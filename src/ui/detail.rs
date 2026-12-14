use crate::app::{ChromaApp, CloseAction, CopyFormat};
use crate::color::ColorModel;
use crate::i18n::{get_text, Language};
use crate::theme::{ThemeColors, ThemePreference};
use crate::ui::palette::render_palette_panel;
use arboard::Clipboard;
use eframe::egui::{self, Color32, CornerRadius, Key, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2, ViewportCommand};
use std::time::{Duration, Instant};

pub fn render_detail_view(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors) {
    let ctx = ui.ctx().clone();
    let win_size = app.detail_window_size();
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(win_size));

    let full_rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full_rect, CornerRadius::same(8), theme.bg_color);
    ui.painter().rect_stroke(full_rect, CornerRadius::same(8), Stroke::new(1.0, theme.border_color), StrokeKind::Outside);

    // 模态锁：弹窗开启时，底层全部组件进入 disabled 状态，彻底禁止 hover 与输入
    let is_modal_open = app.show_close_dialog || app.show_reset_confirm;
    let mut toast_anchor = Pos2::ZERO;
    ui.add_enabled_ui(!is_modal_open, |ui| {
        ui.horizontal_top(|ui| {
            // 左侧主面板
            ui.allocate_ui(Vec2::new(430.0, app.detail_panel_height()), |ui| {
                ui.vertical(|ui| {
                    render_main_title_bar(app, ui, theme, &ctx);
                    ui.add_space(2.0);
                    render_toolbar(app, ui, theme, &ctx);
                    ui.add_space(6.0);
                    render_history_dots(app, ui);
                    ui.add_space(6.0);
                    render_color_cards_and_strip(app, ui, theme);
                    // toast 锚点：色卡区底部（WCAG 行上方间隙带），不占布局高度
                    toast_anchor = ui.cursor().min;
                    render_permission_banner(app, ui);
                });
            });

            // toast 浮层：叠绘在锚点下方留白带，避免与 WCAG 行/窗口底边重叠
            render_toast_overlay(app, ui, &ctx, toast_anchor);

            // 右侧展开面板（调色板与设置互斥，共用展开区）
            if app.show_palette_window {
                let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(1.0, app.detail_panel_height()), Sense::hover());
                ui.painter().rect_filled(sep_rect, CornerRadius::ZERO, theme.border_color);
                ui.add_space(8.0);

                ui.vertical(|p_ui| {
                    render_palette_panel(app, p_ui, theme);
                });
            } else if app.show_settings_window {
                let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(1.0, app.detail_panel_height()), Sense::hover());
                ui.painter().rect_filled(sep_rect, CornerRadius::ZERO, theme.border_color);
                ui.add_space(8.0);

                ui.vertical(|s_ui| {
                    crate::ui::settings::render_settings_panel(app, s_ui, theme);
                });
            }
        });
    });

    // 模态确认层 (全屏物理遮罩 + 焦点保持，无死锁设计)
    if app.show_close_dialog {
        render_close_dialog(app, ui, &ctx, full_rect);
    } else if app.show_reset_confirm {
        crate::ui::settings::render_reset_confirm(app, ui, &ctx, full_rect);
    }
}

