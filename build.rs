fn main() {
    // winresource 仅在 Windows 宿主上作为 build-dependency 存在，
    // 必须用 cfg 门控编译（非 Windows 宿主上该 crate 不可用）
    #[cfg(target_os = "windows")]
    {
        // 宿主是 Windows 但目标可能是 macOS/Linux（交叉 cargo check），
        // 需按 CARGO_CFG_TARGET_OS 判断，否则 winresource 报错
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.compile().unwrap();
        }
    }
}