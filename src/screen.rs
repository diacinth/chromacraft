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

    // Hook handle (written by the hook thread, read by the main thread on stop)
    static HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);
    static HOOK_THREAD_ID: AtomicI32 = AtomicI32::new(0);
    // Guards against spawning the hook thread twice
    static STARTING: AtomicBool = AtomicBool::new(false);
    // Click events: hook thread -> UI thread
    static CLICK_TX: OnceLock<Sender<(i32, i32)>> = OnceLock::new();
    static CLICK_RX: OnceLock<Mutex<Receiver<(i32, i32)>>> = OnceLock::new();
    // Whether a left-button-down was swallowed (to swallow the matching up event)
    static SWALLOWED_DOWN: AtomicBool = AtomicBool::new(false);
    // Accumulated wheel notches (up +1 / down -1): the click-through loupe window
    // never receives egui scroll events, so the hook reports them instead
    static SCROLL: AtomicI32 = AtomicI32::new(0);

    /// Call when picking starts: spawns a dedicated thread installing a
    /// WH_MOUSE_LL low-level mouse hook. While picking, left-button down/up
    /// are intercepted (no click-through to windows below) and click
    /// coordinates are reported through a channel.
    /// Idempotent: safe to call every frame while picking.
    pub fn start() {
        if HOOK_THREAD_ID.load(Ordering::SeqCst) != 0 {
            return; // already running
        }
        if STARTING.swap(true, Ordering::SeqCst) {
            return; // thread is starting; do not spawn again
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

            // A low-level hook requires a message loop on this thread to dispatch callbacks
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

    /// Whether the hook is installed and ready; when not, picking must fall
    /// back to polling so it still works
    pub fn is_active() -> bool {
        HOOK_HANDLE.load(Ordering::SeqCst) != 0
    }

    /// Call when picking ends (confirm / ESC cancel): tells the hook thread
    /// to leave its message loop and unhooks.
    pub fn stop() {
        SWALLOWED_DOWN.store(false, Ordering::SeqCst);
        // Clear the handle before signalling exit so is_active turns false
        // immediately even if the thread is still starting
        HOOK_HANDLE.store(0, Ordering::SeqCst);
        let tid = HOOK_THREAD_ID.swap(0, Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                PostThreadMessageW(tid as u32, WM_QUIT, 0, 0);
            }
        }
        // Drain leftover clicks and wheel notches so the next pick is not mis-triggered
        while try_recv_click().is_ok() {}
        SCROLL.store(0, Ordering::SeqCst);
    }

    /// Non-blocking take of an intercepted left-click position (UI thread)
    pub fn try_recv_click() -> Result<(i32, i32), ()> {
        CLICK_RX
            .get()
            .ok_or(())?
            .lock()
            .map_err(|_| ())?
            .try_recv()
            .map_err(|_| ())
    }

    /// Take accumulated wheel notches (consuming; up is positive)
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
                    return 1; // swallow the down event: windows below never see the click
                }
                WM_LBUTTONUP
                    if SWALLOWED_DOWN.swap(false, Ordering::SeqCst) => {
                        return 1; // swallow the matching up event
                    }
                WM_MOUSEWHEEL => {
                    // High 16 bits of mouseData are the signed wheel delta
                    // (multiples of WHEEL_DELTA=120). Count notches and swallow:
                    // while picking, the wheel adjusts zoom only and must not
                    // scroll windows below (sub-notch deltas are ignored)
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

// The Connection trait is imported inside x11_conn; only xproto extensions are needed here
#[cfg(target_os = "linux")]
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};

/// Process-wide reusable X11 connection: avoids per-frame connection setup
/// (handshake cost + fd usage). Reset on failure/disconnect so the next call
/// reconnects automatically (e.g. after an XWayland restart).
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

    /// Run a query on the shared connection; drop it on query failure so the
    /// next call reconnects. (Image-capture failures do not trigger reconnect:
    /// a denied screenshot with valid coordinates is a permission issue.)
    pub fn with_conn<T>(f: impl FnOnce(&RustConnection, &Screen) -> Option<T>) -> Option<T> {
        let mut guard = state().lock().ok()?;
        if guard.is_none() {
            *guard = x11rb::connect(None).ok();
        }
        let (conn, screen_num) = guard.as_ref()?;
        let screen = conn.setup().roots.get(*screen_num)?;
        f(conn, screen)
    }

    /// Drop the current connection (error paths only)
    pub fn reset() {
        if let Ok(mut guard) = state().lock() {
            *guard = None;
        }
    }
}