fn render_main_title_bar(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors, ctx: &egui::Context) {
    let t = get_text(app.lang);
    let (title_rect, title_resp) = ui.allocate_exact_size(Vec2::new(430.0, 32.0), Sense::click_and_drag());
    if title_resp.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let mut title_ui = ui.new_child(egui::UiBuilder::new().max_rect(title_rect));
    title_ui.horizontal_centered(|ui| {
        ui.add_space(10.0);
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
        ui.painter().circle_filled(icon_rect.center(), 7.0, app.current_color.to_color32());

        let dot_stroke = if app.is_dark_mode() {
            Color32::from_rgba_unmultiplied(255, 255, 255, 70)
        } else {
            Color32::from_black_alpha(25)
        };
        ui.painter().circle_stroke(icon_rect.center(), 7.0, Stroke::new(1.0, dot_stroke));

        ui.add_space(6.0);
        ui.label(RichText::new(t.app_name).strong().size(12.5).color(theme.text_primary));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // 关闭按钮
            let (close_rect, close_resp) = ui.allocate_exact_size(Vec2::new(38.0, 28.0), Sense::click());
            let close_bg = if close_resp.hovered() { theme.close_btn_hover } else { Color32::TRANSPARENT };
            let close_fg = if close_resp.hovered() { Color32::WHITE } else { theme.text_secondary };
            ui.painter().rect_filled(close_rect, CornerRadius { nw: 0, ne: 8, sw: 0, se: 0 }, close_bg);

            // 已记住关闭行为时，右键可临时重新选择
            if close_resp.hovered() && app.close_action.is_some() {
                let hint = match app.lang {
                    Language::Zh => "右键：重新选择关闭行为",
                    Language::En => "Right-click: re-choose close action",
                };
                close_resp.clone().on_hover_text(hint);
            }

            let c = close_rect.center();
            ui.painter().line_segment([Pos2::new(c.x - 4.5, c.y - 4.5), Pos2::new(c.x + 4.5, c.y + 4.5)], Stroke::new(1.2, close_fg));
            ui.painter().line_segment([Pos2::new(c.x - 4.5, c.y + 4.5), Pos2::new(c.x + 4.5, c.y - 4.5)], Stroke::new(1.2, close_fg));

            if close_resp.clicked_by(egui::PointerButton::Secondary) {
                // 右键关闭按钮：重新弹窗选择；勾选“记住”更新配置，
                // 不勾选则清除已记住行为（回到每次询问）
                app.close_choice_overridden = true;
                app.temp_close_choice = app.close_action.unwrap_or(CloseAction::MinimizeToTray);
                app.remember_close_choice = app.close_action.is_none();
                app.show_close_dialog = true;
            } else if close_resp.clicked() {
                handle_close_button_clicked(app, ctx);
            }

            // 最小化按钮
            let (min_rect, min_resp) = ui.allocate_exact_size(Vec2::new(38.0, 28.0), Sense::click());
            let min_bg = if min_resp.hovered() { theme.min_btn_hover } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(min_rect, CornerRadius::ZERO, min_bg);

            let m = min_rect.center();
            ui.painter().line_segment([Pos2::new(m.x - 5.0, m.y), Pos2::new(m.x + 5.0, m.y)], Stroke::new(1.2, theme.text_secondary));

            if min_resp.clicked() {
                app.hide_window(ctx);
            }
        });
    });
}

fn handle_close_button_clicked(app: &mut ChromaApp, ctx: &egui::Context) {
    if app.close_choice_overridden {
        // 右键触发的重选尚未完成：继续弹窗决策
        app.show_close_dialog = true;
        return;
    }
    match app.close_action {
        Some(CloseAction::Quit) => app.request_quit(ctx),
        Some(CloseAction::MinimizeToTray) => app.hide_window(ctx),
        None => {
            app.show_close_dialog = true;
        }
    }
}

