use crate::app::{AppMode, ChromaApp};
use crate::color::ColorModel;
use crate::screen::ScreenTracker;
use crate::theme::ThemeColors;
use crate::ui::calculate_safe_window_pos;
use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, RichText, Stroke, StrokeKind, Vec2, ViewportCommand,
};

pub fn render_loupe_view(app: &mut ChromaApp, ui: &mut egui::Ui, theme: ThemeColors) {
    let ctx = ui.ctx().clone();

    // Wayland session: XWayland capture is all-black; use the system-native
    // PickColor instead. Must run before the visibility check: the window is
    // transparent while waiting but results still need polling.
    #[cfg(target_os = "linux")]
    if crate::screen::wayland_session::is_wayland() {
        // Only call at pick startup; calling again while waiting would reset
        // the startup grace period
        if app.pick_start_time.is_none() {
            crate::ui::events::start_picking_mode(app, &ctx);
        }
        crate::ui::frozen::render_wayland_picking(app, ui, theme);
        return;
    }

    // Window hidden (ESC from the initial pick returns to the tray): return
    // immediately. Never reinstall hooks/grabs here — that would swallow
    // global input in the background and freeze the desktop. Also skip
    // request_repaint so the background heartbeat throttling takes effect.
    if !app.window_visible {
        return;
    }

    // macOS without Screen Recording permission: captures only show the
    // wallpaper, so picking would be wrong. Do not enter picking (no hooks);
    // return to the detail page which shows the permission banner.
    #[cfg(target_os = "macos")]
    if !crate::screen::screen_capture_permission::is_granted() {
        app.mode = AppMode::Detail;
        app.window_visible = true;
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        return;
    }

    ctx.request_repaint();

    // Ensure the hook is installed while picking (idempotent): covers entry
    // paths that bypass start_picking_mode (first launch, detail-page pick
    // button). Window click-through is enabled only once the hook is ready.
    #[cfg(target_os = "windows")]
    {
        crate::screen::mouse_hook::start();
        let hook_ready = crate::screen::mouse_hook::is_active();
        ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(hook_ready));
    }
    // Non-Windows: no window click-through (restoring input after X11
    // passthrough is unreliable); the X11 active grab intercepts left clicks
    // instead, so clicks never reach windows below (same as the Windows hook)
    #[cfg(target_os = "linux")]
    crate::screen::mouse_grab::start();
    // macOS: CGEventTap intercepts clicks/wheel (needs Accessibility
    // permission; without it is_active=false and picking falls back to
    // polling + native egui input)
    #[cfg(target_os = "macos")]
    crate::screen::macos_hook::start();

    // ESC detection
    if check_escape(app, ui, &ctx) {
        return;
    }

    // Wheel zoom (sampling radius 1..=7, fixed window with finer cells) and
    // 1px arrow-key nudging
    handle_zoom_scroll(app, ui);
    handle_arrow_nudge(app);

    // Capture screen pixels; on failure (lock screen / secure desktop /
    // broken connection) keep the previous color, draw a warning overlay and
    // block confirming so garbage data is never picked
    let radius = app.loupe_radius;
    let (mouse_x, mouse_y, matrix, capture_ok) = ScreenTracker::get_cursor_pixel_matrix(radius);
    let center_color = if capture_ok {
        let idx = radius as usize;
        // Normal picking: the preview writes current_color live;
        // WCAG background mode previews only, confirming writes wcag_bg
        if !app.wcag_bg_pick_active {
            app.current_color = matrix[idx][idx];
        }
        matrix[idx][idx]
    } else {
        app.current_color
    };

    // Follow the cursor with edge-flip protection
    let screen_size = ctx.input(|i| {
        if let Some(mon_size) = i.viewport().monitor_size {
            (mon_size.x, mon_size.y)
        } else if let Some(rect) = i.raw.screen_rect {
            (rect.width(), rect.height())
        } else {
            (1920.0, 1080.0)
        }
    });
    let loupe_size = (126.0, 152.0);

    let safe_pos = calculate_safe_window_pos(
        (mouse_x, mouse_y),
        loupe_size,
        screen_size,
        22.0, // margin from the cursor
    );

    // Send viewport commands only on change: resending identical
    // InnerSize/OuterPosition every frame makes the window jitter on X11.
    // The cache is cleared on pick entry/exit, so the first frame always sends.
    let rect = (safe_pos, Vec2::new(loupe_size.0, loupe_size.1));
    if app.last_loupe_rect != Some(rect) {
        app.last_loupe_rect = Some(rect);
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(rect.1));
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(rect.0));
    }

    // Draw the loupe frame and pixel grid
    draw_loupe_container(ui, theme);
    draw_pixel_grid(ui, &matrix, radius, theme);
    draw_color_footer(ui, center_color, app.is_dark_mode(), theme, radius);
    if !capture_ok {
        draw_capture_warning(ui, app);
        return;
    }

    // Click-to-confirm (also computes a safe on-screen position for the detail panel)
    check_color_picked(app, ui, center_color, (mouse_x, mouse_y), screen_size, &ctx);
}