/// X11 click interception for picking: actively grabs the pointer so left
/// clicks are consumed exclusively (no click-through) and reported via events,
/// mirroring the Windows low-level hook approach.
/// X11 only; Wayland has no global grab, so picking falls back to polling.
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
    // Whether the ESC hardware listener started (settings shows an input-group hint if not)
    static ESC_LISTENER: AtomicBool = AtomicBool::new(false);
    // Accumulated wheel notches (X11 wheel = ButtonPress 4/5, already grabbed exclusively)
    static SCROLL: AtomicI32 = AtomicI32::new(0);

    // evdev standard key codes (independent of X11 keycodes / keymap layout)
    const KEY_ESC: u16 = 1;
    const EV_KEY: u16 = 1;

    fn click_slot() -> &'static Mutex<Option<(i32, i32)>> {
        CLICK.get_or_init(|| Mutex::new(None))
    }

    /// ESC hardware event listener: reads /dev/input keyboard devices directly
    /// (requires input device read permission, e.g. root or the input group).
    /// X11 keymap polling can miss short presses between samples; hardware
    /// events never do. Falls back to polling silently without permission.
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
        // evdev ioctls: EVIOCGBIT(0, len) for event-type bits, EVIOCGBIT(EV_KEY, len)
        // for key bits. The number varies with sizeof(long): the len field is
        // 8 bytes on 64-bit, 4 bytes on 32-bit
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
            // Check EV_KEY support first, then whether the device has an ESC key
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
            ESC_LISTENER.store(true, Ordering::SeqCst);
            std::thread::spawn(move || {
                // input_event layout: timeval(2*usize) + type(2B) + code(2B) + value(4B),
                // adapts to the platform word size
                let off = ptr_size * 2;
                let mut buf = vec![0u8; off + 8];
                loop {
                    if file.read_exact(&mut buf).is_err() {
                        break; // device unplugged or permission changed; exit the thread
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

    /// Whether the ESC hardware listener could not start due to missing
    /// permission (settings shows the input-group hint accordingly).
    /// Probes keyboard device readability live instead of caching the startup
    /// result, so a new login session after `usermod` works without a reboot
    /// and the check is correct even before picking has ever started.
    pub fn esc_listener_denied() -> bool {
        if ESC_LISTENER.load(Ordering::SeqCst) {
            return false;
        }
        // /dev/input/by-path symlinks point at real event nodes: *-kbd is a
        // keyboard; avoids misjudging permission from other readable devices
        // (mice, power buttons) that also expose ESC
        let Ok(links) = std::fs::read_dir("/dev/input/by-path") else {
            return true;
        };
        for link in links.flatten() {
            let name = link.file_name().to_string_lossy().into_owned();
            if name.contains("kbd") && std::fs::File::open(link.path()).is_ok() {
                return false;
            }
        }
        true
    }

    /// Take and clear the ESC-pressed flag (hardware event channel)
    pub fn take_esc() -> bool {
        ESC.swap(false, Ordering::SeqCst)
    }

    /// Call when picking starts / every frame while picking (idempotent):
    /// grabs pointer and keyboard if not yet grabbed. The keyboard is grabbed
    /// too so ESC is still detectable via keymap polling but never leaks to
    /// applications below.
    pub fn start() {
        // On Wayland the X root window is an empty shell (the real desktop and
        // input live in the compositor): a grab may "succeed" yet capture no
        // events, leaving picking stuck. Skip it and use the polling fallback
        // (click/ESC still detectable via XWayland pointer/keymap queries).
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
            // Keyboard grab failure is non-fatal: pointer interception still
            // works, ESC just gets delivered to applications as usual
            let _ = conn.grab_keyboard(false, screen.root, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC);
            Some(true)
        })
        .unwrap_or(false);
        if ok {
            // Discard clicks left over from the previous pick session
            if let Ok(mut slot) = click_slot().lock() {
                *slot = None;
            }
            SCROLL.store(0, Ordering::SeqCst);
            GRABBED.store(true, Ordering::SeqCst);
        }
    }

    /// Whether the grab is in effect (UI falls back to polling otherwise)
    pub fn is_active() -> bool {
        GRABBED.load(Ordering::SeqCst)
    }

    /// Call when picking ends (confirm / ESC cancel): ungrabs and drops leftover clicks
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

    /// Non-blocking take of the intercepted left-click position (also drains
    /// all queued events)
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
                        // Wheel: 4 = up, 5 = down; grab is exclusive so they
                        // never leak to applications below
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

    /// Take accumulated wheel notches (consuming; up is positive).
    /// Wheel events are pumped into the accumulator by try_recv_click.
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
    // Screen Recording permission (macOS 10.15+): without it,
    // CGDisplay::screenshot only captures the wallpaper
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    // Accessibility permission (macOS 10.9+): without it, CGEventTap creation
    // fails and picking clicks pass through to windows below
    fn AXIsProcessTrustedWithOptions(options: core_foundation::dictionary::CFDictionaryRef) -> bool;
}

/// Accessibility permission check and guidance (macOS only; required by the
/// picking CGEventTap)
#[cfg(target_os = "macos")]
pub mod accessibility_permission {
    /// Whether granted; not cached (the toggle in System Settings takes effect
    /// immediately, no app restart needed)
    pub fn is_granted() -> bool {
        unsafe { super::AXIsProcessTrustedWithOptions(std::ptr::null()) }
    }

    /// Trigger the system permission prompt (first time only; silent if
    /// previously denied); returns the current grant state
    pub fn request() -> bool {
        use core_foundation::base::TCFType;
        use core_foundation::boolean::CFBoolean;
        use core_foundation::dictionary::CFDictionary;
        use core_foundation::string::CFString;
        // Key string equals the value of kAXTrustedCheckOptionPrompt
        // (an ApplicationServices constant; inlined to avoid linking that framework)
        let key = CFString::new("AXTrustedCheckOptionPrompt");
        let opts = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value().as_CFType())]);
        unsafe { super::AXIsProcessTrustedWithOptions(opts.as_concrete_TypeRef()) }
    }

    /// Open the Accessibility pane in System Settings for manual granting
    pub fn open_settings() {
        use core_foundation::base::TCFType;
        use core_foundation::string::CFString;
        use core_foundation::url::{CFURL, kCFURLPOSIXPathStyle};
        #[link(name = "CoreServices", kind = "framework")]
        unsafe extern "C" {
            fn LSOpenCFURLRef(url: core_foundation::url::CFURLRef, out: *mut core_foundation::url::CFURLRef) -> i32;
        }
        let url = CFURL::from_file_system_path(
            CFString::new("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"),
            kCFURLPOSIXPathStyle,
            false,
        );
        unsafe {
            LSOpenCFURLRef(url.as_concrete_TypeRef(), std::ptr::null_mut());
        }
    }
}

