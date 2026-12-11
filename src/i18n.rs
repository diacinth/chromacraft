use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Language {
    Zh,
    En,
}

#[allow(dead_code)]
pub struct Strings {
    pub app_name: &'static str,
    pub pick_btn: &'static str,
    pub palette_btn: &'static str,
    pub palette_window_title: &'static str,
    pub mode_label: &'static str,
    pub basic_colors: &'static str,
    pub ok_btn: &'static str,
    pub cancel_btn: &'static str,
    pub copied: &'static str,
    pub lang_btn: &'static str,

    // 主题
    pub theme_light: &'static str,
    pub theme_dark: &'static str,

    // 托盘与热键
    pub tray_show: &'static str,
    pub tray_pick: &'static str,
    pub tray_quit: &'static str,

    // 关闭确认弹窗
    pub close_dialog_title: &'static str,
    pub close_option_tray: &'static str,
    pub close_option_quit: &'static str,
    pub close_remember: &'static str,

    // RGB
    pub red: &'static str,
    pub green: &'static str,
    pub blue: &'static str,

    // HSV / HSL
    pub hue: &'static str,
    pub sat: &'static str,
    pub val: &'static str,
    pub lit: &'static str,

    // CMYK
    pub cyan: &'static str,
    pub magenta: &'static str,
    pub yellow: &'static str,
    pub black: &'static str,

    // macOS 屏幕录制权限
    pub perm_screen_title: &'static str,
    pub perm_screen_hint: &'static str,
    pub perm_screen_btn: &'static str,
    pub capture_failed: &'static str,

    // Linux Wayland 会话（系统原生 PickColor 取色）
    pub portal_failed: &'static str,
}

pub fn get_text(lang: Language) -> Strings {
    match lang {
        Language::Zh => Strings {
            app_name: "炫彩取色器",
            pick_btn: "🖌 取色",
            palette_btn: "🎨 调色板",
            palette_window_title: "编辑颜色",
            mode_label: "模式:",
            basic_colors: "基本颜色",
            ok_btn: "确定",
            cancel_btn: "取消",
            copied: "已复制到剪贴板！",
            lang_btn: "English",

            theme_light: "☀️ 浅色",
            theme_dark: "🌙 深色",

            tray_show: "显示主界面",
            tray_pick: "快捷取色 (Ctrl+Alt+C)",
            tray_quit: "退出程序",

            close_dialog_title: "关闭提示",
            close_option_tray: "最小化到系统托盘，不退出程序",
            close_option_quit: "彻底退出程序",
            close_remember: "记住我的选择，不再提示",

            red: "红:",
            green: "绿:",
            blue: "蓝:",

            hue: "色相:",
            sat: "饱和度:",
            val: "明度:",
            lit: "亮度:",

            cyan: "青:",
            magenta: "品红:",
            yellow: "黄:",
            black: "黑:",

            perm_screen_title: "⚠ 未获得屏幕录制权限，取色结果不正确",
            perm_screen_hint: "授权后需重新启动应用才能生效",
            perm_screen_btn: "去授权",
            capture_failed: "⚠ 屏幕抓取失败",

            portal_failed: "⚠ 取色被取消或不可用",
        },
        Language::En => Strings {
            app_name: "ChromaCraft Color Picker",
            pick_btn: "🖌 Pick",
            palette_btn: "🎨 Palette",
            palette_window_title: "Edit colors",
            mode_label: "Mode:",
            basic_colors: "Basic colors",
            ok_btn: "OK",
            cancel_btn: "Cancel",
            copied: "Copied to clipboard!",
            lang_btn: "中文",

            theme_light: "☀️ Light",
            theme_dark: "🌙 Dark",

            tray_show: "Show Window",
            tray_pick: "Quick Pick (Ctrl+Alt+C)",
            tray_quit: "Quit",

            close_dialog_title: "Close Options",
            close_option_tray: "Minimize to system tray",
            close_option_quit: "Exit program",
            close_remember: "Remember my choice",

            red: "Red:",
            green: "Green:",
            blue: "Blue:",

            hue: "Hue:",
            sat: "Sat:",
            val: "Value:",
            lit: "Light:",

            cyan: "Cyan:",
            magenta: "Mag:",
            yellow: "Yellow:",
            black: "Black:",

            perm_screen_title: "⚠ Screen Recording permission required for accurate picking",
            perm_screen_hint: "Relaunch the app after granting access",
            perm_screen_btn: "Grant",
            capture_failed: "⚠ Screen capture failed",

            portal_failed: "⚠ Color picking cancelled or unavailable",
        },
    }
}