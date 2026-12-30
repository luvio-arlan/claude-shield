//! Connection-level telemetry domain firewall, host validation & HTTP target parsing helpers
//! for Claude Shield's 0ms local Fail-Closed Proxy Gate.

use crate::gate_ipc::GateAuditEntry;
use chrono::{Local, TimeZone};
use std::collections::VecDeque;
#[cfg(test)]
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
#[cfg(unix)]
use std::os::unix::io::AsRawFd;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
#[cfg(unix)]
use tokio::net::UnixStream;
use tokio::sync::watch;

const UPSTREAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const ACCEPT_ERROR_BACKOFF: Duration = Duration::from_millis(25);

/// Back off after a failed `accept()` (EMFILE / ENFILE / ECONNABORTED). Without it, fd exhaustion
/// turns the gate's accept loop into a 100% CPU spin that starves every live tunnel.
pub(crate) async fn accept_error_backoff() {
    tokio::time::sleep(ACCEPT_ERROR_BACKOFF).await;
}

pub(crate) struct RawAuditEntry {
    pub(crate) unix_secs: i64,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) proto: &'static str,
    pub(crate) action: &'static str,
}

/// Bounded audit ring shared by the desktop and mobile gates (oldest entry evicted at `cap`).
pub(crate) fn push_audit(log: &std::sync::Mutex<VecDeque<RawAuditEntry>>, cap: usize, host: &str, port: u16, proto: &'static str, action: &'static str) {
    let unix_secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    if let Ok(mut q) = log.lock() {
        if q.len() >= cap {
            q.pop_front();
        }
        q.push_back(RawAuditEntry { unix_secs, host: host.to_string(), port, proto, action });
    }
}

fn raw_to_audit_entry(e: &RawAuditEntry) -> GateAuditEntry {
    GateAuditEntry {
        timestamp: Local
            .timestamp_opt(e.unix_secs, 0)
            .single()
            .map(|dt| dt.format("%H:%M:%S").to_string())
            .unwrap_or_default(),
        host: e.host.clone(),
        port: e.port,
        proto: e.proto.to_string(),
        action: e.action.to_string(),
    }
}

pub(crate) fn format_recent_audit(q: &VecDeque<RawAuditEntry>, limit: usize) -> Vec<GateAuditEntry> {
    q.iter().rev().take(limit).map(raw_to_audit_entry).collect()
}

pub(crate) fn format_mode_state_line(boot: &str, mode: GateMode, reason: Option<&str>) -> String {
    let prefix = if boot.is_empty() { String::new() } else { format!("boot={}|", boot) };
    match (mode, reason) {
        (GateMode::Open, _) => format!("{}open\n", prefix),
        (_, Some(r)) => format!("{}{}:{}\n", prefix, mode.as_str(), sanitize_header_value(r)),
        (_, None) => format!("{}{}\n", prefix, mode.as_str()),
    }
}

/// Write `data` within `timeout`, aborting immediately (`Err(true)`) if the 0ms gate cut fires.
pub(crate) async fn write_all_or_cut(
    stream: &mut TcpStream,
    data: &[u8],
    cut_rx: &mut watch::Receiver<u64>,
    timeout: Duration,
) -> Result<(), bool> {
    tokio::select! {
        biased;
        _ = cut_rx.changed() => Err(true),
        res = tokio::time::timeout(timeout, stream.write_all(data)) => match res {
            Ok(Ok(())) => Ok(()),
            _ => Err(false),
        },
    }
}

// MARK: - Gate mode state machine (lock-free packed control word + crash-safe persistence)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum GateMode {
    Open = 0,
    FrozenSleep = 1,
    TrippedDrift = 2,
    Paused = 3,
}

