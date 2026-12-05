//! Click-capture worker: polls the left mouse button so "Add point by click"
//! can turn a physical click into coordinates — the Rust twin of the
//! PowerShell capture poller (`main.js:699-797`, script `main.js:706-746`).
//!
//! Parity map:
//! - one poller at a time (main.js:700-703): supersession lives in
//!   [`Runner::start_capture`](crate::runner::Runner::start_capture), which
//!   stops and joins the previous worker before spawning a new one. The old
//!   PowerShell process was `taskkill`-ed with its output dropped
//!   (main.js:80-85); here the stop flag makes the worker exit silently — a
//!   superseded worker sends no further events, though a single answer already
//!   in flight can still race out; the UI drops it by `gen`.
//! - the script's `COORDS:x,y` / `CANCELLED` stdout lines were regex-parsed
//!   by main.js:760-771; the worker instead sends
//!   [`AppEvent::Captured`](crate::runner::AppEvent::Captured) /
//!   [`AppEvent::CaptureCancelled`](crate::runner::AppEvent::CaptureCancelled)
//!   straight over the event channel. Reproducing the stdout text parsing is
//!   a deliberate non-goal — the channel replaces it (as with every other
//!   PowerShell script in this port). The "Waiting for mouse click..."
//!   request log is emitted by `start_capture` (main.js:704 parity).
//! - the `gen` counter is this port's addition (the killed-powershell
//!   design could never answer after supersession; a thread exiting on a
//!   flag can have one answer in flight) — the UI drops answers whose `gen`
//!   is older than the current capture request.
//! - spawn failure: `thread::Builder` (not `thread::spawn`) so OS thread
//!   exhaustion degrades to an inert handle plus one
//!   [`AppEvent::CaptureError`](crate::runner::AppEvent::CaptureError)
//!   instead of a panic — the `spawn_esc_hotkey` precedent. That is why
//!   [`CaptureHandle`] holds an `Option<JoinHandle<()>>` rather than the
//!   plan sketch's bare `JoinHandle`.
//!
//! windows-crate deviations (crate 0.62, adapted): `GetAsyncKeyState` takes
//! the virtual key as `i32` and returns `i16` (Win32 `SHORT`); the
//! "currently pressed" high bit (0x8000 — the C# `-band 0x8000`) does not
//! fit an `i16` literal, so the result is cast to `u16` before masking.
//! `GetCursorPos` takes `*mut POINT` and wraps the Win32 `BOOL` in `Result`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_ESCAPE, VK_LBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

use crate::input::{capture_step, slice_sleep, CaptureStep};
use crate::runner::AppEvent;

/// Poll period of the capture loop — `Start-Sleep -Milliseconds 10`
/// (main.js:745). Also the supersede latency bound: a stopped worker exits
/// within roughly one iteration.
const CAPTURE_POLL_MS: u64 = 10;

/// `GetAsyncKeyState` "currently pressed" high bit — the `-band 0x8000` of
/// the C# (main.js:730-733). `u16` because the windows crate returns the
/// state as `i16`, where `0x8000` is not a legal literal.
const ASYNC_KEY_DOWN: u16 = 0x8000;

/// Handle to the live capture worker: [`CaptureHandle::stop_and_join`]
/// raises the stop flag and waits for the worker's last iteration (the
/// supersede path).
///
/// No `Drop` on purpose: the worker is a thread of this very process, so it
/// dies with the process at app exit — the explicit `taskkill` of
/// main.js:46-57 (`stopCaptureProcess()` on window-all-closed) exists only
/// because the PowerShell poller was a separate child process. Its lifetime
/// is bounded by its handle: the runner supersedes it (stop + join) before
/// any replacement spawns, and the runner lives for the app's lifetime.
pub struct CaptureHandle {
    stop: Arc<AtomicBool>,
    /// `None` only when the worker thread could not be spawned (see the
    /// module doc): the handle is then inert and `stop_and_join` is a no-op.
    joined: Option<JoinHandle<()>>,
}

