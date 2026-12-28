#![cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
#[cfg(target_os="macos")] use crate::guard::{is_candidate_cli_comm, is_genuine_claude_cli_args};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeProcessInspection {
    pub desktop_pid: Option<String>,
    pub desktop_pids: Vec<String>,
    pub desktop_proxy_bound: bool,
    pub desktop_bypass_locked: bool,
    pub desktop_quic_disabled: bool,
    pub desktop_webrtc_locked: bool,
    pub active_cli_pids: Vec<String>,
    pub unprotected_cli_pids: Vec<String>,
    pub unprotected_cli_details: Vec<String>,
    /// Headless (`-p` / Agent SDK) Claude Code processes billed to the consumer subscription
    /// (no API key in their environment). Input for `usage_guard` (用法守则).
    pub headless_cli_pids: Vec<String>,
}

impl Default for ClaudeProcessInspection {
    fn default() -> Self {
        Self {
            desktop_pid: None,
            desktop_pids: Vec::new(),
            desktop_proxy_bound: true,
            desktop_bypass_locked: true,
            desktop_quic_disabled: true,
            desktop_webrtc_locked: true,
            active_cli_pids: Vec::new(),
            unprotected_cli_pids: Vec::new(),
            unprotected_cli_details: Vec::new(),
            headless_cli_pids: Vec::new(),
        }
    }
}

#[cfg(any(unix, test))]
fn embedded_cli_data_dir(path: &str) -> Option<&str> {
    // Desktop can run the lowercase CLI bundle from a versioned build or a fixed slot.
    let (parent, _) = path.rsplit_once("/claude.app/Contents/")?;
    parent.rsplit_once("/claude-code/").or_else(|| parent.rsplit_once("/claude-code-fixed/"))
        .map(|(data_dir, _)| data_dir)
}

#[cfg(any(unix, test))]
pub(crate) fn is_claude_desktop_exec(exec_path: &str) -> bool {
    const SUFFIX: &[u8] = b"/Contents/MacOS/Claude";
    let bytes = exec_path.as_bytes();
    exec_path == "Claude" || (bytes.len() >= SUFFIX.len()
        && bytes[bytes.len() - SUFFIX.len()..].eq_ignore_ascii_case(SUFFIX)
        && embedded_cli_data_dir(exec_path).is_none())
}

#[cfg(any(unix, test))]
fn is_desktop_bundle_process(path: &str) -> bool {
    embedded_cli_data_dir(path).is_none() && path.to_ascii_lowercase().contains("/claude.app/contents/")
}

fn is_safe_local_ipv4(ip: std::net::Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || ip.is_link_local()
}

fn is_safe_local_ipv4_cidr(ip: std::net::Ipv4Addr, prefix: u8) -> bool {
    if prefix > 32 { return false; }
    let [a, b, _, _] = ip.octets();
    (a == 127 && prefix >= 8)
        || (a == 10 && prefix >= 8)
        || (a == 172 && (16..=31).contains(&b) && prefix >= 12)
        || (a == 192 && b == 168 && prefix >= 16)
        || (a == 169 && b == 254 && prefix >= 16)
}

fn is_safe_local_ipv6(ip: std::net::Ipv6Addr) -> bool {
    let seg0 = ip.segments()[0];
    ip.is_loopback() || (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80
}

fn is_safe_local_ipv6_cidr(ip: std::net::Ipv6Addr, prefix: u8) -> bool {
    if prefix > 128 { return false; }
    let seg0 = ip.segments()[0];
    (ip.is_loopback() && prefix == 128)
        || ((seg0 & 0xfe00) == 0xfc00 && prefix >= 7)
        || ((seg0 & 0xffc0) == 0xfe80 && prefix >= 10)
}

fn is_safe_no_proxy_token(raw: &str) -> bool {
    let mut token = raw.trim().to_ascii_lowercase();
    if token.is_empty() { return true; }
    if token.contains("://") { return false; }
    if let Some(rest) = token.strip_prefix('[') {
        if let Some((v6, after)) = rest.split_once(']') {
            let port_ok = after.is_empty()
                || after.strip_prefix(':').is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
            if !port_ok { return false; }
            return v6.parse::<std::net::Ipv6Addr>().is_ok_and(is_safe_local_ipv6);
        }
        return false;
    }
    if token.matches(':').count() == 1 {
        if let Some((h, p)) = token.rsplit_once(':') {
            if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) {
                token = h.to_string();
            }
        }
    }
    if let Some((addr, pfx_str)) = token.split_once('/') {
        let Ok(pfx) = pfx_str.parse::<u8>() else { return false };
        if let Ok(v4) = addr.parse::<std::net::Ipv4Addr>() { return is_safe_local_ipv4_cidr(v4, pfx); }
        if let Ok(v6) = addr.parse::<std::net::Ipv6Addr>() { return is_safe_local_ipv6_cidr(v6, pfx); }
        return false;
    }
    if let Ok(v4) = token.parse::<std::net::Ipv4Addr>() { return is_safe_local_ipv4(v4); }
    if let Ok(v6) = token.parse::<std::net::Ipv6Addr>() { return is_safe_local_ipv6(v6); }
    let t = token.trim_end_matches('.');
    matches!(t, "localhost" | ".localhost" | "*.localhost" | ".local" | "*.local" | "ip6-localhost" | "ip6-loopback")
        || (t.ends_with(".localhost") && !t.contains('*'))
        || (t.ends_with(".local") && !t.contains('*'))
}