impl GateMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            GateMode::Open => "open",
            GateMode::FrozenSleep => "frozen_sleep",
            GateMode::TrippedDrift => "tripped_drift",
            GateMode::Paused => "paused",
        }
    }

    pub(crate) fn from_u8(v: u8) -> Self {
        match v {
            0 => GateMode::Open,
            1 => GateMode::FrozenSleep,
            2 => GateMode::TrippedDrift,
            _ => GateMode::Paused,
        }
    }

    /// Parse the persisted `gate_mode.state` line (optionally prefixed with `boot=<uuid>|`).
    /// A cross-reboot file fails CLOSED as `FrozenSleep("boot_unverified")` so traffic never leaks
    /// on boot before the radar verifies the exit. An empty/corrupted file fails CLOSED as
    /// `TrippedDrift("state_corrupt")`.
    pub(crate) fn from_persisted_for_boot(s: &str, current_boot: &str) -> (Self, Option<String>) {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return (GateMode::TrippedDrift, Some("state_corrupt".to_string()));
        }
        let body = if let Some(rest) = trimmed.strip_prefix("boot=") {
            let Some((saved_boot, after)) = rest.split_once('|') else {
                return (GateMode::TrippedDrift, Some("state_corrupt".to_string()));
            };
            if current_boot.is_empty() || saved_boot != current_boot {
                return (GateMode::FrozenSleep, Some("boot_unverified".to_string()));
            }
            after.trim()
        } else if Self::from_persisted(trimmed).0.is_open() {
            return (GateMode::FrozenSleep, Some("boot_unverified".to_string()));
        } else {
            trimmed
        };
        Self::from_persisted(body)
    }

    /// Parse a bare persisted mode token (`open`, `frozen_sleep:reason`, `tripped_drift:reason`, `paused:reason`).
    pub(crate) fn from_persisted(s: &str) -> (Self, Option<String>) {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return (GateMode::TrippedDrift, Some("state_corrupt".to_string()));
        }
        let (kind, reason) = trimmed
            .split_once(':')
            .map(|(k, r)| (k, (!r.is_empty()).then(|| r.to_string())))
            .unwrap_or((trimmed, None));
        let (mode, reason) = match kind {
            "open" if trimmed == "open" => (GateMode::Open, None),
            "frozen_sleep" => (GateMode::FrozenSleep, reason),
            "tripped_drift" => (GateMode::TrippedDrift, reason),
            "paused" => (GateMode::Paused, reason),
            _ => (GateMode::TrippedDrift, Some("state_corrupt".to_string())),
        };
        (mode, if mode.is_open() { None } else { reason })
    }

    pub fn is_open(&self) -> bool {
        matches!(self, GateMode::Open)
    }
}

pub(crate) fn pack_ctrl(mode: GateMode, upstream_port: u16, telemetry_block: bool) -> u64 {
    (mode as u64) | ((telemetry_block as u64) << 8) | ((upstream_port as u64) << 16)
}

pub(crate) fn unpack_ctrl(packed: u64) -> (GateMode, u16, bool) {
    let mode = GateMode::from_u8((packed & 0xff) as u8);
    let telemetry_block = ((packed >> 8) & 1) != 0;
    let upstream_port = ((packed >> 16) & 0xffff) as u16;
    (mode, upstream_port, telemetry_block)
}

/// Crash-safe persistence of `gate_mode.state` (unique PID+seq tmp + fsync + rename, 0600). The
/// fsync keeps a power loss from publishing a zero-length file (which would boot as `state_corrupt`).
pub(crate) fn persist_mode_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    crate::fs_atomic::write_atomic(path, bytes, 0o600)
}


#[cfg(unix)]
#[repr(C)]
struct LingerOpt {
    l_onoff: i32,
    l_linger: i32,
}

#[cfg(unix)]
extern "C" {
    fn setsockopt(socket: i32, level: i32, option_name: i32, option_value: *const core::ffi::c_void, option_len: u32) -> i32;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn getpeereid(fd: i32, euid: *mut u32, egid: *mut u32) -> i32;
    fn geteuid() -> u32;
}

/// Immediately tear down a TCP stream with TCP RST (`SO_LINGER(1, 0)`) so zero buffered
/// bytes can drain after a 0ms fail-closed cut.
#[cfg(windows)]
pub use crate::platform::windows::ipc_win::abort_tcp_stream;
#[cfg(unix)]
pub fn abort_tcp_stream(stream: TcpStream) {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const SOL_SOCKET: i32 = 0xffff;
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    const SOL_SOCKET: i32 = 1;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    const SO_LINGER: i32 = 0x0080;
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    const SO_LINGER: i32 = 13;

    let linger = LingerOpt { l_onoff: 1, l_linger: 0 };
    unsafe {
        let _ = setsockopt(stream.as_raw_fd(), SOL_SOCKET, SO_LINGER, (&linger as *const LingerOpt).cast(), std::mem::size_of::<LingerOpt>() as u32);
    }
    drop(stream);
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub fn verify_ipc_peer_uid(stream: &UnixStream) -> bool {
    let (mut euid, mut egid) = (u32::MAX, u32::MAX);
    if unsafe { getpeereid(stream.as_raw_fd(), &mut euid, &mut egid) } != 0 {
        return false;
    }
    let self_uid = unsafe { geteuid() };
    euid == self_uid || euid == 0
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "ios"))))]
pub fn verify_ipc_peer_uid(stream: &UnixStream) -> bool {
    let Ok(cred) = stream.peer_cred() else { return false };
    let self_uid = unsafe { geteuid() };
    cred.uid() == self_uid || cred.uid() == 0
}

