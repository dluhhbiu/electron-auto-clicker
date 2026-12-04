//! Run orchestration: modes, thread spawning, cooperative stop semantics.
//!
//! Stop semantics (controller ruling R9) — exactly one final event per run:
//! - one run at a time: [`Runner::start`] returns [`StartError::Busy`] while a
//!   `RunHandle` sits in the slot — the slot IS the busy flag;
//! - a joiner thread is spawned with every run; once both worker threads have
//!   finished it clears the slot and, if `stop()` was called during the run
//!   (`stop_requested`), releases all keys and sends exactly one
//!   [`AppEvent::Stopped`] (guarded by `stopped_sent` via `compare_exchange`);
//! - a clicker that ends naturally sends [`AppEvent::Complete`] itself and
//!   raises the shared stop flag only afterwards (extinguishing a coupled
//!   mover) — natural end never releases keys and never sends `Stopped`;
//! - [`Runner::stop`] with nothing running still sends one `Stopped` (the
//!   main.js parity: stop without a clicker replies `clicker-stopped`), through
//!   the same `stopped_sent` guard.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::coords::Coord;
use crate::input::clicker::{run_hybrid, run_mouse};
use crate::input::mover::run_mover;
use crate::input::release_all_keys;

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

/// Events the runner (and, later, the hotkey/capture layers) push to the UI.
/// `HotkeyEsc`/`Captured`/`CaptureCancelled`/`CaptureError` are reserved for
/// Tasks 10/11.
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
    /// A run is already active (the slot is occupied).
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
}

impl Runner {
    pub fn new(events: Sender<AppEvent>) -> Runner {
        Runner {
            events,
            slot: Arc::new(Mutex::new(None)),
            stopped_sent: Arc::new(AtomicBool::new(false)),
        }
    }

    /// `true` while a run's threads are alive (slot occupied).
    pub fn is_busy(&self) -> bool {
        self.slot.lock().expect("runner slot poisoned").is_some()
    }

    /// Start a run; [`StartError::Busy`] if one is already active.
    ///
    /// The four clicker modes additionally spawn a coupled no-click mover when
    /// `coords` is non-empty (spec'd feature, shared stop flag); [`Mode::Moving`]
    /// spawns only the mover, with clicks.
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
        // Fresh run: re-arm the one-shot Stopped guard.
        self.stopped_sent.store(false, Ordering::SeqCst);

        let stop = Arc::new(AtomicBool::new(false));
        let coords = coords.unwrap_or_default();
        let excluded = excluded.map(<[u8]>::to_vec);

        let clicker = match mode {
            Mode::Clicks => {
                let events = self.events.clone();
                let stop = Arc::clone(&stop);
                Some(thread::spawn(move || {
                    run_mouse(&stop, &events, Some(TIMED_SECONDS))
                }))
            }
            Mode::ClicksInfinite => {
                let events = self.events.clone();
                let stop = Arc::clone(&stop);
                Some(thread::spawn(move || run_mouse(&stop, &events, None)))
            }
            Mode::Hybrid => {
                let events = self.events.clone();
                let stop = Arc::clone(&stop);
                Some(thread::spawn(move || {
                    run_hybrid(&stop, &events, Some(TIMED_SECONDS), excluded.as_deref())
                }))
            }
            Mode::HybridInfinite => {
                let events = self.events.clone();
                let stop = Arc::clone(&stop);
                Some(thread::spawn(move || {
                    run_hybrid(&stop, &events, None, excluded.as_deref())
                }))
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
        let mover = mover_job.map(|(with_click, coords)| {
            let stop = Arc::clone(&stop);
            thread::spawn(move || run_mover(&stop, &coords, with_click))
        });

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
        thread::spawn(move || joiner_run(slot, events));
        Ok(())
    }

    /// Cooperative stop. Busy: raise the shared flag and mark the run
    /// stopped; the joiner does the join/release/`Stopped` work. Not busy:
    /// still send one `Stopped` (main.js parity for stop-without-clicker),
    /// guarded by the same one-shot flag so repeated stops stay silent.
    pub fn stop(&self) {
        let guard = self.slot.lock().expect("runner slot poisoned");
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
}

/// Joiner thread body: wait for both worker threads of the run to finish,
/// then — in one critical section, so concurrent `start`/`stop` serialize
/// behind it — clear busy, join the finished threads, and on a requested stop
/// release all keys and send exactly one [`AppEvent::Stopped`].
fn joiner_run(slot: Arc<Mutex<Option<RunHandle>>>, events: Sender<AppEvent>) {
    loop {
        let done = {
            let guard = slot.lock().expect("runner slot poisoned");
            match guard.as_ref() {
                Some(handle) => {
                    handle.clicker.as_ref().is_none_or(JoinHandle::is_finished)
                        && handle.mover.as_ref().is_none_or(JoinHandle::is_finished)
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
    if let Some(clicker) = handle.clicker {
        let _ = clicker.join();
    }
    if let Some(mover) = handle.mover {
        let _ = mover.join();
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
