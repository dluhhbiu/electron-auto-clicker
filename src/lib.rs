// The app shell pulls the target-gated `runner`, so it is Windows-only too —
// the host test suite (`cargo test --lib`) keeps compiling without it.
#[cfg(windows)]
pub mod app;
pub mod coords;
pub mod i18n;
pub mod input;
pub mod keys;
#[cfg(windows)]
pub mod log;
#[cfg(windows)]
pub mod runner;
pub mod settings;