/// Wheel adjusts the sampling radius: up +1 (more pixels, finer cells),
/// down -1. With Windows passthrough / X11 grab / macOS tap the window gets
/// no egui wheel events, so notches come from the interception layer;
/// native egui wheel is the fallback when interception is not ready
/// (the main path on macOS without Accessibility permission).
fn handle_zoom_scroll(app: &mut ChromaApp, ui: &egui::Ui) {
    #[allow(unused_mut)]
    let mut steps = 0i32;
    #[cfg(target_os = "windows")]
    {
        steps += crate::screen::mouse_hook::take_scroll();
    }
    #[cfg(target_os = "linux")]
    {
        steps += crate::screen::mouse_grab::take_scroll();
    }
    #[cfg(target_os = "macos")]
    {
        steps += crate::screen::macos_hook::take_scroll();
    }
    // Native egui wheel fallback (reachable when the interception layer is
    // not ready and the window is not click-through). Aggregate raw
    // MouseWheel events: count one notch per frame so smoothed deltas cannot
    // apply the same scroll multiple times across frames.
    let egui_delta: f32 = ui.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                _ => None,
            })
            .sum()
    });
    if egui_delta != 0.0 {
        steps += if egui_delta > 0.0 { 1 } else { -1 };
    }
    if steps != 0 {
        let new_radius = (app.loupe_radius + steps).clamp(1, 7);
        if new_radius != app.loupe_radius {
            app.loupe_radius = new_radius;
            app.save_config();
        }
    }
}

/// Arrow keys nudge by 1px via a real cursor warp (what you see is what you
/// pick). First press steps immediately; holding repeats every 50ms after a
/// 250ms delay (matching the heartbeat).
fn handle_arrow_nudge(app: &mut ChromaApp) {
    let (dx, dy) = ScreenTracker::arrow_key_deltas();
    if dx == 0 && dy == 0 {
        app.arrow_repeat_at = None;
        return;
    }
    let now = std::time::Instant::now();
    let due = app.arrow_repeat_at.map(|t| now >= t).unwrap_or(true);
    if due {
        ScreenTracker::warp_cursor(dx, dy);
        let delay = if app.arrow_repeat_at.is_none() { 250 } else { 50 };
        app.arrow_repeat_at = Some(now + std::time::Duration::from_millis(delay));
    }
}

/// Warning overlay on capture failure (drawn last, covering grid and value)
fn draw_capture_warning(ui: &mut egui::Ui, app: &ChromaApp) {
    let rect = ui.max_rect();
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), Color32::from_black_alpha(170));
    let t = crate::i18n::get_text(app.lang);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        t.capture_failed,
        egui::FontId::proportional(12.0),
        Color32::from_rgb(255, 170, 60),
    );
}

