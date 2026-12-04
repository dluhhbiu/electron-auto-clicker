//! Clicker run loops: mouse-only and hybrid (the Bongo Cat cycle).
//!
//! Run-layer half of the C# `MouseClicker`/`HybridClicker` PowerShell scripts
//! (`main.js:282-299`, `main.js:203-278`): the deadline/stop loop replaces the
//! script's `while` + `Stopwatch`, the log lines are the `Write-Output` ports.
//! Cooperative stop: a raised `stop` flag means a silent exit — the runner's
//! joiner thread owns the single `Stopped` event and the key release.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use crate::keys::effective_keys;
use crate::log::log;
use crate::runner::AppEvent;

use super::{build_hybrid_batches, click_once, send_batch, HybridBatches};

/// One hybrid cycle: the four SendInput batches in order, with the C# timing
/// contract — `Sleep(15)/Sleep(10)/Sleep(15)/Sleep(10)` between them as PLAIN
/// sleeps (`main.js:255-264`). Never `slice_sleep` here: the rhythm is part of
/// what Bongo Cat sees.
pub fn smash(batches: &HybridBatches) {
    send_batch(&batches.press1);
    thread::sleep(Duration::from_millis(15));
    send_batch(&batches.release1);
    thread::sleep(Duration::from_millis(10));
    send_batch(&batches.press2);
    thread::sleep(Duration::from_millis(15));
    send_batch(&batches.release2);
    thread::sleep(Duration::from_millis(10));
}

/// Mouse-only loop: `click_once()` until the (optional) deadline or a stop.
/// Natural end logs and emits exactly one [`AppEvent::Complete`], then raises
/// `stop` AFTER the event so a coupled mover dies with the clicker; a stop
/// exits silently (the joiner owns `Stopped`).
pub fn run_mouse(stop: &AtomicBool, events: &Sender<AppEvent>, seconds: Option<u64>) {
    let deadline = seconds.map(|secs| Instant::now() + Duration::from_secs(secs));
    let mut clicks: u64 = 0;
    loop {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        if let Some(deadline) = deadline {
            if Instant::now() >= deadline {
                break;
            }
        }
        click_once();
        clicks += 1;
    }
    log(&format!("Done. Total clicks: {clicks}"));
    let _ = events.send(AppEvent::Complete);
    stop.store(true, Ordering::SeqCst);
}

/// Hybrid loop: `smash()` per cycle until the (optional) deadline or a stop.
/// The key set comes from [`effective_keys`] per run (`excluded: None` keeps
/// the F/R defaults). Natural end logs the C# summary line and emits
/// [`AppEvent::Complete`], then raises `stop` after the event; a stop exits
/// silently.
pub fn run_hybrid(
    stop: &AtomicBool,
    events: &Sender<AppEvent>,
    seconds: Option<u64>,
    excluded: Option<&[u8]>,
) {
    let effective = effective_keys(excluded);
    let batches = build_hybrid_batches(&effective.keys, &effective.alpha_keys);
    // actionsPerCycle = 1 click + keys + 1 shift + alpha (`main.js:217`).
    let actions_per_cycle = 1 + effective.keys.len() + 1 + effective.alpha_keys.len();
    let deadline = seconds.map(|secs| Instant::now() + Duration::from_secs(secs));
    let stopwatch = Instant::now();
    let mut cycles: u64 = 0;
    loop {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        if let Some(deadline) = deadline {
            if Instant::now() >= deadline {
                break;
            }
        }
        smash(&batches);
        cycles += 1;
    }
    let total_actions = cycles * actions_per_cycle as u64;
    log(&format!(
        "Done. Cycles: {cycles}, Total actions: {total_actions} in {}ms",
        stopwatch.elapsed().as_millis()
    ));
    let _ = events.send(AppEvent::Complete);
    stop.store(true, Ordering::SeqCst);
}
