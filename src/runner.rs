//! Run orchestration: modes, thread spawning, cooperative stop semantics.
//!
//! Stop semantics (controller ruling R9) — exactly one final event per run:
//! - one run at a time: [`Runner::start`] returns [`StartError::Busy`] while a
//!   `RunHandle` sits in the slot — the slot IS the busy flag;
//! - a joiner thread is spawned with every run; once the run's workers are
//!   done — the clicker is the driver: a coupled mover is never waited on
//!   past a finished clicker, and one outliving a panicked clicker is
//!   force-stopped and reaped (a panic is the one exit that never raises the
//!   shared stop flag; see `joiner_run`) — it clears the slot and, if
//!   `stop()` was called during the run (`stop_requested`), releases all
//!   keys and sends exactly one [`AppEvent::Stopped`] (guarded by
//!   `stopped_sent` via `compare_exchange`);
//! - a clicker that ends naturally sends [`AppEvent::Complete`] itself and
//!   raises the shared stop flag only afterwards (extinguishing a coupled
//!   mover) — natural end never releases keys and never sends `Stopped`;
//! - [`Runner::stop`] with nothing running still sends one `Stopped` (the
//!   main.js parity: stop without a clicker replies `clicker-stopped`), through
//!   the same `stopped_sent` guard.
//!
//! Failure routing (review hardening): a panicked worker thread ends the run
//! with a single [`AppEvent::Error`] instead of silence, and its run's stop
//! flag is raised so a coupled mover cannot be orphaned; a failed thread spawn
//! tears down the half-built run and fails the start; `Moving` with no
//! coordinates reports [`AppEvent::Complete`] immediately (main.js parity for
//! a mover that cannot start).
//!
//! Global ESC parity (`registerGlobalEsc`/`unregisterGlobalEsc`, main.js:136
//! -153 + call sites): ESC is registered only while a run is live — the
//! runner spawns the hotkey watcher after every run thread exists and it is
//! released by `stop()` (first thing) and by the joiner on every reap, so a
//! failed spawn can never leave Escape grabbed with nothing running.

use std::any::Any;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::coords::Coord;
use crate::input::clicker::{run_hybrid, run_mouse};
use crate::input::mover::run_mover;
use crate::input::{release_all_keys, spawn_capture, spawn_esc_hotkey, CaptureHandle, EscHotkey};
use crate::keys::effective_keys;
use crate::log::log;

/// Duration of the timed clicker modes (`CLICK_DURATION_SECONDS`, main.js:302).
const TIMED_SECONDS: u64 = 10;

/// Joiner poll interval while waiting for the worker threads to finish.
const JOINER_POLL_MS: u64 = 5;

/// What to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Clicks,
    ClicksInfinite,
    Hybrid,
    HybridInfinite,
    Moving,
}

/// Events the runner pushes to the UI. `HotkeyEsc` is emitted by the global
/// ESC watcher ([`crate::input::hotkey`]); `Captured`/`CaptureCancelled`/
/// `CaptureError` by the click-capture worker ([`crate::input::capture`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppEvent {
    HotkeyEsc,
    Complete,
    Stopped,
    Error(String),
    Captured { gen: u64, x: i32, y: i32 },
    CaptureCancelled { gen: u64 },
    CaptureError(String),
}

/// Why a run could not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartError {
    /// A run is already active (the slot is occupied). Also doubles as "not
    /// started" on internal spawn failure: the plan's interface has no other
    /// variant (changing it is out of scope), and the UI treats the result as
    /// a no-op — the failure itself is reported as an [`AppEvent::Error`].
    Busy,
}

/// One run's bookkeeping. Lives in the runner's slot for exactly the lifetime
/// of the run — `Some(handle)` means busy.
struct RunHandle {
    /// Shared cooperative-stop flag: clicker, mover and `stop()` all touch it.
    stop: Arc<AtomicBool>,
    /// Set only by [`Runner::stop`] during an active run; the joiner reacts to
    /// it after joining (release + one `Stopped`).
    stop_requested: AtomicBool,
    /// The one-shot guard for `Stopped` sends, shared with the runner so the
    /// not-busy `stop()` branch and the joiner serialize on the same flag.
    stopped_sent: Arc<AtomicBool>,
    /// `None` for [`Mode::Moving`] (mover-only run).
    clicker: Option<JoinHandle<()>>,
    /// `None` for clicker modes without coordinates.
    mover: Option<JoinHandle<()>>,
}

