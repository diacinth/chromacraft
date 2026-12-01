#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use arboard::Clipboard;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2};
use std::collections::VecDeque;

#[cfg(windows)]
use windows_sys::Win32::Foundation::POINT;
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PickedColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl PickedColor {
    pub fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn to_rgb(&self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    pub fn to_hsl(&self) -> String {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;

        let mut h = 0.0;
        if delta != 0.0 {
            if max == r {
                h = 60.0 * (((g - b) / delta) % 6.0);
            } else if max == g {
                h = 60.0 * (((b - r) / delta) + 2.0);
            } else {
                h = 60.0 * (((r - g) / delta) + 4.0);
            }
        }
        if h < 0.0 {
            h += 360.0;
        }

        let l = (max + min) / 2.0;
        let s = if delta == 0.0 {
            0.0
        } else {
            delta / (1.0 - (2.0 * l - 1.0).abs())
        };

        format!("hsl({:.0}, {:.0}%, {:.0}%)", h, s * 100.0, l * 100.0)
    }

    pub fn to_color32(&self) -> Color32 {
        Color32::from_rgb(self.r, self.g, self.b)
    }

    /// 生成明暗梯度的色块（用于左侧条带）
    pub fn tint(&self, factor: f32) -> Color32 {
        let r = (self.r as f32 * factor).clamp(0.0, 255.0) as u8;
        let g = (self.g as f32 * factor).clamp(0.0, 255.0) as u8;
        let b = (self.b as f32 * factor).clamp(0.0, 255.0) as u8;
        Color32::from_rgb(r, g, b)
    }
}

#[derive(PartialEq)]
enum AppMode {
    Picking,
    Detail,
}

struct ColorPickerApp {
    mode: AppMode,
    current_color: PickedColor,
    history: VecDeque<PickedColor>,
    toast_msg: Option<(String, std::time::Instant)>,
}

impl Default for ColorPickerApp {
    fn default() -> Self {
        let initial = PickedColor::new(10, 86, 135);
        let mut history = VecDeque::new();
        // 初始化一些优雅的预设历史颜色
        history.push_back(initial);
        history.push_back(PickedColor::new(230, 240, 250));
        history.push_back(PickedColor::new(245, 237, 218));
        history.push_back(PickedColor::new(255, 255, 255));
        history.push_back(PickedColor::new(210, 210, 212));
        history.push_back(PickedColor::new(245, 140, 235));

        Self {
            mode: AppMode::Picking,
            current_color: initial,
            history,
            toast_msg: None,
        }
    }
}

fn get_screen_pixel() -> (i32, i32, PickedColor) {
    #[cfg(windows)]
    unsafe {
        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);
        let hdc = GetDC(std::ptr::null_mut());
        let color_ref = GetPixel(hdc, pt.x, pt.y);
        ReleaseDC(std::ptr::null_mut(), hdc);

        let r = (color_ref & 0x000000ff) as u8;
        let g = ((color_ref & 0x0000ff00) >> 8) as u8;
        let b = ((color_ref & 0x00ff0000) >> 16) as u8;

        (pt.x, pt.y, PickedColor::new(r, g, b))
    }
    #[cfg(not(windows))]
    (0, 0, PickedColor::new(10, 86, 135))
}