fn render_close_dialog(app: &mut ChromaApp, ui: &mut egui::Ui, ctx: &egui::Context, full_rect: Rect) {
    let t = get_text(app.lang);
    let is_dark = app.is_dark_mode();
    let mut close_dialog = false;
    let mut confirm = false;

    // 键盘支持：ESC 取消
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        app.show_close_dialog = false;
        app.close_choice_overridden = false;
        return;
    }

    // 1. 在当前 ui 上分配全屏交互区域吞噬点击事件（绝不嵌套额外窗口，杜绝 Deadlock）
    let backdrop_color = if is_dark {
        Color32::from_black_alpha(155)
    } else {
        Color32::from_black_alpha(85)
    };

    // 使用 LayerId 在 Middle 层画遮罩并截断点击
    let backdrop_layer = egui::LayerId::new(egui::Order::Middle, egui::Id::NULL.with("backdrop"));
    let painter = ctx.layer_painter(backdrop_layer);
    painter.rect_filled(full_rect, CornerRadius::same(8), backdrop_color);

    // 检查背景点击以触发聚焦高光
    let bg_resp = ui.interact(full_rect, egui::Id::NULL.with("modal_barrier"), Sense::click());
    if bg_resp.clicked() {
        app.modal_flash_until = Some(Instant::now() + Duration::from_millis(250));
        ctx.request_repaint();
    }

    // 2. 判断是否处于高光状态
    let is_flashing = if let Some(until) = app.modal_flash_until {
        if Instant::now() < until {
            ctx.request_repaint();
            true
        } else {
            app.modal_flash_until = None;
            false
        }
    } else {
        false
    };

    let border_color = if is_flashing {
        Color32::from_rgb(0, 120, 240) // 点击背景时的聚焦高光蓝
    } else if is_dark {
        Color32::from_white_alpha(35)
    } else {
        Color32::from_black_alpha(30)
    };
    let border_width = if is_flashing { 1.8 } else { 1.0 };

    // 3. 唯一的模态内容窗口
    egui::Window::new("##close_confirm_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .fixed_size([352.0, 248.0])
        .frame(
            egui::Frame::NONE
                .corner_radius(CornerRadius::same(12))
                .fill(if is_dark { Color32::from_rgb(32, 33, 36) } else { Color32::WHITE })
                .stroke(Stroke::new(border_width, border_color))
                .inner_margin(egui::Margin::symmetric(20, 16)),
        )
        .show(ctx, |ui| {
            // 顶栏：应用主色圆点 + 标题 + 右上角微关闭
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 5.0, app.current_color.to_color32());
                ui.add_space(4.0);
                ui.label(RichText::new(t.close_dialog_title).strong().size(14.0).color(if is_dark { Color32::WHITE } else { Color32::from_rgb(20, 20, 20) }));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (x_rect, x_resp) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
                    let x_color = if x_resp.hovered() { Color32::from_rgb(235, 75, 75) } else { Color32::from_gray(135) };
                    let c = Pos2::new(x_rect.center().x, x_rect.center().y + 0.5);
                    ui.painter().line_segment([Pos2::new(c.x - 3.5, c.y - 3.5), Pos2::new(c.x + 3.5, c.y + 3.5)], Stroke::new(1.3, x_color));
                    ui.painter().line_segment([Pos2::new(c.x - 3.5, c.y + 3.5), Pos2::new(c.x + 3.5, c.y - 3.5)], Stroke::new(1.3, x_color));
                    if x_resp.clicked() {
                        close_dialog = true;
                    }
                });
            });

            ui.add_space(12.0);

            // 卡片 1：最小化到托盘
            let tray_sub = match app.lang {
                Language::Zh => "常驻后台托盘，按快捷键随时唤起",
                Language::En => "Keep running in tray, wake up via hotkey",
            };
            render_rich_choice_card(
                ui,
                0,
                t.close_option_tray,
                tray_sub,
                app.temp_close_choice == CloseAction::MinimizeToTray,
                is_dark,
                || app.temp_close_choice = CloseAction::MinimizeToTray,
            );

            ui.add_space(8.0);

            // 卡片 2：彻底退出
            let quit_sub = match app.lang {
                Language::Zh => "关闭后台监听并释放全部系统内存",
                Language::En => "Exit process completely and free memory",
            };
            render_rich_choice_card(
                ui,
                1,
                t.close_option_quit,
                quit_sub,
                app.temp_close_choice == CloseAction::Quit,
                is_dark,
                || app.temp_close_choice = CloseAction::Quit,
            );

            ui.add_space(14.0);

            // 贯通对齐的轻量分割线
            let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(312.0, 1.0), Sense::hover());
            ui.painter().rect_filled(sep_rect, CornerRadius::ZERO, if is_dark { Color32::from_white_alpha(15) } else { Color32::from_black_alpha(14) });

            ui.add_space(10.0);

            // 底部操作区
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut app.remember_close_choice,
                    RichText::new(t.close_remember).size(12.0).color(if is_dark { Color32::from_gray(190) } else { Color32::from_gray(80) }),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let confirm_btn = egui::Button::new(RichText::new(t.ok_btn).size(12.5).color(Color32::WHITE).strong())
                        .fill(Color32::from_rgb(0, 114, 214))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(68.0, 28.0));
                    if ui.add(confirm_btn).clicked() {
                        confirm = true;
                        close_dialog = true;
                    }

                    ui.add_space(8.0);

                    let cancel_stroke = if is_dark {
                        Stroke::new(1.0, Color32::from_white_alpha(35))
                    } else {
                        Stroke::new(1.0, Color32::from_black_alpha(35))
                    };
                    let cancel_text_color = if is_dark { Color32::from_gray(230) } else { Color32::from_rgb(40, 40, 40) };
                    let cancel_btn = egui::Button::new(RichText::new(t.cancel_btn).size(12.5).color(cancel_text_color))
                        .fill(if is_dark { Color32::from_white_alpha(15) } else { Color32::from_black_alpha(6) })
                        .stroke(cancel_stroke)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(60.0, 28.0));

                    if ui.add(cancel_btn).clicked() {
                        close_dialog = true;
                    }
                });
            });
        });

    if confirm {
        // 勾选“记住”：写入所选行为；不勾选：清除已记住行为（下次关闭重新询问）
        app.close_action = if app.remember_close_choice {
            Some(app.temp_close_choice)
        } else {
            None
        };
        app.save_config();
        app.close_choice_overridden = false;
        match app.temp_close_choice {
            CloseAction::Quit => app.request_quit(ctx),
            CloseAction::MinimizeToTray => app.hide_window(ctx),
        }
    }

    if close_dialog {
        app.show_close_dialog = false;
        app.close_choice_overridden = false;
    }
}

