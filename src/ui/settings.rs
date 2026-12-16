//! Settings panel (right expansion area of the detail page, mutually
//! exclusive with the palette panel): global hotkey (recordable) / picking
//! (auto-copy + format) / general (language, theme, close action, autostart)
//! / reset to defaults / about

use crate::app::{ChromaApp, CloseAction, CopyFormat, HotkeyConfig, HotkeyError, HotkeyStatus};
use crate::i18n::{get_text, Language};
use crate::theme::{ThemeColors, ThemePreference};
use eframe::egui::{self, Color32, CornerRadius, Key, RichText, Vec2, ViewportCommand};
use global_hotkey::hotkey::{Code, Modifiers};

pub fn render_settings_panel(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors) {
    let ctx = ui.ctx().clone();
    // The update-check result is taken by the event pump (app.update_info);
    // the About section only displays it
    
    // Keep a 14px right margin so dropdowns/long labels never touch the window
    // edge. Before a resize command takes effect, available_width may still
    // report the old (smaller) window width; clamp to non-negative because
    // egui panics on a negative desired size.
    let panel_w = (ui.available_width() - 14.0).max(0.0);
    ui.allocate_ui(Vec2::new(panel_w, app.detail_panel_height()), |ui| {
        // Title bar (fixed height: horizontal_centered would consume all
        // remaining height, so cap it first)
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

        // Horizontal scrolling as a safety net for over-wide content (longer
        // labels / higher DPI). Note: inside ScrollArea::both, available_width
        // is the growable content width, not the viewport width; right-aligned
        // rows must use the outer viewport width (panel_w) explicitly or
        // widgets get pushed past the right edge.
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
            // Recording state: highlighted prompt box, captures the next
            // modifier+key combo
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

    // Status/error hint: recording errors first, then registration status
    // (texts fetched in the current language at render time)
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

/// Single entry point for the recording toggle: entering recording
/// temporarily unregisters the current global hotkey — otherwise pressing
/// that very combo is swallowed by the system (Windows WM_HOTKEY / X11 grab)
/// and recording never sees the event; leaving restores the registration.
/// Wayland portal bindings are unaffected (they apply on restart).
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
        // Restore failure is non-fatal: app.hotkey still points at the key
        // and the next change flow re-registers it
        let _ = app.hotkey_manager.as_ref().map(|m| m.register(hk));
    }
}

/// Keyboard capture while recording: ESC cancels; only modifier+key combos
/// are accepted (a bare key would swallow global input)
fn capture_hotkey_recording(app: &mut ChromaApp, ctx: &egui::Context) {
    // Modifier keys arrive as key presses too; they are not invalid combos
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
        // egui-winit converts Ctrl+C/X/V (Cmd on macOS) into Copy/Cut/Paste
        // events and swallows the Key events; reconstruct the combos here.
        // Combos with extra modifiers (e.g. Ctrl+Alt+C) arrive as normal Keys.
        let clipboard_combo = i.events.iter().find_map(|ev| match ev {
            egui::Event::Copy => Some((Modifiers::CONTROL, Code::KeyC)),
            egui::Event::Cut => Some((Modifiers::CONTROL, Code::KeyX)),
            egui::Event::Paste(_) | egui::Event::PasteImage(_) => Some((Modifiers::CONTROL, Code::KeyV)),
            _ => None,
        });
        if let Some((mods, code)) = clipboard_combo {
            // Clipboard shortcuts use Cmd+C/X/V on macOS, Ctrl elsewhere
            let mods = if cfg!(target_os = "macos") { Modifiers::META } else { mods };
            return Some(Some(Ok((mods, code))));
        }
        // Scan all press events and keep the last valid result: do not bail
        // on the first invalid key, or a main key later in the same frame
        // (e.g. Ctrl+C delivered together on X11) would be masked by an error
        let mut result = None;
        for ev in &i.events {
            if let egui::Event::Key { key, pressed: true, modifiers, physical_key, .. } = ev {
                if matches!(key, Key::Escape) {
                    return Some(None);
                }
                // Super/Win/Meta is OS-reserved (Win+R etc., not registrable
                // via RegisterHotKey): skip silently instead of reporting an
                // invalid combo when the user presses a system shortcut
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
                    // No modifiers: flag as invalid but keep recording
                    result = Some(Err(()));
                    continue;
                }
                if let Some(code) = egui_key_to_code(*key) {
                    result = Some(Ok((mods, code)));
                } else {
                    // Modifiers present but the main key is unsupported (e.g. media keys)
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

/// Apply a new hotkey: Windows/X11 re-register immediately (roll back on
/// failure); Wayland persists it for the next launch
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
        // Portal shortcuts bind once at startup: persist; the new trigger
        // binds after a restart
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
                // Roll back: best-effort restore of the old hotkey
                if let Some(old_hk) = app.hotkey {
                    let _ = manager.register(old_hk);
                }
                app.hotkey_error = Some(HotkeyError::Conflict);
            }
        }
    } else {
        // No hotkey manager (unsupported system): only save the preference
        app.hotkey_config = new_cfg;
        app.hotkey_status = HotkeyStatus::Unavailable;
        app.save_config();
        app.sync_tray_menu_texts();
    }
}

/// egui Key -> global_hotkey Code (common keys usable as global-hotkey main
/// keys; modifiers return None)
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

/// Right-aligned combo in a label row: labels stay left, controls align to
/// the panel's right edge (label widths differ between languages, so
/// following the label would leave a ragged right edge). row_w is the outer
/// viewport width (available_width is unreliable inside ScrollArea::both);
/// an 8px margin keeps controls off the edge.
/// Width is measured from all options: longest label (Button font, matching
/// the ComboBox button) + arrow icon + padding slack, computed per language,
/// so switching the selected option never changes the width.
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
    // Arrow icon + icon-text spacing + button padding + small breathing room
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

    // Copy format is tied to auto-copy, so it follows right after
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

    // WCAG rating row toggle: grows/shrinks the panel height immediately
    // (the row below the color cards shows/hides with it)
    if ui
        .checkbox(&mut app.show_wcag, RichText::new(get_text(app.lang).settings_show_wcag).size(12.0).color(theme.text_primary))
        .changed()
    {
        app.save_config();
        ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
    }

    // X11 without /dev/input read permission: the ESC hardware listener is
    // not running and short presses may be missed; hint to join the input
    // group (same warning style as the hotkey hint; not applicable on Wayland)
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

    // Label/control rows: controls right-aligned via horizontal rows with
    // explicit gap filling (a Grid would size columns to the longest label)
    // Language (texts fetched live: rows below follow a switch in the same frame)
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

    // Theme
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

    // Close-button action (same semantics as the right-click re-choose:
    // writes close_action directly)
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

    // Autostart: state queried live from the system (registry / LaunchAgent /
    // .desktop is the source of truth, not stored in config); the checkbox is
    // right-aligned too, using its measured width (same right edge as the
    // combos, with the 8px margin)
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

/// Reset-to-defaults confirmation modal (same pattern as the close dialog:
/// backdrop + centered card + ESC cancels)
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
    // Swallow backdrop clicks so they never reach underlying widgets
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

/// Reset to defaults (re-registers the hotkey); history palette is kept
pub fn reset_to_defaults(app: &mut ChromaApp) {
    app.theme_preference = ThemePreference::Light;
    app.lang = Language::En;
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
    // Rarely used content collapsed by default so everyday controls fit one screen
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
                // New version found: orange hint + link to the Release page (no auto-update)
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