use crate::app::{ChromaApp, PaletteInputMode};
use crate::color::{ColorModel, SwatchMeta, BASIC_SWATCHES_META};
use crate::i18n::{get_text, Language};
use crate::theme::ThemeColors;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2, ViewportCommand};

/// Aggregated transient palette state passed between the render helpers
pub struct PaletteState {
    pub temp_c: ColorModel,
    pub rgb: (u8, u8, u8),
    pub hsv: (f32, f32, f32),
    pub hsl: (f32, f32, f32),
    pub cmyk: (f32, f32, f32, f32),
}

impl PaletteState {
    pub fn update_from_color(&mut self, c: ColorModel) {
        self.temp_c = c;
        self.rgb = (c.r, c.g, c.b);
        let (hh, sh, vh) = c.to_hsv();
        if sh > 0.001 && vh > 0.001 { self.hsv.0 = hh.round(); }
        self.hsv.1 = sh.round();
        self.hsv.2 = vh.round();

        let (hl, sl, ll) = c.to_hsl();
        if sl > 0.001 && ll > 0.001 && ll < 99.999 { self.hsl.0 = hl.round(); }
        self.hsl.1 = sl.round();
        self.hsl.2 = ll.round();

        self.cmyk = c.to_cmyk();
    }
}

pub fn render_palette_panel(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors) {
    let ctx = ui.ctx().clone();
    let p_t = get_text(app.lang);

    let mut state = PaletteState {
        temp_c: app.temp_palette_color,
        rgb: app.rgb_cache,
        hsv: app.hsv_cache,
        hsl: app.hsl_cache,
        cmyk: app.cmyk_cache,
    };
    let mut input_mode = app.palette_input_mode;
    let mut apply_color = false;
    let mut close_dialog = false;

    // Title bar
    render_palette_title_bar(ui, state.temp_c, app.is_dark_mode(), theme, p_t.palette_window_title, &ctx, &mut close_dialog);

    ui.add_space(2.0);

    // 2D spectrum board + value slider + parameter inputs
    ui.horizontal(|p_ui| {
        draw_2d_spectrum_board(p_ui, theme, &mut state);
        p_ui.add_space(8.0);
        draw_luminance_slider(p_ui, theme, &mut state);
        p_ui.add_space(10.0);
        draw_input_controls(p_ui, theme, app.lang, &mut input_mode, &mut state);
    });

    ui.add_space(4.0);

    // Preset basic color swatches
    draw_basic_swatches(ui, theme, app.lang, app.is_dark_mode(), &mut state);

    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);

    // Bottom OK / Cancel buttons
    draw_bottom_actions(ui, theme, p_t.ok_btn, p_t.cancel_btn, &mut apply_color, &mut close_dialog);

    // Sync back to the app
    app.palette_input_mode = input_mode;
    app.temp_palette_color = state.temp_c;
    app.rgb_cache = state.rgb;
    app.hsv_cache = state.hsv;
    app.hsl_cache = state.hsl;
    app.cmyk_cache = state.cmyk;

    if apply_color {
        // WCAG background mode: OK writes only the comparison background,
        // never the current color / history
        if app.wcag_bg_pick_active {
            app.wcag_bg = state.temp_c;
            app.save_config();
        } else {
            app.set_color(state.temp_c);
        }
    }
    if close_dialog {
        app.wcag_bg_pick_active = false;
        app.show_palette_window = false;
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
    }
}

fn render_palette_title_bar(
    ui: &mut egui::Ui,
    color: ColorModel,
    is_dark: bool,
    theme: ThemeColors,
    title: &str,
    ctx: &egui::Context,
    close_dialog: &mut bool,
) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), egui::Sense::click_and_drag());
    if resp.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let mut title_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    title_ui.horizontal_centered(|ui| {
        ui.add_space(4.0);
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
        ui.painter().circle_filled(dot_rect.center(), 7.0, color.to_color32());

        let dot_stroke = if is_dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 70)
        } else {
            Color32::from_black_alpha(25)
        };
        ui.painter().circle_stroke(dot_rect.center(), 7.0, Stroke::new(1.0, dot_stroke));

        ui.add_space(6.0);
        ui.label(RichText::new(title).strong().size(12.5).color(theme.text_primary));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(4.0);
            let (close_rect, close_resp) = ui.allocate_exact_size(Vec2::new(32.0, 28.0), egui::Sense::click());
            let close_bg = if close_resp.hovered() { theme.close_btn_hover } else { Color32::TRANSPARENT };
            let close_fg = if close_resp.hovered() { Color32::WHITE } else { theme.text_secondary };
            ui.painter().rect_filled(close_rect, CornerRadius::same(4), close_bg);

            let c = close_rect.center();
            ui.painter().line_segment([Pos2::new(c.x - 4.5, c.y - 4.5), Pos2::new(c.x + 4.5, c.y + 4.5)], Stroke::new(1.2, close_fg));
            ui.painter().line_segment([Pos2::new(c.x - 4.5, c.y + 4.5), Pos2::new(c.x + 4.5, c.y - 4.5)], Stroke::new(1.2, close_fg));

            if close_resp.clicked() {
                *close_dialog = true;
            }
        });
    });
}

