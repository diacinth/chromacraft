use crate::color::ColorModel;
use crate::i18n::Language;
use crate::theme::{ThemeColors, ThemePreference};
use crate::ui::detail::render_detail_view;
use crate::ui::events::handle_system_events;
use crate::ui::loupe::render_loupe_view;
use directories::ProjectDirs;
use eframe::egui::{self, Pos2, Vec2};
use global_hotkey::{hotkey::Modifiers, GlobalHotKeyManager};
use global_hotkey::hotkey::HotKey;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;

#[derive(PartialEq)]
pub enum AppMode {
    Picking,
    Detail,
}

/// 历史色上限：色点 18px 单行可容 20 个（12+20×18+19×2=410 < 430）
pub const HISTORY_LIMIT: usize = 20;

/// 导出结果一次性槽位：(是否成功, 导出色数)，后台线程写入、UI 帧 take
pub type ExportSlot = std::sync::Arc<std::sync::Mutex<Option<(bool, usize)>>>;

#[derive(PartialEq, Clone, Copy)]
pub enum PaletteInputMode {
    Rgb,
    Hsv,
    Hsl,
    Cmyk,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum CloseAction {
    MinimizeToTray,
    Quit,
}

/// 取色后自动复制的颜色格式（前五种对应详情页格式卡；开发者格式仅复制通道）
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum CopyFormat {
    #[default]
    Hex,
    Rgb,
    Hsl,
    Hsv,
    Cmyk,
    Android,
    SwiftUi,
    Flutter,
}

impl CopyFormat {
    pub const ALL: [CopyFormat; 8] = [
        CopyFormat::Hex,
        CopyFormat::Rgb,
        CopyFormat::Hsl,
        CopyFormat::Hsv,
        CopyFormat::Cmyk,
        CopyFormat::Android,
        CopyFormat::SwiftUi,
        CopyFormat::Flutter,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CopyFormat::Hex => "HEX",
            CopyFormat::Rgb => "RGB",
            CopyFormat::Hsl => "HSL",
            CopyFormat::Hsv => "HSV",
            CopyFormat::Cmyk => "CMYK",
            CopyFormat::Android => "Android",
            CopyFormat::SwiftUi => "SwiftUI",
            CopyFormat::Flutter => "Flutter",
        }
    }

    /// 按该格式生成颜色文本（前五种与详情页格式卡同源）
    pub fn format_color(self, c: &ColorModel) -> String {
        match self {
            CopyFormat::Hex => c.to_hex(),
            CopyFormat::Rgb => c.to_rgb_str(),
            CopyFormat::Hsl => c.to_hsl_str(),
            CopyFormat::Hsv => c.to_hsv_str(),
            CopyFormat::Cmyk => c.to_cmyk_str(),
            CopyFormat::Android => c.to_android_str(),
            CopyFormat::SwiftUi => c.to_swiftui_str(),
            CopyFormat::Flutter => c.to_flutter_str(),
        }
    }
}

/// 全局取色热键配置：以 "control+alt+KeyC" 形式持久化（global_hotkey 的字符串
/// 表示，跨平台稳定且自带 FromStr/Display 往返），全应用唯一热键定义来源
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(try_from = "String", into = "String")]
pub struct HotkeyConfig {
    pub text: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            text: HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), global_hotkey::hotkey::Code::KeyC)
                .into_string(),
        }
    }
}

impl TryFrom<String> for HotkeyConfig {
    type Error = String;
    fn try_from(text: String) -> Result<Self, Self::Error> {
        // 仅接受可解析且带修饰键的组合（裸主键会吞掉全局按键）
        let hk: HotKey = text.parse().map_err(|e: global_hotkey::hotkey::HotKeyParseError| e.to_string())?;
        if hk.mods.is_empty() {
            return Err("hotkey requires modifiers".into());
        }
        Ok(Self { text: hk.into_string() })
    }
}

impl From<HotkeyConfig> for String {
    fn from(cfg: HotkeyConfig) -> String {
        cfg.text
    }
}

impl HotkeyConfig {
    pub fn from_hotkey(hk: HotKey) -> Self {
        Self { text: hk.into_string() }
    }

    pub fn to_hotkey(&self) -> Option<HotKey> {
        self.text.parse().ok()
    }

    /// 人读展示：Ctrl+Alt+C
    pub fn display(&self) -> String {
        let Some(hk) = self.to_hotkey() else {
            return self.text.clone();
        };
        let mut parts: Vec<&str> = Vec::new();
        if hk.mods.contains(Modifiers::CONTROL) {
            parts.push("Ctrl");
        }
        if hk.mods.contains(Modifiers::ALT) {
            parts.push("Alt");
        }
        if hk.mods.contains(Modifiers::SHIFT) {
            parts.push("Shift");
        }
        if hk.mods.contains(Modifiers::META) {
            parts.push(if cfg!(target_os = "macos") { "Cmd" } else { "Super" });
        }
        parts.push(key_display_name(hk.key));
        parts.join("+")
    }

