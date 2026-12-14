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
        WM_LBUTTONUP, WM_MOUSEWHEEL, WM_QUIT,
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
    // 滚轮档位增量累积（上滚 +1 / 下滚 -1）：穿透态窗口收不到 egui 滚轮，经钩子回传
    static SCROLL: AtomicI32 = AtomicI32::new(0);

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
        // 排空残留点击与滚轮，避免下次取色误触发
        while try_recv_click().is_ok() {}
        SCROLL.store(0, Ordering::SeqCst);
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

    /// UI 线程取回滚轮档位增量（消费式；上滚为正）
    pub fn take_scroll() -> i32 {
        SCROLL.swap(0, Ordering::SeqCst)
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
                WM_LBUTTONUP
                    if SWALLOWED_DOWN.swap(false, Ordering::SeqCst) => {
                        return 1; // 吞掉配对的抬起
                    }
                WM_MOUSEWHEEL => {
                    // mouseData 高 16 位为带符号滚动量（WHEEL_DELTA=120 的倍数）；
                    // 记档位后吞掉：取色期间滚轮专用于调档，不再穿透滚动下层窗口
                    // （与左键拦截语义一致；高精度滚轮不足一格的余量忽略）
                    let delta = ((info.mouseData >> 16) & 0xFFFF) as u16 as i16 as i32;
                    let steps = delta / 120;
                    if steps != 0 {
                        SCROLL.fetch_add(steps, Ordering::SeqCst);
                    }
                    return 1;
                }
                _ => {}
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }
}

// Connection trait 由 x11_conn 模块内部引入；这里只需 xproto 扩展
#[cfg(target_os = "linux")]
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};

/// 进程级复用 X11 连接：避免取色态每帧新建连接（握手开销 + fd 消耗）；
/// 连接失败/断开时重置，下次调用自动重连（如 XWayland 重启）
#[cfg(target_os = "linux")]
pub(crate) mod x11_conn {
    use std::sync::{Mutex, OnceLock};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::Screen;
    use x11rb::rust_connection::RustConnection;

    static CONN: OnceLock<Mutex<Option<(RustConnection, usize)>>> = OnceLock::new();

    fn state() -> &'static Mutex<Option<(RustConnection, usize)>> {
        CONN.get_or_init(|| Mutex::new(None))
    }

    /// 在复用连接上执行查询；查询失败时丢弃连接以便下次重连
    /// （抓图失败不触发重连：坐标有效但截屏被拒属权限问题，重连无益）
    pub fn with_conn<T>(f: impl FnOnce(&RustConnection, &Screen) -> Option<T>) -> Option<T> {
        let mut guard = state().lock().ok()?;
        if guard.is_none() {
            *guard = x11rb::connect(None).ok();
        }
        let (conn, screen_num) = guard.as_ref()?;
        let screen = conn.setup().roots.get(*screen_num)?;
        f(conn, screen)
    }

    /// 丢弃当前连接（仅错误路径使用）
    pub fn reset() {
        if let Ok(mut guard) = state().lock() {
            *guard = None;
        }
    }
}

/// X11 取色点击拦截：取色期间主动抓取指针（grab_pointer），左键按下/抬起被独占消费，
/// 不再穿透到下层窗口；点击坐标经事件回传（与 Windows 低级鼠标钩子方案对齐）。
/// 仅 X11 生效；Wayland 无全局抓取能力，回退到轮询判定。
#[cfg(target_os = "linux")]
pub mod mouse_grab {
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
    use std::sync::{Mutex, OnceLock};
    use x11rb::connection::Connection;
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{ConnectionExt, EventMask, GrabMode, GrabStatus};

    static GRABBED: AtomicBool = AtomicBool::new(false);
    static CLICK: OnceLock<Mutex<Option<(i32, i32)>>> = OnceLock::new();
    static ESC: AtomicBool = AtomicBool::new(false);
    // 滚轮档位增量累积（X11 滚轮即 ButtonPress 4/5，已被 grab 独占）
    static SCROLL: AtomicI32 = AtomicI32::new(0);

    // evdev 标准键码（与 X11 keycode 无关，不受键位映射影响）
    const KEY_ESC: u16 = 1;
    const EV_KEY: u16 = 1;