/// Spawns run threads and owns their lifecycle.
pub struct Runner {
    events: Sender<AppEvent>,
    slot: Arc<Mutex<Option<RunHandle>>>,
    stopped_sent: Arc<AtomicBool>,
    /// Global ESC watcher of the current run (`Arc` so the joiner thread can
    /// own the same slot — same reason as `slot`/`stopped_sent` above).
    /// `Some` only between a successful run publication and its stop/reap:
    /// ESC зарегистрирован только пока идёт прогон — как globalShortcut в
    /// Electron (main.js parity).
    hotkey: Arc<Mutex<Option<EscHotkey>>>,
    /// Live "Add point by click" poller ([`crate::input::capture`]) — `Some`
    /// while one is live. Independent of the run slot on purpose: capture is
    /// available while the clicker is idle AND while it runs (main.js wires
    /// `capture-mouse-click` with no busy check), so it never touches
    /// `RunHandle`, the busy flag or key release.
    capture: Mutex<Option<CaptureHandle>>,
    /// Generation id handed to each capture worker at spawn; `fetch_add`
    /// keeps it monotonic across requests. The UI drops
    /// `Captured`/`CaptureCancelled` answers whose `gen` is older than the
    /// current one (wired in T13) — that is what makes superseding safe for
    /// a late answer of the request it replaced. Atomic per the task
    /// interface, though every current access sits behind the capture lock;
    /// `u64` wraparound needs 2^64 capture requests — unreachable.
    capture_gen: AtomicU64,
}

impl Runner {
    pub fn new(events: Sender<AppEvent>) -> Runner {
        Runner {
            events,
            slot: Arc::new(Mutex::new(None)),
            stopped_sent: Arc::new(AtomicBool::new(false)),
            hotkey: Arc::new(Mutex::new(None)),
            capture: Mutex::new(None),
            capture_gen: AtomicU64::new(1),
        }
    }

    /// `true` while a run's threads are alive (slot occupied).
    pub fn is_busy(&self) -> bool {
        self.slot.lock().expect("runner slot poisoned").is_some()
    }