pub async fn dial_upstream_connect(upstream_port: u16, host: &str, port: u16) -> Result<(TcpStream, Vec<u8>), String> {
    if upstream_port == 0 { return Err(crate::vpn::UNAVAILABLE.into()); }
    let deadline = Instant::now() + UPSTREAM_CONNECT_TIMEOUT;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, upstream_port));
    let mut upstream = tokio::time::timeout(UPSTREAM_CONNECT_TIMEOUT, TcpStream::connect(addr))
        .await
        .map_err(|_| "上游代理连接超时".to_string())?
        .map_err(|e| format!("无法连接上游代理 127.0.0.1:{}: {}", upstream_port, e))?;
    let _ = upstream.set_nodelay(true);

    let auth = format_connect_authority(host, port);
    let req = format!("CONNECT {} HTTP/1.1\r\nHost: {}\r\nProxy-Connection: Keep-Alive\r\n\r\n", auth, auth);
    let rem = deadline.saturating_duration_since(Instant::now());
    if rem.is_zero() {
        return Err("上游代理握手超时".to_string());
    }
    tokio::time::timeout(rem, upstream.write_all(req.as_bytes()))
        .await
        .map_err(|_| "向上游发送 CONNECT 超时".to_string())?
        .map_err(|e| format!("向上游发送 CONNECT 失败: {}", e))?;

    let mut resp_buf = Vec::with_capacity(256);
    let mut chunk = [0u8; 512];
    let mut scan_from = 0usize;
    let header_end = loop {
        if resp_buf.len() >= 4096 {
            return Err("上游代理响应头超长".to_string());
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return Err("读取上游 CONNECT 响应超时".to_string());
        }
        let n = tokio::time::timeout(rem, upstream.read(&mut chunk))
            .await
            .map_err(|_| "读取上游 CONNECT 响应超时".to_string())?
            .map_err(|e| format!("读取上游 CONNECT 响应失败: {}", e))?;
        if n == 0 {
            return Err("上游代理提前关闭连接".to_string());
        }
        resp_buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = resp_buf[scan_from..].windows(4).position(|w| w == b"\r\n\r\n") {
            break scan_from + pos + 4;
        }
        scan_from = resp_buf.len().saturating_sub(3);
    };
    let first_line = String::from_utf8_lossy(&resp_buf[..header_end]).lines().next().unwrap_or("").to_string();
    if first_line.split_whitespace().nth(1) != Some("200") {
        return Err(format!("上游代理拒绝隧道: {}", first_line));
    }
    let trailing = if resp_buf.len() > header_end { resp_buf[header_end..].to_vec() } else { Vec::new() };
    Ok((upstream, trailing))
}

pub async fn send_socks5_reply(client: &mut TcpStream, rep: u8) {
    let _ = tokio::time::timeout(
        Duration::from_secs(2),
        client.write_all(&[0x05, rep, 0x00, 0x01, 0, 0, 0, 0, 0, 0]),
    )
    .await;
}

async fn read_exact_buffered(client: &mut TcpStream, buf: &mut Vec<u8>, pos: &mut usize, need: usize, deadline: Instant) -> bool {
    while buf.len() - *pos < need {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return false;
        }
        let mut tmp = [0u8; 256];
        let n = match tokio::time::timeout(rem, client.read(&mut tmp)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => return false,
        };
        buf.extend_from_slice(&tmp[..n]);
    }
    true
}