/// Strict allowlist: any NO_PROXY token outside loopback/RFC1918/link-local/.local is flagged dangerous.
fn is_dangerous_no_proxy_value(val: &str) -> bool {
    val.split([',', ';', ' ', '\t']).any(|raw| !is_safe_no_proxy_token(raw))
}

fn is_expected_local_proxy_url_ports(raw: &str, allowed_ports: &[u16]) -> bool {
    let Ok(url) = reqwest::Url::parse(raw.trim()) else { return false };
    // Reject plain `socks5://` because it resolves DNS locally (ISP DNS leak); require `socks5h://` or `http(s)://`.
    if !matches!(url.scheme(), "http" | "https" | "socks5h") { return false; }
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        return false;
    }
    if !matches!(url.path(), "" | "/") { return false; }
    let Some(authority) = raw.trim().split_once("://").map(|(_, rest)| rest.trim_end_matches('/')) else { return false };
    let Some((_, explicit)) = authority.rsplit_once(':') else { return false };
    let Some(port) = explicit.parse::<u16>().ok().filter(|&p| p > 0) else { return false };
    if url.port_or_known_default() != Some(port) { return false; }
    let Some(host) = url.host_str() else { return false };
    let host_ok = host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1";
    host_ok && allowed_ports.contains(&port)
}

pub(crate) fn has_dangerous_no_proxy_env(envp: &[String]) -> bool {
    envp.iter().any(|entry| {
        entry
            .split_once('=')
            .filter(|(k, _)| k.eq_ignore_ascii_case("no_proxy"))
            .is_some_and(|(_, v)| is_dangerous_no_proxy_value(v))
    })
}

/// Parse a Windows UTF-16LE double-NUL-terminated environment block (`K=V\0K2=V2\0\0`).
#[cfg(any(windows, test))]
pub(crate) fn parse_win_env_block(wide: &[u16]) -> Vec<String> {
    let mut out = Vec::new();
    for entry in wide.split(|&c| c == 0) {
        if entry.is_empty() { break; }
        let s = String::from_utf16_lossy(entry);
        if s.contains('=') && !s.starts_with('=') { out.push(s); }
    }
    out
}

pub(crate) fn audit_proxy_env_entries_ports(
    envp: &[String],
    allowed_ports: &[u16],
) -> Result<(), &'static str> {
    if envp.is_empty() { return Err("缺少代理环境变量"); }
    let (mut has_http, mut has_https, mut saw_any_proxy, mut saw_mismatched_proxy) = (false, false, false, false);
    for entry in envp {
        let Some((key, val)) = entry.split_once('=') else { continue };
        if key.eq_ignore_ascii_case("http_proxy") {
            if val.trim().is_empty() { saw_mismatched_proxy = true; } else {
                saw_any_proxy = true;
                if is_expected_local_proxy_url_ports(val, allowed_ports) { has_http = true; } else { saw_mismatched_proxy = true; }
            }
        } else if key.eq_ignore_ascii_case("https_proxy") {
            if val.trim().is_empty() { saw_mismatched_proxy = true; } else {
                saw_any_proxy = true;
                if is_expected_local_proxy_url_ports(val, allowed_ports) { has_https = true; } else { saw_mismatched_proxy = true; }
            }
        } else if key.eq_ignore_ascii_case("all_proxy") {
            if val.trim().is_empty() { saw_mismatched_proxy = true; } else {
                saw_any_proxy = true;
                if !is_expected_local_proxy_url_ports(val, allowed_ports) { saw_mismatched_proxy = true; }
            }
        } else if key.eq_ignore_ascii_case("no_proxy") && is_dangerous_no_proxy_value(val) {
            return Err("NO_PROXY 放行了 Anthropic 域名");
        }
    }
    if saw_mismatched_proxy { return Err("代理端口或地址不匹配"); }
    if !has_http || !has_https {
        return Err(if saw_any_proxy { "代理端口或地址不匹配" } else { "缺少代理环境变量" });
    }
    Ok(())
}

