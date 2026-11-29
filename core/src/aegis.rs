//! Aegis — the single native, isolated browser of the Claude Shield suite.
//!
//! Rust owns the browser *contract*: the pinned network identity, the fail-closed network
//! path (0ms gate), OAuth handoff and the URL inbox. The Swift/WebKit shell in
//! `browser/Sources/` only renders it. There is exactly ONE engine (system WebKit) and ONE
//! stable identity per Mac: no engine tiers, no fingerprint seeds, nothing to "refresh".
//! A stable, boring identity is the safest identity; rotating fingerprints is what risk
//! engines flag.

use crate::aegis_install::{find_aegis_app, is_aegis_running};
use crate::config::ShieldConfig;
use crate::gate_ipc::{ensure_gate_daemon_started, query_gate_status};
use crate::profiles::active_profile;
use crate::purity_score::is_region_supported;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const AEGIS_BRAND: &str = "Aegis";
pub const AEGIS_LANGUAGE: &str = "en-US";
pub const AEGIS_ACCEPT_LANGUAGE: &str = "en-US,en;q=0.9";
/// `WKWebsiteDataStore.proxyConfigurations` (the fail-closed path) requires macOS 14.
pub const AEGIS_MIN_MACOS_MAJOR: u32 = 14;
const INBOX_TTL: Duration = Duration::from_secs(15 * 60);
const FAST_VERIFY_TTL: Duration = Duration::from_secs(5);
const MAX_URL_LEN: usize = 8192;

pub use crate::exit_lease::{
    invalidate_verified_exit_lease, record_verified_exit_lease, sync_verified_exit_lease_from_gate,
    sync_verified_exit_lease_from_telemetry,
};

/// The active identity Aegis presents. Every field is enforced at the engine level by the
/// WebKit shell (process-pool timezone override, pinned AppleLanguages, WebRTC disabled,
/// isolated `WKWebsiteDataStore(forIdentifier: store_uuid)`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisIdentity {
    pub profile_id: String,
    pub profile_name: String,
    pub profile_color: String,
    pub store_uuid: String,
    pub timezone: String,
    pub language: String,
    pub accept_language: String,
    pub platform: String,
    pub webrtc: String,
}

/// Console-facing snapshot. Deliberately plain: installed / running / protected.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AegisStatus {
    pub brand: String,
    pub installed: bool,
    pub app_path: Option<String>,
    pub running: bool,
    pub supported: bool,
    pub configured: bool,
    pub oauth_takeover: bool,
    pub gate_ready: bool,
    pub gate_port: u16,
    pub identity: AegisIdentity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AegisLaunchOutcome {
    pub ok: bool,
    /// `opened` | `clipboard` | `blocked`
    pub action: String,
    pub url: String,
    pub message: String,
}

/// Runtime contract handed to the Aegis app at startup (after the gate is ensured).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AegisRuntime {
    pub ok: bool,
    pub configured: bool,
    pub proxy_port: u16,
    pub expected_ip: String,
    pub identity: AegisIdentity,
    pub fast_verified: bool,
    pub fast_loc: Option<String>,
    pub fast_colo: Option<String>,
    pub message: String,
}

/// Zero-fork macOS version detection straight from SystemVersion.plist.
pub fn host_macos_version() -> String {
    let fallback = || "14.0".to_string();
    let Ok(plist) = fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist") else {
        return fallback();
    };
    plist_string_value(&plist, "ProductVersion").unwrap_or_else(fallback)
}

pub fn host_macos_major() -> u32 {
    host_macos_version()
        .split('.')
        .next()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0)
}

pub fn is_aegis_supported() -> bool {
    host_macos_major() >= AEGIS_MIN_MACOS_MAJOR
}

