//! 设置面板（详情页右侧展开区，与调色板面板互斥）：
//! 全局热键（可录制更改）/ 取色（自动复制+格式）/ 常规（语言、主题、关闭行为）/
//! 恢复默认 / 关于

use crate::app::{ChromaApp, CloseAction, CopyFormat, HotkeyConfig, HotkeyError, HotkeyStatus};
use crate::i18n::{get_text, Language};
use crate::theme::{ThemeColors, ThemePreference};
use eframe::egui::{self, Color32, CornerRadius, Key, RichText, Vec2, ViewportCommand};
use global_hotkey::hotkey::{Code, Modifiers};

pub fn render_settings_panel(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors) {
    let ctx = ui.ctx().clone();
    // 更新检查结果由事件泵统一取走（app.update_info），关于区仅展示

    // 右侧留 14px 边距：下拉框/长文案不贴窗口边框（英文文案更长）。
    // 尺寸命令生效前的过渡帧里 available_width 可能仍是旧小窗宽度，
    // 减边距后必须兜底非负（egui 对负 desired size 直接 panic）
    let panel_w = (ui.available_width() - 14.0).max(0.0);
    ui.allocate_ui(Vec2::new(panel_w, app.detail_panel_height()), |ui| {
        // 标题栏（固定行高：horizontal_centered 会占满剩余高度，必须先限高）
        ui.allocate_ui(Vec2::new(ui.available_width(), 28.0), |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(get_text(app.lang).settings_title).strong().size(13.0).color(theme.text_primary));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("✕").clicked() {
                        app.show_settings_window = false;
                        set_hotkey_recording(app, false);
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
                    }
                });
            });
        });
        ui.add_space(4.0);

        // 横向滚动兜底：未来更长文案/更大 DPI 下内容超宽时可滚动查看，不裁切。
        // 注意：both 滚动区内 available_width 是内容宽（可增长）非视口宽，
        // 右对齐行必须用外层视口宽 panel_w 显式限宽，否则控件被推出右缘
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            render_hotkey_section(app, ui, theme, &ctx);
            ui.add_space(8.0);
            render_pick_section(app, ui, theme, panel_w);
            ui.add_space(8.0);
            render_general_section(app, ui, theme, panel_w);
            ui.add_space(8.0);
            render_about_section(app, ui, theme);
        });
    });
}

fn section_title(ui: &mut egui::Ui, theme: ThemeColors, text: &str) {
    ui.label(RichText::new(text).strong().size(12.0).color(theme.text_secondary));
    ui.add_space(3.0);
}

fn render_hotkey_section(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors, ctx: &egui::Context) {
    section_title(ui, theme, get_text(app.lang).settings_hotkey_section);

    ui.horizontal(|ui| {
        ui.label(RichText::new(get_text(app.lang).settings_hotkey_label).size(12.0).color(theme.text_primary));
        ui.add_space(6.0);
        if app.hotkey_recording {
            // 录制态：高亮提示框，捕获下一组"修饰键+主键"
            let resp = ui.add(
                egui::Button::new(RichText::new(get_text(app.lang).settings_hotkey_recording).size(12.0).color(Color32::WHITE))
                    .fill(Color32::from_rgb(0, 120, 240))
                    .corner_radius(CornerRadius::same(6)),
            );
            if resp.clicked() {
                set_hotkey_recording(app, false);
            }
            capture_hotkey_recording(app, ctx);
        } else {
            ui.label(
                RichText::new(app.hotkey_config.display())
                    .monospace()
                    .strong()
                    .size(12.5)
                    .color(theme.text_primary),
            );
            ui.add_space(6.0);
            if ui.small_button(get_text(app.lang).settings_hotkey_change).clicked() {
                set_hotkey_recording(app, true);
            }
        }
    });

    // 状态/错误提示：录制错误优先，其次启动注册状态（文案按当前语言现取）
    if let Some(err) = app.hotkey_error {
        let msg = match err {
            HotkeyError::Invalid => get_text(app.lang).settings_hotkey_invalid,
            HotkeyError::Conflict => get_text(app.lang).settings_hotkey_conflict,
        };
        ui.label(RichText::new(msg).size(11.0).color(Color32::from_rgb(230, 120, 40)));
    } else if app.hotkey_status != HotkeyStatus::Ok {
        ui.label(
            RichText::new(get_text(app.lang).settings_hotkey_unavailable)
                .size(11.0)
                .color(Color32::from_rgb(230, 120, 40)),
        );
    }
}