    /// Start a run; [`StartError::Busy`] if one is already active (or if a
    /// worker could not be spawned — see [`StartError::Busy`]).
    ///
    /// The four clicker modes additionally spawn a coupled no-click mover when
    /// `coords` is non-empty (spec'd feature, shared stop flag); [`Mode::Moving`]
    /// spawns only the mover, with clicks — and with no coordinates it reports
    /// [`AppEvent::Complete`] immediately instead of starting (main.js parity:
    /// `if (!started) { event.reply("clicker-complete"); return; }`).
    pub fn start(
        &self,
        mode: Mode,
        coords: Option<Vec<Coord>>,
        excluded: Option<&[u8]>,
    ) -> Result<(), StartError> {
        let mut guard = self.slot.lock().expect("runner slot poisoned");
        if guard.is_some() {
            return Err(StartError::Busy);
        }
        let coords = coords.unwrap_or_default();

        // Nothing to move: report completion instead of spawning a run whose
        // mover would exit silently with no event at all.
        if mode == Mode::Moving && coords.is_empty() {
            let _ = self.events.send(AppEvent::Complete);
            return Ok(());
        }

        // Fresh run: re-arm the one-shot Stopped guard.
        self.stopped_sent.store(false, Ordering::SeqCst);

        let stop = Arc::new(AtomicBool::new(false));
        let excluded = excluded.map(<[u8]>::to_vec);

        // Builder (not thread::spawn) so OS thread exhaustion is a handled
        // Err, not a panic: every failure funnels into `spawn_failed`, which
        // reaps the partial run before the slot is ever published (or right
        // after, for a failed joiner). The slot guard stays held throughout,
        // so no concurrent start can slip in during teardown.
        let clicker = match mode {
            Mode::Clicks => {
                let events = self.events.clone();
                let worker_stop = Arc::clone(&stop);
                match spawn_worker(move || run_mouse(&worker_stop, &events, Some(TIMED_SECONDS))) {
                    Ok(handle) => Some(handle),
                    Err(_) => return self.spawn_failed(&stop, None, None),
                }
            }
            Mode::ClicksInfinite => {
                let events = self.events.clone();
                let worker_stop = Arc::clone(&stop);
                match spawn_worker(move || run_mouse(&worker_stop, &events, None)) {
                    Ok(handle) => Some(handle),
                    Err(_) => return self.spawn_failed(&stop, None, None),
                }
            }
            Mode::Hybrid => {
                warn_if_no_keys(excluded.as_deref());
                let events = self.events.clone();
                let worker_stop = Arc::clone(&stop);
                match spawn_worker(move || {
                    run_hybrid(
                        &worker_stop,
                        &events,
                        Some(TIMED_SECONDS),
                        excluded.as_deref(),
                    )
                }) {
                    Ok(handle) => Some(handle),
                    Err(_) => return self.spawn_failed(&stop, None, None),
                }
            }
            Mode::HybridInfinite => {
                warn_if_no_keys(excluded.as_deref());
                let events = self.events.clone();
                let worker_stop = Arc::clone(&stop);
                match spawn_worker(move || {
                    run_hybrid(&worker_stop, &events, None, excluded.as_deref())
                }) {
                    Ok(handle) => Some(handle),
                    Err(_) => return self.spawn_failed(&stop, None, None),
                }
            }
            Mode::Moving => None,
        };

        let mover_job = match mode {
            Mode::Moving => Some((true, coords)),
            Mode::Clicks | Mode::ClicksInfinite | Mode::Hybrid | Mode::HybridInfinite
                if !coords.is_empty() =>
            {
                Some((false, coords))
            }
            _ => None,
        };
        let mover = match mover_job
            .map(|(with_click, coords)| {
                let worker_stop = Arc::clone(&stop);
                spawn_worker(move || run_mover(&worker_stop, &coords, with_click))
            })
            .transpose()
        {
            Ok(mover) => mover,
            Err(_) => return self.spawn_failed(&stop, clicker, None),
        };

        *guard = Some(RunHandle {
            stop,
            stop_requested: AtomicBool::new(false),
            stopped_sent: Arc::clone(&self.stopped_sent),
            clicker,
            mover,
        });
        drop(guard);

        let slot = Arc::clone(&self.slot);
        let events = self.events.clone();
        let hotkey = Arc::clone(&self.hotkey);
        if spawn_worker(move || joiner_run(slot, events, hotkey)).is_err() {
            // The joiner is the run's only reaper: without it the published
            // run would clear busy for no one and never emit a final event.
            // The ESC slot is still `None` here (publication happens only in
            // the success branch below), so a failed start cannot leave
            // Escape grabbed — nothing to cancel, by construction.
            let mut guard = self.slot.lock().expect("runner slot poisoned");
            match guard.take() {
                Some(handle) => {
                    let RunHandle {
                        stop,
                        clicker,
                        mover,
                        ..
                    } = handle;
                    self.spawn_failed(&stop, clicker, mover)
                }
                None => {
                    let _ = self
                        .events
                        .send(AppEvent::Error("failed to spawn worker".into()));
                    Err(StartError::Busy)
                }
            }
        } else {
            // ESC parity (main.js:409 `registerGlobalEsc()` right after the
            // spawn succeeded; main.js:628-630 for Moving): the binding is
            // created only after every worker AND the joiner spawned, so a
            // spawn failure never grabs Escape with nothing running. The
            // empty-coords `Moving` early-out and `Busy` returned above this
            // point for the same reason. The watcher publishes its `HotkeyEsc`
            // events through the same channel as the run itself; a press
            // during this window still lands before the joiner stops the
            // watcher, which is exactly what ESC is for.
            *self.hotkey.lock().expect("esc hotkey slot poisoned") =
                Some(spawn_esc_hotkey(self.events.clone()));
            Ok(())
        }
    }