/// Screen Recording permission check and guidance (macOS only)
#[cfg(target_os = "macos")]
pub mod screen_capture_permission {
    /// Whether granted; cached (the system requires an app restart after
    /// granting, so it cannot change while running)
    pub fn is_granted() -> bool {
        use std::sync::OnceLock;
        static GRANTED: OnceLock<bool> = OnceLock::new();
        *GRANTED.get_or_init(|| unsafe { super::CGPreflightScreenCaptureAccess() })
    }

    /// Trigger the system permission prompt and open System Settings;
    /// returns the current grant state
    pub fn request() -> bool {
        unsafe { super::CGRequestScreenCaptureAccess() }
    }
}

/// macOS input interception while picking (CGEventTap, requires Accessibility
/// permission): swallows left clicks and wheel events — clicks are reported as
/// the pick-confirm signal (no click-through), wheel events adjust zoom (no
/// scrolling of apps below). Without permission the tap cannot be created and
/// picking degrades to polling + native egui input; ESC always uses
/// CGEventSourceKeyState polling.
/// Once created, the tap stays installed for the process lifetime: CF event
/// sources have no safe removal API, so start/stop only toggle ACTIVE and the
/// callback passes events through when inactive.
#[cfg(target_os = "macos")]
pub mod macos_hook {
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
    use std::sync::mpsc::{Receiver, SyncSender};
    use std::sync::{Mutex, OnceLock};

    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static SCROLL: AtomicI32 = AtomicI32::new(0);
    static CLICK: OnceLock<(SyncSender<()>, Mutex<Receiver<()>>)> = OnceLock::new();
    // Set when the first install attempt failed (no permission): retry once
    // permission is granted. A successfully created tap is never reinstalled.
    static FAILED_ONCE: AtomicBool = AtomicBool::new(false);
    // Set by the tap thread once the tap is ready; is_active reads this.
    // When not ready, picking falls back to polling (same as the Windows hook).
    static READY: AtomicBool = AtomicBool::new(false);
    // Raw mach port of the tap (only read/written by the tap thread): used to
    // re-enable the tap from the timeout-disabled callback. The tap lives for
    // the whole process, so the pointer never dangles.
    static TAP_PORT: std::sync::atomic::AtomicPtr<std::ffi::c_void> =
        std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