/// 录制态开关（唯一入口）：进入时临时注销当前全局热键——
/// 否则按下的恰是当前热键时按键被系统截走（Windows WM_HOTKEY / X11 grab），
/// 录制永远等不到事件；退出时恢复注册。Wayland portal 绑定不受此影响（重启生效制）
pub fn set_hotkey_recording(app: &mut ChromaApp, on: bool) {
    if app.hotkey_recording == on {
        return;
    }
    app.hotkey_recording = on;
    app.hotkey_error = None;
    if on {
        if let (Some(manager), Some(hk)) = (&app.hotkey_manager, app.hotkey)
            && manager.unregister(hk).is_ok()
        {
            app.hotkey_suspended = Some(hk);
        }
    } else if let Some(hk) = app.hotkey_suspended.take() {
        // 恢复失败不致命：app.hotkey 仍指向该键，下次改键流程会重新注册
        let _ = app.hotkey_manager.as_ref().map(|m| m.register(hk));
    }
}

/// 录制态键盘捕获：ESC 取消；修饰键+主键齐备才受理（裸主键会吞全局按键）
fn capture_hotkey_recording(app: &mut ChromaApp, ctx: &egui::Context) {
    // 事件流里的修饰键按下（Ctrl/Alt/Shift 本身也是主键位，不能当无效组合报错）
    let is_modifier_key = |k: Key| {
        matches!(
            k,
            Key::ControlLeft | Key::ControlRight | Key::AltLeft | Key::AltRight
                | Key::ShiftLeft | Key::ShiftRight | Key::SuperLeft | Key::SuperRight
        )
    };
    let captured = ctx.input(|i| {
        if i.key_pressed(Key::Escape) {
            return Some(None);
        }
        // egui-winit 默认把 Ctrl+C/X/V（macOS Cmd）转成 Copy/Cut/Paste 事件并吞掉 Key 事件，
        // 这里反向还原成组合键；Ctrl+Alt+C 等带额外修饰键的组合不受影响，走正常 Key 分支
        let clipboard_combo = i.events.iter().find_map(|ev| match ev {
            egui::Event::Copy => Some((Modifiers::CONTROL, Code::KeyC)),
            egui::Event::Cut => Some((Modifiers::CONTROL, Code::KeyX)),
            egui::Event::Paste(_) | egui::Event::PasteImage(_) => Some((Modifiers::CONTROL, Code::KeyV)),
            _ => None,
        });
        if let Some((mods, code)) = clipboard_combo {
            // macOS 剪贴板快捷键是 Cmd+C/X/V（其它平台 Ctrl）
            let mods = if cfg!(target_os = "macos") { Modifiers::META } else { mods };
            return Some(Some(Ok((mods, code))));
        }
        // 遍历全部按下事件取最后一个有效结果：不能遇首个无效键就提前报错，
        // 否则同帧后续的主键（如 X11 同帧送达的 Ctrl+C）会被误报掩盖
        let mut result = None;
        for ev in &i.events {
            if let egui::Event::Key { key, pressed: true, modifiers, physical_key, .. } = ev {
                if matches!(key, Key::Escape) {
                    return Some(None);
                }
                // Super/Win/Meta：系统保留（Win+R 等由 OS 处理，RegisterHotKey 也注册不了），
                // 不参与录制且不报错，避免用户按系统组合时误报“无效组合”
                if matches!(
                    key,
                    Key::SuperLeft | Key::SuperRight
                ) || matches!(
                    physical_key,
                    Some(Key::SuperLeft | Key::SuperRight)
                ) {
                    continue;
                }
                if is_modifier_key(*key) {
                    continue;
                }
                let mut mods = Modifiers::empty();
                if modifiers.ctrl || modifiers.command {
                    mods |= Modifiers::CONTROL;
                }
                if modifiers.alt {
                    mods |= Modifiers::ALT;
                }
                if modifiers.shift {
                    mods |= Modifiers::SHIFT;
                }
                #[cfg(target_os = "macos")]
                if modifiers.mac_cmd {
                    mods |= Modifiers::META;
                }
                if mods.is_empty() {
                    // 无修饰键：提示无效但继续录制
                    result = Some(Err(()));
                    continue;
                }
                if let Some(code) = egui_key_to_code(*key) {
                    result = Some(Ok((mods, code)));
                } else {
                    // 有修饰键但主键不在支持列表（如多媒体键）
                    result = Some(Err(()));
                }
            }
        }
        result.map(Some)
    });

    match captured {
        Some(None) => {
            set_hotkey_recording(app, false);
        }
        Some(Some(Err(()))) => {
            app.hotkey_error = Some(HotkeyError::Invalid);
            ctx.request_repaint();
        }
        Some(Some(Ok((mods, code)))) => {
            let new_cfg = HotkeyConfig::from_hotkey(global_hotkey::hotkey::HotKey::new(Some(mods), code));
            set_hotkey_recording(app, false);
            apply_hotkey_change(app, new_cfg);
        }
        None => {
            ctx.request_repaint();
        }
    }
}