/// Complete SOCKS5 method negotiation + CONNECT target parsing within `deadline`.
/// Returns `Some((host, port, trailing_client_bytes))` or sends the proper error reply and returns `None`.
pub async fn parse_socks5_connect_request(
    client: &mut TcpStream,
    first_bytes: &[u8],
    deadline: Instant,
) -> Option<(String, u16, Vec<u8>)> {
    let mut buf = first_bytes.to_vec();
    let mut pos = 0usize;
    if !read_exact_buffered(client, &mut buf, &mut pos, 2, deadline).await || buf[pos] != 0x05 {
        return None;
    }
    let nmethods = buf[pos + 1] as usize;
    pos += 2;
    if !read_exact_buffered(client, &mut buf, &mut pos, nmethods, deadline).await {
        return None;
    }
    let has_no_auth = buf[pos..pos + nmethods].contains(&0x00);
    pos += nmethods;
    if !has_no_auth {
        let rem = deadline.saturating_duration_since(Instant::now());
        if !rem.is_zero() {
            let _ = tokio::time::timeout(rem, client.write_all(&[0x05, 0xFF])).await;
        }
        return None;
    }
    let rem = deadline.saturating_duration_since(Instant::now());
    if rem.is_zero() {
        return None;
    }
    tokio::time::timeout(rem, client.write_all(&[0x05, 0x00])).await.ok()?.ok()?;

    if !read_exact_buffered(client, &mut buf, &mut pos, 4, deadline).await || buf[pos] != 0x05 {
        return None;
    }
    let (cmd, atyp) = (buf[pos + 1], buf[pos + 3]);
    pos += 4;
    if cmd != 0x01 {
        send_socks5_reply(client, 0x07).await;
        return None;
    }
    let host = match atyp {
        0x01 => {
            if !read_exact_buffered(client, &mut buf, &mut pos, 4, deadline).await {
                return None;
            }
            let ip = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
            pos += 4;
            Ipv4Addr::from(ip).to_string()
        }
        0x03 => {
            if !read_exact_buffered(client, &mut buf, &mut pos, 1, deadline).await {
                return None;
            }
            let len = buf[pos] as usize;
            pos += 1;
            if !read_exact_buffered(client, &mut buf, &mut pos, len, deadline).await {
                return None;
            }
            let domain = String::from_utf8_lossy(&buf[pos..pos + len]).to_string();
            pos += len;
            domain
        }
        0x04 => {
            if !read_exact_buffered(client, &mut buf, &mut pos, 16, deadline).await {
                return None;
            }
            let mut ip = [0u8; 16];
            ip.copy_from_slice(&buf[pos..pos + 16]);
            pos += 16;
            Ipv6Addr::from(ip).to_string()
        }
        _ => {
            send_socks5_reply(client, 0x08).await;
            return None;
        }
    };
    if !read_exact_buffered(client, &mut buf, &mut pos, 2, deadline).await {
        return None;
    }
    let port = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
    pos += 2;
    let trailing = if pos < buf.len() { buf[pos..].to_vec() } else { Vec::new() };
    Some((host, port, trailing))
}

fn matches_domain(host: &str, domain: &str) -> bool {
    if host == domain {
        return true;
    }
    host.len() > domain.len()
        && host.ends_with(domain)
        && host.as_bytes()[host.len() - domain.len() - 1] == b'.'
}

/// Deterministic connection-level telemetry firewall.
/// Strictly preserves core Anthropic, Claude, Cloudflare Turnstile, and OAuth hosts.
pub fn is_blocked_telemetry_host(raw_host: &str) -> bool {
    let host = raw_host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }

    const CORE_ALLOW: &[&str] = &[
        "localhost", "127.0.0.1", "::1", "claude.ai", "api.anthropic.com",
        "console.anthropic.com", "claude.com", "accounts.google.com", "challenges.cloudflare.com",
    ];
    if CORE_ALLOW.contains(&host.as_str()) { return false; }

    const EXACT_BLOCK: &[&str] = &[
        "statsig.anthropic.com", "telemetry.anthropic.com", "cdn.segment.com",
        "events.launchdarkly.com", "api.amplitude.com", "api2.amplitude.com",
        "api.mixpanel.com", "update.electronjs.org", "r.lr-ingest.io",
    ];
    if EXACT_BLOCK.contains(&host.as_str()) { return true; }

    // Keep feature-flag delivery (`growthbook.io`, `featureassets.org`) unblocked for Claude dictation interim-typing.
    const DOMAIN_TREE_BLOCK: &[&str] = &[
        "statsig.com", "statsigapi.net", "sentry.io", "segment.io", "datadoghq.com",
        "crashlytics.com", "hotjar.com", "fullstory.com", "logrocket.io", "logrocket.com",
        "posthog.com", "bugsnag.com", "nr-data.net", "heapanalytics.com", "clarity.ms",
    ];
    DOMAIN_TREE_BLOCK.iter().any(|d| matches_domain(&host, d))
}

fn is_anthropic_ipv4(v4: Ipv4Addr) -> bool {
    let [a, b, c, _] = v4.octets();
    a == 160 && b == 79 && (c == 104 || c == 105)
}

/// Claude's own service hosts and dedicated Anthropic ASN (AS399358) IP blocks.
pub fn is_claude_service_host(raw_host: &str) -> bool {
    let host = raw_host.trim().trim_start_matches('[').trim_end_matches(']').trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() { return false; }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => is_anthropic_ipv4(v4),
            IpAddr::V6(v6) => {
                if let Some(v4) = v6.to_ipv4_mapped() { return is_anthropic_ipv4(v4); }
                let seg = v6.segments();
                seg[0] == 0x2607 && seg[1] == 0x6bc0 && seg[2] == 0
            }
        };
    }
    ["claude.ai", "claude.com", "anthropic.com", "anthropic.io", "claudeusercontent.com", "clau.de"]
        .iter().any(|d| matches_domain(&host, d))
}

