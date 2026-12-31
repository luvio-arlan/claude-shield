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
use crate::gate_ipc::{ensure_gate_daemon_started, query_gate_status_brief};
#[cfg(any(windows, test))]
use crate::profiles::active_profile;
use serde::{Deserialize, Serialize};
use std::fs;
#[cfg(any(windows, test))]
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
#[cfg(test)]
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const AEGIS_BRAND: &str = "Aegis";
pub const AEGIS_LANGUAGE: &str = "en-US";
pub const AEGIS_ACCEPT_LANGUAGE: &str = "en-US,en;q=0.9";
/// `WKWebsiteDataStore.proxyConfigurations` (the fail-closed path) requires macOS 14.
pub const AEGIS_MIN_MACOS_MAJOR: u32 = 14;
pub const MAX_URL_LEN: usize = 8192;

pub use crate::exit_lease::{
    invalidate_verified_exit_lease, record_verified_exit_lease, sync_verified_exit_lease_from_gate,
    sync_verified_exit_lease_from_telemetry,
};

/// The active identity Aegis presents. Every field is enforced at the engine level by the
/// WebKit shell (process-pool timezone override, pinned AppleLanguages, WebRTC disabled,
/// isolated `WKWebsiteDataStore(forIdentifier: store_uuid)`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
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
    pub proxy_mode: Option<String>,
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
    pub gate_enabled: bool,
    pub proxy_port: u16,
    pub expected_ip: String,
    pub identity: AegisIdentity,
    pub fast_verified: bool,
    pub fast_loc: Option<String>,
    pub fast_colo: Option<String>,
    pub proxy_mode: Option<String>,
    pub message: String,
}

/// Zero-fork cached macOS version detection straight from SystemVersion.plist.
pub fn host_macos_version() -> String {
    static OS_VER: OnceLock<String> = OnceLock::new();
    OS_VER
        .get_or_init(|| {
            fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist")
                .ok()
                .and_then(|plist| plist_string_value(&plist, "ProductVersion"))
                .unwrap_or_else(|| "14.0".to_string())
        })
        .clone()
}

pub fn host_macos_major() -> u32 {
    host_macos_version()
        .split('.')
        .next()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0)
}