/// 应用新热键：Windows/X11 即时重注册（失败回滚旧键）；Wayland 持久化下次启动生效
fn apply_hotkey_change(app: &mut ChromaApp, new_cfg: HotkeyConfig) {
    if new_cfg == app.hotkey_config {
        app.hotkey_error = None;
        return;
    }

    #[cfg(target_os = "linux")]
    if crate::screen::wayland_session::is_wayland() {
        if new_cfg.portal_trigger().is_none() {
            app.hotkey_error = Some(HotkeyError::Invalid);
            return;
        }
        // portal 快捷键会话为启动时一次性绑定：持久化，重启后由新 trigger 绑定
        app.hotkey_config = new_cfg;
        app.hotkey_error = None;
        app.save_config();
        app.sync_tray_menu_texts();
        app.toast_msg = Some((get_text(app.lang).settings_hotkey_restart_hint.to_string(), std::time::Instant::now()));
        return;
    }

    let Some(new_hk) = new_cfg.to_hotkey() else {
        app.hotkey_error = Some(HotkeyError::Invalid);
        return;
    };
    if let Some(manager) = &app.hotkey_manager {
        if let Some(old_hk) = app.hotkey {
            let _ = manager.unregister(old_hk);
        }
        match manager.register(new_hk) {
            Ok(_) => {
                app.hotkey = Some(new_hk);
                app.hotkey_config = new_cfg;
                app.hotkey_status = HotkeyStatus::Ok;
                app.hotkey_error = None;
                app.save_config();
                app.sync_tray_menu_texts();
            }
            Err(err) => {
                eprintln!("Hotkey re-register failed: {err:?}");
                // 回滚：尽力恢复旧热键
                if let Some(old_hk) = app.hotkey {
                    let _ = manager.register(old_hk);
                }
                app.hotkey_error = Some(HotkeyError::Conflict);
            }
        }
    } else {
        // 热键管理器不可用（系统不支持）：仅保存偏好
        app.hotkey_config = new_cfg;
        app.hotkey_status = HotkeyStatus::Unavailable;
        app.save_config();
        app.sync_tray_menu_texts();
    }
}