    /// Wayland GlobalShortcuts portal 的 trigger 语法："CTRL+ALT+c"
    #[cfg(target_os = "linux")]
    pub fn portal_trigger(&self) -> Option<String> {
        let hk = self.to_hotkey()?;
        let mut parts: Vec<String> = Vec::new();
        if hk.mods.contains(Modifiers::SHIFT) {
            parts.push("SHIFT".into());
        }
        if hk.mods.contains(Modifiers::CONTROL) {
            parts.push("CTRL".into());
        }
        if hk.mods.contains(Modifiers::ALT) {
            parts.push("ALT".into());
        }
        if hk.mods.contains(Modifiers::META) {
            parts.push("LOGO".into());
        }
        parts.push(portal_key_name(hk.key)?);
        Some(parts.join("+"))
    }
}

/// Code → 简短展示名（KeyA→A、Digit1→1、ArrowUp→↑，其余用 Debug 名）
fn key_display_name(code: global_hotkey::hotkey::Code) -> &'static str {
    use global_hotkey::hotkey::Code::*;
    match code {
        KeyA => "A", KeyB => "B", KeyC => "C", KeyD => "D", KeyE => "E",
        KeyF => "F", KeyG => "G", KeyH => "H", KeyI => "I", KeyJ => "J",
        KeyK => "K", KeyL => "L", KeyM => "M", KeyN => "N", KeyO => "O",
        KeyP => "P", KeyQ => "Q", KeyR => "R", KeyS => "S", KeyT => "T",
        KeyU => "U", KeyV => "V", KeyW => "W", KeyX => "X", KeyY => "Y", KeyZ => "Z",
        Digit0 => "0", Digit1 => "1", Digit2 => "2", Digit3 => "3", Digit4 => "4",
        Digit5 => "5", Digit6 => "6", Digit7 => "7", Digit8 => "8", Digit9 => "9",
        ArrowUp => "Up", ArrowDown => "Down", ArrowLeft => "Left", ArrowRight => "Right",
        other => code_debug_name(other),
    }
}

/// 非字母数字键的展示名（静态映射表，覆盖可录制的常见键）
fn code_debug_name(code: global_hotkey::hotkey::Code) -> &'static str {
    use global_hotkey::hotkey::Code::*;
    match code {
        Space => "Space", Enter => "Enter", Tab => "Tab", Backspace => "Backspace",
        Delete => "Delete", Insert => "Insert", Home => "Home", End => "End",
        PageUp => "PageUp", PageDown => "PageDown", Escape => "Esc",
        F1 => "F1", F2 => "F2", F3 => "F3", F4 => "F4", F5 => "F5", F6 => "F6",
        F7 => "F7", F8 => "F8", F9 => "F9", F10 => "F10", F11 => "F11", F12 => "F12",
        Minus => "-", Equal => "=", BracketLeft => "[", BracketRight => "]",
        Backslash => "\\", Semicolon => ";", Quote => "'", Comma => ",",
        Period => ".", Slash => "/", Backquote => "`",
        _ => "Key",
    }
}

/// Code → portal trigger 键名（字母小写、数字 "1"、其余 XKB 键名）
#[cfg(target_os = "linux")]
fn portal_key_name(code: global_hotkey::hotkey::Code) -> Option<String> {
    use global_hotkey::hotkey::Code::*;
    let name = match code {
        KeyA => "a", KeyB => "b", KeyC => "c", KeyD => "d", KeyE => "e",
        KeyF => "f", KeyG => "g", KeyH => "h", KeyI => "i", KeyJ => "j",
        KeyK => "k", KeyL => "l", KeyM => "m", KeyN => "n", KeyO => "o",
        KeyP => "p", KeyQ => "q", KeyR => "r", KeyS => "s", KeyT => "t",
        KeyU => "u", KeyV => "v", KeyW => "w", KeyX => "x", KeyY => "y", KeyZ => "z",
        Digit0 => "0", Digit1 => "1", Digit2 => "2", Digit3 => "3", Digit4 => "4",
        Digit5 => "5", Digit6 => "6", Digit7 => "7", Digit8 => "8", Digit9 => "9",
        Space => "space", Enter => "Return", Tab => "Tab", Backspace => "BackSpace",
        Delete => "Delete", Insert => "Insert", Home => "Home", End => "End",
        PageUp => "Page_Up", PageDown => "Page_Down",
        ArrowUp => "Up", ArrowDown => "Down", ArrowLeft => "Left", ArrowRight => "Right",
        F1 => "F1", F2 => "F2", F3 => "F3", F4 => "F4", F5 => "F5", F6 => "F6",
        F7 => "F7", F8 => "F8", F9 => "F9", F10 => "F10", F11 => "F11", F12 => "F12",
        Minus => "minus", Equal => "equal", BracketLeft => "bracketleft",
        BracketRight => "bracketright", Backslash => "backslash", Semicolon => "semicolon",
        Quote => "apostrophe", Comma => "comma", Period => "period", Slash => "slash",
        Backquote => "grave",
        _ => return None,
    };
    Some(name.to_string())
}