    fn click_slot() -> &'static Mutex<Option<(i32, i32)>> {
        CLICK.get_or_init(|| Mutex::new(None))
    }

    /// ESC 硬件事件监听：直接读 /dev/input 键盘设备（需输入设备读权限，如 root/input 组）。
    /// X11 keymap 轮询会漏掉两次采样间的短按，硬件事件不丢；无权限时静默降级回轮询
    fn spawn_esc_listener() {
        use std::io::Read;
        use std::os::unix::io::AsRawFd;
        static SPAWNED: AtomicBool = AtomicBool::new(false);
        if SPAWNED.swap(true, Ordering::SeqCst) {
            return;
        }
        let Ok(entries) = std::fs::read_dir("/dev/input") else {
            return;
        };
        // evdev ioctl：EVIOCGBIT(0, len) 取事件类型能力位，EVIOCGBIT(EV_KEY, len) 取键能力位
        // 编号随 sizeof(long) 变化：64 位 len 字段 8B，32 位 4B
        let ptr_size = std::mem::size_of::<usize>();
        let eviocgbit = |ev: u32, len: usize| -> libc::c_ulong {
            (2u64 << 30) as libc::c_ulong
                | ((len as libc::c_ulong) << 16)
                | (('E' as libc::c_ulong) << 8)
                | (0x20 + ev) as libc::c_ulong
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("event") {
                continue;
            }
            let Ok(mut file) = std::fs::File::open(entry.path()) else {
                continue;
            };
            // 先看设备是否支持 EV_KEY，再看是否支持 ESC 键
            let mut ev_bits = [0u8; 8];
            let mut key_bits = [0u8; 128];
            let ok = unsafe {
                libc::ioctl(file.as_raw_fd(), eviocgbit(0, ev_bits.len()), ev_bits.as_mut_ptr()) >= 0
                    && (ev_bits[0] & (1 << EV_KEY)) != 0
                    && libc::ioctl(file.as_raw_fd(), eviocgbit(EV_KEY as u32, key_bits.len()), key_bits.as_mut_ptr()) >= 0
            };
            if !ok || (key_bits[0] & (1 << KEY_ESC)) == 0 {
                continue;
            }
            std::thread::spawn(move || {
                // input_event：timeval(2*usize) + type(2B) + code(2B) + value(4B)，随平台字长自适应
                let off = ptr_size * 2;
                let mut buf = vec![0u8; off + 8];
                loop {
                    if file.read_exact(&mut buf).is_err() {
                        break; // 设备拔出/权限变更，线程退出
                    }
                    let ev_type = u16::from_ne_bytes([buf[off], buf[off + 1]]);
                    let code = u16::from_ne_bytes([buf[off + 2], buf[off + 3]]);
                    let value = i32::from_ne_bytes([buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7]]);
                    if ev_type == EV_KEY && code == KEY_ESC && value == 1 {
                        ESC.store(true, Ordering::SeqCst);
                    }
                }
            });
        }
    }

    /// 取回并清除 ESC 按下标记（硬件事件通道）
    pub fn take_esc() -> bool {
        ESC.swap(false, Ordering::SeqCst)
    }

    /// 取色开始/取色态每帧调用（幂等）：未抓取则尝试抓取指针与键盘
    /// 键盘一并抓取：ESC 经全局 keymap 轮询仍可检测，但不会泄漏给下层应用
    pub fn start() {
        // Wayland 会话下 X 根窗口是空壳（真实桌面/输入在 compositor 手里），
        // 抓取可能“成功”但截获不到任何事件，导致确认/ESC 永久失效卡死取色态；
        // 直接跳过，走轮询回退（点击/ESC 经 XWayland 指针与 keymap 查询仍可判定）
        if super::wayland_session::is_wayland() {
            return;
        }
        if GRABBED.load(Ordering::SeqCst) {
            return;
        }
        spawn_esc_listener();
        let ok = super::x11_conn::with_conn(|conn, screen| {
            let mask = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE;
            let pointer_ok = conn
                .grab_pointer(false, screen.root, mask, GrabMode::ASYNC, GrabMode::ASYNC, x11rb::NONE, x11rb::NONE, x11rb::CURRENT_TIME)
                .ok()?
                .reply()
                .map(|r| r.status == GrabStatus::SUCCESS)
                .unwrap_or(false);
            if !pointer_ok {
                return Some(false);
            }
            // 键盘抓取失败不影响指针拦截，仅 ESC 会照常下发
            let _ = conn.grab_keyboard(false, screen.root, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC);
            Some(true)
        })
        .unwrap_or(false);
        if ok {
            // 清掉上一轮残留点击，避免本次取色误触发
            if let Ok(mut slot) = click_slot().lock() {
                *slot = None;
            }
            SCROLL.store(0, Ordering::SeqCst);
            GRABBED.store(true, Ordering::SeqCst);
        }
    }

    /// 抓取是否生效（未生效时 UI 回退到轮询判定，保证能取色）
    pub fn is_active() -> bool {
        GRABBED.load(Ordering::SeqCst)
    }

    /// 取色结束（确认/ESC 取消）时调用：释放抓取并丢弃残留点击
    pub fn stop() {
        ESC.store(false, Ordering::SeqCst);
        if GRABBED.swap(false, Ordering::SeqCst) {
            let _ = super::x11_conn::with_conn(|conn, _screen| {
                let _ = conn.ungrab_pointer(x11rb::CURRENT_TIME);
                let _ = conn.ungrab_keyboard(x11rb::CURRENT_TIME);
                let _ = conn.flush();
                Some(())
            });
        }
        if let Ok(mut slot) = click_slot().lock() {
            *slot = None;
        }
        SCROLL.store(0, Ordering::SeqCst);
    }

    /// 非阻塞取回被拦截的左键点击坐标（顺带消费全部积压事件）
    pub fn try_recv_click() -> Option<(i32, i32)> {
        let _ = super::x11_conn::with_conn(|conn, _screen| {
            while let Ok(Some(event)) = conn.poll_for_event() {
                if let Event::ButtonPress(press) = event {
                    match press.detail {
                        1 => {
                            if let Ok(mut slot) = click_slot().lock() {
                                *slot = Some((press.root_x as i32, press.root_y as i32));
                            }
                        }
                        // 滚轮：4=上滚 5=下滚；grab 已独占，消费后不再泄漏给下层
                        4 => { SCROLL.fetch_add(1, Ordering::SeqCst); }
                        5 => { SCROLL.fetch_add(-1, Ordering::SeqCst); }
                        _ => {}
                    }
                }
            }
            Some(())
        });
        click_slot().lock().ok()?.take()
    }

    /// UI 线程取回滚轮档位增量（消费式；上滚为正）。
    /// 滚轮事件经 try_recv_click 的事件泵入槽，这里只取结果
    pub fn take_scroll() -> i32 {
        SCROLL.swap(0, Ordering::SeqCst)
    }
}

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
    // 屏幕录制权限（macOS 10.15+）：未授权时 CGDisplay::screenshot 只能截到壁纸
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// 屏幕录制权限检测与引导（仅 macOS 需要，其它平台无此概念）
#[cfg(target_os = "macos")]
pub mod screen_capture_permission {
    /// 是否已授权；结果缓存（授权后系统要求重启应用，运行期不会变化）
    pub fn is_granted() -> bool {
        use std::sync::OnceLock;
        static GRANTED: OnceLock<bool> = OnceLock::new();
        *GRANTED.get_or_init(|| unsafe { super::CGPreflightScreenCaptureAccess() })
    }

