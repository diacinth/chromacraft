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

    // Wayland 会话：XWayland 抓屏全黑，改走系统原生 PickColor 取色。
    // 必须先于窗口可见性检查：取色等待期窗口透明隐形仍需轮询结果
    #[cfg(target_os = "linux")]
    if crate::screen::wayland_session::is_wayland() {
        // 仅在取色态启动阶段调用；等待结果期间不能重复调用（会重置启动保护期）
        if app.pick_start_time.is_none() {
            crate::ui::events::start_picking_mode(app, &ctx);
        }
        crate::ui::frozen::render_wayland_picking(app, ui, theme);
        return;
    }

    // 窗口隐藏（初始取色态按 ESC 退回托盘）时直接返回：
    // 绝不能重装钩子/重新抓取指针，否则后台吞掉全局键鼠导致桌面假死；
    // 也不发 request_repaint，让心跳降频在后台真正生效
    if !app.window_visible {
        return;
    }

    // macOS 未获屏幕录制权限：截到的只是壁纸，取色必然错误。
    // 不进入取色态（不装钩子），退回详情页展示授权引导横幅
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

    // 取色态下确保钩子已安装（幂等）：覆盖首次启动、详情窗取色按钮等
    // 不经 start_picking_mode 的进入路径；钩子就绪后才开启窗口鼠标穿透
    #[cfg(target_os = "windows")]
    {
        crate::screen::mouse_hook::start();
        let hook_ready = crate::screen::mouse_hook::is_active();
        ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(hook_ready));
    }
    // 非 Windows：不启用窗口穿透（X11 穿透恢复后输入永久失效），
    // 改用 X11 主动抓取拦截左键，点击不会下发到下层窗口（同 Windows 钩子方案）
    #[cfg(target_os = "linux")]
    crate::screen::mouse_grab::start();

    // 1. ESC 检测
    if check_escape(app, ui, &ctx) {
        return;
    }

    // 3. 抓取屏幕像素；失败（锁屏/安全桌面/连接异常）时保留上一帧颜色，
    // 绘制警示覆盖层并禁止确认，避免把垃圾数据当取色结果
    let (mouse_x, mouse_y, matrix, capture_ok) = ScreenTracker::get_cursor_pixel_matrix(3);
    let center_color = if capture_ok {
        app.current_color = matrix[3][3];
        matrix[3][3]
    } else {
        app.current_color
    };

    // 4. 悬浮窗位置智能同步（支持屏幕边缘翻转保护）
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
        22.0, // 与鼠标指针的边距
    );

    ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(loupe_size.0, loupe_size.1)));
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(safe_pos));

    // 5. 绘制放大镜外框与网格
    draw_loupe_container(ui, theme);
    draw_pixel_grid(ui, &matrix, theme);
    draw_color_footer(ui, center_color, app.is_dark_mode(), theme);
    if !capture_ok {
        draw_capture_warning(ui, app);
        return;
    }

    // 6. 点击确认判定（附带主面板弹出防出界计算）
    check_color_picked(app, ui, center_color, (mouse_x, mouse_y), screen_size, &ctx);
}

/// 抓取失败时覆盖在放大镜上的警示条（绘制在最后，盖住网格与色值）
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
    // Linux：优先用 evdev 硬件事件（不丢短按），keymap 轮询仅作无权限时的回退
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

fn draw_pixel_grid(ui: &mut egui::Ui, matrix: &[Vec<ColorModel>], theme: ThemeColors) {
    ui.vertical_centered(|ui| {
        ui.add_space(8.0);
        let grid_size = 98.0;
        let (grid_rect, _) = ui.allocate_exact_size(Vec2::new(grid_size, grid_size), egui::Sense::hover());
        let cell_w = grid_size / 7.0;

        for (r, row_cells) in matrix.iter().enumerate().take(7) {
            for (c, cell) in row_cells.iter().enumerate().take(7) {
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

        // 中心准星高亮
        let center_cell = Rect::from_min_size(
            Pos2::new(grid_rect.min.x + 3.0 * cell_w, grid_rect.min.y + 3.0 * cell_w),
            Vec2::new(cell_w, cell_w),
        );
        ui.painter().rect_stroke(center_cell.expand(1.0), CornerRadius::ZERO, Stroke::new(1.5, Color32::BLACK), StrokeKind::Outside);
        ui.painter().rect_stroke(center_cell, CornerRadius::ZERO, Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
        ui.painter().rect_stroke(grid_rect, CornerRadius::same(3), Stroke::new(1.0, theme.border_color), StrokeKind::Outside);
    });
}

fn draw_color_footer(ui: &mut egui::Ui, color: ColorModel, is_dark: bool, theme: ThemeColors) {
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

    // Windows：优先消费钩子拦截的左键点击（不穿透）；钩子未就绪时回退到轮询，保证能取色
    #[cfg(target_os = "windows")]
    let clicked = {
        let hook_click = crate::screen::mouse_hook::try_recv_click().ok();
        if !is_ready {
            // 启动保护期内的点击直接丢弃
            false
        } else if hook_click.is_some() {
            true
        } else if !crate::screen::mouse_hook::is_active() {
            // 钩子安装中/失败的回退判定（此时未开穿透，行为同旧版）
            ScreenTracker::is_left_clicked()
                || ui.input(|i| i.pointer.primary_clicked() || i.pointer.any_click())
        } else {
            false
        }
    };

    // 其他平台：Linux 优先消费抓取拦截的左键（不穿透）；抓取未生效（如 Wayland）回退轮询
    #[cfg(not(target_os = "windows"))]
    let clicked = {
        #[cfg(target_os = "linux")]
        {
            let grab_click = crate::screen::mouse_grab::try_recv_click();
            if !is_ready {
                // 启动保护期内的点击直接丢弃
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
        #[cfg(not(target_os = "linux"))]
        {
            let global_clicked = is_ready && ScreenTracker::is_left_clicked();
            let egui_clicked = ui.input(|i| i.pointer.primary_clicked() || i.pointer.any_click());
            global_clicked || egui_clicked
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
        app.set_color(center_color);
        app.auto_copy_picked();
        app.initial_launch = false;
        app.mode = AppMode::Detail;
        app.pick_start_time = None;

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