/// 热键注册状态（设置页展示；Wayland 由 portal 绑定结果回写）
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HotkeyStatus {
    Ok,
    Conflict,
    Unavailable,
}

/// 热键错误类型（只存类型不存文案：渲染时按当前语言现取，切换语言即时跟随）
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HotkeyError {
    Invalid,
    Conflict,
}

#[derive(Serialize, Deserialize)]
pub struct AppConfig {
    pub theme: ThemePreference,
    pub lang: Language,
    pub history: Vec<ColorModel>,
    #[serde(default)]
    pub close_action: Option<CloseAction>,
    #[serde(default)]
    pub hotkey: HotkeyConfig,
    #[serde(default)]
    pub auto_copy: bool,
    #[serde(default)]
    pub copy_format: CopyFormat,
    // 放大镜采样半径（3=7×7）；旧配置缺失时用默认值
    #[serde(default = "default_loupe_radius")]
    pub loupe_radius: i32,
    // WCAG 对比度评级行（默认关闭，保持原面板高度）
    #[serde(default)]
    pub show_wcag: bool,
    // WCAG 对比背景色（默认黑）
    #[serde(default = "default_wcag_bg")]
    pub wcag_bg: ColorModel,
    // 已跳过的新版本号：更新弹窗不再主动打扰该版本（关于区提示保留）
    #[serde(default)]
    pub skipped_version: Option<String>,
}

fn default_wcag_bg() -> ColorModel {
    ColorModel::new(0, 0, 0)
}

fn default_loupe_radius() -> i32 {
    3
}

pub struct ChromaApp {
    pub mode: AppMode,
    pub initial_launch: bool,
    pub current_color: ColorModel,
    pub history: VecDeque<ColorModel>,
    pub lang: Language,
    // 已同步到系统窗口标题的语言（任务栏按钮悬浮文字来自窗口标题，需随语言切换）
    pub synced_title_lang: Option<Language>,
    // Wayland 启动首帧的详情面板视口同步是否已执行（仅 Linux）
    #[cfg(target_os = "linux")]
    pub wayland_viewport_synced: bool,
    // Wayland 取色等待期：缩成 1x1 透明小窗让出屏幕（set_visible 在 Wayland 是空操作）
    #[cfg(target_os = "linux")]
    pub wayland_pending_pick: bool,
    // Wayland 托盘隐藏态：同样缩成 1x1 透明小窗（Wayland 无法隐藏/最小化窗口）
    #[cfg(target_os = "linux")]
    pub wayland_hidden: bool,
    // Wayland 隐藏时刻：winit Wayland 不上报焦点事件（focused 恒为 false 不可用），
    // Dash/Alt-Tab 唤回改用“隐藏后首个鼠标按下”判定；保护期内忽略
    // （缩窗过渡帧/compositor 自动行为可能伴随瞬时输入，防闪弹）
    #[cfg(target_os = "linux")]
    pub wayland_hidden_since: Option<std::time::Instant>,
    pub theme_preference: ThemePreference,

    pub hex_input: String,
    pub rgb_input: String,
    pub hsl_input: String,
    pub hsv_input: String,
    pub cmyk_input: String,

    pub show_palette_window: bool,
    pub temp_palette_color: ColorModel,
    pub palette_input_mode: PaletteInputMode,

    // 设置面板（与调色板面板互斥，共用右侧展开区）
    pub show_settings_window: bool,
    pub hotkey_config: HotkeyConfig,
    pub hotkey_recording: bool,
    // 录制期临时注销的全局热键（退出录制时恢复注册，防止按当前热键被系统吞掉）
    pub hotkey_suspended: Option<HotKey>,
    pub hotkey_error: Option<HotkeyError>,
    pub hotkey_status: HotkeyStatus,
    pub auto_copy: bool,
    pub copy_format: CopyFormat,
    // 放大镜采样半径 1..=7（滚轮调档，持久化）
    pub loupe_radius: i32,
    // WCAG 对比度评级行开关（设置页可配，默认关）
    pub show_wcag: bool,
    // WCAG 对比背景色：吸管/调色板选色只改它，不影响当前取色（持久化）
    pub wcag_bg: ColorModel,
    // WCAG 背景选色进行中：吸管取色确认/调色板确定改道写 wcag_bg
    pub wcag_bg_pick_active: bool,
    // 方向键连续微调节流：下次允许的步进时刻（首按立即，250ms 后每 50ms 一步）
    pub arrow_repeat_at: Option<std::time::Instant>,
    // 放大镜窗口上次下发的 (位置, 尺寸)：仅变化时发 viewport 命令（X11 防抖动）
    pub last_loupe_rect: Option<(Pos2, Vec2)>,
    // --tray 启动（开机自启）：首帧隐藏进托盘不弹窗，处理后置 false
    pub start_in_tray: bool,
    // 更新检查结果（事件泵低频 take）：主动弹窗 + 设置关于区橙字提示
    pub update_info: Option<crate::update::UpdateInfo>,
    // 新版本主动弹窗（跳过此版本后不再弹；取色态延迟到回详情页再弹）
    pub show_update_dialog: bool,
    // 已跳过的版本号（持久化；重启后同版本不再打扰）
    pub skipped_version: Option<String>,
    pub show_reset_confirm: bool,