/// Minimal XML plist `<key>K</key><string>V</string>` reader (no external deps, no fork).
pub fn plist_string_value(plist: &str, key: &str) -> Option<String> {
    let marker = format!("<key>{}</key>", key);
    let rest = &plist[plist.find(&marker)? + marker.len()..];
    let open = rest.find("<string>")?;
    // The value must belong to this key: only whitespace may separate them.
    if !rest[..open].trim().is_empty() {
        return None;
    }
    let after = &rest[open + "<string>".len()..];
    let value = after[..after.find("</string>")?].trim();
    (!value.is_empty()).then(|| value.to_string())
}

pub fn aegis_identity(cfg: &ShieldConfig) -> AegisIdentity {
    let profile = active_profile(cfg);
    AegisIdentity {
        profile_id: profile.id,
        profile_name: profile.name,
        profile_color: profile.color,
        store_uuid: profile.store_uuid,
        timezone: cfg.target_tz.clone(),
        language: AEGIS_LANGUAGE.to_string(),
        accept_language: AEGIS_ACCEPT_LANGUAGE.to_string(),
        platform: format!("macOS {}", host_macos_version()),
        webrtc: "disabled".to_string(),
    }
}

/// Fail-closed fast-path check: only returns `(true, loc, colo)` when the live 0ms gate is open
/// AND either a fresh boot-bound verified exit lease (<= 45s) or a fresh telemetry snapshot (<= 5s)
/// proves Proxy + TUN + Claude-edge IPs all match `cfg.expected_ip` in supported regions.
fn check_fresh_verified_telemetry(cfg: &ShieldConfig) -> (bool, Option<String>, Option<String>) {
    if !cfg.is_ip_configured() {
        return (false, None, None);
    }
    let gate = query_gate_status(cfg);
    if cfg.gate_enabled && (!gate.running || gate.mode != "open") {
        return (false, None, None);
    }
    if let Some((loc, colo)) = crate::exit_lease::check_verified_exit_lease(cfg) {
        return (true, loc, colo);
    }
    let path = cfg.config_dir.join("last_telemetry.json");
    let Ok(meta) = fs::metadata(&path) else {
        return (false, None, None);
    };
    let fresh = meta
        .modified()
        .ok()
        .and_then(|m| SystemTime::now().duration_since(m).ok())
        .map(|age| age <= FAST_VERIFY_TTL)
        .unwrap_or(false);
    if !fresh {
        return (false, None, None);
    }
    let Ok(raw) = fs::read_to_string(&path) else {
        return (false, None, None);
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return (false, None, None);
    };
    let expected = val.pointer("/expected_ip").and_then(|v| v.as_str()).unwrap_or("");
    if expected != cfg.expected_ip {
        return (false, None, None);
    }
    let check_chan = |ptr: &str| -> bool {
        let reachable = val
            .pointer(&format!("{}/reachable", ptr))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let ip = val
            .pointer(&format!("{}/ip", ptr))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        reachable && ip == cfg.expected_ip
    };
    if !check_chan("/proxy") || !check_chan("/tun") || !check_chan("/claude_edge") {
        return (false, None, None);
    }
    let edge_loc = val
        .pointer("/claude_edge/loc")
        .and_then(|v| v.as_str())
        .map(String::from);
    let tun_loc = val
        .pointer("/tun/loc")
        .and_then(|v| v.as_str())
        .map(String::from);
    if let Some(ref loc) = edge_loc {
        if !is_region_supported(loc) {
            return (false, None, None);
        }
    }
    if let Some(ref loc) = tun_loc {
        if !is_region_supported(loc) {
            return (false, None, None);
        }
    }
    let colo = val
        .pointer("/claude_edge/colo")
        .and_then(|v| v.as_str())
        .map(String::from);
    (true, edge_loc, colo)
}

