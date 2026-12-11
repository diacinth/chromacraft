//! Wayland 会话的 Portal 通道（仅 Linux 编译）：
//! - PickColor portal：系统原生取色 UI（GNOME/KDE 自带放大镜），实时瞄准、
//!   点击返回真实屏幕像素色。Wayland 安全模型禁止应用直接读屏，这是正规通道
//! - GlobalShortcuts portal：Wayland 下 X11 全局热键收不到按键（注册在 XWayland
//!   里但 compositor 不转发），经 compositor 正规通道绑定 Ctrl+Alt+C
//!
//! ashpd 是异步 API：专用线程跑 current-thread tokio runtime，
//! UI 线程经原子标记触发、经 Mutex 槽位取结果（与托盘指令的解耦方式一致）

use crate::color::ColorModel;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// 应用身份（portal 权限管理/Dash 窗口匹配/.desktop 文件名共用同一 ID）
const APP_ID: &str = "com.chromacraft.ColorPicker";

/// 安装用户级 .desktop 与图标（幂等，内容变化时覆写）：
/// portal 注册 app_id 需校验应用存在；顺带修复 GNOME Dash 通用占位图标
fn ensure_desktop_entry() {
    let Ok(data_dir) = std::env::var("XDG_DATA_HOME")
        .or_else(|_| std::env::var("HOME").map(|h| format!("{h}/.local/share")))
    else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = exe.to_string_lossy().into_owned();

    // 图标：释放内嵌 PNG 到 hicolor 主题目录（Icon= 按名查找）
    let icon_dir = format!("{data_dir}/icons/hicolor/256x256/apps");
    let icon_path = format!("{icon_dir}/{APP_ID}.png");
    if std::fs::create_dir_all(&icon_dir).is_ok() && !std::path::Path::new(&icon_path).exists() {
        let _ = std::fs::write(&icon_path, include_bytes!("../assets/icon.png"));
    }

    let apps_dir = format!("{data_dir}/applications");
    let desktop_path = format!("{apps_dir}/{APP_ID}.desktop");
    // Actions 供 GNOME Dash 右键菜单使用（菜单本身由 Shell 生成，应用只能提供动作项）；
    // 单实例架构下“新建窗口”映射为唤回主界面
    let content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=ChromaCraft Color Picker\n\
         Name[zh_CN]=\u{70ab}\u{5f69}\u{53d6}\u{8272}\u{5668}\n\
         Exec=\"{exe}\" %u\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         Categories=Graphics;Utility;\n\
         StartupWMClass=chromacraft\n\
         Actions=pick;show;\n\
         \n\
         [Desktop Action pick]\n\
         Name=Pick Color\n\
         Name[zh_CN]=\u{53d6}\u{8272}\n\
         Exec=\"{exe}\" --pick\n\
         \n\
         [Desktop Action show]\n\
         Name=Open Main Window\n\
         Name[zh_CN]=\u{6253}\u{5f00}\u{4e3b}\u{754c}\u{9762}\n\
         Exec=\"{exe}\"\n"
    );
    // 内容一致则不重写（避免每次启动刷 mtime 触发桌面数据库重建）
    if std::fs::read_to_string(&desktop_path).map(|s| s == content).unwrap_or(false) {
        return;
    }
    if std::fs::create_dir_all(&apps_dir).is_ok() && std::fs::write(&desktop_path, content).is_ok() {
        // 刷新桌面数据库（失败不影响 portal：它直接读 .desktop 文件）
        let _ = std::process::Command::new("update-desktop-database")
            .arg(&apps_dir)
            .status();
    }
}

/// 取色请求标记（UI 置位，portal 线程消费）
static PICK_REQUEST: AtomicBool = AtomicBool::new(false);
/// 取色完成槽位：Some(Ok)=颜色，Some(Err)=失败（用户取消/portal 缺失）
static PICK_RESULT: OnceLock<Mutex<Option<Result<ColorModel, ()>>>> = OnceLock::new();
/// 热键激活标记（portal 线程置位，UI 消费）
static HOTKEY_FIRED: AtomicBool = AtomicBool::new(false);
/// 热线程只启动一次
static SPAWNED: AtomicBool = AtomicBool::new(false);