    fn click_channel() -> &'static (SyncSender<()>, Mutex<Receiver<()>>) {
        CLICK.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::sync_channel(8);
            (tx, Mutex::new(rx))
        })
    }

    // CFRunLoopTimer callout is a plain extern "C" fn (not Option, not unsafe)
    extern "C" fn noop_timer(
        _timer: core_foundation::runloop::CFRunLoopTimerRef,
        _info: *mut std::ffi::c_void,
    ) {
    }

    /// Request installation (idempotent, safe every frame while picking):
    /// the first call spawns a background thread with its own CFRunLoop
    /// hosting the tap (which also triggers the system permission prompt);
    /// later calls only toggle ACTIVE.
    pub fn start() {
        static SPAWNED: AtomicBool = AtomicBool::new(false);
        // Previous creation failed (no permission) but access is now granted:
        // allow a retry spawn. The trust check runs at most once per pick.
        if FAILED_ONCE.load(Ordering::SeqCst) {
            if !super::accessibility_permission::is_granted() {
                return;
            }
            FAILED_ONCE.store(false, Ordering::SeqCst);
            SPAWNED.store(false, Ordering::SeqCst);
        }
        // Drain stale clicks so a late click from the previous pick cannot confirm this one
        while try_recv_click().is_ok() {}
        SCROLL.store(0, Ordering::SeqCst);
        ACTIVE.store(true, Ordering::SeqCst);
        if SPAWNED.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::spawn(|| {
            use core_foundation::base::TCFType;
            use core_foundation::runloop::{CFRunLoop, CFRunLoopTimer, CFRunLoopTimerContext};
            use core_graphics::event::{
                CallbackResult, CGEventTap, CGEventTapLocation, CGEventTapOptions,
                CGEventTapPlacement, CGEventType, EventField,
            };

            let tap = CGEventTap::new(
                CGEventTapLocation::HID,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                vec![
                    CGEventType::LeftMouseDown,
                    CGEventType::LeftMouseUp,
                    CGEventType::ScrollWheel,
                ],
                |_proxy, etype, event| {
                    if !ACTIVE.load(Ordering::SeqCst) {
                        return CallbackResult::Keep;
                    }
                    match etype {
                        CGEventType::LeftMouseDown => {
                            let _ = click_channel().0.try_send(());
                            CallbackResult::Drop
                        }
                        CGEventType::LeftMouseUp => CallbackResult::Drop,
                        CGEventType::ScrollWheel => {
                            let dy = event.get_integer_value_field(EventField::SCROLL_WHEEL_EVENT_DELTA_AXIS_1);
                            if dy != 0 {
                                SCROLL.fetch_add(if dy > 0 { 1 } else { -1 }, Ordering::SeqCst);
                            }
                            CallbackResult::Drop
                        }
                        // The system disables taps on timeout/user input:
                        // re-enable immediately so interception never silently stops
                        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => {
                            let port = TAP_PORT.load(Ordering::SeqCst);
                            if !port.is_null() {
                                unsafe { CGEventTapEnable(port.cast(), true) };
                            }
                            CallbackResult::Keep
                        }
                        _ => CallbackResult::Keep,
                    }
                },
            );
            // No Accessibility permission: tap creation failed. Mark for retry
            // after granting; is_active stays false and picking uses polling.
            let Ok(tap) = tap else {
                FAILED_ONCE.store(true, Ordering::SeqCst);
                return;
            };
            let Ok(source) = tap.mach_port().create_runloop_source(0) else {
                FAILED_ONCE.store(true, Ordering::SeqCst);
                return;
            };
            TAP_PORT.store(tap.mach_port().as_concrete_TypeRef().cast(), Ordering::SeqCst);
            let rl = CFRunLoop::get_current();
            unsafe {
                rl.add_source(&source, core_foundation::runloop::kCFRunLoopCommonModes);
            }
            // 200ms periodic timer as a watchdog: keeps the runloop from
            // sleeping indefinitely when no events arrive
            let timer = CFRunLoopTimer::new(
                0.0,
                0.2,
                0,
                0,
                noop_timer,
                std::ptr::null_mut::<CFRunLoopTimerContext>(),
            );
            unsafe {
                rl.add_timer(&timer, core_foundation::runloop::kCFRunLoopCommonModes);
            }
            tap.enable();
            READY.store(true, Ordering::SeqCst);
            // The tap lives on this thread's runloop until process exit;
            // when stopped the callback passes events through unchanged
            loop {
                let _ = CFRunLoop::run_in_mode(
                    unsafe { core_foundation::runloop::kCFRunLoopDefaultMode },
                    std::time::Duration::from_millis(200),
                    false,
                );
            }
        });
    }

    /// Disable interception (idempotent): callback passes through and slots
    /// are drained so the next pick is not mis-triggered
    pub fn stop() {
        ACTIVE.store(false, Ordering::SeqCst);
        SCROLL.store(0, Ordering::SeqCst);
        while try_recv_click().is_ok() {}
    }

    /// Whether interception is ready (picking falls back to polling otherwise)
    pub fn is_active() -> bool {
        READY.load(Ordering::SeqCst)
    }

    /// Take one intercepted left click (the pick-confirm signal)
    pub fn try_recv_click() -> Result<(), std::sync::mpsc::TryRecvError> {
        click_channel().1.lock().unwrap().try_recv()
    }

    /// Take and reset accumulated wheel notches
    pub fn take_scroll() -> i32 {
        SCROLL.swap(0, Ordering::SeqCst)
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventTapEnable(tap: core_foundation::mach_port::CFMachPortRef, enable: bool);
    }
}

