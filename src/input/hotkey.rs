//! Global ESC hotkey: `RegisterHotKey` on a dedicated message-pump thread.
//!
//! main.js parity (`registerGlobalEsc`/`unregisterGlobalEsc`, main.js:136-153
//! and their call sites): the ESC binding exists only while a run is live —
//! the runner spawns this watcher right after every run thread exists, and it
//! is released on stop and on every reap. A message pump cannot be polled or
//! selected on (no async handle), so the classic Win32 pattern applies: a
//! dedicated thread owns the hotkey, and stopping it means posting `WM_QUIT`
//! to its thread id — the `GetMessageW` loop returns 0 and unwinds through
//! `UnregisterHotKey`.
//!
//! windows-crate deviations from the controller notes (adapted, crate 0.62):
//! `RegisterHotKey`/`UnregisterHotKey`/`HOT_KEY_MODIFIERS`/`VK_ESCAPE` live in
//! `Win32::UI::Input::KeyboardAndMouse` (not WindowsAndMessaging) and the
//! modifiers type is `HOT_KEY_MODIFIERS` (not `HOT_KEY_MODS`). Everything else
//! matches: `GetMessageW`/`PostThreadMessageW`/`MSG`/`WM_HOTKEY`/`WM_QUIT` in
//! `Win32::UI::WindowsAndMessaging`, `GetCurrentThreadId` in
//! `Win32::System::Threading`, `GetMessageW` returning `BOOL` (`>0` message,
//! `0` = WM_QUIT, `-1` = error).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_HOTKEY, WM_QUIT,
};

use crate::log::log;
use crate::runner::AppEvent;

/// `RegisterHotKey` id — a single global shortcut mirrors the Electron side,
/// which registers exactly one accelerator ("Escape") with no id.
const HOTKEY_ID: i32 = 1;

/// Handle to the spawned ESC watcher. [`EscHotkey::stop`] is idempotent,
/// callable from any thread, and safe before the worker has even registered.
#[derive(Clone)]
pub struct EscHotkey {
    /// Worker thread id, `Some` once the worker has primed its message
    /// queue; `None` only in the early-race window before that (and forever
    /// if the watcher thread itself could not be spawned).
    thread_id: Arc<Mutex<Option<u32>>>,
    /// Early-stop fallback (controller ruling): set by every `stop()` and
    /// checked by the worker right after a successful registration, so a
    /// stop that raced the whole registration still cannot leave the hotkey
    /// grabbed — the worker unregisters immediately instead of pumping.
    cancelled: Arc<AtomicBool>,
}

/// Spawn the ESC watcher thread; the hotkey itself is registered on that
/// thread (a hotkey's `WM_HOTKEY` is delivered to the registering thread's
/// message queue). Never fails: if the watcher thread cannot be spawned the
/// returned handle simply stays inert (`thread_id` is `None`, `stop()` is a
/// no-op) and ESC is never grabbed — main.js parity (`registerGlobalEsc`'s
/// try/catch treats an unregistered shortcut as safe to ignore, main.js:142).
pub fn spawn_esc_hotkey(events: Sender<AppEvent>) -> EscHotkey {
    let hotkey = EscHotkey {
        thread_id: Arc::new(Mutex::new(None)),
        cancelled: Arc::new(AtomicBool::new(false)),
    };
    let worker = hotkey.clone();
    // Builder, not thread::spawn, so OS thread exhaustion degrades to the
    // inert handle above instead of panicking the runner mid-start.
    let _ = thread::Builder::new()
        .name("esc-hotkey".into())
        .spawn(move || worker_run(&worker, events));
    hotkey
}

impl EscHotkey {
    /// Release the global ESC binding: post `WM_QUIT` to the watcher thread,
    /// whose pump then exits and unregisters. Taking the id out makes repeats
    /// no-ops.
    ///
    /// Early-race handling (controller ruling): if the id is still `None`,
    /// the worker has not registered yet — this method has already set the
    /// `cancelled` flag, and the worker checks it right after a successful
    /// registration and exits through `UnregisterHotKey` without ever
    /// pumping. So either the `WM_QUIT` reaches a primed queue, or the flag
    /// pre-empts the pump; the hotkey can never be left grabbed by a stop
    /// that raced the start.
    pub fn stop(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let thread_id = self
            .thread_id
            .lock()
            .expect("esc hotkey thread id poisoned")
            .take();
        if let Some(thread_id) = thread_id {
            // SAFETY: constant message arguments; the id belongs to this
            // hotkey's own watcher thread by construction. The queue is
            // guaranteed to exist at this point — the worker primes it
            // *before* publishing its id (see `worker_run`).
            unsafe {
                let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// Watcher thread body: prime the message queue, publish the thread id,
/// register the hotkey, pump until `WM_QUIT`, unregister.
fn worker_run(hotkey: &EscHotkey, events: Sender<AppEvent>) {
    let thread_id = unsafe { GetCurrentThreadId() };

    // Create this thread's message queue BEFORE publishing the thread id:
    // `PostThreadMessageW` fails for a thread that has no queue yet, and a
    // lost `WM_QUIT` would leave the pump running forever with the hotkey
    // grabbed. A single `PeekMessageW(PM_NOREMOVE)` forces queue creation
    // without consuming anything, closing that race: every `stop()` that
    // observes `Some(id)` posts into a queue that definitely exists.
    let mut msg = MSG::default();
    // SAFETY: valid MSG pointer; no window filter, PM_NOREMOVE only peeks.
    unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
    }
    *hotkey
        .thread_id
        .lock()
        .expect("esc hotkey thread id poisoned") = Some(thread_id);

    // main.js:409/630 — `registerGlobalEsc()`, called only after the run's
    // spawn succeeded; a modifier-less global Escape binding.
    // SAFETY: `None` window = thread-level hotkey, constant id/modifiers.
    let registered = unsafe {
        RegisterHotKey(
            None,
            HOTKEY_ID,
            HOT_KEY_MODIFIERS(0),
            u32::from(VK_ESCAPE.0),
        )
    };
    if registered.is_err() {
        // main.js:141-143: a failed registration is ignored — the run keeps
        // going, ESC just won't stop it globally.
        return;
    }

    // Early-stop fallback: `stop()` ran before registration could be seen;
    // unregister right away instead of pumping a hotkey nothing needs.
    if hotkey.cancelled.load(Ordering::SeqCst) {
        // SAFETY: constant id; the hotkey was registered by this thread.
        unsafe {
            let _ = UnregisterHotKey(None, HOTKEY_ID);
        }
        return;
    }

    loop {
        let mut msg = MSG::default();
        // SAFETY: valid MSG pointer; `None` window = this thread's messages.
        // Returns >0 per message, 0 on WM_QUIT (posted by `stop()`), -1 on
        // error — any non-positive value ends the pump.
        let received = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if received.0 <= 0 {
            break;
        }
        if msg.message == WM_HOTKEY {
            // main.js:138-141: log the press, then route it through the same
            // event stream as a stop-clicker request (`HotkeyEsc` → the app
            // layer calls `Runner::stop`, like `ipcMain.emit("stop-clicker")`).
            log("Global ESC pressed");
            let _ = events.send(AppEvent::HotkeyEsc);
        }
    }

    // main.js:437/456/617 — `unregisterGlobalEsc()` on every close/error
    // path: the binding never outlives the pump that owned it.
    // SAFETY: constant id; the hotkey was registered by this thread.
    unsafe {
        let _ = UnregisterHotKey(None, HOTKEY_ID);
    }
}