    /// Cooperative stop. Busy: raise the shared flag and mark the run
    /// stopped; the joiner does the join/release/`Stopped` work. Not busy:
    /// still send one `Stopped` (main.js parity for stop-without-clicker),
    /// guarded by the same one-shot flag so repeated stops stay silent.
    /// Either way the run's global ESC binding is released first (main.js
    /// parity: the stop handlers call `unregisterGlobalEsc()`).
    pub fn stop(&self) {
        let guard = self.slot.lock().expect("runner slot poisoned");
        // ESC parity first (main.js stop-clicker handlers call
        // `unregisterGlobalEsc()`): release the binding before touching any
        // stop flags, in both the busy and the idle branch. Slot order
        // (slot → hotkey) matches the joiner's, so this cannot deadlock with
        // a concurrent reap; `take` makes repeated stops no-ops.
        if let Some(hotkey) = self.hotkey.lock().expect("esc hotkey slot poisoned").take() {
            hotkey.stop();
        }
        match guard.as_ref() {
            Some(handle) => {
                handle.stop.store(true, Ordering::SeqCst);
                handle.stop_requested.store(true, Ordering::SeqCst);
            }
            None => {
                if self
                    .stopped_sent
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    let _ = self.events.send(AppEvent::Stopped);
                }
            }
        }
    }

    /// Start a click-capture poller — "Add point by click" (main.js:699).
    /// Supersedes any previous capture (main.js:700-703): the old worker is
    /// stopped and joined BEFORE the new one spawns, so at most one poller
    /// is ever live and a superseded poller can never answer a second time.
    ///
    /// Deliberately independent of the run slot (see the `capture` field
    /// doc): callable while the clicker is idle or while a run is live. The
    /// capture worker owns its ESC detection (async-key polling,
    /// main.js:733), which coexists with a run's global hotkey watcher.
    pub fn start_capture(&self) {
        let mut guard = self.capture.lock().expect("capture slot poisoned");
        // Supersede under the lock (join inside is a considered choice): the
        // worker's first action each iteration is the stop-flag check and it
        // sleeps at most 10 ms per poll, so the join is bounded by ~one poll
        // iteration (~10-20 ms) — same reasoning as joining run workers
        // under the run slot, whose workers never lock it either. Keeping
        // the guard held means "at most one live poller" is literally true
        // at every instant and no second start can slip between the two
        // spawns; the worker takes no locks at all and its final event goes
        // through the never-blocking mpsc channel, so this cannot deadlock.
        // The alternative (spawn first, join via drop guard afterwards)
        // would briefly have two pollers alive and buy nothing.
        if let Some(previous) = guard.take() {
            previous.stop_and_join();
        }
        let gen = self.capture_gen.fetch_add(1, Ordering::SeqCst);
        log("Waiting for mouse click to capture coordinates...");
        // Never fails: on thread-spawn exhaustion this stores an inert
        // handle and the worker reports CaptureError over the channel.
        *guard = Some(spawn_capture(self.events.clone(), gen));
    }

    /// The LAST generation id a [`Runner::start_capture`] handed to a worker
    /// (T13 wiring). `start_capture` returns `()`, so this getter is how the
    /// UI learns the gen of the request it just made: call it AFTER
    /// `start_capture` and keep a copy, then drop
    /// `Captured`/`CaptureCancelled` answers whose `gen` differs — the one
    /// possible late answer of a superseded poller (see `capture.rs`).
    ///
    /// `start_capture` publishes its gen with `fetch_add`, which returns the
    /// PREVIOUS counter value (init 1 → first issued gen is 1, second is 2,
    /// …), so after that call the counter sits one ABOVE the last issued gen
    /// and the raw `load()` here would never match a worker answer. Subtract
    /// the one: the counter only ever grows from 1, so `saturating_sub(1)`
    /// cannot underflow — it just states the pairing invariant explicitly.
    pub fn current_capture_gen(&self) -> u64 {
        self.capture_gen.load(Ordering::SeqCst).saturating_sub(1)
    }

    /// Spawn-failure teardown (review hardening): stop whatever already
    /// spawned, reap it, report one [`AppEvent::Error`], and fail the start.
    /// `StartError::Busy` doubles as "not started" here — the plan's enum has
    /// no other variant (changing the interface is out of scope) and the UI
    /// treats it as a no-op. The caller holds the slot lock (or has already
    /// emptied the slot), so this must not lock again; worker threads never
    /// lock the slot, so joining under it cannot deadlock.
    ///
    /// Keys are deliberately NOT released here: workers exit between hybrid
    /// cycles (batches self-release), so nothing can be left pressed — the
    /// release stays exclusive to the stop path per ruling R9.
    fn spawn_failed(
        &self,
        stop: &AtomicBool,
        clicker: Option<JoinHandle<()>>,
        mover: Option<JoinHandle<()>>,
    ) -> Result<(), StartError> {
        stop.store(true, Ordering::SeqCst);
        if let Some(clicker) = clicker {
            let _ = clicker.join();
        }
        if let Some(mover) = mover {
            let _ = mover.join();
        }
        let _ = self
            .events
            .send(AppEvent::Error("failed to spawn worker".into()));
        Err(StartError::Busy)
    }
}

