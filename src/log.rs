//! Append-only file log, replacing the renderer's "log" channel persistence.
//!
//! std-only by design (controller ruling: no new dependencies): the timestamp
//! is unix-epoch seconds from `SystemTime`, formatted `[<secs>] <msg>`. Every
//! I/O error is swallowed — the log must never crash or slow down the clicker
//! run, so there is no `Result` and no panic path.

use std::fs;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::settings::config_dir;

/// Append `[<epoch-secs>] <msg>\n` to `config_dir()/clicker.log`, creating the
/// parent directory when missing. Best-effort append: a failed write is
/// silently dropped (the same policy as the C# scripts' `Write-Output` lines,
/// which the Electron build merely forwarded to a UI pane).
pub fn log(msg: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = config_dir().join("clicker.log");
    if let Some(parent) = path.parent() {
        if fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let _ = writeln!(file, "[{secs}] {msg}");
}