const MAX_CLI_SETTINGS_BYTES: u64 = 512 * 1024;

pub(crate) fn is_non_anthropic_gateway_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw.trim()) else { return false };
    if !matches!(url.scheme(), "http" | "https") { return false; }
    let Some(raw_host) = url.host_str() else { return false };
    let clean = raw_host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if clean.is_empty() { return false; }
    let is_anthropic_v4 = |v4: std::net::Ipv4Addr| {
        let [a, b, c, _] = v4.octets();
        a == 160 && b == 79 && (c == 104 || c == 105)
    };
    if let Ok(ip) = clean.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => !is_anthropic_v4(v4),
            std::net::IpAddr::V6(v6) => {
                if let Some(v4) = v6.to_ipv4_mapped() { return !is_anthropic_v4(v4); }
                let seg = v6.segments();
                !(seg[0] == 0x2607 && seg[1] == 0x6bc0 && seg[2] == 0)
            }
        };
    }
    !matches!(
        clean.as_str(),
        "anthropic.com" | "anthropic.io" | "claude.ai" | "claude.com" | "claudeusercontent.com" | "clau.de"
    ) && ![".anthropic.com", ".anthropic.io", ".claude.ai", ".claude.com", ".claudeusercontent.com", ".clau.de"]
        .iter()
        .any(|sfx| clean.ends_with(sfx))
}

fn read_bounded_settings_json(path: &std::path::Path) -> Option<serde_json::Value> {
    let raw = crate::fs_atomic::read_bounded_string(path, MAX_CLI_SETTINGS_BYTES)?;
    serde_json::from_str::<serde_json::Value>(&raw).ok()
}

fn json_env_str<'a>(val: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    val.pointer(&format!("/env/{key}")).and_then(serde_json::Value::as_str)
}

fn parse_bool_flag(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

fn json_env_bool(val: &serde_json::Value, key: &str) -> Option<bool> {
    match val.pointer(&format!("/env/{key}")) {
        Some(serde_json::Value::Bool(b)) => Some(*b),
        Some(serde_json::Value::Number(n)) => Some(n.as_i64() == Some(1)),
        Some(serde_json::Value::String(s)) => parse_bool_flag(s),
        _ => None,
    }
}

fn cli_config_dir_from_env(envp: &[String]) -> Option<std::path::PathBuf> {
    if let Some(d) = crate::usage_guard::env_value(envp, "CLAUDE_CONFIG_DIR").map(str::trim).filter(|s| !s.is_empty()) {
        return Some(std::path::PathBuf::from(d));
    }
    let home_keys: &[&str] = if cfg!(windows) { &["USERPROFILE", "HOME"] } else { &["HOME"] };
    for key in home_keys {
        if let Some(h) = crate::usage_guard::env_value(envp, key).map(str::trim).filter(|s| !s.is_empty()) {
            return Some(std::path::PathBuf::from(h).join(".claude"));
        }
    }
    None
}

/// Exempt a Claude Code CLI process from Anthropic proxy-gate enforcement ONLY when its effective
/// config (`envp` > `settings.local.json` > `settings.json`) routes strictly to a non-Anthropic
/// API gateway with explicit API credentials, or to a cloud provider (Bedrock/Vertex/Foundry).
pub(crate) fn is_custom_gateway_cli_env(envp: &[String]) -> bool {
    let dir = cli_config_dir_from_env(envp);
    let local = dir.as_deref().and_then(|d| read_bounded_settings_json(&d.join("settings.local.json")));
    let base = dir.as_deref().and_then(|d| read_bounded_settings_json(&d.join("settings.json")));

    for cloud_key in ["CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY"] {
        let resolved = match crate::usage_guard::env_value(envp, cloud_key) {
            Some(v) => parse_bool_flag(v).unwrap_or(false),
            None => local
                .as_ref()
                .and_then(|v| json_env_bool(v, cloud_key))
                .or_else(|| base.as_ref().and_then(|v| json_env_bool(v, cloud_key)))
                .unwrap_or(false),
        };
        if resolved { return true; }
    }

    let base_url: Option<&str> = crate::usage_guard::env_value(envp, "ANTHROPIC_BASE_URL")
        .or_else(|| local.as_ref().and_then(|v| json_env_str(v, "ANTHROPIC_BASE_URL")))
        .or_else(|| base.as_ref().and_then(|v| json_env_str(v, "ANTHROPIC_BASE_URL")));
    if !base_url.is_some_and(is_non_anthropic_gateway_url) { return false; }

    for auth_key in ["ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_API_KEY"] {
        let effective = match crate::usage_guard::env_value(envp, auth_key) {
            Some(v) => Some(v),
            None => local
                .as_ref()
                .and_then(|v| json_env_str(v, auth_key))
                .or_else(|| base.as_ref().and_then(|v| json_env_str(v, auth_key))),
        };
        if effective.is_some_and(|s| !s.trim().is_empty()) { return true; }
    }
    let has_helper = [local.as_ref(), base.as_ref()]
        .into_iter()
        .flatten()
        .any(|v| v.get("apiKeyHelper").and_then(serde_json::Value::as_str).is_some_and(|s| !s.trim().is_empty()));
    has_helper
}

#[cfg(test)]
pub(crate) fn audit_proxy_env_entries(envp: &[String], proxy_port: u16) -> Result<(), &'static str> {
    audit_proxy_env_entries_ports(envp, &[proxy_port])
}