fn render_rich_choice_card<F: FnOnce()>(
    ui: &mut egui::Ui,
    icon_type: u8,
    title: &str,
    subtitle: &str,
    selected: bool,
    is_dark: bool,
    on_select: F,
) {
    let (card_rect, resp) = ui.allocate_exact_size(Vec2::new(312.0, 52.0), Sense::click());
    let hovered = resp.hovered();

    let bg_color = if selected {
        if is_dark { Color32::from_rgb(26, 44, 68) } else { Color32::from_rgb(238, 246, 255) }
    } else if hovered {
        if is_dark { Color32::from_white_alpha(18) } else { Color32::from_black_alpha(10) }
    } else {
        if is_dark { Color32::from_white_alpha(8) } else { Color32::from_rgb(248, 249, 250) }
    };

    let border_stroke = if selected {
        Stroke::new(1.5, Color32::from_rgb(0, 120, 240))
    } else {
        Stroke::new(1.0, if is_dark { Color32::from_white_alpha(20) } else { Color32::from_black_alpha(18) })
    };

    ui.painter().rect_filled(card_rect, CornerRadius::same(8), bg_color);
    ui.painter().rect_stroke(card_rect, CornerRadius::same(8), border_stroke, StrokeKind::Outside);

    let icon_color = if selected {
        Color32::from_rgb(0, 120, 240)
    } else if is_dark {
        Color32::from_gray(180)
    } else {
        Color32::from_gray(105)
    };
    let center_x = card_rect.min.x + 22.0;
    let center_y = card_rect.center().y;

    if icon_type == 0 {
        ui.painter().line_segment([Pos2::new(center_x - 7.0, center_y + 2.0), Pos2::new(center_x - 7.0, center_y + 6.0)], Stroke::new(1.3, icon_color));
        ui.painter().line_segment([Pos2::new(center_x - 7.0, center_y + 6.0), Pos2::new(center_x + 7.0, center_y + 6.0)], Stroke::new(1.3, icon_color));
        ui.painter().line_segment([Pos2::new(center_x + 7.0, center_y + 6.0), Pos2::new(center_x + 7.0, center_y + 2.0)], Stroke::new(1.3, icon_color));
        ui.painter().line_segment([Pos2::new(center_x, center_y - 6.0), Pos2::new(center_x, center_y + 2.0)], Stroke::new(1.4, icon_color));
        ui.painter().line_segment([Pos2::new(center_x - 3.5, center_y - 1.5), Pos2::new(center_x, center_y + 2.0)], Stroke::new(1.4, icon_color));
        ui.painter().line_segment([Pos2::new(center_x + 3.5, center_y - 1.5), Pos2::new(center_x, center_y + 2.0)], Stroke::new(1.4, icon_color));
    } else {
        ui.painter().line_segment([Pos2::new(center_x - 1.5, center_y - 6.5), Pos2::new(center_x - 7.0, center_y - 6.5)], Stroke::new(1.3, icon_color));
        ui.painter().line_segment([Pos2::new(center_x - 7.0, center_y - 6.5), Pos2::new(center_x - 7.0, center_y + 6.5)], Stroke::new(1.3, icon_color));
        ui.painter().line_segment([Pos2::new(center_x - 7.0, center_y + 6.5), Pos2::new(center_x - 1.5, center_y + 6.5)], Stroke::new(1.3, icon_color));
        ui.painter().line_segment([Pos2::new(center_x - 3.0, center_y), Pos2::new(center_x + 6.5, center_y)], Stroke::new(1.4, icon_color));
        ui.painter().line_segment([Pos2::new(center_x + 2.5, center_y - 4.0), Pos2::new(center_x + 6.5, center_y)], Stroke::new(1.4, icon_color));
        ui.painter().line_segment([Pos2::new(center_x + 2.5, center_y + 4.0), Pos2::new(center_x + 6.5, center_y)], Stroke::new(1.4, icon_color));
    }

    let title_color = if selected {
        if is_dark { Color32::from_rgb(90, 180, 255) } else { Color32::from_rgb(0, 102, 204) }
    } else if is_dark {
        Color32::WHITE
    } else {
        Color32::from_rgb(30, 30, 30)
    };

    let sub_color = if is_dark { Color32::from_gray(175) } else { Color32::from_gray(115) };

    ui.painter().text(
        Pos2::new(card_rect.min.x + 42.0, card_rect.min.y + 14.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(12.5),
        title_color,
    );

    ui.painter().text(
        Pos2::new(card_rect.min.x + 42.0, card_rect.min.y + 35.0),
        egui::Align2::LEFT_CENTER,
        subtitle,
        egui::FontId::proportional(10.5),
        sub_color,
    );

    if selected {
        let mark_pos = Pos2::new(card_rect.max.x - 18.0, card_rect.center().y);
        ui.painter().circle_filled(mark_pos, 7.0, Color32::from_rgb(0, 120, 240));
        ui.painter().text(
            mark_pos,
            egui::Align2::CENTER_CENTER,
            "✓",
            egui::FontId::proportional(10.0),
            Color32::WHITE,
        );
    }

    if resp.clicked() {
        on_select();
    }
}

fn render_toolbar(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors, ctx: &egui::Context) {
    let t = get_text(app.lang);
    let is_dark = app.is_dark_mode();

    ui.horizontal(|ui| {
        ui.add_space(12.0);

        let pick_btn = egui::Button::new(RichText::new(t.pick_btn).size(13.0).strong().color(theme.text_primary))
            .corner_radius(CornerRadius::same(6))
            .fill(theme.btn_bg)
            .stroke(Stroke::new(1.0, theme.btn_border));

        if ui.add(pick_btn).clicked() {
            // 普通取色入口：清除 WCAG 背景选色态（含调色板选背景中途改取色）
            app.wcag_bg_pick_active = false;
            // 统一入口：Wayland 下含 Portal 截图请求与全屏视口切换
            crate::ui::events::start_picking_mode(app, ctx);
        }

        let palette_bg = if app.show_palette_window {
            if is_dark { Color32::from_rgb(30, 60, 95) } else { Color32::from_rgb(220, 235, 252) }
        } else {
            theme.btn_bg
        };

        let palette_btn = egui::Button::new(RichText::new(t.palette_btn).size(13.0).color(theme.text_primary))
            .corner_radius(CornerRadius::same(6))
            .fill(palette_bg)
            .stroke(Stroke::new(1.0, theme.btn_border));

        if ui.add(palette_btn).clicked() {
            // 普通调色板入口：同上，清除背景选色态
            app.wcag_bg_pick_active = false;
            app.show_palette_window = !app.show_palette_window;
            if app.show_palette_window {
                app.show_settings_window = false;
                crate::ui::settings::set_hotkey_recording(app, false);
                app.sync_palette_caches_from(app.current_color);
            }
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            render_switch_actions(app, ui, theme);
        });
    });
}