    /// 触发系统授权弹窗并打开系统设置引导；返回当前是否已授权
    pub fn request() -> bool {
        unsafe { super::CGRequestScreenCaptureAccess() }
    }
}

/// Wayland 会话检测（仅 Linux 需要）：取色/拦截走 X11 API，Wayland 下经 XWayland
/// 只能抓取 X 应用窗口且点击拦截不可用，需在界面上明示限制（原生 Portal 支持计划中）
#[cfg(target_os = "linux")]
pub mod wayland_session {
    /// 是否运行在 Wayland 会话；结果缓存（会话类型运行期不会变化）
    pub fn is_wayland() -> bool {
        use std::sync::OnceLock;
        static WAYLAND: OnceLock<bool> = OnceLock::new();
        *WAYLAND.get_or_init(|| {
            std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland")
                || std::env::var_os("WAYLAND_DISPLAY").is_some()
        })
    }
}

pub struct ScreenTracker;

impl ScreenTracker {
    #[allow(dead_code)]
    pub fn get_cursor_pixel() -> (i32, i32, ColorModel) {
        let (x, y, matrix, _) = Self::get_cursor_pixel_matrix(0);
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
            x11_conn::with_conn(|conn, screen| {
                let reply = conn.query_pointer(screen.root).ok()?.reply().ok()?;
                Some((reply.root_x as i32, reply.root_y as i32))
            })
            .unwrap_or((0, 0))
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        (0, 0)
    }

    /// 光标相对移动（取色态方向键 1px 微调）：读当前坐标后绝对定位。
    /// Wayland 下 X11 warp 只动 XWayland 内部指针，无意义，直接 no-op
    pub fn warp_cursor(dx: i32, dy: i32) {
        let (x, y) = Self::get_cursor_pos();
        let (nx, ny) = (x + dx, y + dy);

        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::SetCursorPos;
            SetCursorPos(nx, ny);
        }