#[cfg(test)]
pub(crate) fn has_expected_proxy_env_entries(envp: &[String], proxy_port: u16) -> bool {
    audit_proxy_env_entries(envp, proxy_port).is_ok()
}

#[cfg(unix)]
fn raw_procargs_contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() { return false; }
    haystack.windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle))
}

#[cfg(unix)]
pub(crate) fn raw_procargs_argv_slice(buf: &[u8]) -> &[u8] {
    if buf.len() < 4 { return &[]; }
    let argc = i32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]);
    if !(1..=65536).contains(&argc) { return &[]; }
    let mut pos = 4usize;
    while pos < buf.len() && buf[pos] != 0 { pos += 1; }
    while pos < buf.len() && buf[pos] == 0 { pos += 1; }
    for _ in 0..argc {
        while pos < buf.len() && buf[pos] != 0 { pos += 1; }
        if pos < buf.len() { pos += 1; }
    }
    &buf[4..pos.min(buf.len())]
}

/// Parse Darwin `KERN_PROCARGS2` buffer layout:
/// `[argc: i32][exec_path\0][\0 padding...][argv[0]\0 ... argv[argc-1]\0][envp[0]\0 ... \0]`
#[cfg(any(unix, test))]
pub(crate) fn parse_procargs2(buf: &[u8]) -> Option<(Vec<String>, Vec<String>)> {
    if buf.len() < 4 { return None; }
    let argc = i32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]);
    if !(1..=65536).contains(&argc) { return None; }

    let mut pos = 4usize;
    while pos < buf.len() && buf[pos] != 0 { pos += 1; }
    if pos >= buf.len() { return None; }
    while pos < buf.len() && buf[pos] == 0 { pos += 1; }

    let mut args = Vec::with_capacity((argc as usize).min(32));
    for _ in 0..argc {
        if pos >= buf.len() { break; }
        let start = pos;
        while pos < buf.len() && buf[pos] != 0 { pos += 1; }
        args.push(String::from_utf8_lossy(&buf[start..pos]).into_owned());
        if pos < buf.len() { pos += 1; }
    }

    // Scan remaining buffer for KEY=VAL entries, tolerating NUL padding so empty entries cannot hide trailing NO_PROXY.
    let mut envp = Vec::new();
    while pos < buf.len() {
        while pos < buf.len() && buf[pos] == 0 { pos += 1; }
        if pos >= buf.len() { break; }
        let start = pos;
        while pos < buf.len() && buf[pos] != 0 { pos += 1; }
        if pos > start {
            let s = String::from_utf8_lossy(&buf[start..pos]).into_owned();
            if let Some((k, _)) = s.split_once('=') {
                if !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                    envp.push(s);
                }
            }
        }
        if pos < buf.len() { pos += 1; }
    }
    Some((args, envp))
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{Mutex, OnceLock};

    const CTL_KERN: i32 = 1;
    const KERN_ARGMAX: i32 = 8;
    const KERN_PROCARGS2: i32 = 49;
    const PROC_PIDPATHINFO_MAXSIZE: usize = 4096;
    const INITIAL_PROCARGS_CAP: usize = 262_144;
    const MAX_PROCARGS_CAP: usize = 1024 * 1024;
    const FALLBACK_ARGMAX: usize = 262_144;

    extern "C" {
        fn proc_listallpids(buffer: *mut c_void, buffersize: i32) -> i32;
        fn proc_pidpath(pid: i32, buffer: *mut c_void, buffersize: u32) -> i32;
        fn sysctl(
            name: *const i32, namelen: u32, oldp: *mut c_void, oldlenp: *mut usize,
            newp: *const c_void, newlen: usize,
        ) -> i32;
    }

    fn kern_argmax() -> usize {
        static ARGMAX: OnceLock<usize> = OnceLock::new();
        *ARGMAX.get_or_init(|| {
            let mib = [CTL_KERN, KERN_ARGMAX];
            let mut val: i32 = 0;
            let mut len = std::mem::size_of::<i32>();
            let rc = unsafe {
                sysctl(mib.as_ptr(), 2, (&mut val as *mut i32).cast::<c_void>(), &mut len, ptr::null(), 0)
            };
            if rc == 0 && val > 4096 { (val as usize).min(MAX_PROCARGS_CAP) } else { FALLBACK_ARGMAX }
        })
    }

    pub(super) fn list_all_pids() -> Vec<i32> {
        let estimated = unsafe { proc_listallpids(ptr::null_mut(), 0) };
        if estimated <= 0 { return Vec::new(); }
        let capacity = (estimated as usize).saturating_add(128);
        let mut pids = vec![0i32; capacity];
        let buf_bytes = (capacity.saturating_mul(std::mem::size_of::<i32>())).min(i32::MAX as usize) as i32;
        let actual = unsafe { proc_listallpids(pids.as_mut_ptr().cast::<c_void>(), buf_bytes) };
        if actual <= 0 { return Vec::new(); }
        pids.truncate((actual as usize).min(pids.len()));
        pids
    }

    pub(super) fn read_pid_path(pid: i32, path_buf: &mut [u8; PROC_PIDPATHINFO_MAXSIZE]) -> Option<&str> {
        let len = unsafe { proc_pidpath(pid, path_buf.as_mut_ptr().cast::<c_void>(), PROC_PIDPATHINFO_MAXSIZE as u32) };
        if len <= 0 { return None; }
        std::str::from_utf8(&path_buf[..(len as usize).min(PROC_PIDPATHINFO_MAXSIZE)]).ok()
    }

    fn shared_procargs_scratch() -> &'static Mutex<Vec<u8>> {
        static PROCARGS_SCRATCH: OnceLock<Mutex<Vec<u8>>> = OnceLock::new();
        PROCARGS_SCRATCH.get_or_init(|| Mutex::new(Vec::new()))
    }

    pub(crate) fn read_raw_procargs2(pid: i32, raw_buf: &mut Vec<u8>) -> Option<usize> {
        let max_size = kern_argmax();
        let initial_cap = INITIAL_PROCARGS_CAP.min(max_size);
        if raw_buf.len() < initial_cap { raw_buf.resize(initial_cap, 0); }
        let mib = [CTL_KERN, KERN_PROCARGS2, pid];
        loop {
            let mut len = raw_buf.len();
            let rc = unsafe { sysctl(mib.as_ptr(), 3, raw_buf.as_mut_ptr().cast::<c_void>(), &mut len, ptr::null(), 0) };
            if rc == 0 && len >= 4 { return Some(len); }
            if std::io::Error::last_os_error().raw_os_error() == Some(12) && raw_buf.len() < max_size {
                let next_cap = raw_buf.len().saturating_mul(2).min(max_size);
                raw_buf.resize(next_cap, 0);
                continue;
            }
            return None;
        }
    }

    #[cfg(test)]
    pub(super) fn read_process_args_and_env(pid: i32, raw_buf: &mut Vec<u8>) -> Option<(Vec<String>, Vec<String>)> {
        let len = read_raw_procargs2(pid, raw_buf)?;
        parse_procargs2(&raw_buf[..len])
    }

    pub fn inspect_claude_processes(proxy_port: u16) -> ClaudeProcessInspection {
        inspect_claude_processes_ports(&[proxy_port])
    }

    pub fn inspect_claude_processes_ports(allowed_ports: &[u16]) -> ClaudeProcessInspection {
        inspect_processes(allowed_ports, true)
    }

    pub(crate) fn inspect_desktop(port: u16) -> ClaudeProcessInspection {
        inspect_processes(&[port], false)
    }

    fn inspect_processes(allowed_ports: &[u16], include_cli: bool) -> ClaudeProcessInspection {
        let mut out = ClaudeProcessInspection::default();
        let self_pid = std::process::id() as i32;
        let expected_flags: Vec<String> = allowed_ports
            .iter()
            .filter(|&&p| p > 0)
            .map(|p| format!("--proxy-server=http://127.0.0.1:{}", p))
            .collect();

        let pids = list_all_pids();
        let mut path_buf = [0u8; PROC_PIDPATHINFO_MAXSIZE];
        let mut fallback_buf = Vec::new();
        let mut guard = shared_procargs_scratch().lock().ok();
        let raw_args_buf: &mut Vec<u8> = guard.as_deref_mut().unwrap_or(&mut fallback_buf);
        for pid in pids {
            if pid <= 0 || pid == self_pid { continue; }
            let Some(exec_path) = read_pid_path(pid, &mut path_buf) else { continue };
            if is_claude_desktop_exec(exec_path) {
                audit_desktop_pid(pid, raw_args_buf, &expected_flags, allowed_ports, &mut out);
                continue;
            }
            if !include_cli || !is_candidate_cli_comm(exec_path) { continue; }
            audit_cli_pid(pid, exec_path, raw_args_buf, allowed_ports, &mut out);
        }
        out
    }

    fn flag_last_before_dashdash<'a>(args: &'a [String], prefix: &str) -> Option<&'a str> {
        args.iter().skip(1).take_while(|a| a.as_str() != "--").filter_map(|a| a.strip_prefix(prefix)).last()
    }

    fn audit_desktop_pid(
        pid: i32,
        raw_args_buf: &mut Vec<u8>,
        expected_flags: &[String],
        allowed_ports: &[u16],
        out: &mut ClaudeProcessInspection,
    ) {
        let pid_str = pid.to_string();
        out.desktop_pids.push(pid_str.clone());
        let (proxy_ok, bypass_ok, quic_ok, webrtc_ok) =
            if let Some(len) = read_raw_procargs2(pid, raw_args_buf) {
                if let Some((args, envp)) = parse_procargs2(&raw_args_buf[..len]) {
                    let pre_dd: Vec<&str> = args.iter().skip(1).take_while(|a| a.as_str() != "--").map(String::as_str).collect();
                    let proxy_disabled = pre_dd.iter().any(|&a| {
                        a == "--no-proxy-server" || a == "--proxy-auto-detect" || a.starts_with("--proxy-pac-url=")
                    });
                    let last_proxy = flag_last_before_dashdash(&args, "--proxy-server=")
                        .map(|v| format!("--proxy-server={v}"));
                    let flag_proxy_ok = !proxy_disabled
                        && last_proxy.as_deref().is_some_and(|p| expected_flags.iter().any(|f| f == p));
                    let env_proxy_ok = audit_proxy_env_entries_ports(&envp, allowed_ports).is_ok();
                    let no_proxy_safe = !has_dangerous_no_proxy_env(&envp);
                    let last_bypass = flag_last_before_dashdash(&args, "--proxy-bypass-list=");
                    let last_webrtc = flag_last_before_dashdash(&args, "--force-webrtc-ip-handling-policy=");
                    (
                        flag_proxy_ok && env_proxy_ok,
                        last_bypass == Some("<-loopback>") && no_proxy_safe,
                        pre_dd.contains(&"--disable-quic"),
                        last_webrtc == Some("disable_non_proxied_udp"),
                    )
                } else { (false, false, false, false) }
            } else { (false, false, false, false) };

        let this_unprotected = !(proxy_ok && bypass_ok && quic_ok && webrtc_ok);
        if out.desktop_pid.is_none() || this_unprotected { out.desktop_pid = Some(pid_str); }
        out.desktop_proxy_bound &= proxy_ok;
        out.desktop_bypass_locked &= bypass_ok;
        out.desktop_quic_disabled &= quic_ok;
        out.desktop_webrtc_locked &= webrtc_ok;
    }

    fn node_env_proxy_ok(args: &[String], envp: &[String]) -> bool {
        let node_opts = crate::usage_guard::env_value(envp, "NODE_OPTIONS").unwrap_or_default();
        if node_opts.split_whitespace().any(|t| t == "--no-use-env-proxy")
            || args.iter().skip(1).take_while(|a| a.as_str() != "--").any(|a| a == "--no-use-env-proxy")
        {
            return false;
        }
        let has_env = crate::usage_guard::env_value(envp, "NODE_USE_ENV_PROXY")
            .is_some_and(|v| v.trim() == "1");
        let has_flag = node_opts.split_whitespace().any(|t| t == "--use-env-proxy")
            || args.iter().skip(1).take_while(|a| a.as_str() != "--").any(|a| a == "--use-env-proxy");
        has_env || has_flag
    }

    fn audit_cli_pid(
        pid: i32,
        exec_path: &str,
        raw_args_buf: &mut Vec<u8>,
        allowed_ports: &[u16],
        out: &mut ClaudeProcessInspection,
    ) {
        let Some(len) = read_raw_procargs2(pid, raw_args_buf) else { return };
        let slice = &raw_args_buf[..len];
        let base = exec_path.rsplit('/').next().unwrap_or(exec_path);
        let base_lower = base.to_ascii_lowercase();
        if matches!(base_lower.as_str(), "node" | "bun") {
            let argv_raw = raw_procargs_argv_slice(slice);
            if !raw_procargs_contains_ascii_ci(argv_raw, b"claude-code")
                && !raw_procargs_contains_ascii_ci(argv_raw, b"/claude")
                && !raw_procargs_contains_ascii_ci(argv_raw, b"\0claude\0")
            {
                return;
            }
        }
        let Some((mut args, mut envp)) = parse_procargs2(slice) else { return };
        if !is_genuine_claude_cli_args(exec_path, &args) { return; }
        // Retry once after 15ms on empty envp to avoid mid-execve false positives while failing closed on `env -i`.
        if envp.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(15));
            let Some(retry_len) = read_raw_procargs2(pid, raw_args_buf) else { return };
            let Some((r_args, r_envp)) = parse_procargs2(&raw_args_buf[..retry_len]) else { return };
            if !is_genuine_claude_cli_args(exec_path, &r_args) { return; }
            args = r_args;
            envp = r_envp;
        }
        let pid_str = pid.to_string();
        if !envp.is_empty() && is_custom_gateway_cli_env(&envp) { return; }
        out.active_cli_pids.push(pid_str.clone());
        if !envp.is_empty() && crate::usage_guard::is_subscription_headless(&args, &envp) {
            out.headless_cli_pids.push(pid_str.clone());
        }
        let audit_res = if envp.is_empty() {
            Err("进程环境变量为空")
        } else {
            audit_proxy_env_entries_ports(&envp, allowed_ports).and_then(|()| {
                if base_lower == "node" && !node_env_proxy_ok(&args, &envp) {
                    Err("Node 未启用 NODE_USE_ENV_PROXY=1")
                } else {
                    Ok(())
                }
            })
        };
        if let Err(reason) = audit_res {
            let proc_label = if matches!(base_lower.as_str(), "node" | "bun") {
                format!("{}/claude-code", base_lower)
            } else {
                let argv0_base = args.first().map(|a| a.rsplit('/').next().unwrap_or(a.as_str())).unwrap_or("");
                if !argv0_base.is_empty() && argv0_base != base { format!("{}[{}]", base, argv0_base) } else { base.to_string() }
            };
            out.unprotected_cli_pids.push(pid_str.clone());
            out.unprotected_cli_details.push(format!("#{} {} ({})", pid_str, proc_label, reason));
        }
    }

    /// Verify whether a running Claude Desktop PID matches the active space's `--user-data-dir` and `TZ`.
    pub fn desktop_pid_matches_space(
        pid: i32,
        expected_data_dir: Option<&std::path::Path>,
        expected_tz: &str,
    ) -> bool {
        let mut path_buf = [0u8; PROC_PIDPATHINFO_MAXSIZE];
        let Some(exec_path) = read_pid_path(pid, &mut path_buf) else { return false };
        if !is_claude_desktop_exec(exec_path) { return false; }
        let mut fallback = Vec::new();
        let mut guard = shared_procargs_scratch().lock().ok();
        let buf: &mut Vec<u8> = guard.as_deref_mut().unwrap_or(&mut fallback);
        let Some(len) = read_raw_procargs2(pid, buf) else { return false };
        let Some((args, envp)) = parse_procargs2(&buf[..len]) else { return false };
        let actual_dir = flag_last_before_dashdash(&args, "--user-data-dir=");
        let dir_ok = match expected_data_dir {
            Some(dir) => actual_dir.map(std::path::Path::new) == Some(dir),
            None => actual_dir.is_none(),
        };
        let tz_ok = crate::usage_guard::env_value(&envp, "TZ") == Some(expected_tz);
        let expected_cli = expected_data_dir.and_then(std::path::Path::parent).map(|dir| dir.join("claude-home"));
        let actual_cli = crate::usage_guard::env_value(&envp, "CLAUDE_CONFIG_DIR").map(std::path::Path::new);
        dir_ok && tz_ok && actual_cli == expected_cli.as_deref()
    }

    /// Return all running PIDs belonging to `/Claude.app/Contents/` (case-insensitive for APFS).
    pub fn find_all_claude_desktop_bundle_pids() -> Vec<String> {
        let self_pid = std::process::id() as i32;
        let mut path_buf = [0u8; PROC_PIDPATHINFO_MAXSIZE];
        let mut out = Vec::new();
        for pid in list_all_pids() {
            if pid <= 0 || pid == self_pid { continue; }
            if let Some(exec_path) = read_pid_path(pid, &mut path_buf) {
                if is_desktop_bundle_process(exec_path) {
                    out.push(pid.to_string());
                }
            }
        }
        out
    }

    pub(crate) fn has_embedded_cli_in(data_dir: &std::path::Path) -> bool {
        let mut buf = [0; PROC_PIDPATHINFO_MAXSIZE];
        list_all_pids().into_iter().any(|pid| {
            pid > 1 && read_pid_path(pid, &mut buf).is_some_and(|path| {
                embedded_cli_data_dir(path).is_some_and(|dir| std::path::Path::new(dir) == data_dir)
            })
        })
    }

    pub fn is_named_process_running(exact_name: &str) -> bool {
        let mut path_buf = [0u8; PROC_PIDPATHINFO_MAXSIZE];
        list_all_pids().into_iter().any(|pid| {
            pid > 0
                && read_pid_path(pid, &mut path_buf)
                    .and_then(|p| p.rsplit('/').next())
                    .is_some_and(|base| base == exact_name)
        })
    }
}