/// egui Key → global_hotkey Code（仅收录可作全局热键主键的常见键；修饰键返回 None）
fn egui_key_to_code(key: Key) -> Option<Code> {
    Some(match key {
        Key::A => Code::KeyA, Key::B => Code::KeyB, Key::C => Code::KeyC,
        Key::D => Code::KeyD, Key::E => Code::KeyE, Key::F => Code::KeyF,
        Key::G => Code::KeyG, Key::H => Code::KeyH, Key::I => Code::KeyI,
        Key::J => Code::KeyJ, Key::K => Code::KeyK, Key::L => Code::KeyL,
        Key::M => Code::KeyM, Key::N => Code::KeyN, Key::O => Code::KeyO,
        Key::P => Code::KeyP, Key::Q => Code::KeyQ, Key::R => Code::KeyR,
        Key::S => Code::KeyS, Key::T => Code::KeyT, Key::U => Code::KeyU,
        Key::V => Code::KeyV, Key::W => Code::KeyW, Key::X => Code::KeyX,
        Key::Y => Code::KeyY, Key::Z => Code::KeyZ,
        Key::Num0 => Code::Digit0, Key::Num1 => Code::Digit1, Key::Num2 => Code::Digit2,
        Key::Num3 => Code::Digit3, Key::Num4 => Code::Digit4, Key::Num5 => Code::Digit5,
        Key::Num6 => Code::Digit6, Key::Num7 => Code::Digit7, Key::Num8 => Code::Digit8,
        Key::Num9 => Code::Digit9,
        Key::F1 => Code::F1, Key::F2 => Code::F2, Key::F3 => Code::F3,
        Key::F4 => Code::F4, Key::F5 => Code::F5, Key::F6 => Code::F6,
        Key::F7 => Code::F7, Key::F8 => Code::F8, Key::F9 => Code::F9,
        Key::F10 => Code::F10, Key::F11 => Code::F11, Key::F12 => Code::F12,
        Key::Space => Code::Space, Key::Enter => Code::Enter, Key::Tab => Code::Tab,
        Key::Backspace => Code::Backspace, Key::Delete => Code::Delete,
        Key::Insert => Code::Insert, Key::Home => Code::Home, Key::End => Code::End,
        Key::PageUp => Code::PageUp, Key::PageDown => Code::PageDown,
        Key::ArrowUp => Code::ArrowUp, Key::ArrowDown => Code::ArrowDown,
        Key::ArrowLeft => Code::ArrowLeft, Key::ArrowRight => Code::ArrowRight,
        Key::Minus => Code::Minus, Key::Equals => Code::Equal,
        Key::OpenBracket => Code::BracketLeft, Key::CloseBracket => Code::BracketRight,
        Key::Backslash => Code::Backslash, Key::Semicolon => Code::Semicolon,
        Key::Quote => Code::Quote, Key::Comma => Code::Comma,
        Key::Period => Code::Period, Key::Slash => Code::Slash,
        Key::Backtick => Code::Backquote,
        _ => return None,
    })
}

/// 行内右对齐下拉框：标签左对齐、控件统一贴面板右缘（中英文标签宽度不同，
/// 左随标签会使右侧参差不齐）。row_w 为外层视口宽（ScrollArea::both 内
/// available_width 不可靠）；控件右缘再留 8px 裕度不贴边。
/// 宽度按全部选项实测：最长文案（Button 字体，与 ComboBox 按钮一致）
/// + 箭头图标 + 内边距裕度，中英文随文案自动各自计算，切换选项不跳宽
fn right_aligned_combo(
    ui: &mut egui::Ui,
    row_w: f32,
    id: &str,
    options: &[&str],
    selected: impl Into<egui::WidgetText>,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let font = egui::FontId::new(
        ui.style().text_styles[&egui::TextStyle::Button].size,
        ui.style().text_styles[&egui::TextStyle::Button].family.clone(),
    );
    let text_w = options
        .iter()
        .map(|s| {
            ui.fonts_mut(|f| f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE))
                .size()
                .x
        })
        .fold(0.0_f32, f32::max);
    // 箭头图标 + 图标与文字间距 + 按钮左右内边距 + 少量呼吸裕度
    let width = text_w + ui.spacing().icon_width + 24.0;
    let used = ui.cursor().left() - ui.max_rect().left();
    let gap = (row_w - used - width - 8.0).max(0.0);
    ui.add_space(gap);
    egui::ComboBox::from_id_salt(id)
        .selected_text(selected)
        .width(width)
        .show_ui(ui, contents);
}

