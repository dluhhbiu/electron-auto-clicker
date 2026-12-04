//! Windows GUI app: no console window on launch (parity with the Electron
//! build). The attribute only affects the Windows target; host-side
//! `cargo test --lib` on Linux is unaffected.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("This application targets Windows only. Build with --target x86_64-pc-windows-gnu");

#[cfg(windows)]
fn main() -> eframe::Result<()> {
    clicker_app::app::run()
}
