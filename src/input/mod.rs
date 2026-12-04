//! SendInput primitives for the hybrid clicker — the Bongo Cat contract.
//!
//! Two layers (controller ruling R2): this module holds the pure, ungated
//! batch composition ([`PlanItem`]/[`Batch`]/[`build_hybrid_batches`]), a
//! byte-exact port of the C# `HybridClicker` static ctor (`main.js:216-253`).
//! The Win32 senders live in the target-gated `primitives` submodule, whose
//! items are re-exported here so callers just use `input::send_batch` & co.

use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

#[cfg(windows)]
pub mod primitives;

// Run-loop submodules (controller rulings R7/R8): everything below pulls the
// gated Win32 senders, so the whole set is compiled only on Windows targets.
#[cfg(windows)]
pub mod capture;
#[cfg(windows)]
pub mod clicker;
#[cfg(windows)]
pub mod hotkey;
#[cfg(windows)]
pub mod mover;

#[cfg(windows)]
pub use capture::{spawn_capture, CaptureHandle};
#[cfg(windows)]
pub use hotkey::{spawn_esc_hotkey, EscHotkey};
#[cfg(windows)]
pub use primitives::{click_once, release_all_keys, send_batch, set_cursor_pos};

/// VK_SHIFT — hardcoded 0x10 exactly as in the C# sources (`main.js:238`).
pub const VK_SHIFT: u8 = 0x10;

/// A keyboard event plan: virtual-key code plus direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPress {
    pub vk: u8,
    pub keyup: bool,
}

/// A left-button event plan: `true` = LEFTDOWN, `false` = LEFTUP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MousePress {
    pub down: bool,
}

/// One planned SendInput entry, still independent of the `windows` crate so
/// the composition is host-testable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanItem {
    Key(KeyPress),
    Mouse(MousePress),
}

/// One SendInput batch: entries are sent in order in a single call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch(pub Vec<PlanItem>);

/// The four hybrid-cycle batches, mirroring `batch1Press`/`batch1Release`/
/// `batch2Press`/`batch2Release` in the C# `HybridClicker` (`main.js:210-213`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridBatches {
    pub press1: Batch,
    pub release1: Batch,
    pub press2: Batch,
    pub release2: Batch,
}

/// Compose the hybrid clicker batches — byte-exact port of the C#
/// `HybridClicker` static ctor (`main.js:216-253`):
///
/// - press1:   `[Mouse(down)] + keys.map(Key{vk, keyup:false})`
/// - release1: `[Mouse(up)]   + keys.map(Key{vk, keyup:true})`
/// - press2:   `[Shift down]  + alpha_keys.map(Key{vk, keyup:false})`
/// - release2: `alpha_keys.map(Key{vk, keyup:true}) + [Shift up]` — Shift LAST
pub fn build_hybrid_batches(keys: &[u8], alpha_keys: &[u8]) -> HybridBatches {
    let press1: Vec<PlanItem> = std::iter::once(PlanItem::Mouse(MousePress { down: true }))
        .chain(
            keys.iter()
                .map(|&vk| PlanItem::Key(KeyPress { vk, keyup: false })),
        )
        .collect();
    let release1: Vec<PlanItem> = std::iter::once(PlanItem::Mouse(MousePress { down: false }))
        .chain(
            keys.iter()
                .map(|&vk| PlanItem::Key(KeyPress { vk, keyup: true })),
        )
        .collect();
    let press2: Vec<PlanItem> = std::iter::once(PlanItem::Key(KeyPress {
        vk: VK_SHIFT,
        keyup: false,
    }))
    .chain(
        alpha_keys
            .iter()
            .map(|&vk| PlanItem::Key(KeyPress { vk, keyup: false })),
    )
    .collect();
    // C# fills alpha releases first and appends Shift at the last index
    // (`main.js:244-252`) — keep that exact order.
    let release2: Vec<PlanItem> = alpha_keys
        .iter()
        .map(|&vk| PlanItem::Key(KeyPress { vk, keyup: true }))
        .chain(std::iter::once(PlanItem::Key(KeyPress {
            vk: VK_SHIFT,
            keyup: true,
        })))
        .collect();
    HybridBatches {
        press1: Batch(press1),
        release1: Batch(release1),
        press2: Batch(press2),
        release2: Batch(release2),
    }
}