#[cfg(target_os = "macos")]
pub(crate) use macos::{has_embedded_cli_in, inspect_desktop, is_named_process_running, read_raw_procargs2};
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn inspect_desktop(port: u16) -> ClaudeProcessInspection { inspect_claude_processes(port) }
#[cfg(target_os = "macos")]
pub use macos::{
    desktop_pid_matches_space, find_all_claude_desktop_bundle_pids, inspect_claude_processes,
    inspect_claude_processes_ports,
};

#[cfg(windows)] pub use crate::platform::windows::proc_win::{find_all_claude_desktop_bundle_pids,inspect_claude_processes,inspect_claude_processes_ports};
#[cfg(not(target_os = "macos"))]
pub fn desktop_pid_matches_space(_pid: i32, _expected_data_dir: Option<&std::path::Path>, _expected_tz: &str) -> bool { false }
#[cfg(not(any(target_os = "macos", windows)))]
pub fn find_all_claude_desktop_bundle_pids() -> Vec<String> { Vec::new() }
#[cfg(not(any(target_os = "macos", windows)))]
pub fn inspect_claude_processes_ports(_allowed_ports: &[u16]) -> ClaudeProcessInspection { ClaudeProcessInspection::default() }
#[cfg(not(any(target_os = "macos", windows)))]
pub fn inspect_claude_processes(_proxy_port: u16) -> ClaudeProcessInspection { ClaudeProcessInspection::default() }

