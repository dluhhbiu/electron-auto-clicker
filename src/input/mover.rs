//! Mouse-move run loop: walks the captured coordinates in circles forever
//! (until stopped), port of the mover PowerShell script's `while ($true)`
//! (`main.js:545-561`). Runs coupled (no click) beside the four clicker modes
//! or standalone (with click) for the Moving mode.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::coords::Coord;
use crate::input::{click_once, set_cursor_pos, slice_sleep};

/// Walk `coords` in a circle: move → optional click → interval wait.
/// The wait uses [`slice_sleep`] so a raised `stop` cuts it short (≤20 ms
/// granularity). Empty coordinates exit immediately instead of spinning (the
/// script's `$null` catch-loop is a PowerShell artifact, not a behavior to
/// port).
///
/// Deliberately NO per-move logging (controller ruling): at a 10 ms interval
/// that would append ~100 lines/s ≈ 9 MB/h to `clicker.log` — patrol events
/// are noise, and the spec reserves the log for technical lines and timed-run
/// summaries (which [`crate::input::clicker`] emits).
pub fn run_mover(stop: &AtomicBool, coords: &[Coord], with_click: bool) {
    if coords.is_empty() {
        return;
    }
    loop {
        for coord in coords {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            set_cursor_pos(coord.x, coord.y);
            if with_click {
                click_once();
            }
            slice_sleep(coord.interval.max(0) as u64, stop);
        }
    }
}
