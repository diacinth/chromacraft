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

/// History cap: 18px swatches fit 20 in one row (12+20×18+19×2=410 < 430)
pub const HISTORY_LIMIT: usize = 20;

/// One-shot export result slot: (success, exported count); written by the
/// background thread, taken by the UI frame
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

/// Color format auto-copied after picking (first five match the detail-page
/// format cards; developer formats copy code snippets)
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

    /// Render the color text in this format (first five share the detail-page card logic)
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

/// Global pick hotkey config, persisted as e.g. "control+alt+KeyC"
/// (global_hotkey's string form: stable across platforms with FromStr/Display
/// round-trip). Single source of truth for the hotkey across the app.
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
        // Only accept parseable combos with modifiers (a bare key would swallow global input)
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

    /// Human-readable display, e.g. Ctrl+Alt+C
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

    /// Trigger syntax for the Wayland GlobalShortcuts portal, e.g. "CTRL+ALT+c"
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

/// Code -> short display name (KeyA->A, Digit1->1, others use a static table)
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

/// Display names for non-alphanumeric keys (static table covering recordable keys)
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

/// Code -> portal trigger key name (lowercase letters, digits, XKB names otherwise)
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

/// Hotkey registration status (shown in settings; on Wayland written back
/// from the portal binding result)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HotkeyStatus {
    Ok,
    Conflict,
    Unavailable,
}

