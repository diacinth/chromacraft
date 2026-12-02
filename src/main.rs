#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod color;
mod i18n;
mod icon;
mod screen;

use app::ChromaApp;
use eframe::egui::{IconData, Vec2, ViewportBuilder};
use std::sync::Arc;

// 从 assets/icon.ico 读取并解析为窗口原生 RGBA 图标
fn load_custom_icon() -> Option<Arc<IconData>> {
    let icon_bytes = include_bytes!("../assets/icon.ico");
    let image = image::load_from_memory(icon_bytes).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(Arc::new(IconData {
        rgba: image.into_raw(),
        width,
        height,
    }))
}

fn main() -> Result<(), eframe::Error> {
    // 优先使用 assets/icon.ico，解析失败则回退至旧的 icon 模块生成
    let icon_data = load_custom_icon().unwrap_or_else(|| Arc::new(icon::generate_app_icon()));

    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_always_on_top()
            .with_decorations(false)
            .with_inner_size(Vec2::new(130.0, 40.0))
            .with_resizable(false)
            .with_maximize_button(false)
            .with_minimize_button(true)
            .with_icon(icon_data)
            .with_title("炫彩取色器"),
        ..Default::default()
    };

    eframe::run_native(
        "ChromaCraft Color Picker",
        options,
        Box::new(|_cc| Ok(Box::new(ChromaApp::default()))),
    )
}