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
use eframe::egui::{FontData, FontDefinitions, FontFamily, IconData, Vec2, ViewportBuilder};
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

// 托盘指令原子同步：0 无, 1 显示主界面, 2 开启取色, 3 请求优雅退出
pub static PENDING_TRAY_ACTION: AtomicU8 = AtomicU8::new(0);

/// 启动退出兜底线程：优雅退出（ViewportCommand::Close）若 800ms 内未完成则硬退
pub fn arm_quit_watchdog() {
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(800));
        std::process::exit(0);
    });
}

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

/// 注册内嵌 CJK 子集字体为最高优先级，保证三平台中文/符号渲染一致
/// 字体由 tools/gen_font_subset.py 生成；emoji 保留 egui 内置字体回退
fn setup_fonts(ctx: &eframe::egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "chroma_ui".to_owned(),
        Arc::new(FontData::from_static(include_bytes!("../assets/ui_font.ttf"))),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "chroma_ui".to_owned());
    }
    ctx.set_fonts(fonts);
}

/// 单实例唯一标识（Windows 命名互斥体 / Linux 抽象 socket / macOS 锁文件名）
const SINGLE_INSTANCE_ID: &str = "com.chromacraft.colorpicker.instance";

fn main() -> Result<(), eframe::Error> {
    // 0. 单实例检测：已有实例在跑则唤醒其主界面后静默退出（macOS 锁文件需完整路径）
    let instance_key = if cfg!(target_os = "macos") {
        let lock_path = app::ChromaApp::config_file_path()
            .parent()
            .map(|p| p.join("instance.lock"))
            .unwrap_or_else(|| std::path::PathBuf::from("chroma_instance.lock"));
        if let Some(parent) = lock_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        lock_path.to_string_lossy().into_owned()
    } else {
        SINGLE_INSTANCE_ID.to_owned()
    };
    let single_instance = single_instance::SingleInstance::new(&instance_key).ok();
    if let Some(ref si) = single_instance {
        if !si.is_single() {
            app::ChromaApp::notify_existing_instance();
            return Ok(());
        }
    }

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

    // 1. 初始化系统托盘菜单（文案随配置语言，启动后由 sync_tray_menu_texts 同步）
    let tray_menu = Menu::new();
    let item_show = MenuItem::with_id("tray_show", "", true, None);
    let item_pick = MenuItem::with_id("tray_pick", "", true, None);
    let item_quit = MenuItem::with_id("tray_quit", "", true, None);
    let _ = tray_menu.append_items(&[&item_show, &item_pick, &item_quit]);

    let tray_icon_img = TrayIconImage::from_rgba(icon_data.rgba.clone(), icon_data.width, icon_data.height)
        .expect("Failed to create tray icon image");

    let tray_icon = TrayIconBuilder::new()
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

    // 2.5 跨进程唤醒监听：仅绑定本机回环，端口写入配置文件供第二实例连接
    let instance_listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .and_then(|l| {
            l.set_nonblocking(true)?;
            Ok(l)
        })
        .ok();
    if let Some(ref listener) = instance_listener {
        if let Ok(addr) = listener.local_addr() {
            let port_path = app::ChromaApp::wake_port_path();
            if let Some(parent) = port_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(port_path, addr.port().to_string());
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
            setup_fonts(&ctx);

            // 托盘后台常驻线程：只做指令转发 + 唤醒 UI，退出逻辑统一在 UI 线程优雅处理
            std::thread::spawn(move || {
                let menu_channel = muda::MenuEvent::receiver();
                while let Ok(event) = menu_channel.recv() {
                    match event.id.0.as_str() {
                        "tray_quit" => {
                            PENDING_TRAY_ACTION.store(3, Ordering::SeqCst);
                            ctx.request_repaint(); // 叫醒 UI 走 request_quit 优雅退出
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
            app.tray_show_item = Some(item_show);
            app.tray_pick_item = Some(item_pick);
            app.tray_quit_item = Some(item_quit);
            app.tray_icon = tray_icon;
            app.single_instance = single_instance;
            app.instance_listener = instance_listener;
            app.sync_tray_menu_texts();
            Ok(Box::new(app))
        }),
    )
}