pub fn is_aegis_supported() -> bool {
    #[cfg(windows)] { true }
    #[cfg(unix)]
    { host_macos_major() >= AEGIS_MIN_MACOS_MAJOR }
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

fn identity_with_mode(cfg: &ShieldConfig) -> (AegisIdentity, Option<String>) {
    #[cfg(windows)]
    let profile = active_profile(cfg);
    #[cfg(unix)]
    let Ok(profile) = crate::profiles::strict_active_profile(cfg) else {
        return (AegisIdentity::default(), None);
    };
    let mode = if profile.mihomo_group.as_deref().is_some_and(|g| !g.trim().is_empty()) {
        crate::mihomo_ctl::current_proxy_mode(cfg)
    } else {
        None
    };
    (identity_for_profile(cfg, profile), mode)
}

fn identity_for_profile(cfg: &ShieldConfig, profile: crate::profiles::IdentityProfile) -> AegisIdentity {
    AegisIdentity {
        profile_id: profile.id,
        profile_name: profile.name,
        profile_color: profile.color,
        store_uuid: profile.store_uuid,
        timezone: cfg.target_tz.clone(),
        language: AEGIS_LANGUAGE.to_string(),
        accept_language: AEGIS_ACCEPT_LANGUAGE.to_string(),
        #[cfg(unix)] platform: format!("macOS {}", host_macos_version()),
        #[cfg(windows)] platform: "Windows".into(),
        #[cfg(unix)] webrtc: "disabled".to_string(),
        #[cfg(windows)] webrtc: "disable_non_proxied_udp".into(),
    }
}

/// Only the boot-bound, revocable lease proves a recent API + web + system check.
/// A telemetry file's mtime is the time of a write, not the time of the probe.
fn check_fresh_verified_telemetry(
    cfg: &ShieldConfig,
    known_gate: Option<&crate::gate_ipc::ProxyGateStatus>,
) -> (bool, Option<String>, Option<String>) {
    let gate_ok = known_gate.is_some_and(|gate| {
        gate.running && gate.mode == "open" && gate.gate_port != 0 && !gate.upstream_failing
            && gate.upstream_port == cfg.proxy_port
            && gate.core_version.as_deref() == Some(env!("CARGO_PKG_VERSION"))
    });
    if cfg.gate_enabled && cfg.is_ip_configured() && gate_ok {
        if let Some((loc, colo)) = crate::exit_lease::check_verified_exit_lease(cfg) {
            return (true, loc, colo);
        }
    }
    (false, None, None)
}

/// Fail-closed network path for Aegis: the 0ms gate must be listening on a valid port with matching upstream.
fn ensure_aegis_network_status(cfg: &ShieldConfig) -> Result<(u16, Option<crate::gate_ipc::ProxyGateStatus>), String> {
    if !cfg.is_ip_configured() {
        return Err("尚未完成一键部署，请先在 Claude Shield 中完成设置".to_string());
    }
    if !cfg.gate_enabled {
        return Ok((cfg.proxy_port, None));
    }
    let st = ensure_gate_daemon_started(cfg).map_err(|e| format!("保护通道未就绪：{}", e))?;
    if !st.running || st.gate_port == 0 {
        return Err("保护通道未就绪：0ms 保护闸门未绑定有效监听端口".to_string());
    }
    if st.core_version.as_deref() != Some(env!("CARGO_PKG_VERSION")) {
        return Err("保护服务版本未同步，请重新打开 Claude Shield 后重试。".into());
    }
    if st.upstream_port != cfg.proxy_port {
        return Err(format!(
            "保护通道端口未同步（当前上游 {}，期望 {}），请稍后重试",
            st.upstream_port, cfg.proxy_port
        ));
    }
    Ok((st.gate_port, Some(st)))
}

pub fn ensure_aegis_network(cfg: &ShieldConfig) -> Result<u16, String> {
    ensure_aegis_network_status(cfg).map(|(port, _)| port)
}

pub fn aegis_status(cfg: &ShieldConfig) -> AegisStatus {
    #[cfg(unix)]
    inbox::sweep_if_due(cfg);
    let app = find_aegis_app(cfg);
    let (identity, proxy_mode) = identity_with_mode(cfg);
    let (gate_ready, gate_port) = if cfg.gate_enabled {
        let gate = query_gate_status_brief(cfg);
        let port = if gate.running && gate.gate_port > 0 { gate.gate_port } else { cfg.client_proxy_port() };
        (gate.running && gate.mode == "open" && gate.gate_port > 0 && !gate.upstream_failing && gate.upstream_port == cfg.proxy_port
            && gate.core_version.as_deref() == Some(env!("CARGO_PKG_VERSION")), port)
    } else {
        (true, cfg.client_proxy_port())
    };
    AegisStatus {
        brand: AEGIS_BRAND.to_string(),
        installed: app.is_some(),
        app_path: app.map(|p| p.display().to_string()),
        running: is_aegis_running(cfg),
        supported: is_aegis_supported(),
        configured: cfg.is_ip_configured() && !identity.store_uuid.is_empty(),
        oauth_takeover: cfg.oauth_takeover(),
        gate_ready,
        gate_port,
        identity,
        proxy_mode,
    }
}

pub fn aegis_runtime(cfg: &ShieldConfig) -> AegisRuntime {
    let (identity, proxy_mode) = identity_with_mode(cfg);
    let scope = inbox_scope(cfg);
    let valid = scope.is_ok_and(|s| s.profile == identity.profile_id && s.store == identity.store_uuid);
    let configured = valid && cfg.is_ip_configured();
    let status = if valid {
        ensure_aegis_network_status(cfg)
    } else {
        Err("身份空间配置无效或已经变更，请重新打开控制台。".to_string())
    };
    match status {
        Ok((port, gate_st)) => {
            let (fast_verified, fast_loc, fast_colo) =
                check_fresh_verified_telemetry(cfg, gate_st.as_ref());
            AegisRuntime {
                ok: true,
                configured,
                gate_enabled: cfg.gate_enabled,
                proxy_port: port,
                expected_ip: cfg.expected_ip.clone(),
                identity,
                fast_verified,
                fast_loc,
                fast_colo,
                proxy_mode,
                message: "保护通道已就绪".to_string(),
            }
        }
        Err(message) => AegisRuntime {
            ok: false,
            configured,
            gate_enabled: cfg.gate_enabled,
            proxy_port: cfg.client_proxy_port(),
            expected_ip: if configured { cfg.expected_ip.clone() } else { String::new() },
            identity,
            fast_verified: false,
            fast_loc: None,
            fast_colo: None,
            proxy_mode,
            message,
        },
    }
}

/// Only valid `http(s)` URLs with a host, no credentials, and no control characters may reach the browser.
pub fn validate_launch_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() || url.len() > MAX_URL_LEN {
        return Err("链接为空或过长，已拒绝打开".to_string());
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("链接包含非法字符，已拒绝打开".to_string());
    }
    let parsed = reqwest::Url::parse(url)
        .map_err(|_| "链接格式无效，已拒绝打开".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("仅允许打开 HTTP 或 HTTPS 链接".to_string());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("链接包含内嵌凭据，已拒绝打开".to_string());
    }
    Ok(url.to_string())
}