/// Wayland session detection (Linux only): picking uses X11 APIs, which under
/// Wayland only reach XWayland windows and cannot intercept input; the UI
/// surfaces this limitation (native Portal support planned).
#[cfg(target_os = "linux")]
pub mod wayland_session {
    /// Whether running in a Wayland session; cached (session type never changes at runtime)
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

    /// Fast cross-platform query of the current cursor screen position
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

    /// Relative cursor move (1px arrow-key nudging while picking): reads the
    /// current position then warps absolutely. No-op on Wayland, where an X11
    /// warp only moves the internal XWayland pointer.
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
            // warp_pointer comes from xproto::ConnectionExt (imported at file top);
            // flush comes from the Connection trait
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

    /// Global arrow-key hold detection (the loupe window is unfocused and
    /// click-through, so egui receives no key events): returns this frame's
    /// (dx, dy), 1px per key, opposite keys cancel out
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
            // macOS virtual key codes: left 123 / right 124 / down 125 / up 126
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
            // evdev key codes: left 105 / up 103 / right 106 / down 108; X keycode = evdev + 8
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

    /// Capture a small pixel matrix around the cursor. The last return value
    /// reports success; on failure the matrix is an all-black placeholder and
    /// must not be used as a pick result.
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
                    // GetDIBits returns the number of scan lines on success.
                    // If BitBlt failed (e.g. lock screen / secure desktop) the
                    // bitmap content is undefined and must not be used.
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

            // CGEvent coordinates are global points; CGDisplay::screenshot takes
            // a rect in points too, but returns physical pixels (Retina 2x), so
            // the stride must be derived from the actual image width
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
                        // Pointer query failure means a broken connection; reset for reconnect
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

                // Capture a local pixel rect from the root window
                let img_reply = conn
                    .get_image(ImageFormat::Z_PIXMAP, screen.root, capture_x, capture_y, w, h, !0)
                    .ok()?
                    .reply()
                    .ok()?;
                let data = &img_reply.data;
                // X11 ZPixmap 32-bit data is typically laid out as BGRA / BGR0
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

                // Do NOT drain the event queue here: grabbed ButtonPress events
                // are consumed by mouse_grab::try_recv_click; draining early
                // would discard clicks and break picking
                Some((cx, cy, true))
            });
            let (cx, cy, ok) = captured.unwrap_or((0, 0, false));
            return (cx, cy, matrix, ok);
        }

        #[allow(unreachable_code)]
        (0, 0, matrix, false)
    }

    /// Whether the left mouse button is held (polling fallback; Windows and
    /// intercepted paths use hooks/grabs instead)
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
                // X11 mask: Button1Mask is (1 << 8), i.e. left button held
                Some((reply.mask.bits() & (1 << 8)) != 0)
            })
            .unwrap_or(false)
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        false
    }

    /// Whether the ESC key is held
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
                // Standard X11 Escape keycode is 9: bit 1 of keys[1] (9/8=1, 9%8=1)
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