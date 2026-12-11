use crate::color::ColorModel;
use crate::i18n::Language;
use crate::theme::{ThemeColors, ThemePreference};
use crate::ui::detail::render_detail_view;
use crate::ui::events::handle_system_events;
use crate::ui::loupe::render_loupe_view;
use directories::ProjectDirs;
use eframe::egui::{self, Vec2};
use global_hotkey::{hotkey::HotKey, GlobalHotKeyManager};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;

#[derive(PartialEq)]
pub enum AppMode {
    Picking,
    Detail,
}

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

#[derive(Serialize, Deserialize)]
pub struct AppConfig {
    pub theme: ThemePreference,
    pub lang: Language,
    pub history: Vec<ColorModel>,
    #[serde(default)]
    pub close_action: Option<CloseAction>,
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
    // Wayland 隐藏后是否已失焦：唤回只认“失焦→重新获焦”跳变
    // （缩窗后 compositor 可能保持焦点，稳态焦点不能当唤回信号）
    #[cfg(target_os = "linux")]
    pub wayland_focus_lost: bool,
    pub theme_preference: ThemePreference,

    pub hex_input: String,
    pub rgb_input: String,
    pub hsl_input: String,
    pub hsv_input: String,
    pub cmyk_input: String,

    pub show_palette_window: bool,
    pub temp_palette_color: ColorModel,
    pub palette_input_mode: PaletteInputMode,

    pub rgb_cache: (u8, u8, u8),
    pub hsv_cache: (f32, f32, f32),
    pub hsl_cache: (f32, f32, f32),
    pub cmyk_cache: (f32, f32, f32, f32),

    pub toast_msg: Option<(String, std::time::Instant)>,
    // 热键管理器句柄：持有期间保持全局热键注册有效（从不读取，但不可提前释放）
    #[allow(dead_code)]
    pub hotkey_manager: Option<GlobalHotKeyManager>,
    pub hotkey: Option<HotKey>,
    pub pick_start_time: Option<std::time::Instant>,
    // 窗口可见性追踪（与 ViewportCommand::Visible 同步维护，用于后台心跳降频）
    pub window_visible: bool,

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

        let (theme, lang, close_action) = if let Some(cfg) = config {
            for c in cfg.history {
                history.push_back(c);
            }
            if history.is_empty() {
                history.push_back(initial);
            }
            (cfg.theme, cfg.lang, cfg.close_action)
        } else {
            history.push_back(initial);
            history.push_back(ColorModel::new(235, 87, 87));
            history.push_back(ColorModel::new(39, 174, 96));
            history.push_back(ColorModel::new(242, 201, 76));
            history.push_back(ColorModel::new(155, 81, 224));
            (ThemePreference::Light, Language::Zh, None)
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
            wayland_focus_lost: false,
            theme_preference: theme,
            hex_input: String::new(),
            rgb_input: String::new(),
            hsl_input: String::new(),
            hsv_input: String::new(),
            cmyk_input: String::new(),
            show_palette_window: false,
            rgb_cache: (active_color.r, active_color.g, active_color.b),
            hsv_cache: (h_hsv.round(), s_hsv.round(), v_hsv.round()),
            hsl_cache: (h_hsl.round(), s_hsl.round(), l_hsl.round()),
            cmyk_cache: active_color.to_cmyk(),
            toast_msg: None,
            hotkey_manager: None,
            hotkey: None,
            pick_start_time: Some(std::time::Instant::now()),
            window_visible: true,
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

    /// 统一优雅退出出口：落盘配置 → 卸载鼠标钩子 → 销毁托盘图标 → 关闭窗口
    /// 硬退兜底由 main.rs 的 watchdog 线程负责，避免 Close 流程卡死导致退不掉
    pub fn request_quit(&mut self, ctx: &eframe::egui::Context) {
        self.save_config();
        #[cfg(target_os = "windows")]
        crate::screen::mouse_hook::stop();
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

    /// 按当前语言刷新托盘菜单文案与图标悬浮提示（启动时与语言切换时调用）
    pub fn sync_tray_menu_texts(&self) {
        let t = crate::i18n::get_text(self.lang);
        if let Some(item) = &self.tray_show_item {
            item.set_text(t.tray_show);
        }
        if let Some(item) = &self.tray_pick_item {
            item.set_text(t.tray_pick);
        }
        if let Some(item) = &self.tray_quit_item {
            item.set_text(t.tray_quit);
        }
        if let Some(tray) = &self.tray_icon {
            // Xfce 面板只显示 ToolTip.title（映射自 Title 属性），description 单独存在时会被忽略，
            // 故 title 与 tooltip 必须同时设置；Windows 忽略 title，macOS 两者均不展示
            tray.set_title(Some(t.app_name));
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
            if self.history.len() >= 7 {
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

    pub fn detail_window_size(&self) -> Vec2 {
        // macOS 未授权时额外留出权限引导横幅的高度
        #[allow(unused_mut)]
        let mut extra = 0.0;
        #[cfg(target_os = "macos")]
        if !crate::screen::screen_capture_permission::is_granted() {
            extra = 46.0;
        }
        if self.show_palette_window {
            Vec2::new(975.0, 386.0 + extra)
        } else {
            Vec2::new(430.0, 386.0 + extra)
        }
    }
}

impl ChromaApp {
    /// Wayland 托盘隐藏：winit 在 Wayland 上 set_visible/minimized 均为空操作，
    /// 缩成 1x1 透明小窗 + 空帧实现等效隐藏；其它平台走原生 Visible(false)
    pub fn hide_window(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "linux")]
        if crate::screen::wayland_session::is_wayland() {
            self.wayland_hidden = true;
            self.wayland_focus_lost = false;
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
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // 窗口标题跟随语言（首帧按配置语言生效，切语言后下一帧刷新），仅在变化时发命令
        if self.synced_title_lang != Some(self.lang) {
            self.synced_title_lang = Some(self.lang);
            let title = crate::i18n::get_text(self.lang).app_name;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(title.to_string()));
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
                handle_system_events(self, &ctx);
                let theme = ThemeColors::new(self.is_dark_mode());
                if self.mode == AppMode::Picking {
                    render_loupe_view(self, ui, theme);
                }
            } else {
                // 托盘隐藏态：500ms 心跳轮询唤醒事件（与 Windows 隐藏态一致）
                handle_system_events(self, &ctx);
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
        handle_system_events(self, ui.ctx());

        // 2. 顶级视图路由
        match self.mode {
            AppMode::Picking => render_loupe_view(self, ui, theme),
            AppMode::Detail => render_detail_view(self, ui, theme),
        }
    }
}