fn check_escape(app: &mut ChromaApp, ui: &mut egui::Ui, ctx: &egui::Context) -> bool {
    let egui_esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
    // Linux: prefer evdev hardware events (never miss short presses); keymap
    // polling is only the fallback without permission
    #[cfg(target_os = "linux")]
    let global_esc = crate::screen::mouse_grab::take_esc() || ScreenTracker::is_escape_pressed();
    #[cfg(not(target_os = "linux"))]
    let global_esc = ScreenTracker::is_escape_pressed();
    if global_esc || egui_esc {
        #[cfg(target_os = "windows")]
        {
            crate::screen::mouse_hook::stop();
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
        }
        #[cfg(target_os = "linux")]
        crate::screen::mouse_grab::stop();
        #[cfg(target_os = "macos")]
        crate::screen::macos_hook::stop();
        // Cancelling background picking: keep the previous background color
        app.wcag_bg_pick_active = false;
        // Returning to the detail window changes size/position: invalidate
        // the loupe rect cache
        app.last_loupe_rect = None;
        if app.initial_launch {
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            app.window_visible = false;
            return true;
        }
        app.mode = AppMode::Detail;
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
        return true;
    }
    false
}

fn draw_loupe_container(ui: &mut egui::Ui, theme: ThemeColors) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(rect, CornerRadius::same(10), theme.card_bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.2, Color32::from_rgb(0, 120, 240)),
        StrokeKind::Outside,
    );
}

fn draw_pixel_grid(ui: &mut egui::Ui, matrix: &[Vec<ColorModel>], radius: i32, theme: ThemeColors) {
    ui.vertical_centered(|ui| {
        ui.add_space(8.0);
        let grid_size = 98.0;
        let side = (radius * 2 + 1) as usize;
        let (grid_rect, _) = ui.allocate_exact_size(Vec2::new(grid_size, grid_size), egui::Sense::hover());
        let cell_w = grid_size / side as f32;

        for (r, row_cells) in matrix.iter().enumerate().take(side) {
            for (c, cell) in row_cells.iter().enumerate().take(side) {
                let cell_rect = Rect::from_min_size(
                    Pos2::new(grid_rect.min.x + c as f32 * cell_w, grid_rect.min.y + r as f32 * cell_w),
                    Vec2::new(cell_w, cell_w),
                );
                ui.painter().rect_filled(cell_rect, CornerRadius::ZERO, cell.to_color32());
                ui.painter().rect_stroke(
                    cell_rect,
                    CornerRadius::ZERO,
                    Stroke::new(0.6, Color32::from_black_alpha(45)),
                    StrokeKind::Inside,
                );
            }
        }

        // Center-cell crosshair highlight
        let center = radius as f32;
        let center_cell = Rect::from_min_size(
            Pos2::new(grid_rect.min.x + center * cell_w, grid_rect.min.y + center * cell_w),
            Vec2::new(cell_w, cell_w),
        );
        ui.painter().rect_stroke(center_cell.expand(1.0), CornerRadius::ZERO, Stroke::new(1.5, Color32::BLACK), StrokeKind::Outside);
        ui.painter().rect_stroke(center_cell, CornerRadius::ZERO, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
        ui.painter().rect_stroke(grid_rect, CornerRadius::same(3), Stroke::new(1.0, theme.border_color), StrokeKind::Outside);
    });
}

fn draw_color_footer(ui: &mut egui::Ui, color: ColorModel, is_dark: bool, theme: ThemeColors, radius: i32) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
        ui.painter().rect_filled(dot_rect, CornerRadius::same(3), color.to_color32());

        let dot_border = if is_dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 70)
        } else {
            Color32::from_black_alpha(50)
        };
        ui.painter().rect_stroke(dot_rect, CornerRadius::same(3), Stroke::new(1.0, dot_border), StrokeKind::Outside);

        ui.add_space(6.0);
        ui.label(
            RichText::new(color.to_hex().to_lowercase())
                .font(egui::FontId::monospace(13.0))
                .strong()
                .color(theme.text_primary),
        );

        // Sampling-size hint (instant wheel feedback; digits need no translation)
        ui.add_space(5.0);
        let side = radius * 2 + 1;
        ui.label(
            RichText::new(format!("{side}×{side}"))
                .font(egui::FontId::monospace(10.0))
                .color(theme.text_secondary),
        );
    });
}