/// Strictly validate a proxy target host (RFC 3986 reg-name / IPv4 / IPv6).
pub fn is_valid_proxy_host(raw_host: &str) -> bool {
    let h = raw_host.trim();
    if h.is_empty() || h.len() > 253 { return false; }
    let inner = h.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(h);
    if inner.is_empty() { return false; }
    if inner.parse::<IpAddr>().is_ok() { return true; }
    inner.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_') && !inner.starts_with('-')
}

fn parse_legacy_ipv4_octets(h: &str) -> Option<Ipv4Addr> {
    let parts: Vec<&str> = h.split('.').collect();
    if parts.is_empty() || parts.len() > 4 { return None; }
    let mut vals = Vec::with_capacity(parts.len());
    for part in &parts {
        if part.is_empty() { return None; }
        let v = if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
            u32::from_str_radix(hex, 16).ok()?
        } else if part.len() > 1 && part.starts_with('0') {
            u32::from_str_radix(part, 8).ok()?
        } else {
            part.parse::<u32>().ok()?
        };
        vals.push(v);
    }
    let ip_u32 = match vals.as_slice() {
        [a] => *a,
        [a, b] if *a <= 0xff && *b <= 0xff_ffff => (a << 24) | b,
        [a, b, c] if *a <= 0xff && *b <= 0xff && *c <= 0xffff => (a << 24) | (b << 16) | c,
        [a, b, c, d] if *a <= 0xff && *b <= 0xff && *c <= 0xff && *d <= 0xff => (a << 24) | (b << 16) | (c << 8) | d,
        _ => return None,
    };
    Some(Ipv4Addr::from(ip_u32))
}

fn is_loopback_or_unspecified_host(raw_host: &str) -> bool {
    let h = raw_host.trim().trim_start_matches('[').trim_end_matches(']').trim_end_matches('.').to_ascii_lowercase();
    if h == "localhost" || h.ends_with(".localhost") { return true; }
    if let Ok(ip) = h.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => v4.is_loopback() || v4.is_unspecified(),
            IpAddr::V6(v6) => {
                let seg = v6.segments();
                let compat_v4 = (seg[0..6] == [0; 6]).then(|| Ipv4Addr::from(((seg[6] as u32) << 16) | (seg[7] as u32)));
                v6.is_loopback() || v6.is_unspecified()
                    || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback() || v4.is_unspecified())
                    || compat_v4.is_some_and(|v4| v4.is_loopback() || v4.is_unspecified())
            }
        };
    }
    parse_legacy_ipv4_octets(&h).is_some_and(|v4| v4.is_loopback() || v4.is_unspecified())
}

/// Reject self-loop connections back into the local 0ms gate port.
pub fn is_self_loop_target(raw_host: &str, port: u16, gate_port: u16) -> bool {
    port == gate_port && is_loopback_or_unspecified_host(raw_host)
}

/// Block port 0, self-loops into the gate, proxy-chaining directly to upstream_port, and Mihomo controller SSRF.
pub fn is_forbidden_local_target(raw_host: &str, port: u16, gate_port: u16, upstream_port: u16) -> bool {
    if port == 0 { return true; }
    if !is_loopback_or_unspecified_host(raw_host) { return false; }
    if port == gate_port || (upstream_port > 0 && port == upstream_port) { return true; }
    crate::mihomo_ctl::is_known_tcp_controller_port(port)
}

/// Sanitize a single-line HTTP header value (strips CR/LF and control characters).
pub fn sanitize_header_value(raw: &str) -> String {
    raw.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(120).collect()
}

pub fn parse_host_port(authority: &str, default_port: u16) -> (String, u16) {
    let trimmed = authority.trim();
    if trimmed.is_empty() || trimmed.contains('\\') { return (String::new(), 0); }
    let without_userinfo = trimmed.rsplit_once('@').map(|(_, h)| h).unwrap_or(trimmed);
    if without_userinfo.is_empty() { return (String::new(), 0); }
    if let Some(rest) = without_userinfo.strip_prefix('[') {
        let Some((v6, after)) = rest.split_once(']') else { return (String::new(), 0); };
        if v6.parse::<Ipv6Addr>().is_err() { return (String::new(), 0); }
        if after.is_empty() { return (v6.to_string(), default_port); }
        return match after.strip_prefix(':').and_then(|p| p.parse::<u16>().ok()).filter(|&p| p > 0) {
            Some(port) => (v6.to_string(), port),
            None => (String::new(), 0),
        };
    }
    if let Some((h, p_str)) = without_userinfo.rsplit_once(':') {
        if h.contains(':') { return (String::new(), 0); }
        return match p_str.parse::<u16>().ok().filter(|&p| p > 0) {
            Some(port) => (h.to_string(), port),
            None => (String::new(), 0),
        };
    }
    (without_userinfo.to_string(), default_port)
}