fn result_slot() -> &'static Mutex<Option<Result<ColorModel, ()>>> {
    PICK_RESULT.get_or_init(|| Mutex::new(None))
}

/// UI 调用：请求一次取色（幂等；已有请求在途时忽略）
pub fn request_pick() {
    ensure_runtime();
    PICK_REQUEST.store(true, Ordering::SeqCst);
}

/// UI 每帧调用：取回取色结果（无结果返回 None；取消/失败返回 Some(Err)）
pub fn take_pick_result() -> Option<Result<ColorModel, ()>> {
    result_slot().lock().ok()?.take()
}

/// UI 每帧调用：消费 Portal 全局热键激活标记
pub fn take_hotkey() -> bool {
    HOTKEY_FIRED.swap(false, Ordering::SeqCst)
}

/// 启动 portal 后台线程（幂等）：取色服务 + 全局热键绑定
pub fn ensure_runtime() {
    if SPAWNED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        // 单线程 runtime 上 spawn 的任务只在 block_on 让出时推进，
        // 用 join 同时驱动两个循环（而非 spawn 后立即 block_on 其一）
        rt.block_on(async {
            // portal 注册 app_id 要求系统里存在同名 .desktop（App info not found 否则拒绝），
            // 裸跑二进制没有安装记录，先自动写入用户级 .desktop
            ensure_desktop_entry();
            // 非沙箱应用必须向 portal 注册 app_id，否则 PickColor/GlobalShortcuts
            // 一律拒绝（NotAllowed: An app id is required）；失败不致命，继续尝试
            if let Ok(app_id) = APP_ID.parse::<ashpd::AppID>()
                && let Err(err) = ashpd::register_host_app(app_id).await
            {
                eprintln!("Portal app-id registration failed: {err}");
            }
            // 热键绑定独立任务：失败（compositor 不支持 GlobalShortcuts）不影响取色
            futures_util::join!(hotkey_task(), pick_loop());
        });
    });
}

/// 取色服务循环：等待 UI 请求，经系统原生取色 UI 取回颜色
async fn pick_loop() {
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if !PICK_REQUEST.swap(false, Ordering::SeqCst) {
            continue;
        }
        let result = pick_color_once().await;
        if let Err(err) = &result {
            eprintln!("Portal PickColor failed: {err}");
        }
        if let Ok(mut slot) = result_slot().lock() {
            *slot = Some(result.map_err(|_| ()));
        }
    }
}

/// 系统原生取色 UI（GNOME/KDE 自带放大镜取色器），返回 0.0-1.0 RGB
async fn pick_color_once() -> Result<ColorModel, ashpd::Error> {
    use ashpd::desktop::screenshot::{ColorOptions, ScreenshotProxy};
    let proxy = ScreenshotProxy::new().await?;
    let request = proxy.pick_color(None, ColorOptions::default()).await?;
    let color = request.response()?;
    let to_u8 = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Ok(ColorModel::new(
        to_u8(color.red()),
        to_u8(color.green()),
        to_u8(color.blue()),
    ))
}

/// 绑定 Ctrl+Alt+C 并监听激活；部分 compositor 首次会弹绑定确认框
async fn hotkey_task() {
    use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
    use ashpd::desktop::CreateSessionOptions;
    use futures_util::StreamExt;

    let result = async {
        let proxy = GlobalShortcuts::new().await?;
        let session = proxy.create_session(CreateSessionOptions::default()).await?;
        let shortcut = NewShortcut::new("pick-color", "Pick color / 取色")
            .preferred_trigger("CTRL+ALT+c");
        proxy
            .bind_shortcuts(&session, &[shortcut], None, Default::default())
            .await?
            .response()?;
        let mut stream = proxy.receive_activated().await?;
        while let Some(activated) = stream.next().await {
            if activated.shortcut_id() == "pick-color" {
                HOTKEY_FIRED.store(true, Ordering::SeqCst);
            }
        }
        Ok::<(), ashpd::Error>(())
    }
    .await;
    if let Err(err) = result {
        eprintln!("Portal global hotkey unavailable: {err}");
    }
}