/// Kill PIDs handed over from an earlier snapshot: re-inspect live processes (including start time on macOS)
/// and sweep Electron bundle helpers whenever a Desktop PID is targeted.
pub fn kill_live_claude_pids(pids: &[String]) -> usize {
    let live = inspect_claude_processes(0);
    let mut still_claude: Vec<String> = pids
        .iter()
        .map(|p| p.trim().to_string())
        .filter(|p| live.desktop_pids.contains(p) || live.active_cli_pids.contains(p) || live.desktop_pid.as_deref() == Some(p.as_str()))
        .collect();
    #[cfg(target_os = "macos")]
    {
        let roots: Vec<_> = live.desktop_pids.iter().filter(|p| still_claude.contains(p))
            .filter_map(|p| p.parse::<i32>().ok()).collect();
        if !roots.is_empty() {
            for helper in find_all_claude_desktop_bundle_pids() {
                if live.desktop_pids.contains(&helper) || still_claude.contains(&helper) { continue; }
                let Some(pid) = helper.parse::<i32>().ok() else { continue };
                if crate::proc_ancestry::parent_pid(pid).is_some_and(|ppid| roots.contains(&ppid)) {
                    still_claude.push(helper);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let pinned: Vec<(i32, Option<(u64, u64)>)> = still_claude
            .iter()
            .filter_map(|p| p.parse::<i32>().ok())
            .map(|pid| (pid, crate::proc_ancestry::process_start_time(pid)))
            .collect();
        let verified: Vec<String> = pinned
            .into_iter()
            .filter(|&(pid, ts)| ts.is_some() && crate::proc_ancestry::process_start_time(pid) == ts)
            .map(|(pid, _)| pid.to_string())
            .collect();
        crate::guard::kill_pids(&verified)
    }
    #[cfg(not(target_os = "macos"))]
    {
        crate::guard::kill_pids(&still_claude)
    }
}

#[cfg(test)]
#[path = "proc_audit_tests.rs"]
mod tests;