    pub rgb_cache: (u8, u8, u8),
    pub hsv_cache: (f32, f32, f32),
    pub hsl_cache: (f32, f32, f32),
    pub cmyk_cache: (f32, f32, f32, f32),

    pub toast_msg: Option<(String, std::time::Instant)>,
    // 导出结果一次性槽位（后台线程对话框+写文件）：(是否成功, 导出色数)，
    // UI 帧轮询 take 后弹 toast；取消对话框槽位永远为空，静默
    pub pending_export: Option<ExportSlot>,
    // 热键管理器句柄：持有期间保持全局热键注册有效（从不读取，但不可提前释放）
    #[allow(dead_code)]
    pub hotkey_manager: Option<GlobalHotKeyManager>,
    pub hotkey: Option<HotKey>,
    pub pick_start_time: Option<std::time::Instant>,
    // 窗口可见性追踪（与 ViewportCommand::Visible 同步维护，用于后台心跳降频）
    pub window_visible: bool,
    // 最小化追踪：最小化期间提交空帧不画 UI，避免最小化/睡眠后 GPU 异常时
    // 大量网格提交触发 egui-wgpu staging buffer panic；恢复时重绘一帧即回
    pub window_minimized: bool,
    // macOS 权限授权状态缓存（屏幕录制, 辅助功能）：变化时重发详情窗尺寸，
    // 保证授权横幅出现/消失后面板高度跟随
    #[cfg(target_os = "macos")]
    pub last_perm_granted: Option<(bool, bool)>,

    // 托盘菜单项句柄：语言切换时实时同步菜单文案
    pub tray_show_item: Option<muda::MenuItem>,
    pub tray_pick_item: Option<muda::MenuItem>,
    pub tray_quit_item: Option<muda::MenuItem>,
    // 托盘图标句柄：优雅退出时主动销毁，避免残留幽灵图标
    pub tray_icon: Option<tray_icon::TrayIcon>,
    // 单实例锁句柄：持有期间独占实例身份，退出时自动释放（从不读取，仅靠所有权保活）
    #[allow(dead_code)]
    pub single_instance: Option<single_instance::SingleInstance>,
    // 跨进程唤醒监听：第二实例启动时通过它唤醒已有实例的主界面
    pub instance_listener: Option<std::net::TcpListener>,

    // 关闭确认对话框相关状态
    pub close_action: Option<CloseAction>,
    pub show_close_dialog: bool,
    pub temp_close_choice: CloseAction,
    pub remember_close_choice: bool,
    pub modal_flash_until: Option<std::time::Instant>,
    // 临时反悔：本次关闭忽略已记住的行为，重新弹窗选择
    pub close_choice_overridden: bool,
}

