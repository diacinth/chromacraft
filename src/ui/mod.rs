pub mod detail;
pub mod events;
#[cfg(target_os = "linux")]
pub mod frozen;
pub mod loupe;
pub mod palette;
pub mod settings;

use eframe::egui::Pos2;

/// 计算在屏幕可见范围内的安全窗口坐标（支持多显示器、负坐标与翻转）
/// 
/// - `cursor`: 鼠标物理全局屏幕坐标 (x, y)（支持副屏的负数或跨屏大坐标）
/// - `win_size`: 当前窗口宽高 (width, height)
/// - `offset`: 窗口距离鼠标指针的默认外边距（如 20.0）
pub fn calculate_safe_window_pos(
    cursor: (i32, i32),
    win_size: (f32, f32),
    _screen_size: (f32, f32),
    offset: f32,
) -> Pos2 {
    let (cx, cy) = (cursor.0 as f32, cursor.1 as f32);

    #[cfg(target_os = "windows")]
    {
        // 窗口尺寸仅边界翻转/Clamp 需要
        let (w, h) = win_size;
        use windows_sys::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        use windows_sys::Win32::Foundation::POINT;

        // 精准获取光标当前所在的具体监视器矩形
        let pt = POINT { x: cursor.0, y: cursor.1 };
        let h_mon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
        let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;

        if unsafe { GetMonitorInfoW(h_mon, &mut mi) } != 0 {
            let left = mi.rcMonitor.left as f32;
            let right = mi.rcMonitor.right as f32;
            let top = mi.rcMonitor.top as f32;
            let bottom = mi.rcMonitor.bottom as f32;

            // 如果右侧放不下，翻转到左侧
            let mut x = if cx + offset + w > right {
                cx - offset - w
            } else {
                cx + offset
            };

            // 如果下方放不下，翻转到上方
            let mut y = if cy + offset + h > bottom {
                cy - offset - h
            } else {
                cy + offset
            };

            // 在该监视器内安全 Clamp
            x = x.clamp(left + 2.0, right - w - 2.0);
            y = y.clamp(top + 2.0, bottom - h - 2.0);

            return Pos2::new(x, y);
        }
    }

    // macOS：CGGetActiveDisplayList 取光标所在显示器全局 point 矩形，
    // 与 CGEvent 坐标同坐标系（无需 Retina 换算），做与 Windows 等价的翻转/Clamp
    #[cfg(target_os = "macos")]
    {
        use core_graphics::display::{CGDisplay, CGPoint};
        if let Ok(displays) = CGDisplay::active_displays() {
            let pt = CGPoint::new(cursor.0 as f64, cursor.1 as f64);
            if let Some(rect) = displays
                .iter()
                .map(|id| CGDisplay::new(*id).bounds())
                .find(|b| {
                    pt.x >= b.origin.x
                        && pt.x < b.origin.x + b.size.width
                        && pt.y >= b.origin.y
                        && pt.y < b.origin.y + b.size.height
                })
            {
                return flip_and_clamp(
                    (cx, cy),
                    win_size,
                    (
                        rect.origin.x as f32,
                        rect.origin.y as f32,
                        (rect.origin.x + rect.size.width) as f32,
                        (rect.origin.y + rect.size.height) as f32,
                    ),
                    offset,
                );
            }
        }
    }

    // Linux(X11)：RandR 取活跃显示器矩形（与 query_pointer 同为像素坐标）
    #[cfg(target_os = "linux")]
    {
        let monitor_rect = crate::screen::x11_conn::with_conn(|conn, screen| {
            use x11rb::protocol::randr::ConnectionExt as _;
            let reply = conn.randr_get_monitors(screen.root, true).ok()?.reply().ok()?;
            let (px, py) = (cursor.0, cursor.1);
            reply
                .monitors
                .iter()
                .find(|m| {
                    px >= m.x as i32
                        && px < m.x as i32 + m.width as i32
                        && py >= m.y as i32
                        && py < m.y as i32 + m.height as i32
                })
                .map(|m| {
                    (
                        m.x as f32,
                        m.y as f32,
                        m.x as f32 + m.width as f32,
                        m.y as f32 + m.height as f32,
                    )
                })
        });
        if let Some(rect) = monitor_rect {
            return flip_and_clamp((cx, cy), win_size, rect, offset);
        }
    }

    // 回退：无法取到显示器矩形时自然跟随
    Pos2::new(cx + offset, cy + offset)
}

/// 在给定显示器矩形内做边缘翻转与安全 Clamp（与 Windows 分支同策略）
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn flip_and_clamp(
    cursor: (f32, f32),
    win_size: (f32, f32),
    bounds: (f32, f32, f32, f32),
    offset: f32,
) -> Pos2 {
    let (cx, cy) = cursor;
    let (w, h) = win_size;
    let (left, top, right, bottom) = bounds;

    let mut x = if cx + offset + w > right {
        cx - offset - w
    } else {
        cx + offset
    };
    let mut y = if cy + offset + h > bottom {
        cy - offset - h
    } else {
        cy + offset
    };
    x = x.clamp(left + 2.0, right - w - 2.0);
    y = y.clamp(top + 2.0, bottom - h - 2.0);
    Pos2::new(x, y)
}