/// Fail-closed network path for Aegis: the 0ms gate must be listening before any page loads.
pub fn ensure_aegis_network(cfg: &ShieldConfig) -> Result<u16, String> {
    if !cfg.is_ip_configured() {
        return Err("尚未完成一键部署，请先在 Claude Shield 中完成设置".to_string());
    }
    if !cfg.gate_enabled {
        return Ok(cfg.proxy_port);
    }
    ensure_gate_daemon_started(cfg)
        .map(|st| st.gate_port)
        .map_err(|e| format!("保护通道未就绪：{}", e))
}

pub fn aegis_status(cfg: &ShieldConfig) -> AegisStatus {
    let app = find_aegis_app(cfg);
    let gate_ready = if cfg.gate_enabled {
        let gate = query_gate_status(cfg);
        gate.running && gate.mode == "open"
    } else {
        true
    };
    AegisStatus {
        brand: AEGIS_BRAND.to_string(),
        installed: app.is_some(),
        app_path: app.map(|p| p.display().to_string()),
        running: is_aegis_running(cfg),
        supported: is_aegis_supported(),
        configured: cfg.is_ip_configured(),
        oauth_takeover: cfg.oauth_takeover(),
        gate_ready,
        gate_port: cfg.client_proxy_port(),
        identity: aegis_identity(cfg),
    }
}

pub fn aegis_runtime(cfg: &ShieldConfig) -> AegisRuntime {
    let identity = aegis_identity(cfg);
    let configured = cfg.is_ip_configured();
    match ensure_aegis_network(cfg) {
        Ok(port) => {
            let (fast_verified, fast_loc, fast_colo) = check_fresh_verified_telemetry(cfg);
            AegisRuntime {
                ok: true,
                configured,
                proxy_port: port,
                expected_ip: cfg.expected_ip.clone(),
                identity,
                fast_verified,
                fast_loc,
                fast_colo,
                message: "保护通道已就绪".to_string(),
            }
        }
        Err(message) => AegisRuntime {
            ok: false,
            configured,
            proxy_port: cfg.client_proxy_port(),
            expected_ip: if configured { cfg.expected_ip.clone() } else { String::new() },
            identity,
            fast_verified: false,
            fast_loc: None,
            fast_colo: None,
            message,
        },
    }
}

/// Only plain `http(s)` links with no control characters may ever reach the browser.
pub fn validate_launch_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() || url.len() > MAX_URL_LEN {
        return Err("链接为空或过长，已拒绝打开".to_string());
    }
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("https://") && !lower.starts_with("http://") {
        return Err(format!("仅允许打开 http(s) 安全链接，已拒绝: {}", url));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("链接包含非法字符，已拒绝打开".to_string());
    }
    Ok(url.to_string())
}

fn extract_url_host(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .or_else(|| {
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("https://") {
                Some(&trimmed[8..])
            } else if lower.starts_with("http://") {
                Some(&trimmed[7..])
            } else {
                None
            }
        })?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host_port = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
    let host = if let Some(inner) = host_port.strip_prefix('[') {
        inner.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let clean = host.trim().trim_end_matches('.').to_ascii_lowercase();
    (!clean.is_empty()).then_some(clean)
}

fn is_claude_host(host: &str) -> bool {
    matches!(host, "claude.ai" | "anthropic.com" | "claude.com")
        || host.ends_with(".claude.ai")
        || host.ends_with(".anthropic.com")
        || host.ends_with(".claude.com")
}

fn is_known_oauth_idp_host(host: &str) -> bool {
    matches!(
        host,
        "accounts.google.com"
            | "appleid.apple.com"
            | "login.microsoftonline.com"
            | "login.live.com"
            | "auth0.com"
            | "sso.anthropic.com"
    ) || host.ends_with(".auth0.com")
        || host.ends_with(".okta.com")
}

fn percent_decode_basic(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Strict host-based Claude/Anthropic URL matcher:
/// Matches direct `claude.ai` / `anthropic.com` / `claude.com` hosts, or known OAuth IdPs
/// ONLY when an OAuth redirect parameter points to a Claude/Anthropic host.
pub fn is_claude_oauth_url(raw: &str) -> bool {
    let Some(host) = extract_url_host(raw) else {
        return false;
    };
    if is_claude_host(&host) {
        return true;
    }
    if !is_known_oauth_idp_host(&host) {
        return false;
    }
    let Some((_, query_and_frag)) = raw.split_once('?') else {
        return false;
    };
    let query = query_and_frag.split('#').next().unwrap_or(query_and_frag);
    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "redirect_uri" | "continue" | "return_to" | "next" | "state_url" | "callback"
        ) {
            let decoded = percent_decode_basic(v);
            if extract_url_host(&decoded).map(|h| is_claude_host(&h)).unwrap_or(false) {
                return true;
            }
        }
    }
    false
}