fn render_switch_actions(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors) {
    let t = get_text(app.lang);
    ui.add_space(14.0);

    let lang_btn = egui::Button::new(RichText::new(t.lang_btn).size(12.0).color(theme.text_primary))
        .corner_radius(CornerRadius::same(6))
        .fill(theme.btn_bg)
        .stroke(Stroke::new(1.0, theme.btn_border));
    if ui.add(lang_btn).clicked() {
        let new_lang = match app.lang {
            Language::Zh => Language::En,
            Language::En => Language::Zh,
        };
        app.set_language(new_lang);
    }

    ui.add_space(4.0);
    let theme_text = match app.theme_preference {
        ThemePreference::Light => t.theme_dark,
        ThemePreference::Dark => t.theme_light,
    };
    let theme_btn = egui::Button::new(RichText::new(theme_text).size(12.0).color(theme.text_primary))
        .corner_radius(CornerRadius::same(6))
        .fill(theme.btn_bg)
        .stroke(Stroke::new(1.0, theme.btn_border));
    if ui.add(theme_btn).clicked() {
        app.theme_preference = match app.theme_preference {
            ThemePreference::Light => ThemePreference::Dark,
            ThemePreference::Dark => ThemePreference::Light,
        };
        app.save_config();
    }

    ui.add_space(4.0);
    let settings_bg = if app.show_settings_window {
        if app.is_dark_mode() { Color32::from_rgb(30, 60, 95) } else { Color32::from_rgb(220, 235, 252) }
    } else {
        theme.btn_bg
    };
    let settings_btn = egui::Button::new(RichText::new(t.settings_btn).size(12.0).color(theme.text_primary))
        .corner_radius(CornerRadius::same(6))
        .fill(settings_bg)
        .stroke(Stroke::new(1.0, theme.btn_border));
    if ui.add(settings_btn).clicked() {
        app.show_settings_window = !app.show_settings_window;
        if app.show_settings_window {
            app.show_palette_window = false;
        } else {
            crate::ui::settings::set_hotkey_recording(app, false);
        }
        ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
    }
}