impl CaptureHandle {
    /// Stop the worker and wait for it to finish — the supersede path. The
    /// wait is bounded by one poll iteration (the worker's FIRST action
    /// each loop is the stop-flag check, and it sleeps at most
    /// [`CAPTURE_POLL_MS`] per iteration), which is what makes joining
    /// under the runner's capture lock safe — see
    /// `Runner::start_capture`.
    pub(crate) fn stop_and_join(self) {
        self.stop.store(true, Ordering::SeqCst);
        // Ignore the join result (panic included): a dead poller goes
        // silent, exactly like a killed PowerShell process whose close
        // carried no COORDS/CANCELLED line — main.js:778-785 sends no reply
        // then either. The loop has no panicking operations (no locks, no
        // indexing), so this path is unreachable barring OOM-level bugs.
        if let Some(joined) = self.joined {
            let _ = joined.join();
        }
    }
}

/// Spawn a capture worker for generation `gen`: sample the left button once
/// (main.js:730), then poll every [`CAPTURE_POLL_MS`] until ESC cancels
/// ([`AppEvent::CaptureCancelled`]), a fresh left-button edge is captured
/// ([`AppEvent::Captured`]), or the stop flag is raised (supersede — silent
/// exit). Never panics: on spawn failure the returned handle is inert and
/// one [`AppEvent::CaptureError`] is sent instead.
pub fn spawn_capture(events: Sender<AppEvent>, gen: u64) -> CaptureHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let worker_events = events.clone();
    // Builder, not thread::spawn, so OS thread exhaustion is handled (see
    // the module doc). The closure sends only through the mpsc channel and
    // touches no locks — joining it under the runner's capture lock is
    // therefore deadlock-free.
    let joined = thread::Builder::new()
        .name("capture-click".into())
        .spawn(move || worker_run(&worker_stop, &worker_events, gen));
    let joined = match joined {
        Ok(joined) => Some(joined),
        Err(_) => {
            let _ = events.send(AppEvent::CaptureError(
                "failed to spawn capture worker".into(),
            ));
            None
        }
    };
    CaptureHandle { stop, joined }
}

/// Worker body — the polling loop of the PowerShell script
/// (main.js:730-746), one decision per iteration via the shared pure
/// [`capture_step`].
fn worker_run(stop: &AtomicBool, events: &Sender<AppEvent>, gen: u64) {
    // Pre-loop sample (main.js:730): a button already held when the poller
    // starts must not count as a fresh click — only a release-then-press
    // edge does.
    let mut was_pressed = key_down(VK_LBUTTON);
    loop {
        // Supersede (main.js:703 `taskkill`s the old process): exit
        // silently, no event — any answer this worker could still emit
        // belongs to a dead request and is dropped UI-side by `gen`.
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let lb_down = key_down(VK_LBUTTON);
        let esc_down = key_down(VK_ESCAPE);
        match capture_step(was_pressed, lb_down, esc_down) {
            CaptureStep::KeepWaiting { was_pressed: next } => {
                was_pressed = next;
                // Sliced sleep doubles as the second stop check: a raised
                // flag cuts the wait short and the next iteration exits.
                slice_sleep(CAPTURE_POLL_MS, stop);
            }
            CaptureStep::Cancelled => {
                let _ = events.send(AppEvent::CaptureCancelled { gen });
                return;
            }
            CaptureStep::Captured => {
                let point = cursor_pos();
                let _ = events.send(AppEvent::Captured {
                    gen,
                    x: point.x,
                    y: point.y,
                });
                return;
            }
        }
    }
}

/// `GetAsyncKeyState` high-bit probe — `true` while the key is physically
/// down. windows 0.62: takes the VK as `i32` and returns the state as `i16`,
/// hence the `u16` recast for the 0x8000 mask (module doc).
fn key_down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: constant virtual-key probe, no pointers involved.
    let state = unsafe { GetAsyncKeyState(i32::from(vk.0)) };
    (state as u16) & ASYNC_KEY_DOWN != 0
}

/// Current cursor position. `GetCursorPos`'s `Result` is ignored on purpose
/// — the script pipes it to `Out-Null` too (main.js:740): on failure the
/// POINT stays zeroed, a case that does not occur on an interactive desktop
/// session.
fn cursor_pos() -> POINT {
    let mut point = POINT::default();
    // SAFETY: valid POINT pointer, filled in by the call.
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}
