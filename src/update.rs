//! Lightweight update check: queries GitHub Releases once in the background
//! after startup; a newer version is delivered via a slot and shown in the
//! settings About section with a link to the release page. Never downloads or
//! replaces the binary; stays silent when up to date or on failure.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const RELEASES_API: &str = "https://api.github.com/repos/diacinth/chromacraft/releases/latest";

#[derive(Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
}

static CHECKED: AtomicBool = AtomicBool::new(false);
static RESULT: OnceLock<Mutex<Option<UpdateInfo>>> = OnceLock::new();

fn result_slot() -> &'static Mutex<Option<UpdateInfo>> {
    RESULT.get_or_init(|| Mutex::new(None))
}

/// Called once after startup (AtomicBool guards re-entry): spawns a background
/// thread that GETs the latest release with an 8s timeout
pub fn spawn_check() {
    if CHECKED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        // rustls-no-provider requires installing the ring backend explicitly
        // (otherwise ureq panics at runtime); ignore failure if a provider is
        // already installed (idempotent). default_provider is deprecated since
        // 0.23.48 only because ring lacks post-quantum algorithms, which does
        // not affect TLS to the GitHub API. Sticking with ring keeps pure-Rust
        // cross-platform builds working (aws-lc needs a C cross toolchain).
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .user_agent(concat!("chromacraft/", env!("CARGO_PKG_VERSION")))
            .build()
            .new_agent();
        let Ok(mut resp) = agent.get(RELEASES_API).call() else {
            return;
        };
        let Ok(json) = resp.body_mut().read_json::<serde_json::Value>() else {
            return;
        };
        let (Some(tag), Some(url)) = (json["tag_name"].as_str(), json["html_url"].as_str()) else {
            return;
        };
        let version = tag.trim_start_matches('v');
        if is_newer(version, env!("CARGO_PKG_VERSION")) {
            *result_slot().lock().unwrap() = Some(UpdateInfo {
                version: version.to_string(),
                url: url.to_string(),
            });
        }
    });
}

/// Takes the check result, clearing the slot (None until a newer version is found)
pub fn take_result() -> Option<UpdateInfo> {
    result_slot().lock().unwrap().take()
}

/// Compares versions numerically segment by segment on `.` (missing segments
/// count as 0); an update exists only if remote is strictly higher
fn is_newer(remote: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches('v')
            .split('.')
            .map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0))
            .collect()
    };
    let a = parse(remote);
    let b = parse(current);
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn test_version_compare() {
        assert!(is_newer("0.10.0", "0.9.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("0.9.1", "0.9.0"));
        assert!(is_newer("v0.9.1", "0.9.0"));
        assert!(is_newer("0.10", "0.9.0"));
        // Equal / lower / zero-padded missing segments: not an update
        assert!(!is_newer("0.9.0", "0.9.0"));
        assert!(!is_newer("0.9", "0.9.0"));
        assert!(!is_newer("0.8.9", "0.9.0"));
        assert!(!is_newer("garbage", "0.9.0"));
    }
}