fn render_history_dots(app: &mut ChromaApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        let mut selected_history = None;
        let is_dark = app.is_dark_mode();

        for hist in &app.history {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
            let is_current = *hist == app.current_color;

            ui.painter().circle_filled(rect.center(), 10.0, hist.to_color32());

            let hist_stroke = if is_dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 60)
            } else {
                Color32::from_black_alpha(25)
            };
            ui.painter().circle_stroke(rect.center(), 10.0, Stroke::new(1.0, hist_stroke));

            if is_current {
                ui.painter().circle_stroke(rect.center(), 13.0, Stroke::new(2.5, Color32::from_rgb(0, 120, 240)));
            }

            if response.clicked() {
                selected_history = Some(*hist);
            }
        }

        if let Some(color) = selected_history {
            app.set_color(color);
        }
    });
}

fn render_color_cards_and_strip(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors) {
    ui.horizontal(|ui| {
        ui.add_space(12.0);

        let bar_width = 24.0;
        let bar_height = 230.0;
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_width, bar_height), Sense::hover());

        let factors = [1.3, 1.15, 1.0, 0.75, 0.45];
        let step_h = bar_height / factors.len() as f32;
        for (i, &f) in factors.iter().enumerate() {
            let seg_rect = Rect::from_min_size(
                Pos2::new(bar_rect.min.x, bar_rect.min.y + i as f32 * step_h),
                Vec2::new(bar_width, step_h),
            );
            let rounding = if i == 0 {
                CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }
            } else if i == factors.len() - 1 {
                CornerRadius { nw: 0, ne: 0, sw: 6, se: 6 }
            } else {
                CornerRadius::ZERO
            };
            ui.painter().rect_filled(seg_rect, rounding, app.current_color.tint(f));
        }
        ui.painter().rect_stroke(bar_rect, CornerRadius::same(6), Stroke::new(1.0, theme.card_border), StrokeKind::Outside);

        ui.add_space(10.0);

        ui.vertical(|ui| {
            render_card(app, ui, "HEX", theme);
            ui.add_space(4.0);
            render_card(app, ui, "RGB", theme);
            ui.add_space(4.0);
            render_card(app, ui, "HSL", theme);
            ui.add_space(4.0);
            render_card(app, ui, "HSV", theme);
            ui.add_space(4.0);
            render_card(app, ui, "CMYK", theme);
            // WCAG 评级行：设置开关开启时才占高（面板高度随之动态扩展）
            if app.show_wcag {
                ui.add_space(2.0);
                render_wcag_rows(app, ui, theme);
            }
        });
    });
}