impl Default for ChromaApp {
    fn default() -> Self {
        let config: Option<AppConfig> = Self::load_config();

        let initial = ColorModel::new(10, 86, 135);
        let mut history = VecDeque::new();

        let (theme, lang, close_action, hotkey_config, auto_copy, copy_format, loupe_radius, show_wcag, wcag_bg, skipped_version) = if let Some(cfg) = config {
            for c in cfg.history {
                history.push_back(c);
            }
            if history.is_empty() {
                history.push_back(initial);
            }
            (cfg.theme, cfg.lang, cfg.close_action, cfg.hotkey, cfg.auto_copy, cfg.copy_format, cfg.loupe_radius.clamp(1, 7), cfg.show_wcag, cfg.wcag_bg, cfg.skipped_version)
        } else {
            history.push_back(initial);
            history.push_back(ColorModel::new(235, 87, 87));
            history.push_back(ColorModel::new(39, 174, 96));
            history.push_back(ColorModel::new(242, 201, 76));
            history.push_back(ColorModel::new(155, 81, 224));
            (ThemePreference::Light, Language::Zh, None, HotkeyConfig::default(), false, CopyFormat::default(), 3, false, ColorModel::new(0, 0, 0), None)
        };

        let active_color = *history.front().unwrap_or(&initial);
        let (h_hsv, s_hsv, v_hsv) = active_color.to_hsv();
        let (h_hsl, s_hsl, l_hsl) = active_color.to_hsl();

        let mut app = Self {
            // Wayland 会话：启动直接显示详情面板（取色走 Portal 冻结屏方案）；
            // --pick 启动则首帧直接进取色（系统快捷键冷启动场景）
            #[cfg(target_os = "linux")]
            mode: if crate::screen::wayland_session::is_wayland()
                && !std::env::args().any(|a| a == "--pick")
            {
                AppMode::Detail
            } else {
                AppMode::Picking
            },
            #[cfg(not(target_os = "linux"))]
            mode: AppMode::Picking,
            #[cfg(target_os = "linux")]
            initial_launch: !crate::screen::wayland_session::is_wayland(),
            #[cfg(not(target_os = "linux"))]
            initial_launch: true,
            current_color: active_color,
            temp_palette_color: active_color,
            palette_input_mode: PaletteInputMode::Rgb,
            history,
            lang,
            synced_title_lang: None,
            #[cfg(target_os = "linux")]
            wayland_viewport_synced: false,
            #[cfg(target_os = "linux")]
            wayland_pending_pick: false,
            #[cfg(target_os = "linux")]
            wayland_hidden: false,
            #[cfg(target_os = "linux")]
            wayland_hidden_since: None,
            theme_preference: theme,
            hex_input: String::new(),
            rgb_input: String::new(),
            hsl_input: String::new(),
            hsv_input: String::new(),
            cmyk_input: String::new(),
            show_palette_window: false,
            show_settings_window: false,
            hotkey_config,
            hotkey_recording: false,
            hotkey_suspended: None,
            hotkey_error: None,
            hotkey_status: HotkeyStatus::Ok,
            auto_copy,
            copy_format,
            loupe_radius,
            show_wcag,
            wcag_bg,
            wcag_bg_pick_active: false,
            arrow_repeat_at: None,
            last_loupe_rect: None,
            start_in_tray: std::env::args().any(|a| a == "--tray"),
            update_info: None,
            show_update_dialog: false,
            skipped_version,
            show_reset_confirm: false,
            rgb_cache: (active_color.r, active_color.g, active_color.b),
            hsv_cache: (h_hsv.round(), s_hsv.round(), v_hsv.round()),
            hsl_cache: (h_hsl.round(), s_hsl.round(), l_hsl.round()),
            cmyk_cache: active_color.to_cmyk(),
            toast_msg: None,
            pending_export: None,
            hotkey_manager: None,
            hotkey: None,
            pick_start_time: Some(std::time::Instant::now()),
            window_visible: true,
            window_minimized: false,
            #[cfg(target_os = "macos")]
            last_perm_granted: None,
            tray_show_item: None,
            tray_pick_item: None,
            tray_quit_item: None,
            tray_icon: None,
            single_instance: None,
            instance_listener: None,
            close_action,
            show_close_dialog: false,
            temp_close_choice: CloseAction::MinimizeToTray,
            remember_close_choice: true,
            modal_flash_until: None,
            close_choice_overridden: false,
        };
        app.sync_inputs_from_color();
        app
    }
}

impl ChromaApp {
    pub fn config_file_path() -> PathBuf {
        if let Some(proj_dirs) = ProjectDirs::from("com", "ChromaCraft", "ColorPicker") {
            let config_dir = proj_dirs.config_dir();
            return config_dir.join("settings.json");
        }
        PathBuf::from("chroma_settings.json")
    }

    /// 单实例唤醒端口文件（与配置同目录）：首实例写入监听端口，第二实例读取后连接唤醒
    pub fn wake_port_path() -> PathBuf {
        Self::config_file_path()
            .parent()
            .map(|p| p.join("instance_port"))
            .unwrap_or_else(|| PathBuf::from("chroma_instance_port"))
    }

    /// 切换语言统一入口：同步托盘文案并持久化（工具栏按钮与设置页下拉共用）
    pub fn set_language(&mut self, lang: crate::i18n::Language) {
        if self.lang == lang {
            return;
        }
        self.lang = lang;
        self.sync_tray_menu_texts();
        self.save_config();
    }