/// Sleep for `total_ms` in steps of at most 20 ms, aborting as soon as `stop`
/// is raised — the cooperative-stop wait used by the mover and capture loops.
/// Layer 1 (host-testable, controller ruling R8): pure std, no Win32.
pub fn slice_sleep(total_ms: u64, stop: &AtomicBool) {
    let mut remaining = total_ms;
    while remaining > 0 {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let step = remaining.min(SLICE_MS);
        thread::sleep(Duration::from_millis(step));
        remaining -= step;
    }
}

/// Maximum slice length of [`slice_sleep`]: stop latency budget per sleep.
const SLICE_MS: u64 = 20;

/// One capture-poll iteration's outcome — the pure, host-testable port of
/// the PowerShell loop body (`main.js:731-745`). The gated [`capture`]
/// submodule feeds it three sampled booleans per iteration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureStep {
    /// Neither terminal condition: keep polling, `was_pressed` updated to
    /// the freshly sampled button state.
    KeepWaiting { was_pressed: bool },
    /// ESC is down — the script prints `CANCELLED` (main.js:734-737).
    Cancelled,
    /// Fresh left-button edge — the script prints `COORDS:x,y`
    /// (main.js:738-743).
    Captured,
}

/// Decide one capture-poll iteration. ESC is checked before the click edge,
/// exactly like the script (both pressed in the same 10 ms window cancels);
/// `was_pressed` only advances when neither terminal branch fired.
pub fn capture_step(was_pressed: bool, lb_down: bool, esc_down: bool) -> CaptureStep {
    if esc_down {
        return CaptureStep::Cancelled;
    }
    if lb_down && !was_pressed {
        return CaptureStep::Captured;
    }
    CaptureStep::KeepWaiting {
        was_pressed: lb_down,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use crate::input::{build_hybrid_batches, capture_step, slice_sleep, CaptureStep, PlanItem};

    // Sample sets from the task brief: n = 3 keys, m = 2 alpha keys.
    const KEYS: [u8; 3] = [0x41, 0x30, 0x60];
    const ALPHA: [u8; 2] = [0x41, 0x42];

    fn key(item: &PlanItem) -> (u8, bool) {
        match item {
            PlanItem::Key(k) => (k.vk, k.keyup),
            PlanItem::Mouse(_) => panic!("expected Key, got Mouse"),
        }
    }

    fn mouse(item: &PlanItem) -> bool {
        match item {
            PlanItem::Mouse(m) => m.down,
            PlanItem::Key(_) => panic!("expected Mouse, got Key"),
        }
    }

    /// batch lengths are (1+n, 1+n, 1+m, m+1)
    #[test]
    fn batch_lengths_are_one_plus_n_one_plus_n_one_plus_m_m_plus_one() {
        let b = build_hybrid_batches(&KEYS, &ALPHA);
        assert_eq!(b.press1.0.len(), 1 + KEYS.len());
        assert_eq!(b.release1.0.len(), 1 + KEYS.len());
        assert_eq!(b.press2.0.len(), 1 + ALPHA.len());
        assert_eq!(b.release2.0.len(), ALPHA.len() + 1);
    }

    /// press1 opens with the mouse LEFTDOWN, release1 with LEFTUP
    #[test]
    fn press1_opens_with_mouse_down_release1_with_mouse_up() {
        let b = build_hybrid_batches(&KEYS, &ALPHA);
        assert_eq!(
            b.press1.0[0],
            PlanItem::Mouse(super::MousePress { down: true })
        );
        assert_eq!(
            b.release1.0[0],
            PlanItem::Mouse(super::MousePress { down: false })
        );
    }

    /// press1 keys follow `keys` in order, all keydowns
    #[test]
    fn press1_keys_follow_keys_in_order_as_keydowns() {
        let b = build_hybrid_batches(&KEYS, &ALPHA);
        for (i, expected) in KEYS.iter().enumerate() {
            assert_eq!(key(&b.press1.0[1 + i]), (*expected, false));
        }
    }

    /// release1 keys follow `keys` in order, all keyups
    #[test]
    fn release1_keys_follow_keys_in_order_as_keyups() {
        let b = build_hybrid_batches(&KEYS, &ALPHA);
        for (i, expected) in KEYS.iter().enumerate() {
            assert_eq!(key(&b.release1.0[1 + i]), (*expected, true));
        }
    }

    /// press2 opens with Shift (0x10) keydown, then alpha keys in order
    #[test]
    fn press2_opens_with_shift_then_alpha_in_order() {
        let b = build_hybrid_batches(&KEYS, &ALPHA);
        assert_eq!(key(&b.press2.0[0]), (0x10, false));
        for (i, expected) in ALPHA.iter().enumerate() {
            assert_eq!(key(&b.press2.0[1 + i]), (*expected, false));
        }
    }

    /// release2 is alpha keyups in order, with Shift keyup LAST
    #[test]
    fn release2_is_alpha_keyups_then_shift_keyup_last() {
        let b = build_hybrid_batches(&KEYS, &ALPHA);
        for (i, expected) in ALPHA.iter().enumerate() {
            assert_eq!(key(&b.release2.0[i]), (*expected, true));
        }
        let last = b.release2.0.last().expect("release2 is never empty");
        assert_eq!(
            key(last),
            (0x10, true),
            "Shift must be the LAST release2 item"
        );
    }

    /// exact numbers on the real key universe: all 86 keys, 26 alpha
    #[test]
    fn real_universe_lengths_all_86_keys_26_alpha() {
        let effective = crate::keys::effective_keys(Some(&[]));
        assert_eq!(effective.keys.len(), 86);
        let alpha: Vec<u8> = effective
            .keys
            .iter()
            .copied()
            .filter(|code| (0x41..=0x5A).contains(code))
            .collect();
        assert_eq!(alpha.len(), 26);
        let b = build_hybrid_batches(&effective.keys, &alpha);
        assert_eq!(b.press1.0.len(), 87);
        assert_eq!(b.release1.0.len(), 87);
        assert_eq!(b.press2.0.len(), 27);
        assert_eq!(b.release2.0.len(), 27);
        assert_eq!(key(&b.press2.0[0]), (0x10, false));
        assert_eq!(key(b.release2.0.last().unwrap()), (0x10, true));
    }

    /// default effective set (F/R excluded): 84 keys, 24 alpha — the shipped
    /// hybrid cycle
    #[test]
    fn default_effective_set_lengths_84_keys_24_alpha() {
        let effective = crate::keys::effective_keys(None);
        let b = build_hybrid_batches(&effective.keys, &effective.alpha_keys);
        assert_eq!(effective.keys.len(), 84);
        assert_eq!(effective.alpha_keys.len(), 24);
        assert_eq!(b.press1.0.len(), 85);
        assert_eq!(b.release1.0.len(), 85);
        assert_eq!(b.press2.0.len(), 25);
        assert_eq!(b.release2.0.len(), 25);
        assert_eq!(key(b.release2.0.last().unwrap()), (0x10, true));
    }

    /// empty key lists still produce valid batches (mouse-only + Shift pair)
    #[test]
    fn empty_key_lists_still_produce_valid_batches() {
        let b = build_hybrid_batches(&[], &[]);
        assert_eq!(
            b.press1.0,
            vec![PlanItem::Mouse(super::MousePress { down: true })]
        );
        assert_eq!(
            b.release1.0,
            vec![PlanItem::Mouse(super::MousePress { down: false })]
        );
        assert_eq!(
            b.press2.0,
            vec![PlanItem::Key(super::KeyPress {
                vk: 0x10,
                keyup: false
            })]
        );
        assert_eq!(
            b.release2.0,
            vec![PlanItem::Key(super::KeyPress {
                vk: 0x10,
                keyup: true
            })]
        );
    }

    /// full equality on the sample sets (order-sensitive, catches swaps)
    #[test]
    fn sample_sets_full_equality() {
        let b = build_hybrid_batches(&KEYS, &ALPHA);
        assert_eq!(
            b.press1.0,
            vec![
                PlanItem::Mouse(super::MousePress { down: true }),
                PlanItem::Key(super::KeyPress {
                    vk: 0x41,
                    keyup: false
                }),
                PlanItem::Key(super::KeyPress {
                    vk: 0x30,
                    keyup: false
                }),
                PlanItem::Key(super::KeyPress {
                    vk: 0x60,
                    keyup: false
                }),
            ]
        );
        assert_eq!(
            b.release1.0,
            vec![
                PlanItem::Mouse(super::MousePress { down: false }),
                PlanItem::Key(super::KeyPress {
                    vk: 0x41,
                    keyup: true
                }),
                PlanItem::Key(super::KeyPress {
                    vk: 0x30,
                    keyup: true
                }),
                PlanItem::Key(super::KeyPress {
                    vk: 0x60,
                    keyup: true
                }),
            ]
        );
        assert_eq!(
            b.press2.0,
            vec![
                PlanItem::Key(super::KeyPress {
                    vk: 0x10,
                    keyup: false
                }),
                PlanItem::Key(super::KeyPress {
                    vk: 0x41,
                    keyup: false
                }),
                PlanItem::Key(super::KeyPress {
                    vk: 0x42,
                    keyup: false
                }),
            ]
        );
        assert_eq!(
            b.release2.0,
            vec![
                PlanItem::Key(super::KeyPress {
                    vk: 0x41,
                    keyup: true
                }),
                PlanItem::Key(super::KeyPress {
                    vk: 0x42,
                    keyup: true
                }),
                PlanItem::Key(super::KeyPress {
                    vk: 0x10,
                    keyup: true
                }),
            ]
        );
    }

    /// With the stop flag pre-raised, slice_sleep must bail out almost
    /// immediately instead of sleeping the full duration (TDD Step 1).
    #[test]
    fn slice_sleep_returns_quickly_when_stop_is_pre_raised() {
        let stop = AtomicBool::new(true);
        let started = Instant::now();
        slice_sleep(5000, &stop);
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "slice_sleep(5000) with a pre-raised flag took {:?}",
            started.elapsed()
        );
    }

    /// ESC wins over a simultaneous fresh click edge — script order
    /// (`main.js:734-743` checks escDown first).
    #[test]
    fn capture_step_esc_beats_fresh_click_edge() {
        assert_eq!(capture_step(false, true, true), CaptureStep::Cancelled);
    }

    /// A left-button press while previously up is a fresh edge → Captured.
    #[test]
    fn capture_step_fresh_edge_captures() {
        assert_eq!(capture_step(false, true, false), CaptureStep::Captured);
    }

    /// A button already held at sample time is NOT a fresh edge.
    #[test]
    fn capture_step_held_button_keeps_waiting() {
        assert_eq!(
            capture_step(true, true, false),
            CaptureStep::KeepWaiting { was_pressed: true }
        );
    }

    /// Releasing the button rearms the edge detector.
    #[test]
    fn capture_step_release_rearms() {
        assert_eq!(
            capture_step(true, false, false),
            CaptureStep::KeepWaiting { was_pressed: false }
        );
    }

    /// Fully idle iteration keeps waiting without changing state.
    #[test]
    fn capture_step_idle_keeps_waiting() {
        assert_eq!(
            capture_step(false, false, false),
            CaptureStep::KeepWaiting { was_pressed: false }
        );
    }
}