fn draw_2d_spectrum_board(ui: &mut egui::Ui, theme: ThemeColors, state: &mut PaletteState) {
    let (board_rect, board_resp) = ui.allocate_exact_size(Vec2::new(190.0, 130.0), egui::Sense::click_and_drag());
    let painter = ui.painter().clone();

    let steps_x = 19;
    let steps_y = 12;
    let dx = board_rect.width() / steps_x as f32;
    let dy = board_rect.height() / steps_y as f32;

    for ix in 0..steps_x {
        let hue = (ix as f32 / steps_x as f32) * 360.0;
        for iy in 0..steps_y {
            let lit = 100.0 - (iy as f32 / steps_y as f32) * 80.0;
            let cell = Rect::from_min_size(
                Pos2::new(board_rect.min.x + ix as f32 * dx, board_rect.min.y + iy as f32 * dy),
                Vec2::new(dx + 0.5, dy + 0.5),
            );
            painter.rect_filled(cell, CornerRadius::ZERO, ColorModel::from_hsl(hue, 100.0, lit).to_color32());
        }
    }
    painter.rect_stroke(board_rect, CornerRadius::same(4), Stroke::new(1.0, theme.border_color), StrokeKind::Outside);

    if (board_resp.clicked() || board_resp.dragged())
        && let Some(pos) = board_resp.interact_pointer_pos() {
            let norm_x = ((pos.x - board_rect.min.x) / board_rect.width()).clamp(0.0, 1.0);
            let norm_y = ((pos.y - board_rect.min.y) / board_rect.height()).clamp(0.0, 1.0);
            let h = (norm_x * 360.0).round();
            let l = (100.0 - norm_y * 80.0).round();
            let nc = ColorModel::from_hsl(h, 100.0, l);
            state.temp_c = nc;
            state.rgb = (nc.r, nc.g, nc.b);
            let (hh, sh, vh) = nc.to_hsv();
            state.hsv = (hh.round(), sh.round(), vh.round());
            state.hsl = (h, 100.0, l);
            state.cmyk = nc.to_cmyk();
        }
}

fn draw_luminance_slider(ui: &mut egui::Ui, theme: ThemeColors, state: &mut PaletteState) {
    let (lum_rect, lum_resp) = ui.allocate_exact_size(Vec2::new(22.0, 130.0), egui::Sense::click_and_drag());
    let h_cur = state.hsl.0;
    let s_cur = state.hsl.1;

    for iy in 0..12 {
        let factor = 1.0 - (iy as f32 / 12.0);
        let seg = Rect::from_min_size(
            Pos2::new(lum_rect.min.x, lum_rect.min.y + iy as f32 * 10.83),
            Vec2::new(22.0, 11.0),
        );
        let col = ColorModel::from_hsl(h_cur, s_cur, factor * 100.0);
        ui.painter().rect_filled(seg, CornerRadius::ZERO, col.to_color32());
    }
    ui.painter().rect_stroke(lum_rect, CornerRadius::same(4), Stroke::new(1.0, theme.border_color), StrokeKind::Outside);

    if (lum_resp.clicked() || lum_resp.dragged())
        && let Some(pos) = lum_resp.interact_pointer_pos() {
            let norm_y = ((pos.y - lum_rect.min.y) / lum_rect.height()).clamp(0.0, 1.0);
            let l_new = ((1.0 - norm_y) * 100.0).round();
            state.hsl.2 = l_new;
            let nc = ColorModel::from_hsl(h_cur, s_cur, l_new);
            state.temp_c = nc;
            state.rgb = (nc.r, nc.g, nc.b);
            let (hh, sh, vh) = nc.to_hsv();
            state.hsv = (hh.round(), sh.round(), vh.round());
            state.cmyk = nc.to_cmyk();
        }
}