    pub fn save_config(&self) {
        let path = Self::config_file_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let cfg = AppConfig {
            theme: self.theme_preference,
            lang: self.lang,
            history: self.history.clone().into(),
            close_action: self.close_action,
            hotkey: self.hotkey_config.clone(),
            auto_copy: self.auto_copy,
            copy_format: self.copy_format,
            loupe_radius: self.loupe_radius,
            show_wcag: self.show_wcag,
            wcag_bg: self.wcag_bg,
            skipped_version: self.skipped_version.clone(),
        };

        if let Ok(json) = serde_json::to_string_pretty(&cfg) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn load_config() -> Option<AppConfig> {
        let path = Self::config_file_path();
        let content = std::fs::read_to_string(&path)
            .or_else(|_| std::fs::read_to_string("chroma_settings.json"))
            .ok()?;
        serde_json::from_str(&content).ok()
    }

    pub fn is_dark_mode(&self) -> bool {
        self.theme_preference == ThemePreference::Dark
    }

    /// 统一优雅退出出口：落盘配置 → 卸载输入拦截 → 销毁托盘图标 → 关闭窗口
    /// 硬退兜底由 main.rs 的 watchdog 线程负责，避免 Close 流程卡死导致退不掉
    pub fn request_quit(&mut self, ctx: &eframe::egui::Context) {
        self.save_config();
        #[cfg(target_os = "windows")]
        crate::screen::mouse_hook::stop();
        #[cfg(target_os = "linux")]
        crate::screen::mouse_grab::stop();
        #[cfg(target_os = "macos")]
        crate::screen::macos_hook::stop();
        if let Some(tray) = self.tray_icon.take() {
            drop(tray);
        }
        crate::arm_quit_watchdog();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// 消费第二实例的跨进程唤醒连接：None=无唤醒，Some(false)=弹主界面，
    /// Some(true)=直接取色（第二实例带 --pick 参数，Wayland 下供系统快捷键调用）
    pub fn poll_instance_wake(&self) -> Option<bool> {
        use std::io::Read;
        let listener = self.instance_listener.as_ref()?;
        let mut woke = None;
        while let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 4];
            // listener 非阻塞会继承给 stream：设短读超时等载荷到达（本机回环，毫秒级）
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(100)));
            let pick = stream.read(&mut buf).map(|n| &buf[..n] == b"pick").unwrap_or(false);
            woke = Some(woke == Some(true) || pick);
        }
        woke
    }

    /// 通知已在运行的实例（第二实例启动时调用，随后静默退出）；pick=true 请求直接取色
    pub fn notify_existing_instance(pick: bool) {
        use std::io::Write;
        let Ok(port_str) = std::fs::read_to_string(Self::wake_port_path()) else {
            return;
        };
        let Ok(port) = port_str.trim().parse::<u16>() else {
            return;
        };
        if let Ok(mut stream) = std::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)) {
            let _ = stream.write_all(if pick { b"pick" } else { b"show" });
        }
    }

    /// 事件泵：热键/托盘/唤醒/心跳的唯一处理入口。
    /// 隐藏/最小化/遮挡时 eframe 只跑 logic() 不跑 ui()（eframe 0.38），
    /// 若只挂在 ui() 里，藏进托盘后所有唤醒入口全部失效
    pub fn pump_events(&mut self, ctx: &egui::Context) {
        // 心跳保底：前台 50ms（取色态由 loupe 每帧 request_repaint 保证跟手）；
        // 藏进托盘/最小化时放宽到 500ms，降低后台功耗
        // （托盘/热键事件均通过 request_repaint 主动唤醒，不受降频影响）
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let heartbeat = if self.window_visible && !minimized { 50 } else { 500 };
        ctx.request_repaint_after(std::time::Duration::from_millis(heartbeat));
        handle_system_events(self, ctx);
        // 更新检查结果低频取走（后台线程启动后最多写入一次）：
        // 非跳过版本安排主动弹窗（取色/隐藏态延迟到回详情页，见 render_detail_view）
        if let Some(info) = crate::update::take_result() {
            if self.skipped_version.as_deref() != Some(info.version.as_str()) {
                self.show_update_dialog = true;
            }
            self.update_info = Some(info);
        }
        // macOS 授权横幅：权限在系统设置里开关后面板高度需跟随变化
        // （横幅渲染与 detail_window_size 同源判定，变化时重发一次尺寸）
        #[cfg(target_os = "macos")]
        if self.mode == AppMode::Detail && self.window_visible {
            let granted = (
                crate::screen::screen_capture_permission::is_granted(),
                crate::screen::accessibility_permission::is_granted(),
            );
            if self.last_perm_granted != Some(granted) {
                self.last_perm_granted = Some(granted);
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(self.detail_window_size()));
            }
        }
    }

    /// 按当前语言刷新托盘菜单文案与图标悬浮提示（启动时与语言切换时调用）
    pub fn sync_tray_menu_texts(&self) {
        let t = crate::i18n::get_text(self.lang);
        if let Some(item) = &self.tray_show_item {
            item.set_text(t.tray_show);
        }
        if let Some(item) = &self.tray_pick_item {
            // 热键可配置：菜单文案随当前配置动态生成
            item.set_text(format!("{} ({})", t.tray_pick, self.hotkey_config.display()));
        }
        if let Some(item) = &self.tray_quit_item {
            item.set_text(t.tray_quit);
        }
        if let Some(tray) = &self.tray_icon {
            // Xfce 面板只显示 ToolTip.title（映射自 Title 属性），description 单独存在时会被忽略，
            // 故 title 与 tooltip 必须同时设置；Windows 忽略 title。
            // macOS 的 title 会直接渲染在菜单栏图标旁（变成图标+文字），置空只留图标
            #[cfg(not(target_os = "macos"))]
            tray.set_title(Some(t.app_name));
            #[cfg(target_os = "macos")]
            tray.set_title(Some(""));
            let _ = tray.set_tooltip(Some(t.app_name));
        }
    }

    pub fn sync_inputs_from_color(&mut self) {
        self.hex_input = self.current_color.to_hex();
        self.rgb_input = self.current_color.to_rgb_str();
        self.hsl_input = self.current_color.to_hsl_str();
        self.hsv_input = self.current_color.to_hsv_str();
        self.cmyk_input = self.current_color.to_cmyk_str();

        self.rgb_cache = (self.current_color.r, self.current_color.g, self.current_color.b);
        let (hh, sh, vh) = self.current_color.to_hsv();
        self.hsv_cache = (hh.round(), sh.round(), vh.round());
        let (hl, sl, ll) = self.current_color.to_hsl();
        self.hsl_cache = (hl.round(), sl.round(), ll.round());
        self.cmyk_cache = self.current_color.to_cmyk();
    }

    pub fn set_color(&mut self, color: ColorModel) {
        self.current_color = color;
        self.temp_palette_color = color;
        self.sync_inputs_from_color();
        if !self.history.contains(&color) {
            if self.history.len() >= HISTORY_LIMIT {
                self.history.pop_back();
            }
            self.history.push_front(color);
            self.save_config();
        }
    }

    pub fn sync_palette_caches_from(&mut self, color: ColorModel) {
        self.temp_palette_color = color;
        self.rgb_cache = (color.r, color.g, color.b);

        let (new_h_hsv, new_s_hsv, new_v_hsv) = color.to_hsv();
        if new_s_hsv > 0.001 && new_v_hsv > 0.001 {
            self.hsv_cache.0 = new_h_hsv.round();
        }
        self.hsv_cache.1 = new_s_hsv.round();
        self.hsv_cache.2 = new_v_hsv.round();

        let (new_h_hsl, new_s_hsl, new_l_hsl) = color.to_hsl();
        if new_s_hsl > 0.001 && new_l_hsl > 0.001 && new_l_hsl < 99.999 {
            self.hsl_cache.0 = new_h_hsl.round();
        }
        self.hsl_cache.1 = new_s_hsl.round();
        self.hsl_cache.2 = new_l_hsl.round();

        self.cmyk_cache = color.to_cmyk();
    }

    /// 详情面板高度：基础 386；WCAG 开关开启时加单行对比预览区 16（行高 14 + 上间距 2）
    pub fn detail_panel_height(&self) -> f32 {
        386.0 + if self.show_wcag { 16.0 } else { 0.0 }
    }

    pub fn detail_window_size(&self) -> Vec2 {
        // macOS 未授权时额外留出权限引导横幅的高度（每种权限一条）
        #[allow(unused_mut)]
        let mut extra = 0.0;
        #[cfg(target_os = "macos")]
        {
            if !crate::screen::screen_capture_permission::is_granted() {
                extra += 46.0;
            }
            if !crate::screen::accessibility_permission::is_granted() {
                extra += 46.0;
            }
        }
        let h = self.detail_panel_height();
        if self.show_palette_window {
            Vec2::new(975.0, h + extra)
        } else if self.show_settings_window {
            // 880 = 左 430 + 分隔 9 + 设置面板（英文关于行最长：应用名+版本+更新提示+右边距）
            Vec2::new(880.0, h + extra)
        } else {
            Vec2::new(430.0, h + extra)
        }
    }

    /// 取色确认后自动复制（设置开关开启时）：按记住的格式写剪贴板并弹 toast
    pub fn auto_copy_picked(&mut self) {
        if !self.auto_copy {
            return;
        }
        let text = self.copy_format.format_color(&self.current_color);
        if let Ok(mut clip) = arboard::Clipboard::new() {
            let _ = clip.set_text(text.clone());
        }
        let t = crate::i18n::get_text(self.lang);
        self.toast_msg = Some((format!("{} ({})", t.copied, text), std::time::Instant::now()));
    }
}

