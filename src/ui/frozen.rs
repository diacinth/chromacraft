//! Wayland pick-wait view (Linux only): picking is done by the system-native
//! PickColor UI (live aiming); this process shrinks its window to a 1x1
//! transparent rect to free the screen (winit cannot hide Wayland windows
//! and a black rect would cover the system picker). This view only polls the
//! result: a color returns to the detail panel; cancel/failure shows a toast
//! and returns the same way.

use crate::app::{AppMode, ChromaApp};
use crate::theme::ThemeColors;
use eframe::egui::{self, ViewportCommand};

/// Poll the Portal PickColor result (the window is transparent while waiting;
/// nothing is drawn)
pub fn render_wayland_picking(app: &mut ChromaApp, ui: &mut egui::Ui, _theme: ThemeColors) {
    let ctx = ui.ctx().clone();
    ctx.request_repaint();

    match crate::portal::take_pick_result() {
        Some(Ok(c)) => {
            // The system picker already handled aiming; a color ends the pick.
            // WCAG background mode: write only the comparison background,
            // never the current color / history / auto-copy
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
            // User cancelled in the system picker / portal unavailable; drop
            // the background-picking state as well
            app.wcag_bg_pick_active = false;
            let t = crate::i18n::get_text(app.lang);
            app.toast_msg = Some((t.portal_failed.to_string(), std::time::Instant::now()));
            exit_to_detail(app, &ctx);
        }
        None => {
            // Still waiting: the system picker interacts on the real desktop;
            // its ESC cancels (arrives as Err)
        }
    }
}

/// End picking: return to the detail panel (restore size / level / visibility)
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