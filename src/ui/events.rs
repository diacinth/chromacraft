use crate::app::{AppMode, ChromaApp};
use crate::PENDING_TRAY_ACTION;
use crate::screen::ScreenTracker;
use crate::ui::calculate_safe_window_pos;
use eframe::egui::{self, Vec2, ViewportCommand};
use global_hotkey::GlobalHotKeyEvent;
use std::sync::atomic::Ordering;
use tray_icon::TrayIconEvent;

pub fn handle_system_events(app: &mut ChromaApp, ctx: &egui::Context) {
    // Heartbeat/throttling is owned by ChromaApp::pump_events (hooked into
    // both ui and logic); this function only dispatches events
    handle_global_hotkey(app, ctx);
    handle_tray_event(app, ctx);
    handle_direct_tray_action(app, ctx);

    // Write back the Wayland portal hotkey binding result (settings shows an
    // unavailable warning on failure)
    #[cfg(target_os = "linux")]
    if crate::screen::wayland_session::is_wayland() && crate::portal::hotkey_failed() {
        app.hotkey_status = crate::app::HotkeyStatus::Unavailable;
    }

    // Wayland tray-hidden state (1x1 transparent window): when the user picks
    // the window from Dash / Alt-Tab, the following mouse click is delivered
    // to this window first — use "first mouse press >1s after hiding" as the
    // wake signal. Focus events are unusable (winit never reports Focused on
    // Wayland); the grace period filters transient input during the shrink
    // transition so the window does not bounce back immediately.
    #[cfg(target_os = "linux")]
    if app.wayland_hidden
        && app
            .wayland_hidden_since
            .is_some_and(|t| t.elapsed() > std::time::Duration::from_millis(1000))
        && ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::PointerButton { pressed: true, .. }))
        })
    {
        open_detail_window(app, ctx);
    }

    // Wayland: Portal global hotkey (X11 hotkeys never receive keys on Wayland)
    #[cfg(target_os = "linux")]
    if crate::screen::wayland_session::is_wayland()
        && crate::portal::take_hotkey()
        && !app.show_close_dialog
        && !app.show_update_dialog
    {
        start_picking_mode(app, ctx);
    }

    // Second-instance wake: a "pick" payload starts picking directly (used by
    // system custom shortcuts on Wayland), otherwise show the main window
    // (polled with the heartbeat; responds within 500ms even when hidden)
    if let Some(pick) = app.poll_instance_wake()
        && !app.show_close_dialog
        && !app.show_update_dialog
    {
        if pick {
            start_picking_mode(app, ctx);
        } else {
            open_detail_window(app, ctx);
        }
    }
}

fn handle_global_hotkey(app: &mut ChromaApp, ctx: &egui::Context) {
    while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
        // Drain hotkeys during modals/recording: never interrupt a close
        // decision, and never treat the new hotkey itself as a pick trigger
        if app.show_close_dialog || app.show_reset_confirm || app.show_update_dialog || app.hotkey_recording {
            continue;
        }

        if let Some(hk) = app.hotkey
            && event.id == hk.id() {
                start_picking_mode(app, ctx);
            }
    }
}

fn handle_tray_event(app: &mut ChromaApp, ctx: &egui::Context) {
    while let Ok(tray_event) = TrayIconEvent::receiver().try_recv() {
        if let TrayIconEvent::DoubleClick { .. } = tray_event {
            open_detail_window(app, ctx);
        }
    }
}

// Consume tray commands forwarded by the background thread
fn handle_direct_tray_action(app: &mut ChromaApp, ctx: &egui::Context) {
    match PENDING_TRAY_ACTION.swap(0, Ordering::SeqCst) {
        1 => open_detail_window(app, ctx),
        2 => {
            if app.show_close_dialog || app.show_update_dialog {
                open_detail_window(app, ctx);
            } else {
                start_picking_mode(app, ctx);
            }
        }
        3 => app.request_quit(ctx),
        _ => {}
    }
}

pub fn start_picking_mode(app: &mut ChromaApp, ctx: &egui::Context) {
    app.mode = AppMode::Picking;
    app.pick_start_time = Some(std::time::Instant::now());
    // Commands sent below bypass the loupe cache; clear it so the loupe's
    // first frame takes over
    app.last_loupe_rect = None;

    // Wayland: XWayland capture is all-black and has no global interception;
    // use the system-native PickColor UI instead
    #[cfg(target_os = "linux")]
    if crate::screen::wayland_session::is_wayland() {
        crate::portal::request_pick();
        // set_visible is a no-op on Wayland (windows cannot be hidden): shrink
        // to a 1x1 transparent window to free the screen, otherwise the black
        // rect would cover the system PickColor UI (which samples the
        // composited screen); restore the detail panel when the result arrives
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(1.0, 1.0)));
        app.window_visible = false;
        app.wayland_pending_pick = true;
        app.wayland_hidden = false;
        ctx.request_repaint();
        return;
    }

    // Install the low-level mouse hook: intercept left clicks while picking
    // so they never activate windows below
    #[cfg(target_os = "windows")]
    crate::screen::mouse_hook::start();
    // Linux (X11): active pointer grab intercepts left clicks (same purpose)
    #[cfg(target_os = "linux")]
    crate::screen::mouse_grab::start();
    // macOS: CGEventTap intercepts clicks/wheel (needs Accessibility
    // permission; degrades to polling without it)
    #[cfg(target_os = "macos")]
    crate::screen::macos_hook::start();

    let (mouse_x, mouse_y) = ScreenTracker::get_cursor_pos();
    let loupe_size = (126.0, 152.0);

    let screen_size = ctx.input(|i| {
        if let Some(mon_size) = i.viewport().monitor_size {
            (mon_size.x, mon_size.y)
        } else if let Some(rect) = i.raw.screen_rect {
            (rect.width(), rect.height())
        } else {
            (1920.0, 1080.0)
        }
    });

    let safe_pos = calculate_safe_window_pos((mouse_x, mouse_y), loupe_size, screen_size, 22.0);

    // Order matters to avoid a flash: position, resize and raise first,
    // Visible(true) last. Showing first would let Windows DWM flash the old
    // frame at the old position/size for one compositor tick.
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(loupe_size.0, loupe_size.1)));
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(safe_pos));
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    app.window_visible = true;
    ctx.send_viewport_cmd(ViewportCommand::Focus);

    ctx.request_repaint();
}

fn open_detail_window(app: &mut ChromaApp, ctx: &egui::Context) {
    // Switching back from picking: make sure hooks/grabs are released and
    // click-through is turned off
    if app.mode == AppMode::Picking {
        // Background picking interrupted by another entry: drop the state so
        // the next normal pick does not write the WCAG background
        app.wcag_bg_pick_active = false;
        app.last_loupe_rect = None;
        #[cfg(target_os = "windows")]
        {
            crate::screen::mouse_hook::stop();
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
        }
        #[cfg(target_os = "linux")]
        crate::screen::mouse_grab::stop();
        #[cfg(target_os = "macos")]
        crate::screen::macos_hook::stop();
    }
    app.mode = AppMode::Detail;
    // Waking from Wayland tray-hidden: clear the empty-frame gate (otherwise
    // the restored window would still draw nothing)
    #[cfg(target_os = "linux")]
    {
        app.wayland_hidden = false;
    }
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    // Un-minimize (works on Windows/macOS/X11; a no-op on Wayland, whose
    // hiding does not use minimize — the InnerSize change restores it there)
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    app.window_visible = true;
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}