fn draw_input_controls(
    ui: &mut egui::Ui,
    theme: ThemeColors,
    lang: Language,
    input_mode: &mut PaletteInputMode,
    state: &mut PaletteState,
) {
    let p_t = get_text(lang);

    // CMYK adds one row over the three-slider modes: tighten the preview bar
    // and row spacing to absorb it, keeping the panel height and bottom
    // buttons unchanged
    let cmyk_mode = *input_mode == PaletteInputMode::Cmyk;
    ui.vertical(|p_ui| {
        let preview_h = if cmyk_mode { 16.0 } else { 22.0 };
        let (c_preview, _) = p_ui.allocate_exact_size(Vec2::new(235.0, preview_h), egui::Sense::hover());
        p_ui.painter().rect_filled(c_preview, CornerRadius::same(4), state.temp_c.to_color32());
        p_ui.painter().rect_stroke(c_preview, CornerRadius::same(4), Stroke::new(1.0, Color32::from_black_alpha(40)), StrokeKind::Outside);

        p_ui.add_space(if cmyk_mode { 2.0 } else { 3.0 });

        egui::Grid::new("palette_controls_grid_compact")
            .min_col_width(45.0)
            .spacing([6.0, if cmyk_mode { 1.0 } else { 2.5 }])
            .show(p_ui, |g_ui| {
                // HEX row
                g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("HEX:").strong().size(12.0).color(theme.text_primary));
                });
                let mut hex_val = state.temp_c.to_hex();
                if g_ui.add(egui::TextEdit::singleline(&mut hex_val).desired_width(170.0)).changed()
                    && let Some(nc) = ColorModel::from_hex(&hex_val) {
                        state.update_from_color(nc);
                    }
                g_ui.end_row();

                // Mode dropdown row
                g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(p_t.mode_label).size(12.0).color(theme.text_secondary));
                });
                egui::ComboBox::from_id_salt("palette_mode_select")
                    .selected_text(match *input_mode {
                        PaletteInputMode::Rgb => "RGB",
                        PaletteInputMode::Hsv => "HSV",
                        PaletteInputMode::Hsl => "HSL",
                        PaletteInputMode::Cmyk => "CMYK",
                    })
                    .width(170.0)
                    .show_ui(g_ui, |cb_ui| {
                        cb_ui.selectable_value(input_mode, PaletteInputMode::Rgb, "RGB");
                        cb_ui.selectable_value(input_mode, PaletteInputMode::Hsv, "HSV");
                        cb_ui.selectable_value(input_mode, PaletteInputMode::Hsl, "HSL");
                        cb_ui.selectable_value(input_mode, PaletteInputMode::Cmyk, "CMYK");
                    });
                g_ui.end_row();

                g_ui.spacing_mut().slider_width = 110.0;

                match *input_mode {
                    PaletteInputMode::Rgb => render_rgb_sliders(g_ui, theme, lang, state),
                    PaletteInputMode::Hsv => render_hsv_sliders(g_ui, theme, lang, state),
                    PaletteInputMode::Hsl => render_hsl_sliders(g_ui, theme, lang, state),
                    PaletteInputMode::Cmyk => render_cmyk_sliders(g_ui, theme, lang, state),
                }
            });
    });
}

fn render_rgb_sliders(g_ui: &mut egui::Ui, theme: ThemeColors, lang: Language, state: &mut PaletteState) {
    let p_t = get_text(lang);
    let labels = [p_t.red, p_t.green, p_t.blue];
    let mut values = [state.rgb.0, state.rgb.1, state.rgb.2];
    let mut changed = false;

    for i in 0..3 {
        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(labels[i]).size(12.0).color(theme.text_secondary));
        });
        let s = g_ui.add(egui::Slider::new(&mut values[i], 0..=255).show_value(false));
        let d = g_ui.add(egui::DragValue::new(&mut values[i]).range(0..=255).speed(1.0));
        if s.changed() || d.changed() {
            changed = true;
        }
        g_ui.end_row();
    }

    if changed {
        state.rgb = (values[0], values[1], values[2]);
        state.temp_c = ColorModel::new(state.rgb.0, state.rgb.1, state.rgb.2);
        state.cmyk = state.temp_c.to_cmyk();
    }
}

