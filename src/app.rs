use crate::color::{ColorModel, BASIC_SWATCHES_META};
use crate::i18n::{get_text, Language};
use crate::screen::ScreenTracker;
use arboard::Clipboard;
use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2, ViewportCommand, ViewportId,
};
use std::collections::VecDeque;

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

#[derive(PartialEq, Clone, Copy)]
pub enum ThemePreference {
    Light,
    Dark,
}

#[derive(Clone, Copy)]
pub struct ThemeColors {
    pub bg_color: Color32,
    pub border_color: Color32,
    pub card_bg: Color32,
    pub card_border: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub btn_bg: Color32,
    pub btn_border: Color32,
    pub close_btn_hover: Color32,
    pub min_btn_hover: Color32,
}

impl ThemeColors {
    pub fn new(is_dark: bool) -> Self {
        if is_dark {
            Self {
                bg_color: Color32::from_rgb(32, 34, 38),
                border_color: Color32::from_rgb(60, 64, 72),
                card_bg: Color32::from_rgb(42, 45, 52),
                card_border: Color32::from_rgb(58, 62, 70),
                text_primary: Color32::from_rgb(235, 238, 242),
                text_secondary: Color32::from_rgb(160, 166, 178),
                btn_bg: Color32::from_rgb(44, 48, 56),
                btn_border: Color32::from_rgb(65, 70, 80),
                close_btn_hover: Color32::from_rgb(232, 17, 35),
                min_btn_hover: Color32::from_rgb(50, 54, 62),
            }
        } else {
            Self {
                bg_color: Color32::from_rgb(243, 246, 251),
                border_color: Color32::from_rgb(215, 222, 232),
                card_bg: Color32::WHITE,
                card_border: Color32::from_rgb(225, 230, 238),
                text_primary: Color32::from_rgb(45, 50, 60),
                text_secondary: Color32::from_rgb(110, 115, 125),
                btn_bg: Color32::WHITE,
                btn_border: Color32::from_rgb(215, 222, 232),
                close_btn_hover: Color32::from_rgb(232, 17, 35),
                min_btn_hover: Color32::from_rgb(225, 230, 238),
            }
        }
    }
}

pub struct ChromaApp {
    pub mode: AppMode,
    pub initial_launch: bool,
    pub current_color: ColorModel,
    pub history: VecDeque<ColorModel>,
    pub lang: Language,
    pub theme_preference: ThemePreference,

    // 主面板绑定的 5 大核心颜色输入框
    pub hex_input: String,
    pub rgb_input: String,
    pub hsl_input: String,
    pub hsv_input: String,
    pub cmyk_input: String,

    // 调色板状态
    pub show_palette_window: bool,
    pub temp_palette_color: ColorModel,
    pub palette_input_mode: PaletteInputMode,
    pub main_window_rect: Option<Rect>,
    pub main_minimized: bool,

    // 各模式独立交互缓存（彻底解决奇异点状态丢失与滑块卡死问题）
    pub rgb_cache: (u8, u8, u8),
    pub hsv_cache: (f32, f32, f32),
    pub hsl_cache: (f32, f32, f32),
    pub cmyk_cache: (f32, f32, f32, f32),

    pub toast_msg: Option<(String, std::time::Instant)>,
}

impl Default for ChromaApp {
    fn default() -> Self {
        let initial = ColorModel::new(10, 86, 135);
        let mut history = VecDeque::new();
        history.push_back(initial);
        history.push_back(ColorModel::new(235, 87, 87));
        history.push_back(ColorModel::new(39, 174, 96));
        history.push_back(ColorModel::new(242, 201, 76));
        history.push_back(ColorModel::new(155, 81, 224));

        let (h_hsv, s_hsv, v_hsv) = initial.to_hsv();
        let (h_hsl, s_hsl, l_hsl) = initial.to_hsl();

        let mut app = Self {
            mode: AppMode::Picking,
            initial_launch: true,
            current_color: initial,
            temp_palette_color: initial,
            palette_input_mode: PaletteInputMode::Rgb,
            history,
            lang: Language::Zh,
            theme_preference: ThemePreference::Light,
            hex_input: String::new(),
            rgb_input: String::new(),
            hsl_input: String::new(),
            hsv_input: String::new(),
            cmyk_input: String::new(),
            show_palette_window: false,
            main_window_rect: None,
            main_minimized: false,
            rgb_cache: (initial.r, initial.g, initial.b),
            hsv_cache: (h_hsv.round(), s_hsv.round(), v_hsv.round()),
            hsl_cache: (h_hsl.round(), s_hsl.round(), l_hsl.round()),
            cmyk_cache: initial.to_cmyk(),
            toast_msg: None,
        };
        app.sync_inputs_from_color();
        app
    }
}

impl ChromaApp {
    pub fn is_dark_mode(&self) -> bool {
        self.theme_preference == ThemePreference::Dark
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
}

impl eframe::App for ChromaApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = get_text(self.lang);
        let is_dark = self.is_dark_mode();
        let theme = ThemeColors::new(is_dark);

        if is_dark {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }

        self.main_minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));

        match self.mode {
            AppMode::Picking => {
                ctx.request_repaint();

                let egui_esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if ScreenTracker::is_escape_pressed() || egui_esc {
                    if self.initial_launch {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                        return;
                    }
                    self.mode = AppMode::Detail;
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(430.0, 420.0)));
                    return;
                }

                let (mouse_x, mouse_y, color) = ScreenTracker::get_cursor_pixel();
                self.current_color = color;

                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(130.0, 40.0)));
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(
                    mouse_x as f32 + 18.0,
                    mouse_y as f32 + 18.0,
                )));

                let painter = ui.painter().clone();
                let rect = ui.available_rect_before_wrap();

                painter.rect_filled(rect, CornerRadius::same(10), theme.card_bg);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(10),
                    Stroke::new(1.2, Color32::from_rgb(0, 120, 240)),
                    StrokeKind::Outside,
                );

                ui.horizontal_centered(|ui| {
                    ui.add_space(8.0);
                    let (c_rect, _) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), egui::Sense::hover());
                    ui.painter().rect_filled(c_rect, CornerRadius::same(6), color.to_color32());
                    ui.painter().rect_stroke(
                        c_rect,
                        CornerRadius::same(6),
                        Stroke::new(1.0, Color32::from_black_alpha(35)),
                        StrokeKind::Outside,
                    );

                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(color.to_hex().to_lowercase())
                            .font(egui::FontId::monospace(15.0))
                            .strong()
                            .color(theme.text_primary),
                    );
                });

                let egui_clicked = ui.input(|i| i.pointer.primary_clicked() || i.pointer.any_click());
                if ScreenTracker::is_left_clicked() || egui_clicked {
                    self.set_color(color);
                    self.initial_launch = false;
                    self.mode = AppMode::Detail;
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(430.0, 420.0)));
                }
            }

            AppMode::Detail => {
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(430.0, 420.0)));
                self.main_window_rect = ctx.input(|i| i.viewport().outer_rect);

                let painter = ui.painter().clone();
                let full_rect = ui.available_rect_before_wrap();

                // 现代 Fluent 圆角卡片背景与外框
                painter.rect_filled(full_rect, CornerRadius::same(8), theme.bg_color);
                painter.rect_stroke(
                    full_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, theme.border_color),
                    StrokeKind::Outside,
                );

                ui.vertical(|ui| {
                    // ================= 自定义现代标题栏 =================
                    let (title_rect, title_resp) = ui.allocate_exact_size(Vec2::new(full_rect.width(), 32.0), egui::Sense::click_and_drag());
                    
                    if title_resp.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }

                    let mut title_ui = ui.new_child(egui::UiBuilder::new().max_rect(title_rect));
                    title_ui.horizontal_centered(|ui| {
                        ui.add_space(10.0);
                        
                        let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
                        ui.painter().circle_filled(icon_rect.center(), 7.0, self.current_color.to_color32());
                        ui.painter().circle_stroke(icon_rect.center(), 7.0, Stroke::new(1.0, Color32::from_black_alpha(25)));

                        ui.add_space(6.0);
                        ui.label(RichText::new(t.app_name).strong().size(12.5).color(theme.text_primary));

                        // 右侧最小化和关闭按钮
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // 关闭按钮 ✕
                            let (close_rect, close_resp) = ui.allocate_exact_size(Vec2::new(38.0, 28.0), egui::Sense::click());
                            let close_bg = if close_resp.hovered() {
                                theme.close_btn_hover
                            } else {
                                Color32::TRANSPARENT
                            };
                            let close_fg = if close_resp.hovered() {
                                Color32::WHITE
                            } else {
                                theme.text_secondary
                            };
                            ui.painter().rect_filled(close_rect, CornerRadius { nw: 0, ne: 8, sw: 0, se: 0 }, close_bg);
                            
                            let c_center = close_rect.center();
                            let s = 4.5;
                            ui.painter().line_segment([Pos2::new(c_center.x - s, c_center.y - s), Pos2::new(c_center.x + s, c_center.y + s)], Stroke::new(1.2, close_fg));
                            ui.painter().line_segment([Pos2::new(c_center.x - s, c_center.y + s), Pos2::new(c_center.x + s, c_center.y - s)], Stroke::new(1.2, close_fg));

                            if close_resp.clicked() {
                                ctx.send_viewport_cmd(ViewportCommand::Close);
                            }

                            // 最小化按钮 ─
                            let (min_rect, min_resp) = ui.allocate_exact_size(Vec2::new(38.0, 28.0), egui::Sense::click());
                            let min_bg = if min_resp.hovered() {
                                theme.min_btn_hover
                            } else {
                                Color32::TRANSPARENT
                            };
                            ui.painter().rect_filled(min_rect, CornerRadius::ZERO, min_bg);

                            let m_center = min_rect.center();
                            ui.painter().line_segment([Pos2::new(m_center.x - 5.0, m_center.y), Pos2::new(m_center.x + 5.0, m_center.y)], Stroke::new(1.2, theme.text_secondary));

                            if min_resp.clicked() {
                                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                            }
                        });
                    });

                    ui.add_space(4.0);

                    // ================= 操作按钮栏 =================
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);

                        let pick_btn = egui::Button::new(
                            RichText::new(t.pick_btn)
                                .size(13.0)
                                .strong()
                                .color(theme.text_primary),
                        )
                        .corner_radius(CornerRadius::same(6))
                        .fill(theme.btn_bg)
                        .stroke(Stroke::new(1.0, theme.btn_border));

                        if ui.add(pick_btn).clicked() {
                            self.mode = AppMode::Picking;
                            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(130.0, 40.0)));
                        }

                        let palette_btn = egui::Button::new(
                            RichText::new(t.palette_btn)
                                .size(13.0)
                                .color(theme.text_primary),
                        )
                        .corner_radius(CornerRadius::same(6))
                        .fill(if self.show_palette_window {
                            if is_dark { Color32::from_rgb(30, 60, 95) } else { Color32::from_rgb(220, 235, 252) }
                        } else {
                            theme.btn_bg
                        })
                        .stroke(Stroke::new(1.0, theme.btn_border));

                        if ui.add(palette_btn).clicked() {
                            self.show_palette_window = !self.show_palette_window;
                            if self.show_palette_window {
                                self.sync_palette_caches_from(self.current_color);
                            }
                        }

                        // 右侧：语言按钮 与 主题切换按钮
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(14.0);
                            
                            // 语言切换
                            let lang_btn = egui::Button::new(RichText::new(t.lang_btn).size(12.0).color(theme.text_primary))
                                .corner_radius(CornerRadius::same(6))
                                .fill(theme.btn_bg)
                                .stroke(Stroke::new(1.0, theme.btn_border));
                            if ui.add(lang_btn).clicked() {
                                self.lang = match self.lang {
                                    Language::Zh => Language::En,
                                    Language::En => Language::Zh,
                                };
                            }

                            ui.add_space(4.0);

                            // 主题切换（Light <-> Dark）
                            let theme_text = match self.theme_preference {
                                ThemePreference::Light => t.theme_dark,
                                ThemePreference::Dark => t.theme_light,
                            };
                            let theme_btn = egui::Button::new(RichText::new(theme_text).size(12.0).color(theme.text_primary))
                                .corner_radius(CornerRadius::same(6))
                                .fill(theme.btn_bg)
                                .stroke(Stroke::new(1.0, theme.btn_border));
                            if ui.add(theme_btn).clicked() {
                                self.theme_preference = match self.theme_preference {
                                    ThemePreference::Light => ThemePreference::Dark,
                                    ThemePreference::Dark => ThemePreference::Light,
                                };
                            }
                        });
                    });

                    ui.add_space(8.0);

                    // ================= 历史记录圆圈列表 =================
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        let mut selected_history = None;
                        for hist in &self.history {
                            let (rect, response) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), egui::Sense::click());
                            let is_current = *hist == self.current_color;

                            ui.painter().circle_filled(rect.center(), 10.0, hist.to_color32());
                            ui.painter().circle_stroke(
                                rect.center(),
                                10.0,
                                Stroke::new(1.0, Color32::from_black_alpha(25)),
                            );

                            if is_current {
                                ui.painter().circle_stroke(
                                    rect.center(),
                                    13.0,
                                    Stroke::new(2.5, Color32::from_rgb(0, 120, 240)),
                                );
                            }

                            if response.clicked() {
                                selected_history = Some(*hist);
                            }
                        }

                        if let Some(color) = selected_history {
                            self.set_color(color);
                        }
                    });

                    ui.add_space(8.0);

                    // 主界面卡片
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);

                        let bar_width = 24.0;
                        let bar_height = 232.0;
                        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_width, bar_height), egui::Sense::hover());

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
                            ui.painter().rect_filled(seg_rect, rounding, self.current_color.tint(f));
                        }
                        // 给渐变柱加一层微边框，确保深色下纯黑段不隐形
                        ui.painter().rect_stroke(bar_rect, CornerRadius::same(6), Stroke::new(1.0, theme.card_border), StrokeKind::Outside);

                        ui.add_space(10.0);

                        ui.vertical(|ui| {
                            // 1. HEX
                            if self.render_editable_card(ui, "HEX", &mut self.hex_input.clone(), theme) {
                                if let Some(new_c) = ColorModel::from_hex(&self.hex_input) {
                                    self.set_color(new_c);
                                }
                            }
                            ui.add_space(4.0);

                            // 2. RGB
                            if self.render_editable_card(ui, "RGB", &mut self.rgb_input.clone(), theme) {
                                if let Some(new_c) = ColorModel::from_rgb_str(&self.rgb_input) {
                                    self.set_color(new_c);
                                }
                            }
                            ui.add_space(4.0);

                            // 3. HSL
                            if self.render_editable_card(ui, "HSL", &mut self.hsl_input.clone(), theme) {
                                if let Some(new_c) = ColorModel::from_hsl_str(&self.hsl_input) {
                                    self.set_color(new_c);
                                }
                            }
                            ui.add_space(4.0);

                            // 4. HSV
                            if self.render_editable_card(ui, "HSV", &mut self.hsv_input.clone(), theme) {
                                if let Some(new_c) = ColorModel::from_hsv_str(&self.hsv_input) {
                                    self.set_color(new_c);
                                }
                            }
                            ui.add_space(4.0);

                            // 5. CMYK
                            if self.render_editable_card(ui, "CMYK", &mut self.cmyk_input.clone(), theme) {
                                if let Some(new_c) = ColorModel::from_cmyk_str(&self.cmyk_input) {
                                    self.set_color(new_c);
                                }
                            }
                        });
                    });

                    // Toast 提示
                    if let Some((ref msg, time)) = self.toast_msg {
                        if time.elapsed().as_secs_f32() < 2.0 {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add_space(14.0);
                                ui.label(
                                    RichText::new(format!("✓ {msg}"))
                                        .color(if is_dark { Color32::from_rgb(72, 199, 116) } else { Color32::from_rgb(16, 124, 65) })
                                        .strong()
                                        .size(12.0),
                                );
                            });
                        } else {
                            self.toast_msg = None;
                        }
                    }
                });

                // ================= 调色板视口 =================
                if self.show_palette_window && !self.main_minimized {
                    let palette_viewport_id = ViewportId::from_hash_of("chroma_palette_window");

                    let default_pos = if let Some(m_rect) = self.main_window_rect {
                        Pos2::new(m_rect.max.x + 10.0, m_rect.min.y)
                    } else {
                        Pos2::new(450.0, 180.0)
                    };

                    let viewport_builder = egui::ViewportBuilder::default()
                        .with_title(t.palette_window_title)
                        .with_inner_size([530.0, 455.0])
                        .with_position(default_pos)
                        .with_resizable(false)
                        .with_maximize_button(false)
                        .with_minimize_button(false)
                        .with_decorations(false)
                        .with_always_on_top();

                    let mut apply_color = false;
                    let mut close_dialog = false;

                    let mut temp_c = self.temp_palette_color;
                    let mut input_mode = self.palette_input_mode;
                    let mut rgb_local = self.rgb_cache;
                    let mut hsv_local = self.hsv_cache;
                    let mut hsl_local = self.hsl_cache;
                    let mut cmyk_local = self.cmyk_cache;
                    let cur_lang = self.lang;

                    ctx.show_viewport_immediate(palette_viewport_id, viewport_builder, |p_ctx, _class| {
                        if p_ctx.input(|i| i.viewport().close_requested()) {
                            close_dialog = true;
                        }

                        if is_dark {
                            p_ctx.set_visuals(egui::Visuals::dark());
                        } else {
                            p_ctx.set_visuals(egui::Visuals::light());
                        }

                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(p_ctx, |p_ui| {
                                let p_t = get_text(cur_lang);
                                let full_rect = p_ui.available_rect_before_wrap();

                                // 窗口背景与阴影描边
                                p_ui.painter().rect_filled(full_rect, CornerRadius::same(8), theme.bg_color);
                                p_ui.painter().rect_stroke(
                                    full_rect,
                                    CornerRadius::same(8),
                                    Stroke::new(1.0, theme.border_color),
                                    StrokeKind::Outside,
                                );

                                // ---------- 自定义调色板标题栏 ----------
                                let (title_rect, title_resp) = p_ui.allocate_exact_size(
                                    Vec2::new(full_rect.width(), 32.0),
                                    egui::Sense::click_and_drag(),
                                );
                                if title_resp.drag_started() {
                                    p_ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
                                }

                                let mut title_ui = p_ui.new_child(egui::UiBuilder::new().max_rect(title_rect));
                                title_ui.horizontal_centered(|ui| {
                                    ui.add_space(10.0);

                                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
                                    ui.painter().circle_filled(dot_rect.center(), 7.0, temp_c.to_color32());
                                    ui.painter().circle_stroke(
                                        dot_rect.center(),
                                        7.0,
                                        Stroke::new(1.0, Color32::from_black_alpha(25)),
                                    );

                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(p_t.palette_window_title)
                                            .strong()
                                            .size(12.5)
                                            .color(theme.text_primary),
                                    );

                                    // 右侧关闭按钮
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let (close_rect, close_resp) =
                                            ui.allocate_exact_size(Vec2::new(38.0, 28.0), egui::Sense::click());
                                        let close_bg = if close_resp.hovered() {
                                            theme.close_btn_hover
                                        } else {
                                            Color32::TRANSPARENT
                                        };
                                        let close_fg = if close_resp.hovered() {
                                            Color32::WHITE
                                        } else {
                                            theme.text_secondary
                                        };
                                        ui.painter().rect_filled(
                                            close_rect,
                                            CornerRadius { nw: 0, ne: 8, sw: 0, se: 0 },
                                            close_bg,
                                        );

                                        let c_center = close_rect.center();
                                        let s = 4.5;
                                        ui.painter().line_segment(
                                            [Pos2::new(c_center.x - s, c_center.y - s), Pos2::new(c_center.x + s, c_center.y + s)],
                                            Stroke::new(1.2, close_fg),
                                        );
                                        ui.painter().line_segment(
                                            [Pos2::new(c_center.x - s, c_center.y + s), Pos2::new(c_center.x + s, c_center.y - s)],
                                            Stroke::new(1.2, close_fg),
                                        );

                                        if close_resp.clicked() {
                                            close_dialog = true;
                                        }
                                    });
                                });

                                p_ui.add_space(6.0);

                                // ---------- 调色板内容区 ----------
                                p_ui.horizontal(|p_ui| {
                                    p_ui.add_space(10.0);

                                    let (board_rect, board_resp) = p_ui.allocate_exact_size(Vec2::new(190.0, 160.0), egui::Sense::click_and_drag());
                                    let painter = p_ui.painter().clone();

                                    let steps_x = 19;
                                    let steps_y = 16;
                                    let dx = board_rect.width() / steps_x as f32;
                                    let dy = board_rect.height() / steps_y as f32;

                                    for ix in 0..steps_x {
                                        let hue = (ix as f32 / steps_x as f32) * 360.0;
                                        for iy in 0..steps_y {
                                            let sat = 100.0;
                                            let lit = 100.0 - (iy as f32 / steps_y as f32) * 80.0;
                                            let cell = Rect::from_min_size(
                                                Pos2::new(board_rect.min.x + ix as f32 * dx, board_rect.min.y + iy as f32 * dy),
                                                Vec2::new(dx + 0.5, dy + 0.5),
                                            );
                                            painter.rect_filled(cell, CornerRadius::ZERO, ColorModel::from_hsl(hue, sat, lit).to_color32());
                                        }
                                    }
                                    painter.rect_stroke(board_rect, CornerRadius::same(4), Stroke::new(1.0, theme.border_color), StrokeKind::Outside);

                                    if board_resp.clicked() || board_resp.dragged() {
                                        if let Some(pos) = board_resp.interact_pointer_pos() {
                                            let norm_x = ((pos.x - board_rect.min.x) / board_rect.width()).clamp(0.0, 1.0);
                                            let norm_y = ((pos.y - board_rect.min.y) / board_rect.height()).clamp(0.0, 1.0);
                                            let h = (norm_x * 360.0).round();
                                            let l = (100.0 - norm_y * 80.0).round();
                                            temp_c = ColorModel::from_hsl(h, 100.0, l);

                                            rgb_local = (temp_c.r, temp_c.g, temp_c.b);
                                            let (hh, sh, vh) = temp_c.to_hsv();
                                            hsv_local = (hh.round(), sh.round(), vh.round());
                                            hsl_local = (h, 100.0, l);
                                            cmyk_local = temp_c.to_cmyk();
                                        }
                                    }

                                    p_ui.add_space(8.0);

                                    let (lum_rect, lum_resp) = p_ui.allocate_exact_size(Vec2::new(22.0, 160.0), egui::Sense::click_and_drag());
                                    let h_cur = hsl_local.0;
                                    let s_cur = hsl_local.1;

                                    for iy in 0..16 {
                                        let factor = 1.0 - (iy as f32 / 16.0);
                                        let seg = Rect::from_min_size(
                                            Pos2::new(lum_rect.min.x, lum_rect.min.y + iy as f32 * 10.0),
                                            Vec2::new(22.0, 10.5),
                                        );
                                        let col = ColorModel::from_hsl(h_cur, s_cur, factor * 100.0);
                                        painter.rect_filled(seg, CornerRadius::ZERO, col.to_color32());
                                    }
                                    painter.rect_stroke(lum_rect, CornerRadius::same(4), Stroke::new(1.0, theme.border_color), StrokeKind::Outside);

                                    if lum_resp.clicked() || lum_resp.dragged() {
                                        if let Some(pos) = lum_resp.interact_pointer_pos() {
                                            let norm_y = ((pos.y - lum_rect.min.y) / lum_rect.height()).clamp(0.0, 1.0);
                                            let l_new = ((1.0 - norm_y) * 100.0).round();
                                            hsl_local.2 = l_new;
                                            temp_c = ColorModel::from_hsl(h_cur, s_cur, l_new);

                                            rgb_local = (temp_c.r, temp_c.g, temp_c.b);
                                            let (hh, sh, vh) = temp_c.to_hsv();
                                            hsv_local = (hh.round(), sh.round(), vh.round());
                                            cmyk_local = temp_c.to_cmyk();
                                        }
                                    }

                                    p_ui.add_space(14.0);

                                    p_ui.vertical(|p_ui| {
                                        let (c_preview, _) = p_ui.allocate_exact_size(Vec2::new(215.0, 28.0), egui::Sense::hover());
                                        p_ui.painter().rect_filled(c_preview, CornerRadius::same(4), temp_c.to_color32());
                                        p_ui.painter().rect_stroke(c_preview, CornerRadius::same(4), Stroke::new(1.0, Color32::from_black_alpha(40)), StrokeKind::Outside);

                                        p_ui.add_space(6.0);

                                        egui::Grid::new("palette_controls_grid")
                                            .min_col_width(45.0)
                                            .spacing([6.0, 6.0])
                                            .show(p_ui, |g_ui| {
                                                // 1. HEX 行
                                                g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new("HEX:").strong().size(12.0).color(theme.text_primary));
                                                });
                                                let mut hex_val = temp_c.to_hex();
                                                if g_ui.add(egui::TextEdit::singleline(&mut hex_val).desired_width(155.0)).changed() {
                                                    if let Some(nc) = ColorModel::from_hex(&hex_val) {
                                                        temp_c = nc;
                                                        rgb_local = (nc.r, nc.g, nc.b);
                                                        let (hh, sh, vh) = nc.to_hsv();
                                                        if sh > 0.001 && vh > 0.001 { hsv_local.0 = hh.round(); }
                                                        hsv_local.1 = sh.round();
                                                        hsv_local.2 = vh.round();

                                                        let (hl, sl, ll) = nc.to_hsl();
                                                        if sl > 0.001 && ll > 0.001 && ll < 99.999 { hsl_local.0 = hl.round(); }
                                                        hsl_local.1 = sl.round();
                                                        hsl_local.2 = ll.round();

                                                        cmyk_local = nc.to_cmyk();
                                                    }
                                                }
                                                g_ui.end_row();

                                                // 2. 模式下拉框
                                                g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(p_t.mode_label).size(12.0).color(theme.text_secondary));
                                                });
                                                egui::ComboBox::from_id_salt("palette_mode_select")
                                                    .selected_text(match input_mode {
                                                        PaletteInputMode::Rgb => "RGB",
                                                        PaletteInputMode::Hsv => "HSV",
                                                        PaletteInputMode::Hsl => "HSL",
                                                        PaletteInputMode::Cmyk => "CMYK",
                                                    })
                                                    .width(155.0)
                                                    .show_ui(g_ui, |cb_ui| {
                                                        cb_ui.selectable_value(&mut input_mode, PaletteInputMode::Rgb, "RGB");
                                                        cb_ui.selectable_value(&mut input_mode, PaletteInputMode::Hsv, "HSV");
                                                        cb_ui.selectable_value(&mut input_mode, PaletteInputMode::Hsl, "HSL");
                                                        cb_ui.selectable_value(&mut input_mode, PaletteInputMode::Cmyk, "CMYK");
                                                    });
                                                g_ui.end_row();

                                                g_ui.spacing_mut().slider_width = 95.0;

                                                // 3. 通道联动：稳定本地交互缓存
                                                match input_mode {
                                                    PaletteInputMode::Rgb => {
                                                        let mut r = rgb_local.0;
                                                        let mut g = rgb_local.1;
                                                        let mut b = rgb_local.2;

                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.red).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let r_slider = g_ui.add(egui::Slider::new(&mut r, 0..=255).show_value(false));
                                                        let r_drag = g_ui.add(egui::DragValue::new(&mut r).range(0..=255).speed(1.0));
                                                        if r_slider.changed() || r_drag.changed() {
                                                            rgb_local.0 = r;
                                                            temp_c = ColorModel::new(rgb_local.0, rgb_local.1, rgb_local.2);
                                                            cmyk_local = temp_c.to_cmyk();
                                                        }
                                                        g_ui.end_row();

                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.green).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let g_slider = g_ui.add(egui::Slider::new(&mut g, 0..=255).show_value(false));
                                                        let g_drag = g_ui.add(egui::DragValue::new(&mut g).range(0..=255).speed(1.0));
                                                        if g_slider.changed() || g_drag.changed() {
                                                            rgb_local.1 = g;
                                                            temp_c = ColorModel::new(rgb_local.0, rgb_local.1, rgb_local.2);
                                                            cmyk_local = temp_c.to_cmyk();
                                                        }
                                                        g_ui.end_row();

                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.blue).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let b_slider = g_ui.add(egui::Slider::new(&mut b, 0..=255).show_value(false));
                                                        let b_drag = g_ui.add(egui::DragValue::new(&mut b).range(0..=255).speed(1.0));
                                                        if b_slider.changed() || b_drag.changed() {
                                                            rgb_local.2 = b;
                                                            temp_c = ColorModel::new(rgb_local.0, rgb_local.1, rgb_local.2);
                                                            cmyk_local = temp_c.to_cmyk();
                                                        }
                                                        g_ui.end_row();
                                                    }
                                                    PaletteInputMode::Hsv => {
                                                        let mut h = hsv_local.0;
                                                        let mut s = hsv_local.1;
                                                        let mut v = hsv_local.2;
                                                        let mut hsv_changed = false;

                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.hue).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let h_slider = g_ui.add(egui::Slider::new(&mut h, 0.0..=360.0).step_by(1.0).show_value(false));
                                                        let h_drag = g_ui.add(
                                                            egui::DragValue::new(&mut h)
                                                                .range(0.0..=360.0)
                                                                .speed(1.0)
                                                                .custom_formatter(|n, _| format!("{:.0}°", n.round()))
                                                                .custom_parser(|str| str.trim_end_matches('°').trim().parse::<f64>().ok()),
                                                        );
                                                        if h_slider.changed() || h_drag.changed() {
                                                            hsv_local.0 = h.round();
                                                            hsv_changed = true;
                                                        }
                                                        g_ui.end_row();

                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.sat).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let s_slider = g_ui.add(egui::Slider::new(&mut s, 0.0..=100.0).step_by(1.0).show_value(false));
                                                        let s_drag = g_ui.add(
                                                            egui::DragValue::new(&mut s)
                                                                .range(0.0..=100.0)
                                                                .speed(1.0)
                                                                .custom_formatter(|n, _| format!("{:.0}%", n.round()))
                                                                .custom_parser(|str| str.trim_end_matches('%').trim().parse::<f64>().ok()),
                                                        );
                                                        if s_slider.changed() || s_drag.changed() {
                                                            hsv_local.1 = s.round();
                                                            hsv_changed = true;
                                                        }
                                                        g_ui.end_row();

                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.val).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let v_slider = g_ui.add(egui::Slider::new(&mut v, 0.0..=100.0).step_by(1.0).show_value(false));
                                                        let v_drag = g_ui.add(
                                                            egui::DragValue::new(&mut v)
                                                                .range(0.0..=100.0)
                                                                .speed(1.0)
                                                                .custom_formatter(|n, _| format!("{:.0}%", n.round()))
                                                                .custom_parser(|str| str.trim_end_matches('%').trim().parse::<f64>().ok()),
                                                        );
                                                        if v_slider.changed() || v_drag.changed() {
                                                            hsv_local.2 = v.round();
                                                            hsv_changed = true;
                                                        }
                                                        g_ui.end_row();

                                                        if hsv_changed {
                                                            temp_c = ColorModel::from_hsv(hsv_local.0, hsv_local.1, hsv_local.2);
                                                            rgb_local = (temp_c.r, temp_c.g, temp_c.b);
                                                            cmyk_local = temp_c.to_cmyk();
                                                        }
                                                    }
                                                    PaletteInputMode::Hsl => {
                                                        let mut h = hsl_local.0;
                                                        let mut s = hsl_local.1;
                                                        let mut l = hsl_local.2;
                                                        let mut hsl_changed = false;

                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.hue).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let h_slider = g_ui.add(egui::Slider::new(&mut h, 0.0..=360.0).step_by(1.0).show_value(false));
                                                        let h_drag = g_ui.add(
                                                            egui::DragValue::new(&mut h)
                                                                .range(0.0..=360.0)
                                                                .speed(1.0)
                                                                .custom_formatter(|n, _| format!("{:.0}°", n.round()))
                                                                .custom_parser(|str| str.trim_end_matches('°').trim().parse::<f64>().ok()),
                                                        );
                                                        if h_slider.changed() || h_drag.changed() {
                                                            hsl_local.0 = h.round();
                                                            hsl_changed = true;
                                                        }
                                                        g_ui.end_row();

                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.sat).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let s_slider = g_ui.add(egui::Slider::new(&mut s, 0.0..=100.0).step_by(1.0).show_value(false));
                                                        let s_drag = g_ui.add(
                                                            egui::DragValue::new(&mut s)
                                                                .range(0.0..=100.0)
                                                                .speed(1.0)
                                                                .custom_formatter(|n, _| format!("{:.0}%", n.round()))
                                                                .custom_parser(|str| str.trim_end_matches('%').trim().parse::<f64>().ok()),
                                                        );
                                                        if s_slider.changed() || s_drag.changed() {
                                                            hsl_local.1 = s.round();
                                                            hsl_changed = true;
                                                        }
                                                        g_ui.end_row();

                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.lit).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let l_slider = g_ui.add(egui::Slider::new(&mut l, 0.0..=100.0).step_by(1.0).show_value(false));
                                                        let l_drag = g_ui.add(
                                                            egui::DragValue::new(&mut l)
                                                                .range(0.0..=100.0)
                                                                .speed(1.0)
                                                                .custom_formatter(|n, _| format!("{:.0}%", n.round()))
                                                                .custom_parser(|str| str.trim_end_matches('%').trim().parse::<f64>().ok()),
                                                        );
                                                        if l_slider.changed() || l_drag.changed() {
                                                            hsl_local.2 = l.round();
                                                            hsl_changed = true;
                                                        }
                                                        g_ui.end_row();

                                                        if hsl_changed {
                                                            temp_c = ColorModel::from_hsl(hsl_local.0, hsl_local.1, hsl_local.2);
                                                            rgb_local = (temp_c.r, temp_c.g, temp_c.b);
                                                            cmyk_local = temp_c.to_cmyk();
                                                        }
                                                    }
                                                    PaletteInputMode::Cmyk => {
                                                        let mut c = cmyk_local.0;
                                                        let mut m = cmyk_local.1;
                                                        let mut y = cmyk_local.2;
                                                        let mut k = cmyk_local.3;
                                                        let mut cmyk_changed = false;

                                                        // --- Cyan ---
                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.cyan).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let c_slider = g_ui.add(egui::Slider::new(&mut c, 0.0..=100.0).step_by(1.0).show_value(false));
                                                        let c_drag = g_ui.add(
                                                            egui::DragValue::new(&mut c)
                                                                .range(0.0..=100.0)
                                                                .speed(1.0)
                                                                .custom_formatter(|n, _| format!("{:.0}%", n.round()))
                                                                .custom_parser(|s| s.trim_end_matches('%').trim().parse::<f64>().ok()),
                                                        );
                                                        if c_slider.changed() || c_drag.changed() {
                                                            cmyk_local.0 = c.round();
                                                            cmyk_changed = true;
                                                        }
                                                        g_ui.end_row();

                                                        // --- Magenta ---
                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.magenta).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let m_slider = g_ui.add(egui::Slider::new(&mut m, 0.0..=100.0).step_by(1.0).show_value(false));
                                                        let m_drag = g_ui.add(
                                                            egui::DragValue::new(&mut m)
                                                                .range(0.0..=100.0)
                                                                .speed(1.0)
                                                                .custom_formatter(|n, _| format!("{:.0}%", n.round()))
                                                                .custom_parser(|s| s.trim_end_matches('%').trim().parse::<f64>().ok()),
                                                        );
                                                        if m_slider.changed() || m_drag.changed() {
                                                            cmyk_local.1 = m.round();
                                                            cmyk_changed = true;
                                                        }
                                                        g_ui.end_row();

                                                        // --- Yellow ---
                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.yellow).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let y_slider = g_ui.add(egui::Slider::new(&mut y, 0.0..=100.0).step_by(1.0).show_value(false));
                                                        let y_drag = g_ui.add(
                                                            egui::DragValue::new(&mut y)
                                                                .range(0.0..=100.0)
                                                                .speed(1.0)
                                                                .custom_formatter(|n, _| format!("{:.0}%", n.round()))
                                                                .custom_parser(|s| s.trim_end_matches('%').trim().parse::<f64>().ok()),
                                                        );
                                                        if y_slider.changed() || y_drag.changed() {
                                                            cmyk_local.2 = y.round();
                                                            cmyk_changed = true;
                                                        }
                                                        g_ui.end_row();

                                                        // --- Black ---
                                                        g_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(p_t.black).size(12.0).color(theme.text_secondary));
                                                        });
                                                        let k_slider = g_ui.add(egui::Slider::new(&mut k, 0.0..=100.0).step_by(1.0).show_value(false));
                                                        let k_drag = g_ui.add(
                                                            egui::DragValue::new(&mut k)
                                                                .range(0.0..=100.0)
                                                                .speed(1.0)
                                                                .custom_formatter(|n, _| format!("{:.0}%", n.round()))
                                                                .custom_parser(|s| s.trim_end_matches('%').trim().parse::<f64>().ok()),
                                                        );
                                                        if k_slider.changed() || k_drag.changed() {
                                                            cmyk_local.3 = k.round();
                                                            cmyk_changed = true;
                                                        }
                                                        g_ui.end_row();

                                                        if cmyk_changed {
                                                            temp_c = ColorModel::from_cmyk(cmyk_local.0, cmyk_local.1, cmyk_local.2, cmyk_local.3);
                                                            rgb_local = (temp_c.r, temp_c.g, temp_c.b);
                                                        }
                                                    }
                                                }
                                            });
                                    });
                                });

                                p_ui.add_space(10.0);

                                // 基本颜色阵列
                                p_ui.horizontal(|p_ui| {
                                    p_ui.add_space(10.0);
                                    p_ui.label(RichText::new(p_t.basic_colors).strong().size(12.5).color(theme.text_primary));
                                });

                                p_ui.add_space(4.0);

                                p_ui.horizontal(|p_ui| {
                                    p_ui.add_space(10.0);
                                    egui::Grid::new("fluent_swatches_grid").spacing([8.0, 7.0]).show(p_ui, |g_ui| {
                                        for (idx, meta) in BASIC_SWATCHES_META.iter().enumerate() {
                                            let col = ColorModel::new(meta.rgb.0, meta.rgb.1, meta.rgb.2);
                                            let (s_rect, s_resp) = g_ui.allocate_exact_size(Vec2::new(18.0, 18.0), egui::Sense::click());
                                            let center = s_rect.center();

                                            g_ui.painter().circle_filled(center, 9.0, col.to_color32());
                                            g_ui.painter().circle_stroke(center, 9.0, Stroke::new(1.0, Color32::from_black_alpha(25)));

                                            let hover_name = match cur_lang {
                                                Language::Zh => meta.name_zh,
                                                Language::En => meta.name_en,
                                            };
                                            let s_resp = s_resp.on_hover_text(hover_name);

                                            if s_resp.clicked() {
                                                temp_c = col;
                                                rgb_local = (col.r, col.g, col.b);
                                                let (hh, sh, vh) = col.to_hsv();
                                                hsv_local = (hh.round(), sh.round(), vh.round());
                                                let (hl, sl, ll) = col.to_hsl();
                                                hsl_local = (hl.round(), sl.round(), ll.round());
                                                cmyk_local = col.to_cmyk();
                                            }

                                            if (idx + 1) % 10 == 0 {
                                                g_ui.end_row();
                                            }
                                        }
                                    });
                                });

                                p_ui.add_space(12.0);
                                p_ui.separator();
                                p_ui.add_space(6.0);

                                p_ui.horizontal(|p_ui| {
                                    p_ui.add_space(10.0);

                                    let ok_btn = egui::Button::new(RichText::new(p_t.ok_btn).size(13.0).color(Color32::WHITE).strong())
                                        .fill(Color32::from_rgb(0, 103, 192))
                                        .corner_radius(CornerRadius::same(5))
                                        .min_size(Vec2::new(240.0, 32.0));

                                    if p_ui.add(ok_btn).clicked() {
                                        apply_color = true;
                                        close_dialog = true;
                                    }

                                    p_ui.add_space(10.0);

                                    let cancel_btn = egui::Button::new(RichText::new(p_t.cancel_btn).size(13.0).color(theme.text_primary))
                                        .fill(theme.btn_bg)
                                        .stroke(Stroke::new(1.0, theme.btn_border))
                                        .corner_radius(CornerRadius::same(5))
                                        .min_size(Vec2::new(240.0, 32.0));

                                    if p_ui.add(cancel_btn).clicked() {
                                        close_dialog = true;
                                    }
                                });
                            });
                    });

                    self.palette_input_mode = input_mode;
                    self.temp_palette_color = temp_c;
                    self.rgb_cache = rgb_local;
                    self.hsv_cache = hsv_local;
                    self.hsl_cache = hsl_local;
                    self.cmyk_cache = cmyk_local;

                    if apply_color {
                        self.set_color(temp_c);
                    }

                    if close_dialog {
                        self.show_palette_window = false;
                    }
                }
            }
        }
    }
}