/// Joiner thread body: wait for both worker threads of the run to finish,
/// then — in one critical section, so concurrent `start`/`stop` serialize
/// behind it — clear busy, release the run's ESC hotkey, join the finished
/// threads, and on a requested stop release all keys and send exactly one
/// [`AppEvent::Stopped`].
fn joiner_run(
    slot: Arc<Mutex<Option<RunHandle>>>,
    events: Sender<AppEvent>,
    hotkey: Arc<Mutex<Option<EscHotkey>>>,
) {
    loop {
        let done = {
            let guard = slot.lock().expect("runner slot poisoned");
            match guard.as_ref() {
                Some(handle) => {
                    let clicker_done = handle.clicker.as_ref().is_none_or(JoinHandle::is_finished);
                    let mover_done = handle.mover.as_ref().is_none_or(JoinHandle::is_finished);
                    // The clicker is the run's driver: once it is done, stop
                    // waiting on a still-live coupled mover here. Either the
                    // clicker ended naturally — it raised the shared stop
                    // flag itself, so the mover is already winding down and
                    // the join below is bounded by one 20 ms slice — or it
                    // PANICKED, and nothing else will ever raise that flag:
                    // waiting for the mover in this loop would deadlock the
                    // run (busy forever, no final event, ESC left grabbed)
                    // while the mover patrols on. A panicked clicker is
                    // force-stopped and reaped in the critical section
                    // below. A mover-only run (Moving, no clicker) still
                    // waits for its mover.
                    clicker_done && (mover_done || handle.clicker.is_some())
                }
                // Only the joiner itself empties the slot; a missing handle
                // means this run was already reaped.
                None => true,
            }
        };
        if done {
            break;
        }
        thread::sleep(Duration::from_millis(JOINER_POLL_MS));
    }

    let mut guard = slot.lock().expect("runner slot poisoned");
    let Some(handle) = guard.take() else {
        return;
    };
    // ESC parity (main.js:437/456/617 — `unregisterGlobalEsc()` runs on every
    // close/error path, natural completion included): the run is over, so its
    // binding goes with it. Done first, inside this same critical section, so
    // a stop that already took the hotkey stays a no-op here and the lock
    // order (slot → hotkey) matches `Runner::stop`.
    if let Some(esc) = hotkey.lock().expect("esc hotkey slot poisoned").take() {
        esc.stop();
    }
    // Review hardening: a panicked worker must not end the run silently. The
    // Error is the run's final event and wins regardless of `stop_requested`;
    // it is sent inside this same critical section, so exactly-once holds and
    // no second send path exists. (Keys are not released here: hybrid cycles
    // self-release their batches, and release stays exclusive to the stop
    // path per ruling R9.)
    //
    // The clicker is joined first — it is the run's driver, and a panic is
    // the ONE exit that never raises the shared stop flag (a natural end
    // raises it after `Complete`; ESC/stop raise it in `Runner::stop`). On a
    // panic it is raised HERE, before the mover join: otherwise a coupled
    // mover would patrol forever after the run is already over (T8-1 rider;
    // the old app never had this gap — its taskkill killed the whole process
    // tree deterministically). Either way the mover join stays bounded: with
    // the flag up it bails within one 20 ms `slice_sleep` slice.
    let clicker_report = handle
        .clicker
        .and_then(|clicker| join_panic(clicker.join(), "clicker"));
    if clicker_report.is_some() {
        handle.stop.store(true, Ordering::SeqCst);
    }
    // The mover is ALWAYS joined — never skipped on a clicker panic — so its
    // JoinHandle is reaped even when only the clicker panicked.
    let mover_report = handle
        .mover
        .and_then(|mover| join_panic(mover.join(), "mover"));
    if let Some(report) = clicker_report.or(mover_report) {
        let _ = events.send(AppEvent::Error(report));
        return;
    }
    if !handle.stop_requested.load(Ordering::SeqCst) {
        return; // natural end: clicker already sent Complete; no release, no Stopped
    }
    release_all_keys();
    if handle
        .stopped_sent
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        let _ = events.send(AppEvent::Stopped);
    }
}

/// Map a worker join result to its panic report (`"<worker> thread panicked"`),
/// or `None` when the thread exited cleanly.
fn join_panic(result: Result<(), Box<dyn Any + Send>>, worker: &str) -> Option<String> {
    result.err().map(|_| format!("{worker} thread panicked"))
}

/// main.js parity (`warnIfNoKeysEnabled`, main.js:479-483): a hybrid run with
/// every key excluded is still structurally valid — click + bare Shift
/// batches — but the user probably did not mean it, so log a heads-up before
/// the workers start. Called only from the hybrid arms (main.js invokes it
/// only in the hybrid handlers), which keeps the Busy and empty-coordinates
/// `Moving` early-outs warning-free. The set is computed here once per start;
/// the dispatch itself passes `excluded` to [`run_hybrid`], whose interface
/// (`Option<&[u8]>`) stays untouched per this task's file scope.
fn warn_if_no_keys(excluded: Option<&[u8]>) {
    if effective_keys(excluded).keys.is_empty() {
        log("Warning: all keys are excluded — the clicker will only click");
    }
}

/// Builder-based spawn: OS thread exhaustion surfaces as `Err` instead of the
/// `thread::spawn` panic, so a half-built run can be torn down cleanly.
fn spawn_worker<F>(f: F) -> std::io::Result<JoinHandle<()>>
where
    F: FnOnce() + Send + 'static,
{
    thread::Builder::new().spawn(f)
}
