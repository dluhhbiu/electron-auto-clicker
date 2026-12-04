//! Target-gated Win32 senders: the `windows`-crate half of [`crate::input`].
//!
//! Digits-true port of the C# `HybridClicker`/`KeyReleaser` P/Invoke calls
//! (`main.js:87-134`, `main.js:155-187`, `main.js:255-264`). Never compiled on
//! non-Windows hosts — the `windows` dependency in Cargo.toml is target-gated.

use core::mem::size_of;
use std::thread;
use std::time::Duration;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, mouse_event, SendInput, INPUT, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

use super::{Batch, PlanItem, VK_SHIFT};

/// One plan entry → a zeroed-then-filled Win32 `INPUT`, matching the C#
/// helpers (`key_input`/`mouse_input`): keydown entries leave `dwFlags` at 0.
fn to_win32_input(item: &PlanItem) -> INPUT {
    let mut input = INPUT::default();
    match item {
        PlanItem::Key(kp) => {
            input.r#type = INPUT_KEYBOARD;
            input.Anonymous.ki = KEYBDINPUT {
                wVk: VIRTUAL_KEY(u16::from(kp.vk)),
                wScan: 0,
                dwFlags: if kp.keyup {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            };
        }
        PlanItem::Mouse(mp) => {
            input.r#type = INPUT_MOUSE;
            input.Anonymous.mi = MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: if mp.down {
                    MOUSEEVENTF_LEFTDOWN
                } else {
                    MOUSEEVENTF_LEFTUP
                },
                time: 0,
                dwExtraInfo: 0,
            };
        }
    }
    input
}

/// Send one batch in a single `SendInput` call; returns how many entries the
/// OS accepted (`main.js:256` passes `batch.Length` and `inputSize` — the
/// windows-crate signature already takes the slice, count is its return).
pub fn send_batch(batch: &Batch) -> u32 {
    let inputs: Vec<INPUT> = batch.0.iter().map(to_win32_input).collect();
    // SAFETY: `inputs` is a valid INPUT array sized by the same `size_of`
    // passed as cbSize; SendInput only reads the slice.
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) }
}

/// One mouse click: LEFTDOWN → 20 ms → LEFTUP → 10 ms — the timed contract of
/// the C# `MouseClicker` cycle (plain `thread::sleep`s, not spin waits).
pub fn click_once() {
    // SAFETY: constant flag arguments, no pointers involved.
    unsafe { mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0) };
    thread::sleep(Duration::from_millis(20));
    unsafe { mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0) };
    thread::sleep(Duration::from_millis(10));
}

/// Move the cursor to screen coordinates; `true` on success (the C# port
/// checked the BOOL return; the windows crate wraps it in `Result`).
pub fn set_cursor_pos(x: i32, y: i32) -> bool {
    // SAFETY: plain two-int Win32 call.
    unsafe { SetCursorPos(x, y).is_ok() }
}

/// Emergency release — port of the C# `KeyReleaser.ReleaseAll`
/// (`main.js:103-117`): LEFTUP, then Shift keyup, then a KEYUP for every key
/// in [`crate::keys::ALL_KEYS`] (order preserved) so no hybrid press can outlive a stop.
pub fn release_all_keys() {
    // SAFETY: constant flags + u8 VK codes copied from ALL_KEYS, no pointers.
    unsafe {
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        keybd_event(VK_SHIFT, 0, KEYEVENTF_KEYUP, 0);
        for vk in crate::keys::ALL_KEYS.iter() {
            keybd_event(*vk, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}
