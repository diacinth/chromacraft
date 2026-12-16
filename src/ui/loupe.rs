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
    // macOS：CGEventTap 拦截左键/滚轮（需辅助功能权限；未授权时
    // is_active=false，回退轮询+egui 原生输入，保持历史行为）
    #[cfg(target_os = "macos")]
    crate::screen::macos_hook::start();

    // 1. ESC 检测
    if check_escape(app, ui, &ctx) {
        return;
    }

    // 2. 滚轮调档（采样半径 1..=7，窗口尺寸固定格子变小）与方向键 1px 微调
    handle_zoom_scroll(app, ui);
    handle_arrow_nudge(app);

    // 3. 抓取屏幕像素；失败（锁屏/安全桌面/连接异常）时保留上一帧颜色，
    // 绘制警示覆盖层并禁止确认，避免把垃圾数据当取色结果
    let radius = app.loupe_radius;
    let (mouse_x, mouse_y, matrix, capture_ok) = ScreenTracker::get_cursor_pixel_matrix(radius);
    let center_color = if capture_ok {
        let idx = radius as usize;
        // 普通取色：预览色实时写 current_color（历史行为）；
        // WCAG 背景选色态只预览不污染当前色，确认时仅写 wcag_bg
        if !app.wcag_bg_pick_active {
            app.current_color = matrix[idx][idx];
        }
        matrix[idx][idx]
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

    // 仅变化时下发 viewport 命令：每帧重发同值 InnerSize/OuterPosition
    // 在 X11 下会引发窗口抖动；进/出取色态时缓存已清空，首帧必发
    let rect = (safe_pos, Vec2::new(loupe_size.0, loupe_size.1));
    if app.last_loupe_rect != Some(rect) {
        app.last_loupe_rect = Some(rect);
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(rect.1));
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(rect.0));
    }

    // 5. 绘制放大镜外框与网格
    draw_loupe_container(ui, theme);
    draw_pixel_grid(ui, &matrix, radius, theme);
    draw_color_footer(ui, center_color, app.is_dark_mode(), theme, radius);
    if !capture_ok {
        draw_capture_warning(ui, app);
        return;
    }

    // 6. 点击确认判定（附带主面板弹出防出界计算）
    check_color_picked(app, ui, center_color, (mouse_x, mouse_y), screen_size, &ctx);
}

/// 滚轮调节采样半径：上滚 +1 档（采样更多像素、格子更细），下滚 -1 档。
/// Windows 穿透/X11 grab/macOS tap 下窗口收不到 egui 滚轮，经拦截层槽位回传；
/// 拦截未就绪时 egui 原生滚轮兜底（macOS 无辅助功能权限时的主路径）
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
    // egui 原生滚轮兜底（拦截层未就绪时窗口未穿透也可达；macOS 无辅助功能权限时的主路径）。
    // 0.38 已无 raw_scroll_delta，改从原始 MouseWheel 事件聚合：每帧只计一档，
    // 避免 smooth_scroll_delta 跨帧平滑导致一次滚动重复调档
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

/// 方向键 1px 微调：真实 warp 光标（所见即所取）。
/// 首按立即步进，按住 250ms 后每 50ms 连续一步（与心跳同频）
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
        #[cfg(target_os = "macos")]
        crate::screen::macos_hook::stop();
        // 取消背景选色：保留原背景色不变
        app.wcag_bg_pick_active = false;
        // 回详情窗会改尺寸位置：作废放大镜窗口缓存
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

        // 中心准星高亮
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

        // 采样范围提示（滚轮调档即时反馈；纯数字符号无需翻译）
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

    // 其他平台：优先消费拦截层回传的左键（不穿透）；拦截未生效时回退轮询
    // （Linux 如 Wayland；macOS 无辅助功能权限）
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
        #[cfg(target_os = "macos")]
        {
            // macOS：优先消费 tap 拦截的左键（不穿透）；未授权/未就绪时
            // 回退轮询+egui 判定（历史行为，点击会穿透到下层窗口）
            let tap_click = crate::screen::macos_hook::try_recv_click().ok();
            if !is_ready {
                // 启动保护期内的点击直接丢弃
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
        // WCAG 背景选色态：确认只写对比背景色，不改当前色/历史/自动复制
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