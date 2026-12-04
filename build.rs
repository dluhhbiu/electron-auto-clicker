//! Embeds `assets/icon.ico` into the Windows executable resources.
//! No-op on non-Windows targets.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.compile()
            .expect("failed to compile Windows resources (assets/icon.ico)");
    }
}