/// WCAG 对比度单行：可点击背景色块（吸管/调色板选色，只改对比背景）
/// + 当前色作文字的预览条 + 比值与评级徽章
fn render_wcag_rows(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors) {
    let t = get_text(app.lang);
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        // 背景色块：点击弹菜单选择选色方式（hover 提亮边框作可点击暗示）
        let (chip, chip_resp) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::click());
        ui.painter().rect_filled(chip, CornerRadius::same(4), app.wcag_bg.to_color32());
        let chip_border = if chip_resp.hovered() { Color32::from_rgb(0, 120, 240) } else { theme.card_border };
        ui.painter().rect_stroke(chip, CornerRadius::same(4), Stroke::new(1.0, chip_border), StrokeKind::Outside);
        let chip_resp = chip_resp.on_hover_text(t.wcag_bg_hint);
        egui::Popup::menu(&chip_resp).show(|ui| {
            if ui.button(t.wcag_pick_bg).clicked() {
                // 背景吸管：不经全局热键，直接进自绘取色；确认改道写 wcag_bg
                app.wcag_bg_pick_active = true;
                crate::ui::events::start_picking_mode(app, &ctx);
                ui.close();
            }
            if ui.button(t.wcag_palette_bg).clicked() {
                app.wcag_bg_pick_active = true;
                app.show_palette_window = true;
                app.show_settings_window = false;
                crate::ui::settings::set_hotkey_recording(app, false);
                // 调色板从当前背景色起编（而非当前取色）
                app.sync_palette_caches_from(app.wcag_bg);
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
                ui.close();
            }
        });
        ui.add_space(6.0);

        // 预览条：背景色上居中绘制当前色文字（所见即所得的对比效果）
        let (bar, _) = ui.allocate_exact_size(Vec2::new(120.0, 14.0), Sense::hover());
        ui.painter().rect_filled(bar, CornerRadius::same(4), app.wcag_bg.to_color32());
        ui.painter().rect_stroke(bar, CornerRadius::same(4), Stroke::new(1.0, theme.card_border), StrokeKind::Outside);
        ui.painter().text(
            bar.center(),
            egui::Align2::CENTER_CENTER,
            "Sample Text",
            egui::FontId::proportional(10.0),
            app.current_color.to_color32(),
        );
        ui.add_space(6.0);

        let ratio = app.current_color.contrast_ratio(app.wcag_bg);
        ui.label(
            RichText::new(format!("{ratio:.2}:1"))
                .font(egui::FontId::monospace(10.5))
                .color(theme.text_primary),
        );
        ui.add_space(4.0);
        let (badge, color) = if ratio >= 7.0 {
            ("AAA", Color32::from_rgb(22, 163, 74))
        } else if ratio >= 4.5 {
            ("AA", Color32::from_rgb(0, 120, 240))
        } else if ratio >= 3.0 {
            (t.wcag_aa_large, Color32::from_rgb(217, 119, 6))
        } else {
            (t.wcag_fail, Color32::from_rgb(140, 140, 140))
        };
        ui.label(RichText::new(badge).strong().size(10.5).color(color));
    });
}

fn render_card(app: &mut ChromaApp, ui: &mut egui::Ui, title: &str, theme: ThemeColors) {
    let mut text_val = match title {
        "HEX" => app.hex_input.clone(),
        "RGB" => app.rgb_input.clone(),
        "HSL" => app.hsl_input.clone(),
        "HSV" => app.hsv_input.clone(),
        "CMYK" => app.cmyk_input.clone(),
        _ => String::new(),
    };

    let (rect, _) = ui.allocate_exact_size(Vec2::new(335.0, 42.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(6), theme.card_bg);
    ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, theme.card_border), StrokeKind::Outside);

    let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child_ui.horizontal_centered(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new(title).color(theme.text_secondary).size(11.5).strong());
        ui.add_space(8.0);

        let res = ui.add(
            egui::TextEdit::singleline(&mut text_val)
                .font(egui::FontId::monospace(13.0))
                .text_color(theme.text_primary)
                .frame(egui::Frame::NONE)
                .desired_width(205.0),
        );

        if res.changed() {
            update_color_from_input(app, title, &text_val);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            render_copy_button(app, ui, theme, title, &text_val);
        });
    });
}

fn update_color_from_input(app: &mut ChromaApp, title: &str, text_val: &str) {
    let parsed_color = match title {
        "HEX" => { app.hex_input = text_val.to_string(); ColorModel::from_hex(text_val) }
        "RGB" => { app.rgb_input = text_val.to_string(); ColorModel::from_rgb_str(text_val) }
        "HSL" => { app.hsl_input = text_val.to_string(); ColorModel::from_hsl_str(text_val) }
        "HSV" => { app.hsv_input = text_val.to_string(); ColorModel::from_hsv_str(text_val) }
        "CMYK" => { app.cmyk_input = text_val.to_string(); ColorModel::from_cmyk_str(text_val) }
        _ => None,
    };
    if let Some(nc) = parsed_color {
        app.set_color(nc);
    }
}

