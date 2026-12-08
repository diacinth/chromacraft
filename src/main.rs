// 仅在 Windows release 模式下禁用控制台黑窗口
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod color;
mod i18n;
mod icon;
mod screen;
mod theme;
mod ui;

use app::ChromaApp;
use eframe::egui::{IconData, Vec2, ViewportBuilder};
use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyManager,
};
use muda::{Menu, MenuItem};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use tray_icon::{Icon as TrayIconImage, TrayIconBuilder};

#[cfg(target_os = "linux")]
use gtk::glib;

// 托盘指令原子同步：0 无, 1 显示主界面, 2 开启取色
pub static PENDING_TRAY_ACTION: AtomicU8 = AtomicU8::new(0);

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

    #[cfg(target_os = "linux")]
    {
        unsafe {
            std::env::set_var("LIBGL_DEBUG", "quiet");
            std::env::set_var("EGL_LOG_LEVEL", "fatal");
        }
        if let Err(e) = gtk::init() {
            eprintln!("Failed to initialize GTK: {:?}", e);
        }
        glib::log_set_default_handler(|domain, level, message| {
            if let Some(dom) = domain {
                if dom.contains("libayatana-appindicator") {
                    return;
                }
            }
            if message.contains("libayatana-appindicator") {
                return;
            }
            glib::log_default_handler(domain, level, Some(message));
        });
    }

    // 1. 初始化系统托盘菜单 (统一快捷键为 Ctrl+Alt+C)
    let tray_menu = Menu::new();
    let item_show = MenuItem::with_id("tray_show", "显示主界面 (Show)", true, None);
    let item_pick = MenuItem::with_id("tray_pick", "吸管取色 (Pick) [Ctrl+Alt+C]", true, None);
    let item_quit = MenuItem::with_id("tray_quit", "退出 (Quit)", true, None);
    let _ = tray_menu.append_items(&[&item_show, &item_pick, &item_quit]);

    let tray_icon_img = TrayIconImage::from_rgba(icon_data.rgba.clone(), icon_data.width, icon_data.height)
        .expect("Failed to create tray icon image");

    let _tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip("炫彩取色器 (ChromaCraft)")
        .with_icon(tray_icon_img)
        .build()
        .ok();

    // 2. 注册全局快捷键 Ctrl + Alt + C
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
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();

            // 托盘后台专用常驻线程：实现退出秒杀 + 菜单即时唤醒 UI
            std::thread::spawn(move || {
                let menu_channel = muda::MenuEvent::receiver();
                while let Ok(event) = menu_channel.recv() {
                    match event.id.0.as_str() {
                        "tray_quit" => {
                            // 0 毫秒操作系统级强制秒退！
                            std::process::exit(0);
                        }
                        "tray_show" => {
                            PENDING_TRAY_ACTION.store(1, Ordering::SeqCst);
                            ctx.request_repaint(); // 强制叫醒 UI 处理
                        }
                        "tray_pick" => {
                            PENDING_TRAY_ACTION.store(2, Ordering::SeqCst);
                            ctx.request_repaint(); // 强制叫醒 UI 处理
                        }
                        _ => {}
                    }
                }
            });

            let mut app = ChromaApp::default();
            app.hotkey_manager = hotkey_manager;
            app.hotkey = Some(hotkey);
            Ok(Box::new(app))
        }),
    )
}