#[path = "aegis_inbox.rs"]
mod inbox;
pub use inbox::{drain_inbox, enqueue_url, inbox_dir};
pub(crate) use inbox::drain_profile_inbox;
use inbox::inbox_scope;
#[cfg(unix)]
use inbox::enqueue_scoped;

fn blocked(url: &str, message: impl Into<String>) -> AegisLaunchOutcome {
    AegisLaunchOutcome {
        ok: false,
        action: "blocked".to_string(),
        url: if cfg!(windows) { url.to_string() } else { String::new() },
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
    #[cfg(windows)] let shown = url.clone().unwrap_or_default();
    #[cfg(unix)] let shown = String::new();
    #[cfg(unix)]
    let scope = match inbox_scope(cfg) {
        Ok(scope) => scope,
        Err(_) => return blocked("", "身份空间配置无效，已停止打开 Aegis"),
    };
    if !is_aegis_supported() {
        return blocked(&shown, "Aegis 需要 macOS 14 或更高版本");
    }
    let Some(app) = find_aegis_app(cfg) else {
        return blocked(&shown, "未找到 Aegis 浏览器，请在 Claude Shield 设置中重新部署");
    };
    if let Err(e) = ensure_aegis_network(cfg) {
        return blocked(&shown, e);
    }
    #[cfg(windows)] let launched = crate::platform::windows::aegis_win::launch(cfg,&app,url.as_deref());
    #[cfg(unix)] let launched = {
    let enqueued_path = if let Some(ref u) = url {
        match enqueue_scoped(cfg, u, scope) {
            Ok(p) => Some(p),
            Err(e) => return blocked(&shown, e),
        }
    } else {
        None
    };
    if crate::aegis_install::is_real_home(cfg) {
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
    let ok = Command::new("/usr/bin/open")
        .arg("-a")
        .arg(&app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        if let Some(p) = enqueued_path {
            let _ = fs::remove_file(p);
        }
    }
    ok
    };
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

#[cfg(windows)]
pub fn copy_to_clipboard(text: &str) {
    #[cfg(unix)]
    let program = PathBuf::from("/usr/bin/pbcopy");
    #[cfg(windows)]
    let Some(program) = std::env::var_os("SystemRoot").map(|p| PathBuf::from(p).join("System32/clip.exe")) else {
        return;
    };
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    if let Ok(mut child) = cmd.spawn() {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

/// Returns `true` when CLI `argv[1]` is a direct HTTP(S) URL passed via `$BROWSER`.
pub fn is_direct_oauth_url_arg(arg: &str) -> bool {
    let lower = arg.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// OAuth handoff shared by the CLI `open` interceptor and the macOS URL router (Claude Desktop):
/// macOS never copies credentials on failure or when takeover is disabled.
pub fn handle_oauth_url(cfg: &ShieldConfig, raw: &str) -> AegisLaunchOutcome {
    let url = match validate_launch_url(raw) {
        Ok(u) => u,
        Err(_) => return blocked("", "登录链接无效，已拦截"),
    };
    if cfg.oauth_takeover() {
        let out = open_in_aegis(cfg, Some(&url));
        if out.ok {
            return AegisLaunchOutcome {
                url: String::new(),
                message: "已在 Aegis 独立浏览器中打开授权页".to_string(),
                ..out
            };
        }
    }
    #[cfg(not(windows))]
    return blocked("", "授权页未打开，请启用 Aegis 接管并重试。链接未复制。");
    #[cfg(windows)]
    {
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
}

pub fn set_oauth_takeover(cfg: &ShieldConfig, enabled: bool) -> Result<bool, String> {
    #[cfg(windows)] crate::platform::windows::aegis_win::set_oauth(cfg,enabled)?;
    let body: &[u8] = if enabled { b"aegis\n" } else { b"clipboard\n" };
    crate::fs_atomic::write_atomic(&cfg.config_dir.join("oauth_browser_mode"), body, 0o600)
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
    fn fast_path_requires_a_current_gate_and_api_verified_lease_not_file_mtime() {
        let home = crate::TestTempPath(temp_home("api-lease"));
        let mut cfg = ShieldConfig::from_home(home.to_path_buf());
        cfg.expected_ip = "192.0.2.66".into();
        let mut gate = crate::gate_ipc::ProxyGateStatus::stopped(&cfg);
        gate.running = true;
        gate.mode = "open".into();
        gate.core_version = Some(env!("CARGO_PKG_VERSION").into());
        let channel = serde_json::json!({"reachable":true, "ip":cfg.expected_ip, "loc":"US"});
        cfg.write_config_json("last_telemetry.json", &serde_json::json!({
            "expected_ip": cfg.expected_ip, "proxy_port": cfg.proxy_port,
            "proxy":channel, "claude_edge":channel, "tun":channel
        })).unwrap();
        assert!(!check_fresh_verified_telemetry(&cfg, Some(&gate)).0);
        record_verified_exit_lease(&cfg, Some("US"), None);
        assert!(check_fresh_verified_telemetry(&cfg, Some(&gate)).0);
        gate.core_version = None;
        assert!(!check_fresh_verified_telemetry(&cfg, Some(&gate)).0);
        gate.core_version = Some(env!("CARGO_PKG_VERSION").into());
        gate.mode = "paused".into();
        assert!(!check_fresh_verified_telemetry(&cfg, Some(&gate)).0);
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
    }

    #[test]
    fn identity_is_pinned_to_config_and_english_without_webrtc() {
        let mut cfg = ShieldConfig::from_home(temp_home("id"));
        cfg.target_tz = "Asia/Tokyo".to_string();
        let id = identity_for_profile(&cfg, active_profile(&cfg));
        assert_eq!(id.timezone, "Asia/Tokyo");
        assert_eq!(id.language, "en-US");
        assert_eq!(id.accept_language, "en-US,en;q=0.9");
        #[cfg(unix)] { assert_eq!(id.webrtc, "disabled"); assert!(id.platform.starts_with("macOS ")); }
        #[cfg(windows)] { assert_eq!(id.webrtc,"disable_non_proxied_udp"); assert!(id.platform.starts_with("Windows")); }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn inbox_removes_only_expired_handoffs_even_after_an_interrupted_claim() {
        let home = crate::TestTempPath(temp_home("inbox-expired"));
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        let old = enqueue_url(&cfg, "https://example.org/old").unwrap();
        let dir = inbox_dir(&cfg);
        let claimed = dir.join(".claiming.321.123.url");
        let partial = dir.join(format!(".{}.tmp", old.file_name().unwrap().to_str().unwrap()));
        let unrelated = dir.join(".claiming.321.notes.url");
        let fresh = dir.join(".claiming.321.321.url");
        for path in [&claimed, &partial, &unrelated, &fresh] {
            fs::write(path, "unclaimed").unwrap();
        }
        for path in [&old, &claimed, &partial, &unrelated] {
            fs::File::open(path).unwrap().set_modified(SystemTime::now() - Duration::from_secs(150)).unwrap();
        }
        let new = enqueue_url(&cfg, "https://example.org/active").unwrap();
        assert!(!old.exists() && !partial.exists() && !claimed.exists());
        assert!(unrelated.exists() && fresh.exists() && new.exists());
        assert_eq!(drain_inbox(&cfg), ["https://example.org/active"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn invalid_profiles_cannot_expose_the_primary_store_as_a_fallback() {
        let home = crate::TestTempPath(temp_home("invalid-profile"));
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        fs::create_dir_all(&cfg.config_dir).unwrap();
        fs::write(cfg.config_dir.join("profiles.json"), "{").unwrap();
        let rt = aegis_runtime(&cfg);
        assert!(!rt.ok && !rt.configured && rt.identity.store_uuid.is_empty());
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

    #[cfg(target_os = "macos")]
    #[test]
    fn launch_errors_and_json_never_echo_private_urls() {
        let home = crate::TestTempPath(temp_home("redaction"));
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        for raw in ["file:///private-marker", "https://invalid:bad/login?code=private-marker",
                    "https://claude.ai/oauth?code=private-marker"] {
            let outcome = open_in_aegis(&cfg, Some(raw));
            assert!(!outcome.ok);
            assert!(!serde_json::to_string(&outcome).unwrap().contains("private-marker"));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn inbox_does_not_restore_unscoped_or_another_stores_links() {
        use std::os::unix::fs::PermissionsExt;
        let home = crate::TestTempPath(temp_home("inbox-scope"));
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        let queued = enqueue_url(&cfg, "https://example.org/one?code=private").unwrap();
        assert_eq!(fs::metadata(&queued).unwrap().permissions().mode() & 0o777, 0o600);
        let dir = inbox_dir(&cfg);
        fs::write(dir.join("legacy.url"), "https://example.org/legacy").unwrap();
        crate::profiles::rotate_profile_store_uuid(&cfg, "primary").unwrap();
        assert!(drain_inbox(&cfg).is_empty());
        assert!(!queued.exists());
        let valid = "https://example.org/valid?state=a%20b#part";
        enqueue_url(&cfg, valid).unwrap();
        let scope = inbox_scope(&cfg).unwrap();
        assert!(drain_profile_inbox(&cfg, "other", &scope.store).is_empty());
        assert!(drain_profile_inbox(&cfg, &scope.profile, "old-store").is_empty());
        assert_eq!(drain_profile_inbox(&cfg, &scope.profile, &scope.store), [valid]);
        fs::write(cfg.config_dir.join("profiles.json"), "{").unwrap();
        assert!(enqueue_url(&cfg, valid).is_err());
        assert!(!aegis_runtime(&cfg).configured);
    }

    #[test]
    fn oauth_takeover_flag_roundtrips_and_defaults_on() {
        let home = temp_home("oauth");
        let cfg = ShieldConfig::from_home(home.clone());
        assert!(cfg.oauth_takeover());
        set_oauth_takeover(&cfg, false).expect("disable");
        #[cfg(target_os = "macos")]
        {
            let disabled = ShieldConfig::from_home(home.clone());
            let out = handle_oauth_url(&disabled, "https://claude.ai/oauth?code=private");
            assert!(!out.ok && out.action == "blocked" && !out.url.contains("private"));
        }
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
        assert!(rt.proxy_mode.is_none());
        assert!(aegis_status(&cfg).proxy_mode.is_none());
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
    fn direct_oauth_url_arg_matches_http_and_https_only() {
        assert!(is_direct_oauth_url_arg("https://claude.ai/oauth?code=1"));
        assert!(is_direct_oauth_url_arg("http://localhost:54321/callback"));
        assert!(!is_direct_oauth_url_arg("gate-daemon"));
        assert!(!is_direct_oauth_url_arg("javascript:alert(1)"));
        assert!(!is_direct_oauth_url_arg("file:///C:/Windows/System32"));
    }
}
