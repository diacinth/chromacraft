// 仅在 Windows release 模式下禁用控制台黑窗口
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod color;
mod i18n;
mod icon;
mod screen;

use app::ChromaApp;
use eframe::egui::{IconData, Vec2, ViewportBuilder};
use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyManager,
};
use muda::{Menu, MenuItem};
use std::sync::Arc;
use tray_icon::{Icon as TrayIconImage, TrayIconBuilder};

#[cfg(target_os = "linux")]
use gtk::glib;

// 解析并加载图标（支持 ICO 与内置矢量图回退）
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
    let icon_data = load_custom_icon().unwrap_or_else(|| Arc::new(icon::generate_app_icon()));

    // Linux 下 muda/tray-icon 依赖 GTK，必须在创建托盘前显式初始化
    #[cfg(target_os = "linux")]
    {
        unsafe {
            std::env::set_var("LIBGL_DEBUG", "quiet");
            std::env::set_var("EGL_LOG_LEVEL", "fatal");
        }

        if let Err(e) = gtk::init() {
            eprintln!("Failed to initialize GTK: {:?}", e);
        }

        // 拦截并过滤掉 libayatana-appindicator 烦人的 C 库废弃提示
        glib::log_set_default_handler(|domain, level, message| {
            if let Some(dom) = domain {
                if dom.contains("libayatana-appindicator") {
                    return; // 忽略该库的一切打印
                }
            }
            if message.contains("libayatana-appindicator") {
                return;
            }
            glib::log_default_handler(domain, level, Some(message));
        });
    }

    // 1. 初始化系统托盘菜单
    let tray_menu = Menu::new();
    let item_show = MenuItem::with_id("tray_show", "显示主界面 (Show)", true, None);
    let item_pick = MenuItem::with_id("tray_pick", "吸管取色 (Pick) [Win+Shift+C]", true, None);
    let item_quit = MenuItem::with_id("tray_quit", "退出 (Quit)", true, None);
    let _ = tray_menu.append_items(&[&item_show, &item_pick, &item_quit]);

    let tray_icon_img = TrayIconImage::from_rgba(icon_data.rgba.clone(), icon_data.width, icon_data.height)
        .expect("Failed to create tray icon image");

    // 驻留系统托盘
    let _tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip("炫彩取色器 (ChromaCraft)")
        .with_icon(tray_icon_img)
        .build()
        .ok();

    // 2. 注册全局快捷键 Win + Shift + C
    let hotkey_manager = GlobalHotKeyManager::new().ok();
    let hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyC);
    if let Some(ref manager) = hotkey_manager {
        match manager.register(hotkey) {
          Ok(_) => println!("✓ Global hotkey registered successfully: Ctrl+Alt+C"),
          Err(err) => eprintln!("✗ Failed to register hotkey: {:?}", err),
        }
    }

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
        Box::new(move |_cc| {
            let mut app = ChromaApp::default();
            app.hotkey_manager = hotkey_manager;
            app.hotkey = Some(hotkey);
            Ok(Box::new(app))
        }),
    )
}