fn check_color_picked(
    app: &mut ChromaApp,
    ui: &mut egui::Ui,
    center_color: ColorModel,
    cursor: (i32, i32),
    screen_size: (f32, f32),
    ctx: &egui::Context,
) {
    let is_ready = app.pick_start_time
        .map(|t| t.elapsed().as_millis() > 200)
        .unwrap_or(true);

    // Windows: prefer the hook-intercepted left click (no click-through);
    // fall back to polling while the hook is not ready so picking still works
    #[cfg(target_os = "windows")]
    let clicked = {
        let hook_click = crate::screen::mouse_hook::try_recv_click().ok();
        if !is_ready {
            // Drop clicks during the startup grace period
            false
        } else if hook_click.is_some() {
            true
        } else if !crate::screen::mouse_hook::is_active() {
            // Fallback while the hook is installing/failed (no passthrough yet)
            ScreenTracker::is_left_clicked()
                || ui.input(|i| i.pointer.primary_clicked() || i.pointer.any_click())
        } else {
            false
        }
    };

    // Other platforms: prefer clicks reported by the interception layer (no
    // click-through); fall back to polling when interception is not in effect
    // (Linux Wayland; macOS without Accessibility permission)
    #[cfg(not(target_os = "windows"))]
    let clicked = {
        #[cfg(target_os = "linux")]
        {
            let grab_click = crate::screen::mouse_grab::try_recv_click();
            if !is_ready {
                // Drop clicks during the startup grace period
                false
            } else if grab_click.is_some() {
                true
            } else if !crate::screen::mouse_grab::is_active() {
                ScreenTracker::is_left_clicked()
                    || ui.input(|i| i.pointer.primary_clicked() || i.pointer.any_click())
            } else {
                false
            }
        }
        #[cfg(target_os = "macos")]
        {
            // macOS: prefer the tap-intercepted left click (no click-through);
            // without permission/readiness fall back to polling + egui input
            // (clicks then pass through to windows below)
            let tap_click = crate::screen::macos_hook::try_recv_click().ok();
            if !is_ready {
                // Drop clicks during the startup grace period
                false
            } else if tap_click.is_some() {
                true
            } else if !crate::screen::macos_hook::is_active() {
                ScreenTracker::is_left_clicked()
                    || ui.input(|i| i.pointer.primary_clicked() || i.pointer.any_click())
            } else {
                false
            }
        }
    };

    if clicked {
        #[cfg(target_os = "windows")]
        {
            crate::screen::mouse_hook::stop();
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
        }
        #[cfg(target_os = "linux")]
        crate::screen::mouse_grab::stop();
        #[cfg(target_os = "macos")]
        crate::screen::macos_hook::stop();
        // WCAG background mode: confirming writes only the comparison
        // background, never the current color / history / auto-copy
        if app.wcag_bg_pick_active {
            app.wcag_bg_pick_active = false;
            app.wcag_bg = center_color;
            app.save_config();
        } else {
            app.set_color(center_color);
            app.auto_copy_picked();
        }
        app.initial_launch = false;
        app.mode = AppMode::Detail;
        app.pick_start_time = None;
        app.last_loupe_rect = None;

        let detail_size = app.detail_window_size();
        let safe_detail_pos = calculate_safe_window_pos(
            cursor,
            (detail_size.x, detail_size.y),
            screen_size,
            16.0,
        );

        ctx.send_viewport_cmd(ViewportCommand::InnerSize(detail_size));
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(safe_detail_pos));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }
}