pub fn extract_http_target_host_port(method: &str, target: &str, headers: &str) -> (String, u16) {
    if method.eq_ignore_ascii_case("CONNECT") {
        if target.contains('@') || target.contains('\\') || target.contains('/') {
            return (String::new(), 0);
        }
        return parse_host_port(target, 443);
    }
    let mut host_header: Option<&str> = None;
    for line in headers.split("\r\n").skip(1) {
        if line.is_empty() { break; }
        if line.starts_with(' ') || line.starts_with('\t') { return (String::new(), 0); }
        let Some((k, v)) = line.split_once(':') else { return (String::new(), 0); };
        if k.trim().eq_ignore_ascii_case("host") {
            if host_header.is_some() { return (String::new(), 80); }
            host_header = Some(v.trim());
        }
    }
    if let Some((scheme, rest)) = target.split_once("://") {
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return (String::new(), 0);
        }
        let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or(rest);
        if authority.matches('@').count() > 1 || (authority.contains('@') && rest.contains('\\')) {
            return (String::new(), 0);
        }
        let default_port = if scheme.eq_ignore_ascii_case("https") { 443 } else { 80 };
        let (u_host, u_port) = parse_host_port(authority, default_port);
        if u_host.is_empty() || u_port == 0 { return (String::new(), 0); }
        if let Some(hdr) = host_header {
            if hdr.contains('@') { return (String::new(), 0); }
            let (h_host, h_port) = parse_host_port(hdr, default_port);
            if !h_host.eq_ignore_ascii_case(&u_host) || h_port != u_port {
                return (String::new(), 80);
            }
        }
        return (u_host, u_port);
    }
    host_header
        .filter(|h| !h.contains('@'))
        .map(|h| parse_host_port(h, 80))
        .unwrap_or_else(|| (String::new(), 80))
}

/// Byte-safe rewrite of a plain HTTP proxy request's header block to force `Connection: close`
/// and strip hop-by-hop tunnel headers (`Connection`, `Proxy-Connection`, `Keep-Alive`, `Upgrade`, `TE`).
pub fn rewrite_http_head_connection_close(head: &[u8], header_end: usize) -> Vec<u8> {
    let end = header_end.min(head.len());
    let mut out = Vec::with_capacity(head.len() + 48);
    let mut pos = 0usize;
    let mut first = true;
    while pos < end {
        let rel_end = head[pos..end].windows(2).position(|w| w == b"\r\n").unwrap_or(end - pos);
        let line = &head[pos..pos + rel_end];
        pos += rel_end + 2.min(end - (pos + rel_end));
        if first {
            first = false;
            out.extend_from_slice(line);
            out.extend_from_slice(b"\r\n");
            continue;
        }
        if line.is_empty() { break; }
        if let Some(colon) = line.iter().position(|&b| b == b':') {
            let key = line[..colon].trim_ascii();
            if key.eq_ignore_ascii_case(b"connection")
                || key.eq_ignore_ascii_case(b"proxy-connection")
                || key.eq_ignore_ascii_case(b"keep-alive")
                || key.eq_ignore_ascii_case(b"upgrade")
                || key.eq_ignore_ascii_case(b"te")
            {
                continue;
            }
        }
        out.extend_from_slice(line);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"Connection: close\r\nProxy-Connection: close\r\n\r\n");
    if end < head.len() { out.extend_from_slice(&head[end..]); }
    out
}

