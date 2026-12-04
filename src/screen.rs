use crate::color::ColorModel;

#[cfg(target_os = "linux")]
use x11rb::connection::Connection;
#[cfg(target_os = "linux")]
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceButtonState(
        state_id: core_graphics::event_source::CGEventSourceStateID,
        button: core_graphics::event::CGMouseButton,
    ) -> bool;
    fn CGEventSourceKeyState(
        state_id: core_graphics::event_source::CGEventSourceStateID,
        key: core_graphics::event::CGKeyCode,
    ) -> bool;
}

pub struct ScreenTracker;

impl ScreenTracker {
    #[allow(dead_code)]
    pub fn get_cursor_pixel() -> (i32, i32, ColorModel) {
        let (x, y, matrix) = Self::get_cursor_pixel_matrix(0);
        (x, y, matrix[0][0])
    }

    /// 快速获取当前鼠标屏幕坐标（跨平台）
    pub fn get_cursor_pos() -> (i32, i32) {
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::Foundation::POINT;
            use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            (pt.x, pt.y)
        }

        #[cfg(target_os = "macos")]
        {
            use core_graphics::event::CGEvent;
            use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

            let event = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
                .ok()
                .and_then(|source| CGEvent::new(source).ok());
            let loc = event
                .map(|e| e.location())
                .unwrap_or(core_graphics::display::CGPoint::new(0.0, 0.0));
            (loc.x as i32, loc.y as i32)
        }

        #[cfg(target_os = "linux")]
        {
            if let Ok((conn, screen_num)) = x11rb::connect(None) {
                let screen = &conn.setup().roots[screen_num];
                if let Ok(cookie) = conn.query_pointer(screen.root) {
                    if let Ok(reply) = cookie.reply() {
                        return (reply.root_x as i32, reply.root_y as i32);
                    }
                }
            }
            (0, 0)
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        (0, 0)
    }