pub fn inbox_dir(cfg: &ShieldConfig) -> PathBuf {
    cfg.config_dir.join("aegis").join("inbox")
}

/// Atomically enqueue a URL for Aegis (0600 temp file + rename). Aegis drains the inbox on
/// launch, on activation and through a kqueue directory watcher, so no Apple Events, URL
/// scheme claims or default-browser registration are ever needed.
pub fn enqueue_url(cfg: &ShieldConfig, url: &str) -> Result<PathBuf, String> {
    let clean = validate_launch_url(url)?;
    let dir = inbox_dir(cfg);
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建 Aegis 收件箱: {}", e))?;
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let name = format!("{:024}-{}.url", nanos, std::process::id());
    let tmp = dir.join(format!(".{}.tmp", name));
    let dst = dir.join(&name);
    let write = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(clean.as_bytes()));
    if let Err(e) = write.and_then(|_| fs::rename(&tmp, &dst)) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("无法写入 Aegis 收件箱: {}", e));
    }
    Ok(dst)
}

/// Drain every pending URL (oldest first). Stale entries (> 15 min) are discarded so an old
/// OAuth link can never pop up unexpectedly.
pub fn drain_inbox(cfg: &ShieldConfig) -> Vec<String> {
    let Ok(entries) = fs::read_dir(inbox_dir(cfg)) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.ends_with(".url") && !n.starts_with('.'))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    let now = SystemTime::now();
    let mut urls = Vec::new();
    for path in files {
        let fresh = fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .map(|age| age <= INBOX_TTL)
            .unwrap_or(false);
        let content = fs::read_to_string(&path).unwrap_or_default();
        let _ = fs::remove_file(&path);
        if let (true, Ok(url)) = (fresh, validate_launch_url(&content)) {
            urls.push(url);
        }
    }
    urls
}

fn blocked(url: &str, message: impl Into<String>) -> AegisLaunchOutcome {
    AegisLaunchOutcome {
        ok: false,
        action: "blocked".to_string(),
        url: url.to_string(),
        message: message.into(),
    }
}