        #[cfg(target_os = "macos")]
        {
            use core_graphics::display::{CGDisplay, CGPoint};
            let _ = CGDisplay::warp_mouse_cursor_position(CGPoint::new(nx as f64, ny as f64));
        }

        #[cfg(target_os = "linux")]
        {
            // warp_pointer 属 xproto::ConnectionExt（文件头已引入），flush 属 Connection trait
            use x11rb::connection::Connection;
            if wayland_session::is_wayland() {
                return;
            }
            let _ = x11_conn::with_conn(|conn, screen| {
                conn.warp_pointer(x11rb::NONE, screen.root, 0, 0, 0, 0, nx as i16, ny as i16).ok()?;
                conn.flush().ok()?;
                Some(())
            });
        }
    }

    /// 全局方向键按住检测（取色窗无焦点/穿透，egui 收不到按键）：
    /// 返回本帧应移动的 (dx, dy)，每键 1px，反向同按抵消
    pub fn arrow_key_deltas() -> (i32, i32) {
        #[cfg(target_os = "windows")]
        unsafe {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                GetAsyncKeyState, VK_DOWN, VK_LEFT, VK_RIGHT, VK_UP,
            };
            let down = |vk: u16| (GetAsyncKeyState(vk as i32) as i16) < 0;
            (
                down(VK_RIGHT) as i32 - down(VK_LEFT) as i32,
                down(VK_DOWN) as i32 - down(VK_UP) as i32,
            )
        }

        #[cfg(target_os = "macos")]
        {
            use core_graphics::event_source::CGEventSourceStateID;
            // macOS 虚拟键码：左 123 / 右 124 / 下 125 / 上 126
            let down = |key: u16| unsafe {
                CGEventSourceKeyState(CGEventSourceStateID::CombinedSessionState, key)
            };
            return (
                down(124) as i32 - down(123) as i32,
                down(125) as i32 - down(126) as i32,
            );
        }

        #[cfg(target_os = "linux")]
        {
            // evdev 键码：左 105 / 上 103 / 右 106 / 下 108；X keycode = evdev + 8
            return x11_conn::with_conn(|conn, _screen| {
                let reply = conn.query_keymap().ok()?.reply().ok()?;
                let down = |evdev: usize| {
                    let kc = evdev + 8;
                    (reply.keys[kc / 8] & (1 << (kc % 8))) != 0
                };
                Some((
                    down(106) as i32 - down(105) as i32,
                    down(108) as i32 - down(103) as i32,
                ))
            })
            .unwrap_or((0, 0));
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        (0, 0)
    }

    /// 高性能局部屏幕像素抓取；末位返回抓取是否成功（失败时矩阵为全黑占位，不可作为取色结果）
    pub fn get_cursor_pixel_matrix(radius: i32) -> (i32, i32, Vec<Vec<ColorModel>>, bool) {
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
            let mut ok = false;

            let screen_dc = GetDC(std::ptr::null_mut());
            if !screen_dc.is_null() {
                let mem_dc = CreateCompatibleDC(screen_dc);
                let mem_bitmap = CreateCompatibleBitmap(screen_dc, size as i32, size as i32);

                if !mem_dc.is_null() && !mem_bitmap.is_null() {
                    let old_bitmap = windows_sys::Win32::Graphics::Gdi::SelectObject(mem_dc, mem_bitmap);

                    let blit_ok = BitBlt(
                        mem_dc,
                        0,
                        0,
                        size as i32,
                        size as i32,
                        screen_dc,
                        cx - radius,
                        cy - radius,
                        SRCCOPY,
                    ) != 0;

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
                    // GetDIBits 成功时返回扫描行数；BitBlt 失败（如锁屏/安全桌面）时
                    // 位图内容未定义，不能把垃圾数据当取色结果
                    let lines = if blit_ok {
                        GetDIBits(
                            mem_dc,
                            mem_bitmap,
                            0,
                            size as u32,
                            buf.as_mut_ptr() as _,
                            &mut bmi,
                            DIB_RGB_COLORS,
                        )
                    } else {
                        0
                    };
                    ok = lines == size as i32;

                    if ok {
                        for (row, matrix_row) in matrix.iter_mut().enumerate() {
                            for (col, cell) in matrix_row.iter_mut().enumerate() {
                                let idx = (row * size + col) * 4;
                                if idx + 2 < buf.len() {
                                    let b = buf[idx];
                                    let g = buf[idx + 1];
                                    let r = buf[idx + 2];
                                    *cell = ColorModel::new(r, g, b);
                                }
                            }
                        }
                    }

                    windows_sys::Win32::Graphics::Gdi::SelectObject(mem_dc, old_bitmap);
                    DeleteObject(mem_bitmap);
                    DeleteDC(mem_dc);
                }
                ReleaseDC(std::ptr::null_mut(), screen_dc);
            }

            return (cx, cy, matrix, ok);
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

            // CGEvent 坐标是全局 point；CGDisplay::screenshot 同样按 point 取矩形，
            // 但返回的 CGImage 是物理像素（Retina 2x），需按实际图像宽度换算步长
            let side = size as f64;
            let rect = CGRect::new(
                &CGPoint::new((cx - radius) as f64, (cy - radius) as f64),
                &CGSize::new(side, side),
            );

            if let Some(image) = CGDisplay::screenshot(rect, 0, 0, 0) {
                let data = image.data();
                let bytes = data.bytes();
                let bytes_per_pixel = image.bits_per_pixel() / 8;
                let pixel_scale = (image.width() / size).max(1);
                let bytes_per_row = image.bytes_per_row();

                for (row, matrix_row) in matrix.iter_mut().enumerate() {
                    for (col, cell) in matrix_row.iter_mut().enumerate() {
                        let offset = row * pixel_scale * bytes_per_row
                            + col * pixel_scale * bytes_per_pixel;
                        if offset + 2 < bytes.len() {
                            *cell = ColorModel::new(bytes[offset + 2], bytes[offset + 1], bytes[offset]);
                        }
                    }
                }
                return (cx, cy, matrix, true);
            }
            return (cx, cy, matrix, false);
        }

        #[cfg(target_os = "linux")]
        {
            let captured = x11_conn::with_conn(|conn, screen| {
                let reply = match conn.query_pointer(screen.root).ok().and_then(|c| c.reply().ok()) {
                    Some(r) => r,
                    None => {
                        // 指针查询失败视为连接异常，重置后下次重连
                        x11_conn::reset();
                        return None;
                    }
                };
                let cx = reply.root_x as i32;
                let cy = reply.root_y as i32;

                let capture_x = (cx - radius).max(0) as i16;
                let capture_y = (cy - radius).max(0) as i16;
                let w = size as u16;
                let h = size as u16;

                // 从 Root Window 抓取局部像素矩形
                let img_reply = conn
                    .get_image(ImageFormat::Z_PIXMAP, screen.root, capture_x, capture_y, w, h, !0)
                    .ok()?
                    .reply()
                    .ok()?;
                let data = &img_reply.data;
                // X11 ZPixmap 32 位通常为 BGRA / BGR0 排布
                for (row, matrix_row) in matrix.iter_mut().enumerate() {
                    for (col, cell) in matrix_row.iter_mut().enumerate() {
                        let idx = (row * size + col) * 4;
                        if idx + 2 < data.len() {
                            let b = data[idx];
                            let g = data[idx + 1];
                            let r = data[idx + 2];
                            *cell = ColorModel::new(r, g, b);
                        }
                    }
                }

                // 注意：不能在此排空事件队列！抓取到的 ButtonPress 由
                // mouse_grab::try_recv_click 消费，提前 drain 会把点击事件清掉导致无法取色
                Some((cx, cy, true))
            });
            let (cx, cy, ok) = captured.unwrap_or((0, 0, false));
            return (cx, cy, matrix, ok);
        }

        #[allow(unreachable_code)]
        (0, 0, matrix, false)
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
            x11_conn::with_conn(|conn, screen| {
                let reply = conn.query_pointer(screen.root).ok()?.reply().ok()?;
                // X11 mask: Button1Mask 为 (1 << 8)，表示鼠标左键被按下
                Some((reply.mask.bits() & (1 << 8)) != 0)
            })
            .unwrap_or(false)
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
            x11_conn::with_conn(|conn, _screen| {
                let reply = conn.query_keymap().ok()?.reply().ok()?;
                // X11 标准 Escape 键对应的 KeyCode 通常是 9
                // keymap 中第 9 位位于 keys[1] 的最低位 (9 / 8 = 1, 9 % 8 = 1)
                let byte_index = 9 / 8;
                let bit_index = 9 % 8;
                Some((reply.keys[byte_index] & (1 << bit_index)) != 0)
            })
            .unwrap_or(false)
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        false
    }
}