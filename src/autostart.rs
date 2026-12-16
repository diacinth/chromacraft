//! Autostart at login: state lives in the system, not in settings.json.
//! Windows writes an HKCU Run registry value; macOS writes a LaunchAgent plist;
//! Linux writes an XDG autostart .desktop entry.
//! Every entry passes --tray so login starts silently in the tray.

#[cfg(not(target_os = "windows"))]
use std::io::Error;
use std::io::Result;

#[cfg(target_os = "windows")]
const RUN_VALUE_NAME: &str = "ChromaCraft";
#[cfg(not(target_os = "windows"))]
const ENTRY_FILE_NAME: &str = "com.chromacraft.ColorPicker";

/// Whether autostart is currently enabled (queried live from the system;
/// drives the settings checkbox)
pub fn is_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::query_run_value().is_some()
    }
    #[cfg(target_os = "macos")]
    {
        macos::plist_path().map(|p| p.exists()).unwrap_or(false)
    }
    #[cfg(target_os = "linux")]
    {
        linux::desktop_path().map(|p| p.exists()).unwrap_or(false)
    }
}

/// Enables/disables autostart; returns io::Error on failure (UI shows a toast)
pub fn set_enabled(on: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    #[cfg(target_os = "windows")]
    {
        windows::set_run_value(on, &exe.to_string_lossy())
    }
    #[cfg(target_os = "macos")]
    {
        let path = macos::plist_path().ok_or_else(|| Error::other("no home directory"))?;
        if on {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, macos::plist_content(&exe.to_string_lossy()))
        } else {
            remove_if_exists(&path)
        }
    }
    #[cfg(target_os = "linux")]
    {
        let path = linux::desktop_path().ok_or_else(|| Error::other("no config directory"))?;
        if on {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, linux::desktop_content(&exe.to_string_lossy()))
        } else {
            remove_if_exists(&path)
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn remove_if_exists(path: &std::path::Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use std::io::{Error, Result};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegQueryValueExW, RegSetValueExW,
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    fn wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Reads the Run\ChromaCraft value (None if absent)
    pub fn query_run_value() -> Option<String> {
        let subkey = wide_nul(RUN_KEY);
        let name = wide_nul(super::RUN_VALUE_NAME);
        let mut key: HKEY = std::ptr::null_mut();
        let status = unsafe {
            RegCreateKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, std::ptr::null_mut(), REG_OPTION_NON_VOLATILE, KEY_READ, std::ptr::null(), &mut key, std::ptr::null_mut())
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let status = unsafe {
            RegQueryValueExW(key, name.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), buf.as_mut_ptr() as *mut u8, &mut len)
        };
        unsafe { RegCloseKey(key) };
        if status != ERROR_SUCCESS {
            return None;
        }
        let n = (len as usize / 2).min(buf.len());
        let end = buf[..n].iter().position(|&c| c == 0).unwrap_or(n);
        Some(String::from_utf16_lossy(&buf[..end]))
    }

    /// Writes/deletes Run\ChromaCraft = "exe path" --tray
    pub fn set_run_value(on: bool, exe: &str) -> Result<()> {
        let subkey = wide_nul(RUN_KEY);
        let name = wide_nul(super::RUN_VALUE_NAME);
        let mut key: HKEY = std::ptr::null_mut();
        let status = unsafe {
            RegCreateKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, std::ptr::null_mut(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, std::ptr::null(), &mut key, std::ptr::null_mut())
        };
        if status != ERROR_SUCCESS {
            return Err(Error::from_raw_os_error(status as i32));
        }
        let status = if on {
            let value = wide_nul(&format!("\"{exe}\" --tray"));
            unsafe {
                RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, value.as_ptr() as *const u8, (value.len() * 2) as u32)
            }
        } else {
            unsafe { RegDeleteValueW(key, name.as_ptr()) }
        };
        unsafe { RegCloseKey(key) };
        if status != ERROR_SUCCESS {
            return Err(Error::from_raw_os_error(status as i32));
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::path::PathBuf;

    pub fn plist_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join("Library/LaunchAgents").join(format!("{}.plist", super::ENTRY_FILE_NAME)))
    }

    /// LaunchAgent: runs at login (--tray starts silently in the tray);
    /// no launchctl load, takes effect at next login
    pub fn plist_content(exe: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n\
             <dict>\n\
             \t<key>Label</key>\n\
             \t<string>{label}</string>\n\
             \t<key>ProgramArguments</key>\n\
             \t<array>\n\
             \t\t<string>{exe}</string>\n\
             \t\t<string>--tray</string>\n\
             \t</array>\n\
             \t<key>RunAtLoad</key>\n\
             \t<true/>\n\
             \t<key>ProcessType</key>\n\
             \t<string>Interactive</string>\n\
             </dict>\n\
             </plist>\n",
            label = super::ENTRY_FILE_NAME,
        )
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::path::PathBuf;

    pub fn desktop_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("autostart").join(format!("{}.desktop", super::ENTRY_FILE_NAME)))
    }

    /// XDG autostart desktop entry (works on GNOME/KDE/Xfce); Exec path is
    /// quoted to survive spaces
    pub fn desktop_content(exe: &str) -> String {
        format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=ChromaCraft\n\
             Exec=\"{exe}\" --tray\n\
             Icon=com.chromacraft.ColorPicker\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n"
        )
    }
}