fn render_pick_section(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors, row_w: f32) {
    section_title(ui, theme, get_text(app.lang).settings_pick_section);

    if ui
        .checkbox(&mut app.auto_copy, RichText::new(get_text(app.lang).settings_auto_copy).size(12.0).color(theme.text_primary))
        .changed()
    {
        app.save_config();
    }

    // 复制格式与自动复制强相关，紧跟其后
    ui.horizontal(|ui| {
        ui.label(RichText::new(get_text(app.lang).settings_copy_format).size(12.0).color(theme.text_primary));
        let fmt_labels: Vec<&str> = CopyFormat::ALL.iter().map(|f| f.label()).collect();
        right_aligned_combo(ui, row_w, "copy_format", &fmt_labels, app.copy_format.label(), |ui| {
            for fmt in CopyFormat::ALL {
                if ui
                    .selectable_value(&mut app.copy_format, fmt, fmt.label())
                    .changed()
                {
                    app.save_config();
                }
            }
        });
    });

    // WCAG 评级行开关：切换即时扩/缩面板高度（左侧色卡下方单行随开关显隐）
    if ui
        .checkbox(&mut app.show_wcag, RichText::new(get_text(app.lang).settings_show_wcag).size(12.0).color(theme.text_primary))
        .changed()
    {
        app.save_config();
        ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
    }

    // X11 无 /dev/input 读权限：ESC 硬件事件监听未启动，短按可能漏检，
    // 提示加入 input 组（风格同热键警示条；hover 可复制命令；Wayland 不适用）
    #[cfg(target_os = "linux")]
    if !crate::screen::wayland_session::is_wayland() && crate::screen::mouse_grab::esc_listener_denied() {
        ui.label(
            RichText::new(get_text(app.lang).settings_input_group_hint)
                .size(11.0)
                .color(Color32::from_rgb(230, 120, 40)),
        );
    }
}