fn is_left_mouse_clicked() -> bool {
    #[cfg(windows)]
    unsafe {
        (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0
    }
    #[cfg(not(windows))]
    false
}

impl eframe::App for ColorPickerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        let bg_color = Color32::from_rgb(240, 244, 249);
        let border_color = Color32::from_rgb(218, 226, 236);

        ctx.set_visuals(egui::Visuals::light());

        match self.mode {
            AppMode::Picking => {
                ctx.request_repaint();

                let (mouse_x, mouse_y, color) = get_screen_pixel();
                self.current_color = color;

                // 取色悬浮气泡：无边框小药丸
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(145.0, 48.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                    mouse_x as f32 + 18.0,
                    mouse_y as f32 + 18.0,
                )));

                // 绘制背景（使用 clone 出来的 painter，避免对 ui 的借用冲突）
                let painter = ui.painter().clone();
                let rect = ui.available_rect_before_wrap();
                painter.rect_filled(rect, CornerRadius::same(10), Color32::WHITE);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(10),
                    Stroke::new(1.0, border_color),
                    StrokeKind::Outside,
                );

                ui.horizontal_centered(|ui| {
                    ui.add_space(8.0);
                    let (color_rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), egui::Sense::hover());
                    ui.painter().rect_filled(color_rect, CornerRadius::same(6), color.to_color32());
                    ui.painter().rect_stroke(
                        color_rect,
                        CornerRadius::same(6),
                        Stroke::new(1.0, Color32::from_black_alpha(40)),
                        StrokeKind::Outside,
                    );

                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(color.to_hex().to_uppercase())
                            .font(egui::FontId::monospace(15.0))
                            .color(Color32::from_rgb(30, 30, 35))
                            .strong(),
                    );
                });

                if is_left_mouse_clicked() {
                    if !self.history.contains(&color) {
                        if self.history.len() >= 6 {
                            self.history.pop_back();
                        }
                        self.history.push_front(color);
                    }
                    self.mode = AppMode::Detail;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(380.0, 340.0)));
                }
            }

            AppMode::Detail => {
                let painter = ui.painter().clone();
                painter.rect_filled(ui.available_rect_before_wrap(), CornerRadius::ZERO, bg_color);

                ui.vertical(|ui| {
                    ui.add_space(8.0);

                    // ================= 顶部操作栏与历史纪录 =================
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);

                        let pick_btn = egui::Button::new(
                            RichText::new("🖌 Pick")
                                .size(13.0)
                                .color(Color32::from_rgb(20, 20, 20)),
                        )
                        .corner_radius(CornerRadius::same(6))
                        .fill(Color32::WHITE)
                        .stroke(Stroke::new(1.0, border_color));

                        if ui.add(pick_btn).clicked() {
                            self.mode = AppMode::Picking;
                        }

                        ui.add_space(12.0);

                        let mut selected_history = None;
                        for hist in &self.history {
                            let (rect, response) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), egui::Sense::click());
                            let is_current = *hist == self.current_color;

                            ui.painter().circle_filled(rect.center(), 10.0, hist.to_color32());
                            ui.painter().circle_stroke(
                                rect.center(),
                                10.0,
                                Stroke::new(1.0, Color32::from_black_alpha(30)),
                            );

                            if is_current {
                                ui.painter().circle_stroke(
                                    rect.center(),
                                    13.0,
                                    Stroke::new(2.5, Color32::from_rgb(0, 102, 204)),
                                );
                            }

                            if response.clicked() {
                                selected_history = Some(*hist);
                            }
                        }

                        if let Some(color) = selected_history {
                            self.current_color = color;
                        }
                    });

                    ui.add_space(12.0);

                    // ================= 核心展示区 =================
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);

                        // 左侧 5 段渐变条
                        let bar_width = 24.0;
                        let bar_height = 200.0;
                        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_width, bar_height), egui::Sense::hover());

                        let factors = [1.3, 1.1, 1.0, 0.75, 0.45];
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

                        ui.add_space(10.0);

                        // 右侧属性卡片列表
                        ui.vertical(|ui| {
                            self.render_color_card(ui, "HEX", &self.current_color.to_hex());
                            ui.add_space(8.0);
                            self.render_color_card(ui, "RGB", &self.current_color.to_rgb());
                            ui.add_space(8.0);
                            self.render_color_card(ui, "HSL", &self.current_color.to_hsl());
                        });
                    });

                    // 底部 Toast 复制提示
                    if let Some((ref msg, time)) = self.toast_msg {
                        if time.elapsed().as_secs_f32() < 2.0 {
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.add_space(16.0);
                                ui.label(
                                    RichText::new(format!("✓ {msg}"))
                                        .color(Color32::from_rgb(16, 124, 65))
                                        .size(13.0),
                                );
                            });
                        } else {
                            self.toast_msg = None;
                        }
                    }
                });
            }
        }
    }
}

impl ColorPickerApp {
    fn render_color_card(&mut self, ui: &mut egui::Ui, title: &str, value: &str) {
        let card_width = 280.0;
        let card_height = 46.0;

        let (rect, _) = ui.allocate_exact_size(Vec2::new(card_width, card_height), egui::Sense::hover());

        ui.painter().rect_filled(rect, CornerRadius::same(6), Color32::WHITE);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0, Color32::from_rgb(228, 232, 238)),
            StrokeKind::Outside,
        );

        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child_ui.horizontal_centered(|ui| {
            ui.add_space(12.0);
            ui.label(
                RichText::new(title)
                    .color(Color32::from_rgb(110, 115, 125))
                    .size(12.0)
                    .strong(),
            );

            ui.add_space(12.0);

            ui.label(
                RichText::new(value)
                    .color(Color32::from_rgb(30, 30, 35))
                    .size(14.0),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(10.0);
                let copy_btn = egui::Button::new(
                    RichText::new("❐")
                        .size(16.0)
                        .color(Color32::from_rgb(90, 95, 105)),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE);

                if ui.add(copy_btn).clicked() {
                    let mut clip = Clipboard::new().unwrap();
                    clip.set_text(value.to_string()).unwrap();
                    self.toast_msg = Some((format!("已复制 {value}"), std::time::Instant::now()));
                }
            });
        });
    }
}

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_always_on_top()
            .with_decorations(false)
            .with_inner_size([145.0, 48.0])
            .with_title("Color Picker"),
        ..Default::default()
    };

    eframe::run_native(
        "Color Picker",
        options,
        Box::new(|_cc| Ok(Box::new(ColorPickerApp::default()))),
    )
}