use crate::app::{AppMode, ChromaApp};
use crate::PENDING_TRAY_ACTION;
use crate::screen::ScreenTracker;
use crate::ui::calculate_safe_window_pos;
use eframe::egui::{self, Vec2, ViewportCommand};
use global_hotkey::GlobalHotKeyEvent;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tray_icon::TrayIconEvent;

pub fn handle_system_events(app: &mut ChromaApp, ctx: &egui::Context) {
    // 心跳保底：前台 50ms（取色态由 loupe 每帧 request_repaint 保证跟手）；
    // 藏进托盘/最小化时放宽到 500ms，降低后台功耗
    // （托盘/热键事件均通过 request_repaint 主动唤醒，不受降频影响）
    let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
    let heartbeat = if app.window_visible && !minimized { 50 } else { 500 };
    ctx.request_repaint_after(Duration::from_millis(heartbeat));

    handle_global_hotkey(app, ctx);
    handle_tray_event(app, ctx);
    handle_direct_tray_action(app, ctx);

    // Wayland portal 热键绑定结果回写（失败时设置页展示不可用警示）
    #[cfg(target_os = "linux")]
    if crate::screen::wayland_session::is_wayland() && crate::portal::hotkey_failed() {
        app.hotkey_status = crate::app::HotkeyStatus::Unavailable;
    }

    // Wayland 托盘隐藏态（1x1 透明小窗）：用户从 Dash 点窗口项/Alt-Tab 切回时
    // compositor 会重新聚焦本窗口。只认“失焦→重新获焦”跳变：
    // 缩窗后 GNOME 可能把焦点留在本窗口，稳态焦点不能当唤回信号
    // （否则保护期一过就自动弹回）
    #[cfg(target_os = "linux")]
    if app.wayland_hidden {
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        if !focused {
            app.wayland_focus_lost = true;
        } else if app.wayland_focus_lost {
            open_detail_window(app, ctx);
        }
    }

    // Wayland：Portal 全局热键（X11 热键在 Wayland 下收不到按键）
    #[cfg(target_os = "linux")]
    if crate::screen::wayland_session::is_wayland()
        && crate::portal::take_hotkey()
        && !app.show_close_dialog
    {
        start_picking_mode(app, ctx);
    }

    // 第二实例启动唤醒：带 "pick" 载荷直接取色（Wayland 下供系统自定义快捷键调用），
    // 否则弹出主界面（随心跳轮询，隐藏态最迟 500ms 内响应）
    if let Some(pick) = app.poll_instance_wake()
        && !app.show_close_dialog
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
        // 模态弹窗/热键录制期间排空快捷键：不打断关闭决策，不把新热键自己当取色触发
        if app.show_close_dialog || app.show_reset_confirm || app.hotkey_recording {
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

// 消费后台线程直通分发的托盘指令
fn handle_direct_tray_action(app: &mut ChromaApp, ctx: &egui::Context) {
    match PENDING_TRAY_ACTION.swap(0, Ordering::SeqCst) {
        1 => open_detail_window(app, ctx),
        2 => {
            if app.show_close_dialog {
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

    // Wayland：XWayland 抓屏全黑且无全局拦截，走系统原生 PickColor 取色 UI
    #[cfg(target_os = "linux")]
    if crate::screen::wayland_session::is_wayland() {
        crate::portal::request_pick();
        // Wayland 上 winit 的 set_visible 是空操作（窗口藏不掉）：
        // 改用 1x1 透明小窗让出屏幕，否则黑底会盖住系统 PickColor
        // 取色器（它采样合成后的屏幕）；结果到达后回详情面板恢复
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(1.0, 1.0)));
        app.window_visible = false;
        app.wayland_pending_pick = true;
        app.wayland_hidden = false;
        ctx.request_repaint();
        return;
    }

    // 安装低级鼠标钩子：取色期间拦截左键，避免点击穿透激活下层窗口
    #[cfg(target_os = "windows")]
    crate::screen::mouse_hook::start();
    // Linux(X11)：X11 主动抓取拦截左键（同目的）
    #[cfg(target_os = "linux")]
    crate::screen::mouse_grab::start();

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

    // 【关键优化：消除闪烁】
    // 必须“先定位、先改尺寸、先置顶”，最后一步才 Visible(true)
    // 如果先 Visible，Windows DWM 会在老位置和老尺寸（430 宽主界面）把残影闪现一下！
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(loupe_size.0, loupe_size.1)));
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(safe_pos));
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    app.window_visible = true;
    ctx.send_viewport_cmd(ViewportCommand::Focus);

    ctx.request_repaint();
}

fn open_detail_window(app: &mut ChromaApp, ctx: &egui::Context) {
    // 若从取色状态直接切回主界面，确保钩子/抓取卸载、穿透关闭
    if app.mode == AppMode::Picking {
        // 背景选色被其它入口打断：丢弃选色态，避免下次普通取色误写背景
        app.wcag_bg_pick_active = false;
        #[cfg(target_os = "windows")]
        {
            crate::screen::mouse_hook::stop();
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
        }
        #[cfg(target_os = "linux")]
        crate::screen::mouse_grab::stop();
    }
    app.mode = AppMode::Detail;
    // Wayland 托盘隐藏态唤醒：清除空帧门控（否则窗口恢复了也不画内容）
    #[cfg(target_os = "linux")]
    {
        app.wayland_hidden = false;
    }
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(app.detail_window_size()));
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    app.window_visible = true;
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}