impl ChromaApp {
    /// Wayland 托盘隐藏：winit 在 Wayland 上 set_visible 是空操作，
    /// set_minimized(false) 也是空操作（xdg 协议只能最小化不能恢复，不可用），
    /// 缩成 1x1 透明小窗 + 空帧实现等效隐藏；其它平台走原生 Visible(false)
    pub fn hide_window(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "linux")]
        if crate::screen::wayland_session::is_wayland() {
            self.wayland_hidden = true;
            self.wayland_hidden_since = Some(std::time::Instant::now());
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(1.0, 1.0)));
            self.window_visible = false;
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.window_visible = false;
    }
}

impl eframe::App for ChromaApp {
    /// 窗口不可见（隐藏/最小化/遮挡）时 eframe 跳过 ui() 只调本钩子：
    /// 事件泵必须在这里也跑，否则托盘/热键永远无法唤回窗口
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.pump_events(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // --tray 启动（开机自启）：首帧直接隐藏进托盘，不进取色不弹窗；
        // 后续热键/托盘唤起走常规路径（initial_launch 保持 true，ESC 可退回托盘）
        if self.start_in_tray {
            self.start_in_tray = false;
            self.hide_window(ui.ctx());
            // Wayland 首帧视口同步会重新 Visible(true)：预置已同步跳过；
            // 首帧窗口尚未映射，尺寸请求可能被 compositor 忽略，
            // 隐藏态分支里会校验实际尺寸并重试（--tray 首帧即隐藏的关键）
            #[cfg(target_os = "linux")]
            {
                self.wayland_viewport_synced = true;
            }
        }

        // 录制态兜底：面板不再渲染（关面板/开模态/切模式）时自动退出录制并恢复热键，
        // 避免热键停留在注销状态
        if self.hotkey_recording && (self.mode != AppMode::Detail || !self.show_settings_window) {
            crate::ui::settings::set_hotkey_recording(self, false);
        }

        // 窗口标题跟随语言（首帧按配置语言生效，切语言后下一帧刷新），仅在变化时发命令
        if self.synced_title_lang != Some(self.lang) {
            self.synced_title_lang = Some(self.lang);
            let title = crate::i18n::get_text(self.lang).app_name;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(title.to_string()));
        }