pub fn format_connect_authority(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{}]:{}", host, port)
    } else {
        format!("{}:{}", host, port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ShieldConfig;
    use crate::proxy_gate::GateRuntime;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn telemetry_firewall_blocks_trackers_and_apexes_while_allowing_core_domains() {
        for blocked in [
            "statsig.anthropic.com", "o12345.ingest.sentry.io", "api.segment.io", "segment.io",
            "posthog.com", "datadoghq.com", "statsig.com", "update.electronjs.org",
            "rs.fullstory.com", "us.i.posthog.com", "bam.nr-data.net",
        ] {
            assert!(is_blocked_telemetry_host(blocked), "{blocked}");
        }
        for allowed in [
            "growthbook.io", "cdn.growthbook.io", "featureassets.org", "api.anthropic.com",
            "claude.ai", "console.anthropic.com", "accounts.google.com",
            "challenges.cloudflare.com", "127.0.0.1", "notposthog.com",
        ] {
            assert!(!is_blocked_telemetry_host(allowed), "{allowed}");
        }
        for claude in ["Claude.AI.", "api.anthropic.com", "claude.com", "anthropic.io", "[2607:6bc0::10]", "160.79.104.12"] {
            assert!(is_claude_service_host(claude), "{claude}");
        }
        for other in ["notclaude.ai", "ads.example.com", "160.79.106.1", "[2607:6bc1::1]"] {
            assert!(!is_claude_service_host(other), "{other}");
        }
    }

    #[test]
    fn http_target_parser_handles_connect_ipv6_userinfo_and_query_boundaries() {
        assert_eq!(extract_http_target_host_port("CONNECT", "api.anthropic.com:443", ""), ("api.anthropic.com".into(), 443));
        assert_eq!(extract_http_target_host_port("CONNECT", "[2606:4700::1]:443", ""), ("2606:4700::1".into(), 443));
        assert_eq!(extract_http_target_host_port("GET", "http://claude.ai/cdn-cgi/trace", ""), ("claude.ai".into(), 80));
        assert_eq!(extract_http_target_host_port("GET", "http://user@statsig.anthropic.com?a=1", ""), ("statsig.anthropic.com".into(), 80));
        assert_eq!(extract_http_target_host_port("GET", "http://posthog.com#frag", ""), ("posthog.com".into(), 80));
    }

    #[test]
    fn host_validation_rejects_crlf_smuggling_and_self_loop() {
        assert!(is_valid_proxy_host("api.anthropic.com"));
        assert!(is_valid_proxy_host("2606:4700::1"));
        assert!(!is_valid_proxy_host("evil.com\r\nX-Injected: 1"));
        assert!(!is_valid_proxy_host("evil.com /foo"));
        assert!(!is_valid_proxy_host(""));
        assert!(is_self_loop_target("127.0.0.1", 17897, 17897));
        assert!(is_self_loop_target("localhost", 17897, 17897));
        assert!(is_self_loop_target("::1", 17897, 17897));
        assert!(!is_self_loop_target("127.0.0.1", 7897, 17897));
        assert!(!is_self_loop_target("claude.ai", 17897, 17897));
    }

    #[test]
    fn plain_http_rewrite_forces_connection_close() {
        let raw = b"GET http://claude.ai/ HTTP/1.1\r\nHost: claude.ai\r\nProxy-Connection: keep-alive\r\nConnection: keep-alive\r\n\r\nBODY";
        let rewritten = rewrite_http_head_connection_close(raw, raw.len() - 4);
        let text = String::from_utf8_lossy(&rewritten);
        assert!(text.contains("Connection: close\r\nProxy-Connection: close\r\n\r\nBODY"));
        assert!(!text.to_ascii_lowercase().contains("keep-alive"));
    }

    #[test]
    fn gate_runtime_restores_persisted_fail_closed_state_across_restart() {
        let dir = std::env::temp_dir().join(format!(
            "claude-shield-gate-persist-{}",
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        let mut cfg = ShieldConfig::from_home(dir.clone());
        cfg.config_dir = dir.clone();
        let _ = fs::create_dir_all(&dir);
        let rt1 = GateRuntime::new_for_config(&cfg);
        assert_eq!(rt1.fast_control().0, GateMode::FrozenSleep);
        fs::write(dir.join("gate_mode.state"), [0xff]).unwrap();
        assert_eq!(GateRuntime::new_for_config(&cfg).fast_control().0, GateMode::TrippedDrift);
        rt1.set_mode(GateMode::Open, None);
        let restarted = GateRuntime::new_for_config(&cfg);
        restarted.set_verifier(Arc::new(crate::gate_supervisor::GateVerifierConfig::live(cfg.clone())));
        assert_eq!(restarted.fast_control().0, GateMode::FrozenSleep);
        assert_eq!(restarted.current_reason().as_deref(), Some("exit_verifying"));
        rt1.set_mode(GateMode::TrippedDrift, Some("ip_drift".to_string()));
        drop(rt1);
        let rt2 = GateRuntime::new_for_config(&cfg);
        assert_eq!(rt2.fast_control().0, GateMode::TrippedDrift);
        assert_eq!(rt2.current_reason().as_deref(), Some("ip_drift"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gate_cas_never_lets_concurrent_reload_resurrect_open_and_corrupt_state_fails_closed() {
        let rt = GateRuntime::new(17991, 7897, true);
        let reloader = {
            let rt = Arc::clone(&rt);
            std::thread::spawn(move || {
                for i in 0..20_000u32 {
                    rt.reload_policy(Some(7890 + (i % 7) as u16), Some(i % 2 == 0));
                }
            })
        };
        rt.set_mode(GateMode::TrippedDrift, Some("ip_drift".to_string()));
        let _ = reloader.join();
        let (mode, port, _) = rt.fast_control();
        assert_eq!(mode, GateMode::TrippedDrift);
        assert!((7890..7897).contains(&port));

        assert_eq!(GateMode::from_persisted("").0, GateMode::TrippedDrift);
        assert_eq!(GateMode::from_persisted("open\n").0, GateMode::Open);
        assert_eq!(GateMode::from_persisted_for_boot("open", "NEW").0, GateMode::FrozenSleep);
        assert_eq!(GateMode::from_persisted_for_boot("boot=A|open", "").0, GateMode::FrozenSleep);
        assert_eq!(GateMode::from_persisted_for_boot("boot=A|open", "A").0, GateMode::Open);
        assert_eq!(GateMode::from_persisted_for_boot("boot=A|open:unexpected", "A").0, GateMode::TrippedDrift);
        assert_eq!(GateMode::from_persisted_for_boot("boot=OLD-BOOT|open\n", "NEW-BOOT"), (GateMode::FrozenSleep, Some("boot_unverified".into())));
        assert_eq!(GateMode::from_persisted("\u{0}garbage"), (GateMode::TrippedDrift, Some("state_corrupt".into())));
        assert_eq!(extract_http_target_host_port("GET", "http://a.com/", "GET http://a.com/ HTTP/1.1\r\nHost: a.com\r\nHost: b.com\r\n\r\n").0, "");
        assert_eq!(extract_http_target_host_port("GET", "http://a.com/", "GET http://a.com/ HTTP/1.1\r\nHost: evil.com\r\n\r\n").0, "");
        assert_eq!(extract_http_target_host_port("GET", "http://a.com/", "GET http://a.com/ HTTP/1.1\r\nHost: a.com\r\n\r\n"), ("a.com".into(), 80));
    }

    #[test]
    fn v11_hardening_blocks_authority_tricks_port0_local_ssrf_and_upgrade_headers() {
        assert_eq!(parse_host_port(r"evil.com\@claude.ai", 80), ("".into(), 0));
        assert_eq!(parse_host_port("[::1]garbage", 80), ("".into(), 0));
        assert_eq!(parse_host_port("claude.ai:0", 80), ("".into(), 0));
        assert_eq!(parse_host_port("[::1]:0", 80), ("".into(), 0));
        assert_eq!(extract_http_target_host_port("CONNECT", "user@claude.ai:443", ""), ("".into(), 0));
        assert!(is_forbidden_local_target("claude.ai", 0, 17897, 7897));
        assert!(is_forbidden_local_target("127.0.0.1", 7897, 17897, 7897));
        assert!(is_forbidden_local_target("localhost.", 17897, 17897, 7897));
        assert!(is_forbidden_local_target("::ffff:127.0.0.1", 7897, 17897, 7897));
        assert!(is_forbidden_local_target("0.0", 7897, 17897, 7897));
        assert!(is_forbidden_local_target("0x007f000001", 7897, 17897, 7897));
        assert!(is_forbidden_local_target("00177.0.0.1", 7897, 17897, 7897));
        assert!(is_forbidden_local_target("::127.0.0.1", 7897, 17897, 7897));
        assert_eq!(extract_http_target_host_port("GET", "http://a@evil.com@claude.ai/", "").0, "");
        assert_eq!(extract_http_target_host_port("GET", "ftp://claude.ai/", "").0, "");
        assert_eq!(extract_http_target_host_port("GET", "/", "GET / HTTP/1.1\r\nHost: evil@claude.ai\r\n\r\n").0, "");
        assert!(!is_forbidden_local_target("claude.ai", 443, 17897, 7897));
        let raw = b"GET http://claude.ai/ HTTP/1.1\r\nHost: claude.ai\r\nUpgrade: websocket\r\nTE: trailers\r\n\r\n";
        let out = String::from_utf8_lossy(&rewrite_http_head_connection_close(raw, raw.len())).to_ascii_lowercase();
        assert!(!out.contains("upgrade:") && !out.contains("\nte:"));
    }
}
