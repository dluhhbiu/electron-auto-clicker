#[cfg(not(windows))]
compile_error!("This application targets Windows only. Build with --target x86_64-pc-windows-gnu");

#[cfg(windows)]
fn main() -> eframe::Result<()> {
    clicker_app::app::run()
}