impl ChromaApp {
    fn render_editable_card(&mut self, ui: &mut egui::Ui, title: &str, bound_text: &mut String, theme: ThemeColors) -> bool {
        let card_width = 335.0;
        let card_height = 42.0;
        let mut changed = false;

        let (rect, _) = ui.allocate_exact_size(Vec2::new(card_width, card_height), egui::Sense::hover());

        ui.painter().rect_filled(rect, CornerRadius::same(6), theme.card_bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0, theme.card_border),
            StrokeKind::Outside,
        );

        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child_ui.horizontal_centered(|ui| {
            ui.add_space(10.0);
            ui.label(
                RichText::new(title)
                    .color(theme.text_secondary)
                    .size(11.5)
                    .strong(),
            );

            ui.add_space(8.0);

            let res = ui.add(
                egui::TextEdit::singleline(bound_text)
                    .font(egui::FontId::monospace(13.0))
                    .text_color(theme.text_primary)
                    .frame(egui::Frame::NONE)
                    .desired_width(205.0),
            );
            if res.changed() {
                match title {
                    "HEX" => self.hex_input = bound_text.clone(),
                    "RGB" => self.rgb_input = bound_text.clone(),
                    "HSL" => self.hsl_input = bound_text.clone(),
                    "HSV" => self.hsv_input = bound_text.clone(),
                    "CMYK" => self.cmyk_input = bound_text.clone(),
                    _ => {}
                }
                changed = true;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                let (btn_rect, btn_resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), egui::Sense::click());

                let painter = ui.painter();
                let icon_color = if btn_resp.hovered() {
                    Color32::from_rgb(0, 120, 240)
                } else {
                    theme.text_secondary
                };

                let back_doc = Rect::from_min_size(btn_rect.min + Vec2::new(6.0, 4.0), Vec2::new(10.0, 12.0));
                painter.rect_stroke(back_doc, CornerRadius::same(2), Stroke::new(1.2, icon_color), StrokeKind::Outside);

                let front_doc = Rect::from_min_size(btn_rect.min + Vec2::new(3.0, 7.0), Vec2::new(10.0, 12.0));
                painter.rect_filled(front_doc, CornerRadius::same(2), theme.card_bg);
                painter.rect_stroke(front_doc, CornerRadius::same(2), Stroke::new(1.2, icon_color), StrokeKind::Outside);

                if btn_resp.clicked() {
                    let mut clip = Clipboard::new().unwrap();
                    clip.set_text(bound_text.to_string()).unwrap();
                    let t = get_text(self.lang);
                    self.toast_msg = Some((format!("{} ({})", t.copied, bound_text), std::time::Instant::now()));
                }
            });
        });

        changed
    }
}