fn render_general_section(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors, row_w: f32) {
    section_title(ui, theme, get_text(app.lang).settings_general_section);

    // 标签/控件两列：控件列统一右对齐（Grid 列宽随最长标签自适应，
    // 右对齐需用 horizontal 行自行补足剩余宽度）
    // 语言（文案现取：同帧内切换后下方各行标签立即跟随新语言）
    ui.horizontal(|ui| {
        ui.label(RichText::new(get_text(app.lang).settings_language).size(12.0).color(theme.text_primary));
        right_aligned_combo(
            ui,
            row_w,
            "settings_lang",
            &["中文", "English"],
            match app.lang { Language::Zh => "中文", Language::En => "English" },
            |ui| {
                let mut new_lang = app.lang;
                let mut changed = false;
                changed |= ui.selectable_value(&mut new_lang, Language::Zh, "中文").changed();
                changed |= ui.selectable_value(&mut new_lang, Language::En, "English").changed();
                if changed {
                    app.set_language(new_lang);
                }
            },
        );
    });
    ui.add_space(6.0);

    // 主题
    ui.horizontal(|ui| {
        ui.label(RichText::new(get_text(app.lang).settings_theme).size(12.0).color(theme.text_primary));
        let t = get_text(app.lang);
        right_aligned_combo(
            ui,
            row_w,
            "settings_theme",
            &[t.theme_light, t.theme_dark],
            match app.theme_preference {
                ThemePreference::Light => get_text(app.lang).theme_light,
                ThemePreference::Dark => get_text(app.lang).theme_dark,
            },
            |ui| {
                let t = get_text(app.lang);
                let mut changed = false;
                changed |= ui.selectable_value(&mut app.theme_preference, ThemePreference::Light, t.theme_light).changed();
                changed |= ui.selectable_value(&mut app.theme_preference, ThemePreference::Dark, t.theme_dark).changed();
                if changed {
                    app.save_config();
                }
            },
        );
    });
    ui.add_space(6.0);

    // 关闭按钮行为（与右键重选语义一致：直接写 close_action）
    ui.horizontal(|ui| {
        ui.label(RichText::new(get_text(app.lang).settings_close_action).size(12.0).color(theme.text_primary));
        let close_label = match app.close_action {
            None => get_text(app.lang).settings_close_ask,
            Some(CloseAction::MinimizeToTray) => get_text(app.lang).close_option_tray,
            Some(CloseAction::Quit) => get_text(app.lang).close_option_quit,
        };
        let t = get_text(app.lang);
        right_aligned_combo(
            ui,
            row_w,
            "settings_close",
            &[t.settings_close_ask, t.close_option_tray, t.close_option_quit],
            close_label,
            |ui| {
                let t = get_text(app.lang);
                let mut new_val = app.close_action;
                let mut changed = false;
                changed |= ui.selectable_value(&mut new_val, None, t.settings_close_ask).changed();
                changed |= ui.selectable_value(&mut new_val, Some(CloseAction::MinimizeToTray), t.close_option_tray).changed();
                changed |= ui.selectable_value(&mut new_val, Some(CloseAction::Quit), t.close_option_quit).changed();
                if changed {
                    app.close_action = new_val;
                    app.save_config();
                }
            },
        );
    });
    ui.add_space(6.0);

    // 开机自启：状态现查系统（注册表/LaunchAgent/.desktop 即真相，不进 config）；
    // 勾选框也右对齐：用实测尺寸占位（与下拉框右缘同线，含 8px 裕度）
    ui.horizontal(|ui| {
        ui.label(RichText::new(get_text(app.lang).settings_autostart).size(12.0).color(theme.text_primary));
        let mut autostart_on = crate::autostart::is_enabled();
        let box_w = ui.spacing().icon_width;
        let used = ui.cursor().left() - ui.max_rect().left();
        let gap = (row_w - used - box_w - 8.0).max(0.0);
        ui.add_space(gap);
        if ui.checkbox(&mut autostart_on, "").changed()
            && crate::autostart::set_enabled(autostart_on).is_err()
        {
            app.toast_msg = Some((get_text(app.lang).autostart_failed.to_string(), std::time::Instant::now()));
        }
    });

    ui.add_space(6.0);
    if ui
        .add(
            egui::Button::new(RichText::new(get_text(app.lang).settings_reset).size(12.0).color(Color32::from_rgb(220, 80, 60)))
                .corner_radius(CornerRadius::same(6)),
        )
        .clicked()
    {
        app.show_reset_confirm = true;
    }
}