/// Open Aegis (optionally on `url`). Fail-closed: refuses when the gate cannot be ensured.
pub fn open_in_aegis(cfg: &ShieldConfig, raw_url: Option<&str>) -> AegisLaunchOutcome {
    let url = match raw_url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(u) => match validate_launch_url(u) {
            Ok(v) => Some(v),
            Err(e) => return blocked(u, e),
        },
        None => None,
    };
    let shown = url.clone().unwrap_or_default();
    if !is_aegis_supported() {
        return blocked(&shown, "Aegis 需要 macOS 14 或更高版本");
    }
    let Some(app) = find_aegis_app(cfg) else {
        return blocked(&shown, "未找到 Aegis 浏览器，请在 Claude Shield 设置中重新部署");
    };
    if let Err(e) = ensure_aegis_network(cfg) {
        return blocked(&shown, e);
    }
    if let Some(ref u) = url {
        if let Err(e) = enqueue_url(cfg, u) {
            return blocked(&shown, e);
        }
    }
    if crate::aegis_install::is_real_home(cfg) {
        // Pre-pin Aegis's per-app Cocoa locale before very first launch so WebKit never caches host locale.
        let _ = Command::new("/usr/bin/defaults")
            .args(["write", crate::aegis_install::AEGIS_BUNDLE_ID, "AppleLanguages", "-array", "en-US"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = Command::new("/usr/bin/defaults")
            .args(["write", crate::aegis_install::AEGIS_BUNDLE_ID, "AppleLocale", "-string", "en_US"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let launched = Command::new("/usr/bin/open")
        .arg("-a")
        .arg(&app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !launched {
        return blocked(&shown, "无法启动 Aegis 浏览器");
    }
    AegisLaunchOutcome {
        ok: true,
        action: "opened".to_string(),
        url: shown,
        message: "已在 Aegis 中打开".to_string(),
    }
}

pub fn copy_to_clipboard(text: &str) {
    if let Ok(mut child) = Command::new("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

/// OAuth handoff shared by the CLI `open` interceptor and the macOS URL router (Claude Desktop):
/// Opens directly in Aegis without polluting Universal Clipboard with OAuth tokens; only copies
/// to clipboard when takeover is disabled or Aegis launch fails.
pub fn handle_oauth_url(cfg: &ShieldConfig, raw: &str) -> AegisLaunchOutcome {
    let url = match validate_launch_url(raw) {
        Ok(u) => u,
        Err(e) => return blocked(raw.trim(), e),
    };
    if cfg.oauth_takeover() {
        let out = open_in_aegis(cfg, Some(&url));
        if out.ok {
            return AegisLaunchOutcome {
                message: "已在 Aegis 独立浏览器中打开授权页".to_string(),
                ..out
            };
        }
    }
    copy_to_clipboard(&url);
    if crate::aegis_install::is_real_home(cfg) {
        crate::guard::send_macos_notification(
            "Claude Shield · 已拦截登录链接",
            "授权链接已复制到剪贴板，请粘贴到 Aegis 完成登录。",
            None,
        );
    }
    AegisLaunchOutcome {
        ok: true,
        action: "clipboard".to_string(),
        url,
        message: "授权链接已复制到剪贴板".to_string(),
    }
}

pub fn set_oauth_takeover(cfg: &ShieldConfig, enabled: bool) -> Result<bool, String> {
    fs::create_dir_all(&cfg.config_dir).map_err(|e| format!("无法创建配置目录: {}", e))?;
    fs::write(
        cfg.config_dir.join("oauth_browser_mode"),
        if enabled { "aegis\n" } else { "clipboard\n" },
    )
    .map_err(|e| format!("写入登录接管设置失败: {}", e))?;
    Ok(enabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn temp_home(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("cs-aegis-{}-{}-{}", tag, std::process::id(), nanos))
    }

    #[test]
    fn url_validator_only_admits_plain_http_links() {
        assert!(validate_launch_url("https://claude.ai/login?x=1").is_ok());
        assert!(validate_launch_url("  http://localhost:8080/  ").is_ok());
        assert!(validate_launch_url("file:///etc/passwd").is_err());
        assert!(validate_launch_url("javascript:alert(1)").is_err());
        assert!(validate_launch_url("https://claude.ai/\nInjected").is_err());
        assert!(validate_launch_url("https://claude.ai/a b").is_err());
        assert!(validate_launch_url("").is_err());
        assert!(is_claude_oauth_url("https://claude.ai/oauth/authorize?client_id=1"));
        assert!(is_claude_oauth_url(
            "https://accounts.google.com/o/oauth2/v2/auth?redirect_uri=https%3A%2F%2Fclaude.ai%2Fapi%2Fauth%2Fgoogle"
        ));
        assert!(!is_claude_oauth_url("https://github.com/anthropic"));
    }

    #[test]
    fn identity_is_pinned_to_config_and_english_without_webrtc() {
        let mut cfg = ShieldConfig::from_home(temp_home("id"));
        cfg.target_tz = "Asia/Tokyo".to_string();
        let id = aegis_identity(&cfg);
        assert_eq!(id.timezone, "Asia/Tokyo");
        assert_eq!(id.language, "en-US");
        assert_eq!(id.accept_language, "en-US,en;q=0.9");
        assert_eq!(id.webrtc, "disabled");
        assert!(id.platform.starts_with("macOS "));
    }

    #[test]
    fn inbox_roundtrip_is_ordered_validated_and_consumed() {
        let home = temp_home("inbox");
        let cfg = ShieldConfig::from_home(home.clone());
        enqueue_url(&cfg, "https://claude.ai/one").expect("enqueue one");
        enqueue_url(&cfg, "https://claude.ai/two").expect("enqueue two");
        assert!(enqueue_url(&cfg, "file:///etc/hosts").is_err());
        fs::write(inbox_dir(&cfg).join("zzz-forged.url"), "javascript:alert(1)").expect("forge");
        let urls = drain_inbox(&cfg);
        assert_eq!(urls, vec!["https://claude.ai/one", "https://claude.ai/two"]);
        assert!(drain_inbox(&cfg).is_empty());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn oauth_takeover_flag_roundtrips_and_defaults_on() {
        let home = temp_home("oauth");
        let cfg = ShieldConfig::from_home(home.clone());
        assert!(cfg.oauth_takeover());
        set_oauth_takeover(&cfg, false).expect("disable");
        assert!(!ShieldConfig::from_home(home.clone()).oauth_takeover());
        set_oauth_takeover(&cfg, true).expect("enable");
        assert!(ShieldConfig::from_home(home.clone()).oauth_takeover());
        fs::write(cfg.config_dir.join("oauth_browser_mode"), "capsule\n").expect("legacy");
        assert!(ShieldConfig::from_home(home.clone()).oauth_takeover());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn unconfigured_runtime_fails_closed() {
        let home = temp_home("runtime");
        let cfg = ShieldConfig::from_home(home.clone());
        let rt = aegis_runtime(&cfg);
        assert!(!rt.ok);
        assert!(!rt.configured);
        assert!(rt.expected_ip.is_empty());
        let out = open_in_aegis(&cfg, Some("javascript:alert(1)"));
        assert!(!out.ok);
        assert_eq!(out.action, "blocked");
        assert!(!Path::new(&inbox_dir(&cfg)).exists());
    }

    #[test]
    fn plist_reader_extracts_only_the_matching_value() {
        let plist = "<dict><key>ProductVersion</key>\n  <string>27.2.1</string><key>Other</key><string>x</string></dict>";
        assert_eq!(plist_string_value(plist, "ProductVersion").as_deref(), Some("27.2.1"));
        assert_eq!(plist_string_value(plist, "Missing"), None);
        let mismatched = "<key>A</key><true/><key>B</key><string>v</string>";
        assert_eq!(plist_string_value(mismatched, "A"), None);
    }

    #[test]
    fn oauth_url_matcher_strictly_checks_host_and_idp_redirect() {
        assert!(is_claude_oauth_url("https://claude.ai/login"));
        assert!(is_claude_oauth_url("https://console.anthropic.com/oauth/authorize"));
        assert!(is_claude_oauth_url("https://accounts.google.com/o/oauth2/v2/auth?redirect_uri=https%3A%2F%2Fclaude.ai%2Fapi%2Fauth%2Fcallback"));
        assert!(!is_claude_oauth_url("https://evil.com/?r=claude.ai"));
        assert!(!is_claude_oauth_url("https://notclaude.ai/login"));
        assert!(!is_claude_oauth_url("https://github.com/search?q=anthropic.com"));
        assert!(!is_claude_oauth_url("https://accounts.google.com/o/oauth2/v2/auth?redirect_uri=https%3A%2F%2Fexample.com"));
    }
}
