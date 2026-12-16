//! Portal channels for Wayland sessions (Linux only):
//! - PickColor portal: the system-native color picker UI (GNOME/KDE ship a
//!   magnifier) that returns the real screen pixel color on click. Wayland's
//!   security model forbids direct screen reads; this is the sanctioned path
//! - GlobalShortcuts portal: X11 global hotkeys never receive keys under
//!   Wayland (registered inside XWayland, not forwarded by the compositor);
//!   bind the pick hotkey through the compositor instead (configurable)
//!
//! ashpd is an async API: a dedicated thread runs a current-thread tokio
//! runtime; the UI thread triggers via atomic flags and reads results from
//! Mutex slots (same decoupling pattern as tray commands)

use crate::color::ColorModel;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// Application identity (shared by portal permission management, Dash window
/// matching and the .desktop file name)
const APP_ID: &str = "com.chromacraft.ColorPicker";

/// Installs a user-level .desktop entry and icon (idempotent, rewritten on
/// content change): portal app_id registration requires the app to exist;
/// also gives GNOME Dash a proper icon instead of the generic placeholder
fn ensure_desktop_entry() {
    let Ok(data_dir) = std::env::var("XDG_DATA_HOME")
        .or_else(|_| std::env::var("HOME").map(|h| format!("{h}/.local/share")))
    else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = exe.to_string_lossy().into_owned();

    // Icon: extract the embedded PNG into the hicolor theme dir (Icon= lookup by name)
    let icon_dir = format!("{data_dir}/icons/hicolor/256x256/apps");
    let icon_path = format!("{icon_dir}/{APP_ID}.png");
    if std::fs::create_dir_all(&icon_dir).is_ok() && !std::path::Path::new(&icon_path).exists() {
        let _ = std::fs::write(&icon_path, include_bytes!("../assets/icon.png"));
    }

    let apps_dir = format!("{data_dir}/applications");
    let desktop_path = format!("{apps_dir}/{APP_ID}.desktop");
    // Actions feed the GNOME Dash right-click menu (the menu itself is built
    // by the Shell; the app only provides action entries). In the single-instance
    // architecture "open main window" maps to recalling the existing window
    let content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=ChromaCraft Color Picker\n\
         Name[zh_CN]=\u{70ab}\u{5f69}\u{53d6}\u{8272}\u{5668}\n\
         Exec=\"{exe}\" %u\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         Categories=Graphics;Utility;\n\
         StartupWMClass=chromacraft\n\
         Actions=pick;show;\n\
         \n\
         [Desktop Action pick]\n\
         Name=Pick Color\n\
         Name[zh_CN]=\u{53d6}\u{8272}\n\
         Exec=\"{exe}\" --pick\n\
         \n\
         [Desktop Action show]\n\
         Name=Open Main Window\n\
         Name[zh_CN]=\u{6253}\u{5f00}\u{4e3b}\u{754c}\u{9762}\n\
         Exec=\"{exe}\"\n"
    );
    // Skip rewriting identical content (avoids bumping mtime on every launch,
    // which would trigger desktop database rebuilds)
    if std::fs::read_to_string(&desktop_path).map(|s| s == content).unwrap_or(false) {
        return;
    }
    if std::fs::create_dir_all(&apps_dir).is_ok() && std::fs::write(&desktop_path, content).is_ok() {
        // Refresh the desktop database (failure is harmless: portals read the
        // .desktop file directly)
        let _ = std::process::Command::new("update-desktop-database")
            .arg(&apps_dir)
            .status();
    }
}

/// Pick request flag (set by the UI, consumed by the portal thread)
static PICK_REQUEST: AtomicBool = AtomicBool::new(false);
/// Pick result slot: Some(Ok) = color, Some(Err) = failure (user cancel / missing portal)
static PICK_RESULT: OnceLock<Mutex<Option<Result<ColorModel, ()>>>> = OnceLock::new();
/// Hotkey activation flag (set by the portal thread, consumed by the UI)
static HOTKEY_FIRED: AtomicBool = AtomicBool::new(false);
/// Hotkey binding failure flag (unsupported compositor / denied; shown as a
/// warning on the settings page)
static HOTKEY_FAILED: AtomicBool = AtomicBool::new(false);
/// The portal thread is spawned only once
static SPAWNED: AtomicBool = AtomicBool::new(false);

fn result_slot() -> &'static Mutex<Option<Result<ColorModel, ()>>> {
    PICK_RESULT.get_or_init(|| Mutex::new(None))
}

/// UI call: request one pick (idempotent; ignored while a request is in flight)
pub fn request_pick() {
    ensure_runtime(None);
    PICK_REQUEST.store(true, Ordering::SeqCst);
}

/// UI per-frame call: take the pick result (None if pending; Some(Err) on cancel/failure)
pub fn take_pick_result() -> Option<Result<ColorModel, ()>> {
    result_slot().lock().ok()?.take()
}