    /// 高性能局部屏幕像素抓取
    pub fn get_cursor_pixel_matrix(radius: i32) -> (i32, i32, Vec<Vec<ColorModel>>) {
        let size = (radius * 2 + 1) as usize;
        let mut matrix = vec![vec![ColorModel::new(0, 0, 0); size]; size];

        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::Foundation::POINT;
            use windows_sys::Win32::Graphics::Gdi::{
                BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
                GetDIBits, GetDC, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
                SRCCOPY,
            };
            use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

            let mut point = POINT { x: 0, y: 0 };
            GetCursorPos(&mut point);
            let (cx, cy) = (point.x, point.y);

            let screen_dc = GetDC(std::ptr::null_mut());
            if !screen_dc.is_null() {
                let mem_dc = CreateCompatibleDC(screen_dc);
                let mem_bitmap = CreateCompatibleBitmap(screen_dc, size as i32, size as i32);

                if !mem_dc.is_null() && !mem_bitmap.is_null() {
                    let old_bitmap = windows_sys::Win32::Graphics::Gdi::SelectObject(mem_dc, mem_bitmap);

                    BitBlt(
                        mem_dc,
                        0,
                        0,
                        size as i32,
                        size as i32,
                        screen_dc,
                        cx - radius,
                        cy - radius,
                        SRCCOPY,
                    );

                    let mut bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: size as i32,
                            biHeight: -(size as i32),
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB,
                            biSizeImage: 0,
                            biXPelsPerMeter: 0,
                            biYPelsPerMeter: 0,
                            biClrUsed: 0,
                            biClrImportant: 0,
                        },
                        bmiColors: [windows_sys::Win32::Graphics::Gdi::RGBQUAD {
                            rgbBlue: 0,
                            rgbGreen: 0,
                            rgbRed: 0,
                            rgbReserved: 0,
                        }],
                    };

                    let mut buf = vec![0u8; size * size * 4];
                    GetDIBits(
                        mem_dc,
                        mem_bitmap,
                        0,
                        size as u32,
                        buf.as_mut_ptr() as _,
                        &mut bmi,
                        DIB_RGB_COLORS,
                    );

                    for row in 0..size {
                        for col in 0..size {
                            let idx = (row * size + col) * 4;
                            if idx + 2 < buf.len() {
                                let b = buf[idx];
                                let g = buf[idx + 1];
                                let r = buf[idx + 2];
                                matrix[row][col] = ColorModel::new(r, g, b);
                            }
                        }
                    }

                    windows_sys::Win32::Graphics::Gdi::SelectObject(mem_dc, old_bitmap);
                    DeleteObject(mem_bitmap);
                    DeleteDC(mem_dc);
                }
                ReleaseDC(std::ptr::null_mut(), screen_dc);
            }

            return (cx, cy, matrix);
        }

        #[cfg(target_os = "macos")]
        {
            use core_graphics::display::{CGDisplay, CGPoint, CGRect, CGSize};
            use core_graphics::event::CGEvent;
            use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

            let event = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
                .ok()
                .and_then(|source| CGEvent::new(source).ok());
            let loc = event
                .map(|e| e.location())
                .unwrap_or(CGPoint::new(0.0, 0.0));
            let (cx, cy) = (loc.x as i32, loc.y as i32);

            let side = size as f64;
            let rect = CGRect::new(
                &CGPoint::new((cx - radius) as f64, (cy - radius) as f64),
                &CGSize::new(side, side),
            );

            if let Some(image) = CGDisplay::screenshot(rect, 0, 0, 0) {
                let data = image.data();
                let bytes = data.bytes();
                let bytes_per_row = image.bytes_per_row();
                let bytes_per_pixel = (image.bits_per_pixel() / 8) as usize;

                for row in 0..size {
                    for col in 0..size {
                        let offset = row * bytes_per_row + col * bytes_per_pixel;
                        if offset + 2 < bytes.len() {
                            matrix[row][col] = ColorModel::new(bytes[offset + 2], bytes[offset + 1], bytes[offset]);
                        }
                    }
                }
            }
            return (cx, cy, matrix);
        }

        #[cfg(target_os = "linux")]
        {
            if let Ok((conn, screen_num)) = x11rb::connect(None) {
                let screen = &conn.setup().roots[screen_num];
                if let Ok(cookie) = conn.query_pointer(screen.root) {
                    if let Ok(reply) = cookie.reply() {
                        let cx = reply.root_x as i32;
                        let cy = reply.root_y as i32;

                        let capture_x = (cx - radius).max(0) as i16;
                        let capture_y = (cy - radius).max(0) as i16;
                        let w = size as u16;
                        let h = size as u16;

                        // 从 Root Window 抓取局部像素矩形
                        if let Ok(img_cookie) = conn.get_image(
                            ImageFormat::Z_PIXMAP,
                            screen.root,
                            capture_x,
                            capture_y,
                            w,
                            h,
                            !0,
                        ) {
                            if let Ok(img_reply) = img_cookie.reply() {
                                let data = &img_reply.data;
                                // X11 ZPixmap 32 位通常为 BGRA / BGR0 排布
                                for row in 0..size {
                                    for col in 0..size {
                                        let idx = (row * size + col) * 4;
                                        if idx + 2 < data.len() {
                                            let b = data[idx];
                                            let g = data[idx + 1];
                                            let r = data[idx + 2];
                                            matrix[row][col] = ColorModel::new(r, g, b);
                                        }
                                    }
                                }
                            }
                        }
                        return (cx, cy, matrix);
                    }
                }
            }
            return (0, 0, matrix);
        }

        #[allow(unreachable_code)]
        (0, 0, matrix)
    }

    /// 检测鼠标左键是否处于按下状态
    pub fn is_left_clicked() -> bool {
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
            (GetAsyncKeyState(VK_LBUTTON as i32) as i16) < 0
        }

        #[cfg(target_os = "macos")]
        {
            use core_graphics::event::CGMouseButton;
            use core_graphics::event_source::CGEventSourceStateID;

            unsafe {
                CGEventSourceButtonState(
                    CGEventSourceStateID::CombinedSessionState,
                    CGMouseButton::Left,
                )
            }
        }

        #[cfg(target_os = "linux")]
        {
            if let Ok((conn, screen_num)) = x11rb::connect(None) {
                let screen = &conn.setup().roots[screen_num];
                if let Ok(cookie) = conn.query_pointer(screen.root) {
                    if let Ok(reply) = cookie.reply() {
                        // X11 mask: Button1Mask 为 (1 << 8)，表示鼠标左键被按下
                        return (reply.mask.bits() & (1 << 8)) != 0;
                    }
                }
            }
            false
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        false
    }

    /// 检测键盘 ESC 是否按下
    pub fn is_escape_pressed() -> bool {
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
            (GetAsyncKeyState(VK_ESCAPE as i32) as i16) < 0
        }

        #[cfg(target_os = "macos")]
        {
            use core_graphics::event_source::CGEventSourceStateID;

            unsafe { CGEventSourceKeyState(CGEventSourceStateID::CombinedSessionState, 53) }
        }

        #[cfg(target_os = "linux")]
        {
            if let Ok((conn, _)) = x11rb::connect(None) {
                if let Ok(cookie) = conn.query_keymap() {
                    if let Ok(reply) = cookie.reply() {
                        // X11 标准 Escape 键对应的 KeyCode 通常是 9
                        // keymap 中第 9 位位于 keys[1] 的最低位 (9 / 8 = 1, 9 % 8 = 1)
                        let byte_index = 9 / 8;
                        let bit_index = 9 % 8;
                        return (reply.keys[byte_index] & (1 << bit_index)) != 0;
                    }
                }
            }
            false
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        false
    }
}