        // 最小化：只跑事件心跳（热键/托盘唤起仍可用），提交空帧不画 UI。
        // 否则睡眠/显卡重置后恢复瞬间整面板网格提交，wgpu 分配 staging buffer
        // 失败会在 egui-wgpu 内部直接 panic 杀掉进程；恢复后下一帧自动重绘
        let minimized = ui.ctx().input(|i| i.viewport().minimized).unwrap_or(false);
        if minimized {
            self.window_minimized = true;
            handle_system_events(self, ui.ctx());
            return;
        }
        if self.window_minimized {
            self.window_minimized = false;
            ui.ctx().request_repaint();
        }

        // Wayland 启动即以详情面板示人：首帧把 130x40 初始小窗扩到详情尺寸并取消置顶
        #[cfg(target_os = "linux")]
        if crate::screen::wayland_session::is_wayland() && !self.wayland_viewport_synced {
            self.wayland_viewport_synced = true;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(self.detail_window_size()));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }

        // Wayland 取色等待期/托盘隐藏态：提交全透明空帧（winit Wayland 无法隐藏窗口，
        // 1x1 透明小窗让出屏幕，避免黑底盖住系统授权弹窗/PickColor 取色器）。
        // 事件处理与结果轮询照常，否则热键/托盘/取色结果全部失联
        #[cfg(target_os = "linux")]
        if self.wayland_pending_pick || self.wayland_hidden {
            let ctx = ui.ctx().clone();
            if self.wayland_pending_pick {
                ctx.request_repaint();
                self.pump_events(&ctx);
                let theme = ThemeColors::new(self.is_dark_mode());
                if self.mode == AppMode::Picking {
                    render_loupe_view(self, ui, theme);
                }
            } else {
                // 托盘隐藏态：500ms 心跳轮询唤醒事件（与 Windows 隐藏态一致）
                self.pump_events(&ctx);
                // 首帧（--tray）窗口尚未映射时 1x1 尺寸请求可能被忽略：
                // 校验实际尺寸，未缩到 1x1 则补发直至生效。
                // 注意 Wayland 上 viewport().inner_rect 永远为 None，
                // 必须用每帧由窗口表面尺寸填充的 raw.screen_rect
                let size = ctx.input(|i| i.raw.screen_rect.map(|r| r.size()));
                if size.map(|s| s.x > 2.0).unwrap_or(true) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(1.0, 1.0)));
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                }
            }
            return;
        }

        let is_dark = self.is_dark_mode();
        let theme = ThemeColors::new(is_dark);

        ui.ctx().set_visuals(if is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });

        // 1. 系统级热键、托盘与右键菜单事件分发
        self.pump_events(ui.ctx());

        // 2. 顶级视图路由
        match self.mode {
            AppMode::Picking => render_loupe_view(self, ui, theme),
            AppMode::Detail => render_detail_view(self, ui, theme),
        }
    }
}