// 仅在 Windows release 模式下禁用控制台黑窗口
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod autostart;
mod color;
mod i18n;
mod icon;
#[cfg(target_os = "linux")]
mod portal;
mod screen;
mod theme;
mod ui;
mod update;

use app::ChromaApp;
use eframe::egui::{FontData, FontDefinitions, FontFamily, IconData, Vec2, ViewportBuilder};
use global_hotkey::GlobalHotKeyManager;
use muda::{Menu, MenuItem};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use tray_icon::{Icon as TrayIconImage, TrayIconBuilder};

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
    // 标准命令行参数（.desktop 规范会探测 --help/--version）：打印即退，不起 GUI
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("ChromaCraft {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!("ChromaCraft {} — 跨平台屏幕取色器", env!("CARGO_PKG_VERSION"));
        println!("用法: chromacraft [--pick] [--tray]");
        println!("  --pick: 直接取色（已有实例则唤醒其取色）");
        println!("  --tray: 启动即静默进托盘不弹窗（开机自启项统一携带）");
        return Ok(());
    }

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
    if let Some(ref si) = single_instance
        && !si.is_single() {
            // --pick：请求已有实例直接取色（Wayland 下由系统自定义快捷键调用）
            let pick = std::env::args().any(|a| a == "--pick");
            app::ChromaApp::notify_existing_instance(pick);
            return Ok(());
        }

    let icon_data = load_custom_icon().unwrap_or_else(|| Arc::new(icon::generate_app_icon()));

    // 启动后台查一次新版本（失败静默，设置关于区被动提示）
    update::spawn_check();

    // Linux 降噪：托盘已改用 ksni（D-Bus）后端，不再依赖 GTK 主循环
    #[cfg(target_os = "linux")]
    {
        unsafe {
            std::env::set_var("LIBGL_DEBUG", "quiet");
            std::env::set_var("EGL_LOG_LEVEL", "fatal");
        }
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
        // 悬浮文案先置空，启动后由 sync_tray_menu_texts 按配置语言统一填充
        .with_icon(tray_icon_img)
        .build()
        .ok();

    // 2. 注册全局取色热键（用户可配置，启动时从 settings.json 读取）
    let hotkey_config = app::ChromaApp::load_config()
        .map(|c| c.hotkey)
        .unwrap_or_default();
    let hotkey = hotkey_config.to_hotkey();
    // Wayland：X11 热键注册在 XWayland 里收不到 compositor 按键，改走 GlobalShortcuts portal
    #[cfg(target_os = "linux")]
    let wayland = screen::wayland_session::is_wayland();
    #[cfg(target_os = "linux")]
    if wayland {
        portal::ensure_runtime(hotkey_config.portal_trigger());
        println!("Wayland session: using portal global shortcuts ({})", hotkey_config.display());
    }
    let hotkey_manager = GlobalHotKeyManager::new().ok();
    #[cfg(target_os = "linux")]
    let skip_x11_hotkey = wayland;
    #[cfg(not(target_os = "linux"))]
    let skip_x11_hotkey = false;
    let mut hotkey_status = app::HotkeyStatus::Ok;
    if !skip_x11_hotkey {
        match (&hotkey_manager, hotkey) {
            (Some(manager), Some(hk)) => match manager.register(hk) {
                Ok(_) => println!("✓ Global hotkey registered successfully: {}", hotkey_config.display()),
                Err(err) => {
                    eprintln!("✗ Failed to register hotkey: {:?}", err);
                    hotkey_status = app::HotkeyStatus::Conflict;
                }
            },
            _ => {
                hotkey_status = app::HotkeyStatus::Unavailable;
            }
        }
    }

    // 2.5 跨进程唤醒监听：仅绑定本机回环，端口写入配置文件供第二实例连接
    let instance_listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .and_then(|l| {
            l.set_nonblocking(true)?;
            Ok(l)
        })
        .ok();
    if let Some(ref listener) = instance_listener
        && let Ok(addr) = listener.local_addr() {
            let port_path = app::ChromaApp::wake_port_path();
            if let Some(parent) = port_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(port_path, addr.port().to_string());
        }

        #[allow(unused_mut)] // 仅 Linux Wayland 下需要 mut（追加透明选项）
        let mut viewport = ViewportBuilder::default()
            .with_always_on_top()
            .with_decorations(false)
            .with_inner_size(Vec2::new(130.0, 40.0))
            .with_resizable(false)
            .with_maximize_button(false)
            .with_minimize_button(true)
            .with_icon(icon_data)
            .with_title("炫彩取色器");
        // Wayland：透明窗口（取色等待期提交空帧即隐形，黑底会盖住系统取色器）；
        // 其它平台保持不透明，渲染行为不变
        #[cfg(target_os = "linux")]
        if screen::wayland_session::is_wayland() {
            viewport = viewport
                .with_transparent(true)
                // app_id 对齐自动安装的 .desktop 文件名，GNOME Dash 才能
                // 匹配到应用图标（否则显示通用占位齿轮）
                .with_app_id("com.chromacraft.ColorPicker");
        }
        let options = eframe::NativeOptions {
            viewport,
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

            let app = ChromaApp {
                hotkey_manager,
                hotkey,
                hotkey_status,
                tray_show_item: Some(item_show),
                tray_pick_item: Some(item_pick),
                tray_quit_item: Some(item_quit),
                tray_icon,
                single_instance,
                instance_listener,
                ..Default::default()
            };
            app.sync_tray_menu_texts();
            Ok(Box::new(app))
        }),
    )
}