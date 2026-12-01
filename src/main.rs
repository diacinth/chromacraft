#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod color;
mod i18n;
mod icon;
mod screen;

use app::ChromaApp;
use eframe::egui::Vec2;

fn main() -> Result<(), eframe::Error> {
    let icon_data = icon::generate_app_icon();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_always_on_top()
            .with_decorations(false)
            .with_inner_size(Vec2::new(130.0, 40.0))
            .with_resizable(false)
            .with_maximize_button(false) // 禁用主窗口最大化
            .with_minimize_button(true)  // 保留主窗口最小化
            .with_decorations(false)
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