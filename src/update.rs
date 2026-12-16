//! 轻量更新检查：启动后后台查一次 GitHub Releases，发现更高版本经槽位回传，
//! 设置关于区被动提示 + 跳转下载。不自动下载/替换二进制；无更新/失败静默。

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

/// main 启动后调用一次（AtomicBool 防重入）：后台线程 GET latest release，超时 8s
pub fn spawn_check() {
    if CHECKED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        // rustls-no-provider 模式必须显式指定 ring 后端（否则 ureq 运行时 panic）；
        // 已有默认 provider 时忽略失败（幂等）。default_provider 自 0.23.48 标记废弃
        // 仅因 ring 不支持后量子算法：GitHub API 的 TLS 场景无影响，继续用 ring
        // 保持全平台纯 check 可行（aws-lc 需 C 交叉工具链）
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

/// UI 低频取结果（设置面板渲染时调用；取走即清空，提示存 app.update_info）
pub fn take_result() -> Option<UpdateInfo> {
    result_slot().lock().unwrap().take()
}

/// 版本号按 `.` 分段数值比较（缺段补 0）；仅 remote 严格更高才算有更新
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
        // 相等/更低/缺段补 0：均不算有更新
        assert!(!is_newer("0.9.0", "0.9.0"));
        assert!(!is_newer("0.9", "0.9.0"));
        assert!(!is_newer("0.8.9", "0.9.0"));
        assert!(!is_newer("garbage", "0.9.0"));
    }
}