fn render_copy_button(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors, title: &str, text_val: &str) {
    ui.add_space(8.0);
    let (btn_rect, btn_resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
    let icon_color = if btn_resp.hovered() { Color32::from_rgb(0, 120, 240) } else { theme.text_secondary };

    let back_doc = Rect::from_min_size(btn_rect.min + Vec2::new(6.0, 4.0), Vec2::new(10.0, 12.0));
    ui.painter().rect_stroke(back_doc, CornerRadius::same(2), Stroke::new(1.2, icon_color), StrokeKind::Outside);

    let front_doc = Rect::from_min_size(btn_rect.min + Vec2::new(3.0, 7.0), Vec2::new(10.0, 12.0));
    ui.painter().rect_filled(front_doc, CornerRadius::same(2), theme.card_bg);
    ui.painter().rect_stroke(front_doc, CornerRadius::same(2), Stroke::new(1.2, icon_color), StrokeKind::Outside);

    if btn_resp.clicked() {
        if let Ok(mut clip) = Clipboard::new() {
            let _ = clip.set_text(text_val.to_string());
        }
        // 自动复制开启时，手动复制的格式即为下次取色自动复制的格式（格式记忆）
        if app.auto_copy {
            let fmt = match title {
                "HEX" => Some(CopyFormat::Hex),
                "RGB" => Some(CopyFormat::Rgb),
                "HSL" => Some(CopyFormat::Hsl),
                "HSV" => Some(CopyFormat::Hsv),
                "CMYK" => Some(CopyFormat::Cmyk),
                _ => None,
            };
            if let Some(fmt) = fmt
                && app.copy_format != fmt
            {
                app.copy_format = fmt;
                app.save_config();
            }
        }
        let t = get_text(app.lang);
        app.toast_msg = Some((format!("{} ({})", t.copied, text_val), std::time::Instant::now()));
    }
}

/// macOS 未获屏幕录制权限时的引导横幅（其它平台编译为空）
fn render_permission_banner(app: &mut ChromaApp, ui: &mut egui::Ui) {
    #[cfg(target_os = "macos")]
    if !crate::screen::screen_capture_permission::is_granted() {
        let t = get_text(app.lang);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(t.perm_screen_title)
                        .color(Color32::from_rgb(230, 120, 40))
                        .strong()
                        .size(12.0),
                );
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t.perm_screen_hint).size(11.0).weak());
                    if ui.small_button(t.perm_screen_btn).clicked() {
                        crate::screen::screen_capture_permission::request();
                    }
                });
            });
        });
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, ui);
    }
}

/// toast 浮层：绘制在色卡区底部锚点下方（不占布局高度），2 秒自动消失；
/// WCAG 行开启时落在其与色卡的间隙带，关闭时落在面板底部留白带
fn render_toast_overlay(app: &mut ChromaApp, ui: &egui::Ui, ctx: &egui::Context, anchor: Pos2) {
    let Some((msg, time)) = app.toast_msg.as_ref() else { return };
    if time.elapsed().as_secs_f32() >= 2.0 {
        app.toast_msg = None;
        return;
    }
    let font = egui::FontId::proportional(12.0);
    let color = if app.is_dark_mode() { Color32::from_rgb(72, 199, 116) } else { Color32::from_rgb(16, 124, 65) };
    let text = format!("✓ {msg}");
    let galley = ctx.fonts_mut(|f| f.layout_no_wrap(text.clone(), font, color));
    let pos = Pos2::new(anchor.x + 14.0, anchor.y + 1.0);
    // WCAG 行开启时间隙带仅容一行小字：胶囊底衬盖住下方行顶，避免文字交叠
    if app.show_wcag {
        // 底衬用面板背景色（与 ThemeColors.bg_color 一致），视觉上无缝
        let bg = if app.is_dark_mode() { Color32::from_rgb(32, 34, 38) } else { Color32::from_rgb(243, 246, 251) };
        let cap = Rect::from_min_size(
            Pos2::new(pos.x - 5.0, pos.y - 1.0),
            galley.size() + Vec2::new(10.0, 2.0),
        );
        ui.painter().rect_filled(cap, CornerRadius::same(7), bg);
        let small = egui::FontId::proportional(10.5);
        let galley = ctx.fonts_mut(|f| f.layout_no_wrap(text, small, color));
        ui.painter().galley(pos, galley, color);
    } else {
        ui.painter().galley(pos, galley, color);
    }
    // 到期帧主动重绘，保证准时消失
    ctx.request_repaint_after(Duration::from_secs_f32(2.0 - time.elapsed().as_secs_f32()));
}