/// Hotkey error kind (stores the kind, not the text: rendered in the current
/// language so it follows language switches instantly)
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
    // Loupe sampling radius (3 = 7×7); default when missing from old configs
    #[serde(default = "default_loupe_radius")]
    pub loupe_radius: i32,
    // WCAG contrast rating row (off by default)
    #[serde(default)]
    pub show_wcag: bool,
    // WCAG comparison background color (default black)
    #[serde(default = "default_wcag_bg")]
    pub wcag_bg: ColorModel,
    // Skipped update version: no proactive dialog for it (About hint remains)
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
    // Language already synced to the OS window title (taskbar hover text comes
    // from the title, so it must follow language switches)
    pub synced_title_lang: Option<Language>,
    // Whether the first-frame detail viewport sync has run on Wayland (Linux only)
    #[cfg(target_os = "linux")]
    pub wayland_viewport_synced: bool,
    // Wayland pick-wait state: shrink to a 1x1 transparent window to free the
    // screen (set_visible is a no-op on Wayland)
    #[cfg(target_os = "linux")]
    pub wayland_pending_pick: bool,
    // Wayland tray-hidden state: also a 1x1 transparent window (Wayland cannot
    // hide or minimize windows)
    #[cfg(target_os = "linux")]
    pub wayland_hidden: bool,
    // Time of hiding: winit on Wayland never reports focus events, so waking
    // from Dash/Alt-Tab is detected via the first mouse press after hiding;
    // presses within a short grace period are ignored (transient input during
    // the shrink transition would otherwise bounce the window back)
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

    // Settings panel (mutually exclusive with the palette panel; shares the right expansion area)
    pub show_settings_window: bool,
    pub hotkey_config: HotkeyConfig,
    pub hotkey_recording: bool,
    // Hotkey temporarily unregistered while recording (restored on exit so the
    // current hotkey is not swallowed by the system during recording)
    pub hotkey_suspended: Option<HotKey>,
    pub hotkey_error: Option<HotkeyError>,
    pub hotkey_status: HotkeyStatus,
    pub auto_copy: bool,
    pub copy_format: CopyFormat,
    // Loupe sampling radius 1..=7 (wheel-adjustable, persisted)
    pub loupe_radius: i32,
    // WCAG contrast rating row toggle (configurable in settings, off by default)
    pub show_wcag: bool,
    // WCAG comparison background: eyedropper/palette picks write here only,
    // never touching the current color (persisted)
    pub wcag_bg: ColorModel,
    // WCAG background picking in progress: pick confirm / palette OK route to wcag_bg
    pub wcag_bg_pick_active: bool,
    // Arrow-key repeat throttle: next allowed step time (first press immediate,
    // then one step per 50ms after a 250ms delay)
    pub arrow_repeat_at: Option<std::time::Instant>,
    // Last (position, size) sent to the loupe window: viewport commands are
    // only sent on change (avoids X11 jitter)
    pub last_loupe_rect: Option<(Pos2, Vec2)>,
    // --tray startup (autostart): hide into the tray on the first frame; cleared after handling
    pub start_in_tray: bool,
    // Update check result (taken by the event pump): proactive dialog + About-section hint
    pub update_info: Option<crate::update::UpdateInfo>,
    // Proactive new-version dialog (suppressed for skipped versions; deferred
    // until back on the detail page if picking)
    pub show_update_dialog: bool,
    // Skipped version (persisted; never prompts again for the same version)
    pub skipped_version: Option<String>,
    pub show_reset_confirm: bool,

    pub rgb_cache: (u8, u8, u8),
    pub hsv_cache: (f32, f32, f32),
    pub hsl_cache: (f32, f32, f32),
    pub cmyk_cache: (f32, f32, f32, f32),

    pub toast_msg: Option<(String, std::time::Instant)>,
    // One-shot export result slot (background thread runs the dialog + file
    // write): (success, exported count). The UI frame takes it and shows a
    // toast; a cancelled dialog leaves the slot empty (silent).
    pub pending_export: Option<ExportSlot>,
    // Hotkey manager handle: keeps the global registration alive while held
    // (never read, but must not be dropped early)
    #[allow(dead_code)]
    pub hotkey_manager: Option<GlobalHotKeyManager>,
    pub hotkey: Option<HotKey>,
    pub pick_start_time: Option<std::time::Instant>,
    // Window visibility tracking (kept in sync with ViewportCommand::Visible;
    // used to lower the background heartbeat rate)
    pub window_visible: bool,
    // Minimized tracking: submit empty frames while minimized instead of
    // drawing the UI — a full mesh submit right after sleep/GPU reset can fail
    // wgpu staging-buffer allocation and panic inside egui-wgpu; one repaint
    // on restore brings the UI back
    pub window_minimized: bool,
    // Cached macOS permission state (screen recording, accessibility): resend
    // the detail window size on change so the panel height follows the banners
    #[cfg(target_os = "macos")]
    pub last_perm_granted: Option<(bool, bool)>,

    // Tray menu item handles: texts are re-synced on language switch
    pub tray_show_item: Option<muda::MenuItem>,
    pub tray_pick_item: Option<muda::MenuItem>,
    pub tray_quit_item: Option<muda::MenuItem>,
    // Tray icon handle: destroyed explicitly on graceful quit to avoid a ghost icon
    pub tray_icon: Option<tray_icon::TrayIcon>,
    // Single-instance lock handle: owns the instance identity while held,
    // released automatically on exit (never read; kept alive by ownership)
    #[allow(dead_code)]
    pub single_instance: Option<single_instance::SingleInstance>,
    // Cross-process wake listener: a second instance wakes this one through it
    pub instance_listener: Option<std::net::TcpListener>,

    // Close-confirmation dialog state
    pub close_action: Option<CloseAction>,
    pub show_close_dialog: bool,
    pub temp_close_choice: CloseAction,
    pub remember_close_choice: bool,
    pub modal_flash_until: Option<std::time::Instant>,
    // One-time override: ignore the remembered close action and ask again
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
            (ThemePreference::Light, Language::En, None, HotkeyConfig::default(), false, CopyFormat::default(), 3, false, ColorModel::new(0, 0, 0), None)
        };

        let active_color = *history.front().unwrap_or(&initial);
        let (h_hsv, s_hsv, v_hsv) = active_color.to_hsv();
        let (h_hsl, s_hsl, l_hsl) = active_color.to_hsl();

        let mut app = Self {
            // Wayland session: open directly on the detail panel (picking uses
            // the Portal frozen-screen flow); --pick starts picking on the
            // first frame (cold start from a system shortcut)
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

    /// Wake-port file (next to the config): the first instance writes its
    /// listening port; a second instance reads it and connects to wake us
    pub fn wake_port_path() -> PathBuf {
        Self::config_file_path()
            .parent()
            .map(|p| p.join("instance_port"))
            .unwrap_or_else(|| PathBuf::from("chroma_instance_port"))
    }

    /// Single entry point for language switching: syncs tray texts and persists
    /// (shared by the toolbar button and the settings dropdown)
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

    /// Single graceful-quit path: save config -> stop input interception ->
    /// destroy the tray icon -> close the window. The watchdog in main.rs
    /// hard-exits if the Close flow stalls.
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

    /// Consume cross-process wake connections from a second instance:
    /// None = no wake, Some(false) = show the main window, Some(true) = start
    /// picking (second instance launched with --pick, e.g. a Wayland system shortcut)
    pub fn poll_instance_wake(&self) -> Option<bool> {
        use std::io::Read;
        let listener = self.instance_listener.as_ref()?;
        let mut woke = None;
        while let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 4];
            // Non-blocking listener propagates to the stream: set a short read
            // timeout to await the payload (loopback, millisecond scale)
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(100)));
            let pick = stream.read(&mut buf).map(|n| &buf[..n] == b"pick").unwrap_or(false);
            woke = Some(woke == Some(true) || pick);
        }
        woke
    }

    /// Notify the running instance (called by a second instance before it
    /// exits quietly); pick=true requests picking directly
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

    /// Event pump: the single handling point for hotkey/tray/wake/heartbeat.
    /// When the window is hidden/minimized/occluded, eframe 0.38 runs only
    /// logic() and not ui(), so the pump must be hooked into both or all wake
    /// paths die once the app is in the tray.
    pub fn pump_events(&mut self, ctx: &egui::Context) {
        // Heartbeat floor: 50ms in the foreground (the loupe additionally
        // requests a repaint every frame while picking); relaxed to 500ms
        // when tray-hidden/minimized to cut background power use.
        // Tray/hotkey events wake the UI via request_repaint regardless.
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let heartbeat = if self.window_visible && !minimized { 50 } else { 500 };
        ctx.request_repaint_after(std::time::Duration::from_millis(heartbeat));
        handle_system_events(self, ctx);
        // Take the update-check result (written at most once by the background
        // thread): schedule the proactive dialog unless the version is skipped
        // (deferred until back on the detail page; see render_detail_view)
        if let Some(info) = crate::update::take_result() {
            if self.skipped_version.as_deref() != Some(info.version.as_str()) {
                self.show_update_dialog = true;
            }
            self.update_info = Some(info);
        }
        // macOS permission banners: the panel height must follow permission
        // toggles in System Settings (banner rendering and detail_window_size
        // share the same checks; resend the size once on change)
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

    /// Refresh tray menu texts and the icon tooltip in the current language
    /// (called at startup and on language switch)
    pub fn sync_tray_menu_texts(&self) {
        let t = crate::i18n::get_text(self.lang);
        if let Some(item) = &self.tray_show_item {
            item.set_text(t.tray_show);
        }
        if let Some(item) = &self.tray_pick_item {
            // The hotkey is configurable: the menu text includes the current combo
            item.set_text(format!("{} ({})", t.tray_pick, self.hotkey_config.display()));
        }
        if let Some(item) = &self.tray_quit_item {
            item.set_text(t.tray_quit);
        }
        if let Some(tray) = &self.tray_icon {
            // Xfce's panel only shows ToolTip.title (mapped from the Title
            // property); a lone description is ignored, so title and tooltip
            // must both be set. Windows ignores title. On macOS the title
            // renders next to the menu-bar icon, so keep it empty there.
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

    /// Detail panel height: base 386; +16 for the WCAG preview row when enabled
    /// (row height 14 + top spacing 2)
    pub fn detail_panel_height(&self) -> f32 {
        386.0 + if self.show_wcag { 16.0 } else { 0.0 }
    }

    pub fn detail_window_size(&self) -> Vec2 {
        // On macOS reserve extra height for permission banners (one per missing permission)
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
            // 880 = left 430 + divider 9 + settings panel (widest row: the
            // English About line with app name + version + update hint + margin)
            Vec2::new(880.0, h + extra)
        } else {
            Vec2::new(430.0, h + extra)
        }
    }

    /// Auto-copy after a confirmed pick (when enabled in settings): write the
    /// clipboard in the chosen format and show a toast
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
    /// Tray-hide: on Wayland both set_visible and set_minimized(false) are
    /// no-ops (the xdg protocol can minimize but not restore), so shrinking to
    /// a 1x1 transparent window with empty frames emulates hiding; other
    /// platforms use native Visible(false).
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
    /// When the window is invisible (hidden/minimized/occluded) eframe skips
    /// ui() and calls only this hook: the event pump must run here too, or
    /// tray/hotkey can never wake the window.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.pump_events(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // --tray startup (autostart): hide into the tray on the first frame,
        // no picking and no window; later hotkey/tray wake-ups follow the
        // normal path (initial_launch stays true so ESC can return to the tray)
        if self.start_in_tray {
            self.start_in_tray = false;
            self.hide_window(ui.ctx());
            // The Wayland first-frame viewport sync would re-show the window:
            // pre-mark it as done. The window is not mapped yet on the first
            // frame and size requests may be ignored by the compositor; the
            // hidden-state branch verifies the actual size and retries.
            #[cfg(target_os = "linux")]
            {
                self.wayland_viewport_synced = true;
            }
        }

        // Recording safety net: if the settings panel stops rendering (panel
        // closed / modal opened / mode switched), leave recording and restore
        // the hotkey so it never stays unregistered
        if self.hotkey_recording && (self.mode != AppMode::Detail || !self.show_settings_window) {
            crate::ui::settings::set_hotkey_recording(self, false);
        }

        // Window title follows the language (applied on the first frame,
        // refreshed the frame after a switch); command sent only on change
        if self.synced_title_lang != Some(self.lang) {
            self.synced_title_lang = Some(self.lang);
            let title = crate::i18n::get_text(self.lang).app_name;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(title.to_string()));
        }

        // Minimized: run only the event heartbeat (hotkey/tray still work) and
        // submit an empty frame. Drawing the full panel right after sleep/GPU
        // reset can fail wgpu staging-buffer allocation and panic inside
        // egui-wgpu; the next frame after restore repaints automatically.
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

        // Wayland opens on the detail panel: on the first frame grow the
        // initial 130x40 window to the detail size and drop always-on-top
        #[cfg(target_os = "linux")]
        if crate::screen::wayland_session::is_wayland() && !self.wayland_viewport_synced {
            self.wayland_viewport_synced = true;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(self.detail_window_size()));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }

        // Wayland pick-wait / tray-hidden: submit fully transparent empty
        // frames (winit cannot hide Wayland windows; the 1x1 transparent
        // window frees the screen so no black rect covers the system
        // permission prompt / PickColor dialog). Events and result polling
        // continue as usual, or hotkey/tray/pick results would all go deaf.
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
                // Tray-hidden: 500ms heartbeat polls wake events (same as Windows hidden state)
                self.pump_events(&ctx);
                // Before the window is mapped (--tray first frame) the 1x1 size
                // request may be ignored: verify the actual size and resend
                // until it takes effect. Note viewport().inner_rect is always
                // None on Wayland; use raw.screen_rect, filled each frame from
                // the window surface size.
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

        // Dispatch system-level hotkey, tray and right-click menu events
        self.pump_events(ui.ctx());

        // Top-level view routing
        match self.mode {
            AppMode::Picking => render_loupe_view(self, ui, theme),
            AppMode::Detail => render_detail_view(self, ui, theme),
        }
    }
}