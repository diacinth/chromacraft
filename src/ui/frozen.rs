//! Wayland 取色等待视图（仅 Linux 编译）：
//! 取色由系统原生 PickColor UI 完成（实时瞄准），本进程窗口缩成 1x1 透明小窗
//! 让出屏幕（winit 在 Wayland 上无法隐藏窗口，黑底会盖住系统取色器），
//! 这里只轮询结果：拿到颜色回详情面板，取消/失败提示后同样返回

use crate::app::{AppMode, ChromaApp};
use crate::theme::ThemeColors;
use eframe::egui::{self, ViewportCommand};

/// 轮询 Portal PickColor 结果（等待期间窗口透明隐形，不画任何内容）
pub fn render_wayland_picking(app: &mut ChromaApp, ui: &mut egui::Ui, _theme: ThemeColors) {
    let ctx = ui.ctx().clone();
    ctx.request_repaint();

    match crate::portal::take_pick_result() {
        Some(Ok(c)) => {
            // 系统取色 UI 已完成瞄准，拿到颜色即结束；
            // WCAG 背景选色态：只写对比背景色，不改当前色/历史/自动复制
            if app.wcag_bg_pick_active {
                app.wcag_bg_pick_active = false;
                app.wcag_bg = c;
                app.save_config();
            } else {
                app.set_color(c);
                app.auto_copy_picked();
            }
            exit_to_detail(app, &ctx);
        }
        Some(Err(())) => {
            // 用户在系统取色器里取消 / portal 不可用；背景选色态一并丢弃
            app.wcag_bg_pick_active = false;
            let t = crate::i18n::get_text(app.lang);
            app.toast_msg = Some((t.portal_failed.to_string(), std::time::Instant::now()));
            exit_to_detail(app, &ctx);
        }
        None => {
            // 等待中：系统取色器在真实桌面上交互，取消由其 ESC 完成（返回 Err）
        }
    }
}

/// 结束取色：回到详情面板（尺寸/层级/可见性恢复）
fn exit_to_detail(app: &mut ChromaApp, ctx: &egui::Context) {
    app.mode = AppMode::Detail;
    app.pick_start_time = None;
    app.window_visible = true;
    app.wayland_pending_pick = false;
    app.wayland_hidden = false;
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
}