fn render_hsv_sliders(g_ui: &mut egui::Ui, theme: ThemeColors, lang: Language, state: &mut PaletteState) {
    let p_t = get_text(lang);
    let mut h = state.hsv.0;
    let mut s = state.hsv.1;
    let mut v = state.hsv.2;
    let mut changed = false;

    g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new(p_t.hue).size(12.0).color(theme.text_secondary));
    });
    let hs = g_ui.add(egui::Slider::new(&mut h, 0.0..=360.0).step_by(1.0).show_value(false));
    let hd = g_ui.add(egui::DragValue::new(&mut h).range(0.0..=360.0).speed(1.0).custom_formatter(|n, _| format!("{:.0}°", n.round())));
    if hs.changed() || hd.changed() { state.hsv.0 = h.round(); changed = true; }
    g_ui.end_row();

    g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new(p_t.sat).size(12.0).color(theme.text_secondary));
    });
    let ss = g_ui.add(egui::Slider::new(&mut s, 0.0..=100.0).step_by(1.0).show_value(false));
    let sd = g_ui.add(egui::DragValue::new(&mut s).range(0.0..=100.0).speed(1.0).custom_formatter(|n, _| format!("{:.0}%", n.round())));
    if ss.changed() || sd.changed() { state.hsv.1 = s.round(); changed = true; }
    g_ui.end_row();

    g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new(p_t.val).size(12.0).color(theme.text_secondary));
    });
    let vs = g_ui.add(egui::Slider::new(&mut v, 0.0..=100.0).step_by(1.0).show_value(false));
    let vd = g_ui.add(egui::DragValue::new(&mut v).range(0.0..=100.0).speed(1.0).custom_formatter(|n, _| format!("{:.0}%", n.round())));
    if vs.changed() || vd.changed() { state.hsv.2 = v.round(); changed = true; }
    g_ui.end_row();

    if changed {
        state.temp_c = ColorModel::from_hsv(state.hsv.0, state.hsv.1, state.hsv.2);
        state.rgb = (state.temp_c.r, state.temp_c.g, state.temp_c.b);
        state.cmyk = state.temp_c.to_cmyk();
    }
}

fn render_hsl_sliders(g_ui: &mut egui::Ui, theme: ThemeColors, lang: Language, state: &mut PaletteState) {
    let p_t = get_text(lang);
    let mut h = state.hsl.0;
    let mut s = state.hsl.1;
    let mut l = state.hsl.2;
    let mut changed = false;

    g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new(p_t.hue).size(12.0).color(theme.text_secondary));
    });
    let hs = g_ui.add(egui::Slider::new(&mut h, 0.0..=360.0).step_by(1.0).show_value(false));
    let hd = g_ui.add(egui::DragValue::new(&mut h).range(0.0..=360.0).speed(1.0).custom_formatter(|n, _| format!("{:.0}°", n.round())));
    if hs.changed() || hd.changed() { state.hsl.0 = h.round(); changed = true; }
    g_ui.end_row();

    g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new(p_t.sat).size(12.0).color(theme.text_secondary));
    });
    let ss = g_ui.add(egui::Slider::new(&mut s, 0.0..=100.0).step_by(1.0).show_value(false));
    let sd = g_ui.add(egui::DragValue::new(&mut s).range(0.0..=100.0).speed(1.0).custom_formatter(|n, _| format!("{:.0}%", n.round())));
    if ss.changed() || sd.changed() { state.hsl.1 = s.round(); changed = true; }
    g_ui.end_row();

    g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(RichText::new(p_t.lit).size(12.0).color(theme.text_secondary));
    });
    let ls = g_ui.add(egui::Slider::new(&mut l, 0.0..=100.0).step_by(1.0).show_value(false));
    let ld = g_ui.add(egui::DragValue::new(&mut l).range(0.0..=100.0).speed(1.0).custom_formatter(|n, _| format!("{:.0}%", n.round())));
    if ls.changed() || ld.changed() { state.hsl.2 = l.round(); changed = true; }
    g_ui.end_row();

    if changed {
        state.temp_c = ColorModel::from_hsl(state.hsl.0, state.hsl.1, state.hsl.2);
        state.rgb = (state.temp_c.r, state.temp_c.g, state.temp_c.b);
        state.cmyk = state.temp_c.to_cmyk();
    }
}

