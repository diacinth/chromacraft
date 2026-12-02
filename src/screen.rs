use crate::color::ColorModel;

pub struct ScreenTracker;

// =========================================================================
// 1. Windows 实现 (Win32 原生 GDI)
// =========================================================================
#[cfg(target_os = "windows")]
mod platform_impl {
    use super::ColorModel;
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    pub fn get_cursor_pixel() -> (i32, i32, ColorModel) {
        unsafe {
            let mut pt: POINT = std::mem::zeroed();
            GetCursorPos(&mut pt);
            let hdc = GetDC(std::ptr::null_mut());
            let color_ref = GetPixel(hdc, pt.x, pt.y);
            ReleaseDC(std::ptr::null_mut(), hdc);

            let r = (color_ref & 0x000000ff) as u8;
            let g = ((color_ref & 0x0000ff00) >> 8) as u8;
            let b = ((color_ref & 0x00ff0000) >> 16) as u8;

            (pt.x, pt.y, ColorModel::new(r, g, b))
        }
    }

    pub fn is_left_clicked() -> bool {
        unsafe { (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 }
    }

    pub fn is_escape_pressed() -> bool {
        unsafe { (GetAsyncKeyState(VK_ESCAPE as i32) as u16 & 0x8000) != 0 }
    }
}

// =========================================================================
// 2. macOS 实现 (CoreGraphics 原生)
// =========================================================================
#[cfg(target_os = "macos")]
mod platform_impl {
    use super::ColorModel;
    use core_graphics::display::{
        kCGEventSourceStateCombinedSessionState, CGDisplay, CGEventCreate, CGEventGetLocation,
        CGEventSourceButtonState, CGEventSourceKeyState, CGPoint, CGRect, CGSize,
    };

    pub fn get_cursor_pixel() -> (i32, i32, ColorModel) {
        unsafe {
            let event = CGEventCreate(std::ptr::null_mut());
            if event.is_null() {
                return (0, 0, ColorModel::new(0, 0, 0));
            }
            let point = CGEventGetLocation(event);
            core_foundation::base::CFRelease(event as *const _);

            let x = point.x as i32;
            let y = point.y as i32;

            let rect = CGRect::new(&CGPoint::new(point.x, point.y), &CGSize::new(1.0, 1.0));
            let display_id = CGDisplay::main().id;
            if let Some(image) = CGDisplay::screenshot(rect, display_id) {
                let data = image.data();
                let bytes = data.bytes();
                if bytes.len() >= 4 {
                    return (x, y, ColorModel::new(bytes[2], bytes[1], bytes[0]));
                }
            }

            (x, y, ColorModel::new(0, 0, 0))
        }
    }

    pub fn is_left_clicked() -> bool {
        unsafe { CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, 0) }
    }

    pub fn is_escape_pressed() -> bool {
        unsafe { CGEventSourceKeyState(kCGEventSourceStateCombinedSessionState, 0x35) }
    }
}

// =========================================================================
// 3. Linux 实现 (保持常驻 X11 连接，杜绝每秒数百次握手阻塞)
// =========================================================================
#[cfg(target_os = "linux")]
mod platform_impl {
    use super::ColorModel;
    use std::cell::RefCell;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};
    use x11rb::rust_connection::RustConnection;

    struct X11State {
        conn: RustConnection,
        screen_num: usize,
    }

    thread_local! {
        static X11_CACHE: RefCell<Option<X11State>> = RefCell::new({
            x11rb::connect(None).ok().map(|(conn, screen_num)| X11State { conn, screen_num })
        });
    }

    pub fn get_cursor_pixel() -> (i32, i32, ColorModel) {
        X11_CACHE.with(|cache| {
            if let Some(ref state) = *cache.borrow() {
                let screen = &state.conn.setup().roots[state.screen_num];
                let root = screen.root;

                if let Ok(cookie) = state.conn.query_pointer(root) {
                    if let Ok(reply) = cookie.reply() {
                        let x = reply.root_x as i32;
                        let y = reply.root_y as i32;

                        if let Ok(img_cookie) = state.conn.get_image(
                            ImageFormat::Z_PIXMAP,
                            root,
                            reply.root_x,
                            reply.root_y,
                            1,
                            1,
                            !0,
                        ) {
                            if let Ok(img_reply) = img_cookie.reply() {
                                let data = &img_reply.data;
                                if data.len() >= 3 {
                                    let b = data[0];
                                    let g = data[1];
                                    let r = data[2];
                                    return (x, y, ColorModel::new(r, g, b));
                                }
                            }
                        }
                        return (x, y, ColorModel::new(0, 0, 0));
                    }
                }
            }
            (0, 0, ColorModel::new(0, 0, 0))
        })
    }

    pub fn is_left_clicked() -> bool {
        X11_CACHE.with(|cache| {
            if let Some(ref state) = *cache.borrow() {
                let screen = &state.conn.setup().roots[state.screen_num];
                if let Ok(cookie) = state.conn.query_pointer(screen.root) {
                    if let Ok(reply) = cookie.reply() {
                        return (reply.mask.bits() & 0x100) != 0;
                    }
                }
            }
            false
        })
    }

    pub fn is_escape_pressed() -> bool {
        X11_CACHE.with(|cache| {
            if let Some(ref state) = *cache.borrow() {
                if let Ok(cookie) = state.conn.query_keymap() {
                    if let Ok(keymap) = cookie.reply() {
                        let byte_idx = 9 / 8;
                        let bit_idx = 9 % 8;
                        return (keymap.keys[byte_idx] & (1 << bit_idx)) != 0;
                    }
                }
            }
            false
        })
    }
}

// =========================================================================
// 4. 未知平台兜底
// =========================================================================
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod platform_impl {
    use super::ColorModel;
    pub fn get_cursor_pixel() -> (i32, i32, ColorModel) { (0, 0, ColorModel::new(0, 0, 0)) }
    pub fn is_left_clicked() -> bool { false }
    pub fn is_escape_pressed() -> bool { false }
}

impl ScreenTracker {
    #[inline]
    pub fn get_cursor_pixel() -> (i32, i32, ColorModel) {
        platform_impl::get_cursor_pixel()
    }

    #[inline]
    pub fn is_left_clicked() -> bool {
        platform_impl::is_left_clicked()
    }

    #[inline]
    pub fn is_escape_pressed() -> bool {
        platform_impl::is_escape_pressed()
    }
}