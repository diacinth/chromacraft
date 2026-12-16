fn main() {
    // winresource only exists as a build-dependency on Windows hosts,
    // so its use must be cfg-gated (the crate is unavailable elsewhere)
    #[cfg(target_os = "windows")]
    {
        // The host may be Windows while the target is macOS/Linux (cross
        // cargo check); gate on CARGO_CFG_TARGET_OS or winresource errors out
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.compile().unwrap();
        }
    }
}