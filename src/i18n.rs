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

    // 设置面板
    pub settings_btn: &'static str,
    pub settings_title: &'static str,
    pub settings_hotkey_section: &'static str,
    pub settings_hotkey_label: &'static str,
    pub settings_hotkey_change: &'static str,
    pub settings_hotkey_recording: &'static str,
    pub settings_hotkey_invalid: &'static str,
    pub settings_hotkey_conflict: &'static str,
    pub settings_hotkey_unavailable: &'static str,
    pub settings_hotkey_restart_hint: &'static str,
    pub settings_pick_section: &'static str,
    pub settings_auto_copy: &'static str,
    pub settings_copy_format: &'static str,
    pub settings_show_wcag: &'static str,
    pub settings_general_section: &'static str,
    pub settings_language: &'static str,
    pub settings_theme: &'static str,
    pub settings_close_action: &'static str,
    pub settings_close_ask: &'static str,
    pub settings_reset: &'static str,
    pub settings_reset_confirm_title: &'static str,
    pub settings_reset_confirm_hint: &'static str,
    pub settings_about_section: &'static str,
    pub settings_about_desc: &'static str,
    pub settings_about_author: &'static str,
    pub settings_about_license: &'static str,

    // WCAG 对比度评级（详情页色卡下方单行）
    pub wcag_bg_hint: &'static str,
    pub wcag_pick_bg: &'static str,
    pub wcag_palette_bg: &'static str,
    pub wcag_aa_large: &'static str,
    pub wcag_fail: &'static str,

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
            tray_pick: "快捷取色",
            tray_quit: "退出程序",

            settings_btn: "⚙ 设置",
            settings_title: "设置",
            settings_hotkey_section: "全局热键",
            settings_hotkey_label: "取色热键",
            settings_hotkey_change: "更改",
            settings_hotkey_recording: "按下新快捷键…Esc 取消",
            settings_hotkey_invalid: "无效组合：需至少一个修饰键 + 一个主键",
            settings_hotkey_conflict: "⚠ 热键被占用或注册失败，已保留原热键",
            settings_hotkey_unavailable: "⚠ 全局热键不可用（被占用或系统不支持）",
            settings_hotkey_restart_hint: "新热键将在下次启动时生效",
            settings_pick_section: "取色",
            settings_auto_copy: "取色后自动复制",
            settings_copy_format: "复制格式",
            settings_show_wcag: "显示 WCAG 对比度评级",
            settings_general_section: "常规",
            settings_language: "语言",
            settings_theme: "主题",
            settings_close_action: "关闭按钮行为",
            settings_close_ask: "每次询问",
            settings_reset: "恢复默认设置",
            settings_reset_confirm_title: "恢复默认设置？",
            settings_reset_confirm_hint: "将重置热键、语言、主题、关闭行为与复制选项；历史色板保留",
            settings_about_section: "关于",
            settings_about_desc: "跨平台屏幕取色器",
            settings_about_author: "作者",
            settings_about_license: "源码 MIT 许可；内嵌字体 SIL OFL 1.1",

            wcag_bg_hint: "点击选择对比背景色",
            wcag_pick_bg: "吸管取背景色",
            wcag_palette_bg: "调色板选背景色",
            wcag_aa_large: "AA大字",
            wcag_fail: "不达标",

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
            tray_pick: "Quick Pick",
            tray_quit: "Quit",

            settings_btn: "⚙ Settings",
            settings_title: "Settings",
            settings_hotkey_section: "Global Hotkey",
            settings_hotkey_label: "Pick hotkey",
            settings_hotkey_change: "Change",
            settings_hotkey_recording: "Press new shortcut… Esc to cancel",
            settings_hotkey_invalid: "Invalid combo: need at least one modifier + one main key",
            settings_hotkey_conflict: "⚠ Hotkey in use or registration failed; previous hotkey kept",
            settings_hotkey_unavailable: "⚠ Global hotkey unavailable (in use or unsupported)",
            settings_hotkey_restart_hint: "New hotkey takes effect on next launch",
            settings_pick_section: "Picking",
            settings_auto_copy: "Auto-copy after picking",
            settings_copy_format: "Copy format",
            settings_show_wcag: "Show WCAG contrast ratings",
            settings_general_section: "General",
            settings_language: "Language",
            settings_theme: "Theme",
            settings_close_action: "Close button action",
            settings_close_ask: "Ask every time",
            settings_reset: "Restore defaults",
            settings_reset_confirm_title: "Restore default settings?",
            settings_reset_confirm_hint: "Resets hotkey, language, theme, close action and copy options; color history is kept",
            settings_about_section: "About",
            settings_about_desc: "Cross-platform screen color picker",
            settings_about_author: "Author",
            settings_about_license: "Source under MIT; embedded font under SIL OFL 1.1",

            wcag_bg_hint: "Click to choose contrast background",
            wcag_pick_bg: "Pick background color",
            wcag_palette_bg: "Choose from palette",
            wcag_aa_large: "AA-L",
            wcag_fail: "Fail",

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