fn render_cmyk_sliders(g_ui: &mut egui::Ui, theme: ThemeColors, lang: Language, state: &mut PaletteState) {
    let p_t = get_text(lang);
    let labels = [p_t.cyan, p_t.magenta, p_t.yellow, p_t.black];
    let mut values = [state.cmyk.0, state.cmyk.1, state.cmyk.2, state.cmyk.3];
    let mut changed = false;

    for i in 0..4 {
        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(labels[i]).size(12.0).color(theme.text_secondary));
        });
        let s = g_ui.add(egui::Slider::new(&mut values[i], 0.0..=100.0).step_by(1.0).show_value(false));
        let d = g_ui.add(egui::DragValue::new(&mut values[i]).range(0.0..=100.0).speed(1.0).custom_formatter(|n, _| format!("{:.0}%", n.round())));
        if s.changed() || d.changed() {
            changed = true;
        }
        g_ui.end_row();
    }

    if changed {
        state.cmyk = (values[0].round(), values[1].round(), values[2].round(), values[3].round());
        state.temp_c = ColorModel::from_cmyk(state.cmyk.0, state.cmyk.1, state.cmyk.2, state.cmyk.3);
        state.rgb = (state.temp_c.r, state.temp_c.g, state.temp_c.b);
    }
}

fn draw_basic_swatches(
    ui: &mut egui::Ui,
    _theme: ThemeColors,
    lang: Language,
    is_dark: bool,
    state: &mut PaletteState,
) {
    let p_t = get_text(lang);
    ui.horizontal(|p_ui| {
        p_ui.label(RichText::new(p_t.basic_colors).strong().size(12.0));
    });

    ui.add_space(2.0);

    ui.horizontal(|p_ui| {
        egui::Grid::new("fluent_swatches_grid").spacing([8.0, 4.5]).show(p_ui, |g_ui| {
            for (idx, meta) in BASIC_SWATCHES_META.iter().enumerate() {
                render_single_swatch(g_ui, meta, lang, is_dark, state);
                if (idx + 1) % 10 == 0 {
                    g_ui.end_row();
                }
            }
        });
    });
}

fn render_single_swatch(
    g_ui: &mut egui::Ui,
    meta: &SwatchMeta,
    lang: Language,
    is_dark: bool,
    state: &mut PaletteState,
) {
    let col = ColorModel::new(meta.rgb.0, meta.rgb.1, meta.rgb.2);
    let (s_rect, s_resp) = g_ui.allocate_exact_size(Vec2::new(18.0, 18.0), egui::Sense::click());
    let center = s_rect.center();

    g_ui.painter().circle_filled(center, 9.0, col.to_color32());

    let stroke_color = if is_dark {
        if s_resp.hovered() { Color32::WHITE } else { Color32::from_rgba_unmultiplied(255, 255, 255, 55) }
    } else {
        if s_resp.hovered() { Color32::BLACK } else { Color32::from_black_alpha(35) }
    };
    let stroke_width = if s_resp.hovered() { 1.5 } else { 1.0 };
    g_ui.painter().circle_stroke(center, 9.0, Stroke::new(stroke_width, stroke_color));

    let hover_name = match lang {
        Language::Zh => meta.name_zh,
        Language::En => meta.name_en,
    };
    let s_resp = s_resp.on_hover_text(hover_name);

    if s_resp.clicked() {
        state.update_from_color(col);
    }
}

fn draw_bottom_actions(
    ui: &mut egui::Ui,
    theme: ThemeColors,
    ok_text: &str,
    cancel_text: &str,
    apply_color: &mut bool,
    close_dialog: &mut bool,
) {
    ui.horizontal(|p_ui| {
        let ok_btn = egui::Button::new(RichText::new(ok_text).size(13.0).color(Color32::WHITE).strong())
            .fill(Color32::from_rgb(0, 103, 192))
            .corner_radius(CornerRadius::same(5))
            .min_size(Vec2::new(235.0, 28.0));

        if p_ui.add(ok_btn).clicked() {
            *apply_color = true;
            *close_dialog = true;
        }

        p_ui.add_space(10.0);

        let cancel_btn = egui::Button::new(RichText::new(cancel_text).size(13.0).color(theme.text_primary))
            .fill(theme.btn_bg)
            .stroke(Stroke::new(1.0, theme.btn_border))
            .corner_radius(CornerRadius::same(5))
            .min_size(Vec2::new(235.0, 28.0));

        if p_ui.add(cancel_btn).clicked() {
            *close_dialog = true;
        }
    });
}