/// 恢复默认二次确认模态层（与关闭确认弹窗同构：遮罩 + 居中卡片 + ESC 取消）
pub fn render_reset_confirm(app: &mut ChromaApp, ui: &mut egui::Ui, ctx: &egui::Context, full_rect: egui::Rect) {
    let t = get_text(app.lang);
    let is_dark = app.is_dark_mode();

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        app.show_reset_confirm = false;
        return;
    }

    let backdrop_color = if is_dark {
        Color32::from_black_alpha(155)
    } else {
        Color32::from_black_alpha(85)
    };
    let backdrop_layer = egui::LayerId::new(egui::Order::Middle, egui::Id::NULL.with("reset_backdrop"));
    ctx.layer_painter(backdrop_layer).rect_filled(full_rect, CornerRadius::same(8), backdrop_color);
    // 吞掉背景点击，防止穿透到底层组件
    let _ = ui.interact(full_rect, egui::Id::NULL.with("reset_barrier"), egui::Sense::click());

    let mut dismiss = false;
    let mut do_reset = false;
    egui::Window::new("##reset_confirm_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .fixed_size([340.0, 150.0])
        .frame(
            egui::Frame::NONE
                .corner_radius(CornerRadius::same(12))
                .fill(if is_dark { Color32::from_rgb(32, 33, 36) } else { Color32::WHITE })
                .stroke(egui::Stroke::new(1.0, if is_dark { Color32::from_white_alpha(35) } else { Color32::from_black_alpha(30) }))
                .inner_margin(egui::Margin::symmetric(20, 16)),
        )
        .show(ctx, |ui| {
            ui.label(
                RichText::new(t.settings_reset_confirm_title)
                    .strong()
                    .size(14.0)
                    .color(if is_dark { Color32::WHITE } else { Color32::from_rgb(20, 20, 20) }),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(t.settings_reset_confirm_hint)
                    .size(11.5)
                    .color(if is_dark { Color32::from_gray(190) } else { Color32::from_gray(80) }),
            );
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let confirm_btn = egui::Button::new(RichText::new(t.ok_btn).size(12.5).color(Color32::WHITE).strong())
                    .fill(Color32::from_rgb(214, 70, 50))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(Vec2::new(68.0, 28.0));
                if ui.add(confirm_btn).clicked() {
                    do_reset = true;
                    dismiss = true;
                }
                ui.add_space(8.0);
                let cancel_btn = egui::Button::new(RichText::new(t.cancel_btn).size(12.5).color(if is_dark { Color32::from_gray(230) } else { Color32::from_rgb(40, 40, 40) }))
                    .fill(if is_dark { Color32::from_white_alpha(15) } else { Color32::from_black_alpha(6) })
                    .corner_radius(CornerRadius::same(6))
                    .min_size(Vec2::new(60.0, 28.0));
                if ui.add(cancel_btn).clicked() {
                    dismiss = true;
                }
            });
        });

    if do_reset {
        reset_to_defaults(app);
    }
    if dismiss {
        app.show_reset_confirm = false;
    }
}

/// 恢复默认（含热键重注册）；历史色板保留
pub fn reset_to_defaults(app: &mut ChromaApp) {
    app.theme_preference = ThemePreference::Light;
    app.lang = Language::Zh;
    app.close_action = None;
    app.auto_copy = false;
    app.copy_format = CopyFormat::default();
    app.loupe_radius = 3;
    app.show_wcag = false;
    app.wcag_bg = crate::color::ColorModel::new(0, 0, 0);
    app.wcag_bg_pick_active = false;
    app.hotkey_error = None;
    set_hotkey_recording(app, false);
    apply_hotkey_change(app, HotkeyConfig::default());
    app.sync_tray_menu_texts();
    app.save_config();
}

fn render_about_section(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors) {
    let t = get_text(app.lang);
    // 低频内容默认折叠：日常操作区一屏放下，免滚动
    egui::CollapsingHeader::new(RichText::new(t.settings_about_section).strong().size(12.0).color(theme.text_secondary))
        .id_salt("settings_about")
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(icon_rect.center(), 7.0, app.current_color.to_color32());
                ui.add_space(4.0);
                ui.label(RichText::new(t.app_name).strong().size(12.5).color(theme.text_primary));
                ui.label(
                    RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                        .size(11.5)
                        .color(theme.text_secondary),
                );
                // 发现新版本：橙字提示 + 链接跳转 Release 页（不自动更新）
                if let Some(info) = &app.update_info {
                    ui.label(
                        RichText::new(format!("{} {}", t.update_available, info.version))
                            .size(11.0)
                            .color(Color32::from_rgb(230, 120, 40)),
                    );
                    ui.hyperlink_to("↗", info.url.as_str());
                }
            });
            ui.label(RichText::new(t.settings_about_desc).size(11.5).color(theme.text_secondary));
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}: diacinth", t.settings_about_author)).size(11.5).color(theme.text_secondary));
                ui.hyperlink_to("GitHub", "https://github.com/diacinth/chromacraft");
            });
            ui.label(RichText::new(t.settings_about_license).size(11.0).weak());
        });
}