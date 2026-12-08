use crate::color::ColorModel;

#[cfg(target_os = "windows")]
pub mod mouse_hook {
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Mutex, OnceLock};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
        TranslateMessage, UnhookWindowsHookEx, MSG, MSLLHOOKSTRUCT, WH_MOUSE_LL, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_QUIT,
    };

    // 钩子句柄（钩子线程写入，主线程卸载时读取）
    static HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);
    static HOOK_THREAD_ID: AtomicI32 = AtomicI32::new(0);
    // 启动中标记：防止重复 spawn 钩子线程
    static STARTING: AtomicBool = AtomicBool::new(false);
    // 点击事件通道：钩子线程 -> UI 线程
    static CLICK_TX: OnceLock<Sender<(i32, i32)>> = OnceLock::new();
    static CLICK_RX: OnceLock<Mutex<Receiver<(i32, i32)>>> = OnceLock::new();
    // 左键是否已被钩子吞掉（用于配对吞掉对应的抬起事件）
    static SWALLOWED_DOWN: AtomicBool = AtomicBool::new(false);

    /// 取色开始时调用：启动专用线程安装 WH_MOUSE_LL 低级鼠标钩子。
    /// 取色期间左键按下/抬起被拦截（不再穿透到下层窗口），点击坐标经通道回传。
    /// 幂等：可在取色态每帧调用，已安装/启动中则直接返回。
    pub fn start() {
        if HOOK_THREAD_ID.load(Ordering::SeqCst) != 0 {
            return; // 已在运行
        }
        if STARTING.swap(true, Ordering::SeqCst) {
            return; // 线程启动中，避免重复 spawn
        }
        if CLICK_TX.get().is_none() {
            let (tx, rx) = mpsc::channel();
            let _ = CLICK_TX.set(tx);
            let _ = CLICK_RX.set(Mutex::new(rx));
        }
        SWALLOWED_DOWN.store(false, Ordering::SeqCst);

        std::thread::spawn(|| unsafe {
            HOOK_THREAD_ID.store(GetCurrentThreadId() as i32, Ordering::SeqCst);
            STARTING.store(false, Ordering::SeqCst);

            let hmodule = GetModuleHandleW(std::ptr::null());
            let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(ll_mouse_proc), hmodule, 0);
            if hook.is_null() {
                HOOK_THREAD_ID.store(0, Ordering::SeqCst);
                return;
            }
            HOOK_HANDLE.store(hook as isize, Ordering::SeqCst);

            // 低级钩子依赖本线程的消息循环派发回调
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            UnhookWindowsHookEx(hook);
            HOOK_HANDLE.store(0, Ordering::SeqCst);
            HOOK_THREAD_ID.store(0, Ordering::SeqCst);
        });
    }

    /// 钩子是否已安装就绪（未就绪时取色应回退到轮询判定，避免无法取色）
    pub fn is_active() -> bool {
        HOOK_HANDLE.load(Ordering::SeqCst) != 0
    }

    /// 取色结束（确认/ESC 取消）时调用：通知钩子线程退出消息循环并卸载钩子。
    pub fn stop() {
        SWALLOWED_DOWN.store(false, Ordering::SeqCst);
        // 先清句柄再通知退出：即使线程尚在启动中，也能让 is_active 立即变为 false
        HOOK_HANDLE.store(0, Ordering::SeqCst);
        let tid = HOOK_THREAD_ID.swap(0, Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                PostThreadMessageW(tid as u32, WM_QUIT, 0, 0);
            }
        }
        // 排空残留点击，避免下次取色误触发
        while try_recv_click().is_ok() {}
    }

    /// UI 线程非阻塞取回被拦截的左键点击坐标
    pub fn try_recv_click() -> Result<(i32, i32), ()> {
        CLICK_RX
            .get()
            .ok_or(())?
            .lock()
            .map_err(|_| ())?
            .try_recv()
            .map_err(|_| ())
    }

    unsafe extern "system" fn ll_mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
            match wparam as u32 {
                WM_LBUTTONDOWN => {
                    SWALLOWED_DOWN.store(true, Ordering::SeqCst);
                    if let Some(tx) = CLICK_TX.get() {
                        let _ = tx.send((info.pt.x, info.pt.y));
                    }
                    return 1; // 吞掉按下：下层窗口不会收到点击
                }
                WM_LBUTTONUP => {
                    if SWALLOWED_DOWN.swap(false, Ordering::SeqCst) {
                        return 1; // 吞掉配对的抬起
                    }
                }
                _ => {}
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }
}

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

    /// 检测鼠标左键是否处于按下状态（Windows 取色已改用低级鼠标钩子拦截，仅其他平台使用）
    #[cfg_attr(target_os = "windows", allow(dead_code))]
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