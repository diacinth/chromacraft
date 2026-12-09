pub mod detail;
pub mod events;
pub mod loupe;
pub mod palette;

use eframe::egui::Pos2;

/// 计算在屏幕可见范围内的安全窗口坐标（支持多显示器、负坐标与翻转）
/// 
/// - `cursor`: 鼠标物理全局屏幕坐标 (x, y)（支持副屏的负数或跨屏大坐标）
/// - `win_size`: 当前窗口宽高 (width, height)
/// - `offset`: 窗口距离鼠标指针的默认外边距（如 20.0）
pub fn calculate_safe_window_pos(
    cursor: (i32, i32),
    #[cfg_attr(not(target_os = "windows"), allow(unused_variables))] win_size: (f32, f32),
    _screen_size: (f32, f32),
    offset: f32,
) -> Pos2 {
    let (cx, cy) = (cursor.0 as f32, cursor.1 as f32);

    #[cfg(target_os = "windows")]
    unsafe {
        // 窗口尺寸仅 Windows 分支的边界翻转/Clamp 需要
        let (w, h) = win_size;
        use windows_sys::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        use windows_sys::Win32::Foundation::POINT;

        // 精准获取光标当前所在的具体监视器矩形
        let pt = POINT { x: cursor.0, y: cursor.1 };
        let h_mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;

        if GetMonitorInfoW(h_mon, &mut mi) != 0 {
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

    // 非 Windows 或回退方案：自然跟随
    Pos2::new(cx + offset, cy + offset)
}