/// UI per-frame call: consume the portal global hotkey activation flag
pub fn take_hotkey() -> bool {
    HOTKEY_FIRED.swap(false, Ordering::SeqCst)
}

/// UI call: whether hotkey binding failed (settings page shows an unavailable warning)
pub fn hotkey_failed() -> bool {
    HOTKEY_FAILED.load(Ordering::SeqCst)
}

/// Spawns the portal background thread (idempotent): pick service + global hotkey binding.
/// trigger: user-configured hotkey in portal syntax (e.g. "CTRL+ALT+c"); None falls back to the default
pub fn ensure_runtime(trigger: Option<String>) {
    if SPAWNED.swap(true, Ordering::SeqCst) {
        return;
    }
    let trigger = trigger
        .unwrap_or_else(|| crate::app::HotkeyConfig::default().portal_trigger().unwrap_or_else(|| "CTRL+ALT+c".into()));
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        // Tasks spawned on a current-thread runtime only progress while
        // block_on yields; join drives both loops concurrently (instead of
        // spawning and then blocking on just one)
        rt.block_on(async {
            // Portal app_id registration requires a matching .desktop entry to
            // exist (otherwise rejected with "App info not found"); a bare
            // binary has no installation record, so write a user-level entry first
            ensure_desktop_entry();
            // Non-sandboxed apps must register their app_id with the portal,
            // otherwise PickColor/GlobalShortcuts are rejected (NotAllowed:
            // An app id is required); failure is not fatal, keep trying
            if let Ok(app_id) = APP_ID.parse::<ashpd::AppID>()
                && let Err(err) = ashpd::register_host_app(app_id).await
            {
                eprintln!("Portal app-id registration failed: {err}");
            }
            // Hotkey binding is an independent task: failure (compositor lacks
            // GlobalShortcuts) does not affect picking
            futures_util::join!(hotkey_task(trigger), pick_loop());
        });
    });
}

/// Pick service loop: waits for UI requests and fetches colors via the
/// system-native picker UI
async fn pick_loop() {
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if !PICK_REQUEST.swap(false, Ordering::SeqCst) {
            continue;
        }
        let result = pick_color_once().await;
        if let Err(err) = &result {
            eprintln!("Portal PickColor failed: {err}");
        }
        if let Ok(mut slot) = result_slot().lock() {
            *slot = Some(result.map_err(|_| ()));
        }
    }
}

/// System-native picker UI (GNOME/KDE magnifier picker), returns 0.0-1.0 RGB
async fn pick_color_once() -> Result<ColorModel, ashpd::Error> {
    use ashpd::desktop::screenshot::{ColorOptions, ScreenshotProxy};
    let proxy = ScreenshotProxy::new().await?;
    let request = proxy.pick_color(None, ColorOptions::default()).await?;
    let color = request.response()?;
    let to_u8 = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Ok(ColorModel::new(
        to_u8(color.red()),
        to_u8(color.green()),
        to_u8(color.blue()),
    ))
}

/// Binds the pick hotkey and listens for activations.
/// The portal persists approved triggers and preferred_trigger only applies
/// to new IDs, so the shortcut ID is derived from a fingerprint of the trigger:
/// changing the key yields a new ID with no history, forcing the new key;
/// switching back returns to the old ID whose stored binding is exactly that
/// key. Bind only once per session: a second bind is rejected by GNOME and
/// kills the whole listener chain
async fn hotkey_task(trigger: String) {
    use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
    use ashpd::desktop::CreateSessionOptions;
    use futures_util::StreamExt;

    let shortcut_id = format!("pick-color-{:08x}", fnv1a(&trigger));
    let result = async {
        let proxy = GlobalShortcuts::new().await?;
        let session = proxy.create_session(CreateSessionOptions::default()).await?;
        let shortcut = NewShortcut::new(shortcut_id.as_str(), "Pick color / 取色")
            .preferred_trigger(trigger.as_str());
        let bound = proxy
            .bind_shortcuts(&session, &[shortcut], None, Default::default())
            .await?
            .response()?;

        // The actually effective trigger (first bind shows a compositor
        // confirmation dialog where the user may choose a different key)
        for s in bound.shortcuts() {
            println!("Portal hotkey bound: id={} trigger={}", s.id(), s.trigger_description());
        }

        let mut stream = proxy.receive_activated().await?;
        while let Some(activated) = stream.next().await {
            // Match by ID (not trigger): still fires if the user chose a
            // different key in the confirmation dialog
            if activated.shortcut_id() == shortcut_id {
                HOTKEY_FIRED.store(true, Ordering::SeqCst);
            }
        }
        Ok::<(), ashpd::Error>(())
    }
    .await;
    if let Err(err) = result {
        eprintln!("Portal global hotkey unavailable: {err}");
        HOTKEY_FAILED.store(true, Ordering::SeqCst);
    }
}

/// Trigger fingerprint (FNV-1a): derives a stable shortcut ID that changes with the key
fn fnv1a(s: &str) -> u32 {
    let mut hash: u32 = 0x811c9dc5;
    for b in s.bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    hash
}
