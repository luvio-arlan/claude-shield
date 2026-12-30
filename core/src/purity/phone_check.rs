//! 扫码给手机体检: a tiny, short-lived LAN web page the phone opens by scanning a QR code.
//!
//! Security contract (enforced by scripts/garden-guard.py):
//! - Runs ONLY while the Console sheet is open, bound to this Mac's private LAN IPv4 on a random port.
//! - Path carries a 128-bit one-time token from the OS CSPRNG (`/dev/urandom`, no weak fallback).
//! - Closes itself after `PHONE_CHECK_TTL_SECS` (≤ 300s), after ONE submitted result, or on `stop()`.
//! - Exactly two endpoints — `GET /c/<token>` (page) and `POST /c/<token>` (result); everything else
//!   is 404. It never forwards or proxies traffic. Hand-rolled std `TcpListener`, no new deps.

use crate::config::ShieldConfig;
use crate::phone_check_verdict::{evaluate, intel_from_phase2, mac_exit, score_ip, PhoneCheckResult, PhoneReport};
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const PHONE_CHECK_TTL_SECS: u64 = 300;
const MAX_HEAD_BYTES: usize = 8 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024;
const MAX_CONCURRENT_CONNS: usize = 8;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const SCORE_TIMEOUT: Duration = Duration::from_secs(15);
const PAGE_HTML: &str = include_str!("../../assets/phone-check.html");

/// What the Console sheet polls. `phase`: idle | waiting | checking | done | expired | error.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhoneCheckSession {
    pub phase: String,
    pub url: Option<String>,
    pub expires_at: i64,
    pub remaining_secs: u64,
    pub error: Option<String>,
    pub result: Option<PhoneCheckResult>,
}

struct Shared {
    generation: u64,
    token: Option<String>,
    phase: &'static str,
    url: Option<String>,
    expires_at: i64,
    deadline: Option<Instant>,
    error: Option<String>,
    result: Option<PhoneCheckResult>,
}

fn state() -> &'static Mutex<Shared> {
    static S: OnceLock<Mutex<Shared>> = OnceLock::new();
    S.get_or_init(|| {
        Mutex::new(Shared {
            generation: 0,
            token: None,
            phase: "idle",
            url: None,
            expires_at: 0,
            deadline: None,
            error: None,
            result: None,
        })
    })
}

fn now_ts() -> i64 {
    crate::shield_events::now_ts()
}

/// 128-bit one-time token straight from the OS CSPRNG. No fallback: if `/dev/urandom` is
/// unavailable the check refuses to start rather than issuing a guessable token.
fn csprng_token() -> Option<String> {
    let mut b = [0u8; 16];
    #[cfg(unix)] std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).ok()?;
    #[cfg(windows)] if !crate::platform::windows::random_bytes(&mut b){return None;}
    Some(b.iter().map(|x| format!("{:02x}", x)).collect())
}

/// Zero-fork private Wi-Fi/Ethernet IPv4 discovery via POSIX `getifaddrs`
/// (prefers `en0..en15`, skips `utun*`/`lo*`/`bridge*`, never returns a public IP).
#[cfg(target_os = "macos")]
fn lan_ipv4() -> Option<Ipv4Addr> {
    let mut best: Option<(u32, Ipv4Addr)> = None;
    for (name, ip) in crate::gate_net_watch::active_ipv4_interfaces() {
        let Some(en_idx) = name.strip_prefix("en").and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        if ip.is_private() && best.map(|(b, _)| en_idx < b).unwrap_or(true) {
            best = Some((en_idx, ip));
        }
    }
    best.map(|(_, ip)| ip)
}

#[cfg(any(target_os = "windows", test))]
fn is_virtual_windows_adapter(label: &str) -> bool {
    let lower = label.to_ascii_lowercase();
    [
        "wintun", "utun", "tun", "tap", "clash", "mihomo", "sing-box", "flclash",
        "tailscale", "wireguard", "zerotier", "hyper-v", "vethernet", "vmware",
        "virtualbox", "virtual", "wsl", "loopback", "npcap", "vpn",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

#[cfg(any(target_os = "windows", test))]
fn select_best_windows_lan_ipv4(candidates: &[(u32, bool, &str, Ipv4Addr)]) -> Option<Ipv4Addr> {
    const IF_TYPE_ETHERNET_CSMACD: u32 = 6;
    const IF_TYPE_IEEE80211: u32 = 71;
    for &(if_type, is_up, label, ip) in candidates {
        if !is_up || (if_type != IF_TYPE_ETHERNET_CSMACD && if_type != IF_TYPE_IEEE80211) {
            continue;
        }
        let oct = ip.octets();
        let is_fake_ip = oct[0] == 198 && (oct[1] == 18 || oct[1] == 19);
        if !ip.is_private() || ip.is_loopback() || ip.is_link_local() || is_fake_ip {
            continue;
        }
        if is_virtual_windows_adapter(label) {
            continue;
        }
        return Some(ip);
    }
    None
}

#[cfg(target_os = "windows")]
fn lan_ipv4() -> Option<Ipv4Addr> {
    use windows_sys::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    unsafe fn pwstr_to_string(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while len < 512 && *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }

    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 16 * 1024;
    let mut buf = vec![0u8; size as usize];
    for _ in 0..3 {
        let rc = unsafe {
            GetAdaptersAddresses(
                AF_INET as u32,
                flags,
                std::ptr::null(),
                buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
                &mut size,
            )
        };
        if rc == 0 {
            let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            while !cur.is_null() {
                let adapter = unsafe { &*cur };
                let desc = unsafe { pwstr_to_string(adapter.Description) };
                let friendly = unsafe { pwstr_to_string(adapter.FriendlyName) };
                let label = format!("{} {}", desc, friendly);
                let is_up = adapter.OperStatus == IfOperStatusUp;
                let mut uni = adapter.FirstUnicastAddress;
                while !uni.is_null() {
                    let addr = unsafe { &*uni }.Address;
                    if !addr.lpSockaddr.is_null()
                        && (addr.iSockaddrLength as usize) >= std::mem::size_of::<SOCKADDR_IN>()
                    {
                        let sin = unsafe { &*(addr.lpSockaddr.cast::<SOCKADDR_IN>()) };
                        if sin.sin_family == AF_INET {
                            let bytes = unsafe { sin.sin_addr.S_un.S_addr }.to_ne_bytes();
                            let ip = Ipv4Addr::from(bytes);
                            if let Some(best) = select_best_windows_lan_ipv4(&[(
                                adapter.IfType,
                                is_up,
                                label.as_str(),
                                ip,
                            )]) {
                                return Some(best);
                            }
                        }
                    }
                    uni = unsafe { &*uni }.Next;
                }
                cur = adapter.Next;
            }
            break;
        }
        if rc == ERROR_BUFFER_OVERFLOW && size > 0 && size <= 1024 * 1024 {
            buf.resize(size as usize, 0);
            continue;
        }
        break;
    }
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
        _ => None,
    }
}

#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
fn lan_ipv4() -> Option<Ipv4Addr> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    // Pure local route-table lookup (no packets are emitted).
    sock.connect("192.0.2.1:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
        _ => None,
    }
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn snapshot() -> PhoneCheckSession {
    let Ok(mut s) = state().lock() else {
        return PhoneCheckSession { phase: "error".into(), url: None, expires_at: 0, remaining_secs: 0, error: Some("内部状态异常".into()), result: None };
    };
    let remaining = s.deadline.map(|d| d.saturating_duration_since(Instant::now()).as_secs()).unwrap_or(0);
    if s.phase == "waiting" && remaining == 0 {
        s.phase = "expired";
        s.token = None;
    }
    PhoneCheckSession {
        phase: s.phase.to_string(),
        url: if s.phase == "waiting" { s.url.clone() } else { None },
        expires_at: s.expires_at,
        remaining_secs: if s.phase == "waiting" { remaining } else { 0 },
        error: s.error.clone(),
        result: s.result.clone(),
    }
}

fn fail_start(msg: &str) -> PhoneCheckSession {
    if let Ok(mut s) = state().lock() {
        s.generation = s.generation.wrapping_add(1);
        (s.phase, s.token, s.url, s.deadline, s.result) = ("error", None, None, None, None);
        s.error = Some(msg.to_string());
    }
    snapshot()
}

/// Local LAN-only listener (no cloud relay; phone must share Wi-Fi).
pub fn start(cfg: &ShieldConfig) -> PhoneCheckSession {
    stop();
    match lan_ipv4() {
        Some(ip) => start_on(cfg, ip),
        None => fail_start("当前没有可用的局域网地址，请让手机和电脑连接同一个 Wi‑Fi 后重试"),
    }
}

fn start_on(cfg: &ShieldConfig, ip: Ipv4Addr) -> PhoneCheckSession {
    let Some(token) = csprng_token() else {
        return fail_start("无法生成安全令牌，已取消");
    };
    let Ok(listener) = TcpListener::bind(SocketAddr::from((ip, 0))) else {
        return fail_start("无法在局域网地址上开启临时体检页");
    };
    let (Ok(addr), Ok(())) = (listener.local_addr(), listener.set_nonblocking(true)) else {
        return fail_start("无法在局域网地址上开启临时体检页");
    };
    let deadline = Instant::now() + Duration::from_secs(PHONE_CHECK_TTL_SECS);
    let generation = {
        let Ok(mut s) = state().lock() else { return fail_start("内部状态异常") };
        s.generation = s.generation.wrapping_add(1);
        s.token = Some(token.clone());
        s.phase = "waiting";
        s.url = Some(format!("http://{}:{}/c/{}", ip, addr.port(), token));
        s.expires_at = now_ts() + PHONE_CHECK_TTL_SECS as i64;
        s.deadline = Some(deadline);
        (s.error, s.result) = (None, None);
        s.generation
    };
    let cfg = cfg.clone();
    std::thread::Builder::new()
        .name("shield-phone-check".into())
        .spawn(move || serve(listener, generation, deadline, &cfg))
        .map(|_| snapshot())
        .unwrap_or_else(|_| fail_start("无法启动临时体检页"))
}

/// Stop immediately (sheet closed). Drops the local socket.
pub fn stop() {
    if let Ok(mut s) = state().lock() {
        s.generation = s.generation.wrapping_add(1);
        (s.token, s.url, s.deadline) = (None, None, None);
        if matches!(s.phase, "waiting" | "checking") {
            s.phase = "idle";
        }
    }
}

fn is_current(generation: u64) -> bool {
    state().lock().map(|s| s.generation == generation).unwrap_or(false)
}

fn spawn_phone_conn(
    stream: TcpStream,
    generation: u64,
    cfg: &ShieldConfig,
    active: &Arc<AtomicUsize>,
) {
    active.fetch_add(1, Ordering::AcqRel);
    let active_c = Arc::clone(active);
    let cfg_c = cfg.clone();
    let spawned = std::thread::Builder::new()
        .name("shield-phone-conn".into())
        .spawn(move || {
            let _ = handle(stream, generation, &cfg_c);
            active_c.fetch_sub(1, Ordering::AcqRel);
        });
    if spawned.is_err() {
        active.fetch_sub(1, Ordering::AcqRel);
    }
}

fn wait_for_listener_event(listener: &TcpListener) {
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        let mut pfd = libc::pollfd {
            fd: listener.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let _ = unsafe { libc::poll(&mut pfd, 1, 250) };
    }
    #[cfg(not(unix))]
    {
        let _ = listener;
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn serve(listener: TcpListener, generation: u64, deadline: Instant, cfg: &ShieldConfig) {
    let active = Arc::new(AtomicUsize::new(0));
    let mut consecutive_errs = 0u32;
    while is_current(generation) && Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => {
                consecutive_errs = 0;
                if active.load(Ordering::Acquire) >= MAX_CONCURRENT_CONNS {
                    drop(stream);
                    continue;
                }
                spawn_phone_conn(stream, generation, cfg, &active);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => wait_for_listener_event(&listener),
            Err(_) => {
                consecutive_errs = consecutive_errs.saturating_add(1);
                if consecutive_errs >= 20 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    let _ = snapshot(); // flips `waiting` → `expired` once the window has passed
}

struct RequestHead {
    method: String,
    path: String,
    content_length: usize,
    chunked: bool,
    trailing: Vec<u8>,
}

fn read_with_deadline(stream: &mut TcpStream, buf: &mut [u8], deadline: Instant) -> Option<usize> {
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return None;
        }
        let _ = stream.set_read_timeout(Some(rem));
        match stream.read(buf) {
            Ok(n) => return Some(n),
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
}

fn read_request_head(stream: &mut TcpStream, deadline: Instant) -> Option<RequestHead> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    let mut scan_from = 0usize;
    let head_end = loop {
        let n = read_with_deadline(stream, &mut chunk, deadline)?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf[scan_from..].windows(4).position(|w| w == b"\r\n\r\n") {
            let found = scan_from + pos + 4;
            if found > MAX_HEAD_BYTES {
                return None;
            }
            break found;
        }
        scan_from = buf.len().saturating_sub(3);
        if buf.len() >= MAX_HEAD_BYTES {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut first = head.lines().next()?.split_whitespace();
    let method = first.next()?.to_string();
    let path = first.next()?.split('?').next()?.to_string();
    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    for (k, v) in head.lines().skip(1).filter_map(|l| l.split_once(':')) {
        if k.trim().eq_ignore_ascii_case("content-length") {
            let trimmed = v.trim();
            if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let n = trimmed.parse::<usize>().ok()?;
            if content_length.is_some_and(|prev| prev != n) {
                return None;
            }
            content_length = Some(n);
        } else if k.trim().eq_ignore_ascii_case("transfer-encoding")
            && v.to_ascii_lowercase().contains("chunked")
        {
            chunked = true;
        }
    }
    let content_length = content_length.unwrap_or(0);
    if content_length > MAX_BODY_BYTES {
        return None;
    }
    Some(RequestHead {
        method,
        path,
        content_length,
        chunked,
        trailing: buf[head_end..].to_vec(),
    })
}

fn read_request_body(
    stream: &mut TcpStream,
    mut body: Vec<u8>,
    content_length: usize,
    deadline: Instant,
) -> Option<Vec<u8>> {
    let mut chunk = [0u8; 2048];
    while body.len() < content_length {
        let n = read_with_deadline(stream, &mut chunk, deadline)?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    Some(body)
}

fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src 'self' https://api.ipify.org https://api6.ipify.org https://api64.ipify.org https://*.edns.ip-api.com; base-uri 'none'; form-action 'none'\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn not_found(stream: &mut TcpStream) {
    respond(stream, "404 Not Found", "text/plain; charset=utf-8", b"Not Found");
}

fn token_matches(path: &str, generation: u64) -> bool {
    state()
        .lock()
        .ok()
        .and_then(|s| (s.generation == generation && s.phase == "waiting").then(|| s.token.clone()).flatten())
        .map(|t| path.strip_prefix("/c/").map(|p| constant_time_eq(p, &t)).unwrap_or(false))
        .unwrap_or(false)
}

/// Returns `true` once a result was accepted (server shuts down: the token is single-use).
fn handle(mut stream: TcpStream, generation: u64, cfg: &ShieldConfig) -> bool {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let deadline = Instant::now() + IO_TIMEOUT;
    let Some(req) = read_request_head(&mut stream, deadline) else {
        return false;
    };
    if !token_matches(&req.path, generation) {
        not_found(&mut stream);
        return false;
    }
    match req.method.as_str() {
        "GET" => {
            respond(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE_HTML.as_bytes());
            false
        }
        "POST" => {
            if req.chunked {
                respond(&mut stream, "400 Bad Request", "application/json", b"{\"error\":\"chunked_unsupported\"}");
                return false;
            }
            let Some(body_bytes) = read_request_body(&mut stream, req.trailing, req.content_length, deadline) else {
                respond(&mut stream, "400 Bad Request", "application/json", b"{\"error\":\"incomplete_body\"}");
                return false;
            };
            let Ok(report) = serde_json::from_slice::<PhoneReport>(&body_bytes) else {
                respond(&mut stream, "400 Bad Request", "application/json", b"{\"error\":\"bad_report\"}");
                return false;
            };
            // Single atomic transition: validate generation + waiting + token AND consume token.
            let claimed = state()
                .lock()
                .ok()
                .map(|mut s| {
                    let ok = s.generation == generation
                        && s.phase == "waiting"
                        && s.token
                            .as_deref()
                            .and_then(|t| req.path.strip_prefix("/c/").map(|p| constant_time_eq(p, t)))
                            .unwrap_or(false);
                    if ok {
                        (s.phase, s.token) = ("checking", None);
                    }
                    ok
                })
                .unwrap_or(false);
            if !claimed {
                not_found(&mut stream);
                return false;
            }
            let result = check(cfg, &report);
            let body = serde_json::to_vec(&result).unwrap_or_default();
            if let Ok(mut s) = state().lock() {
                if s.generation == generation {
                    (s.phase, s.result, s.url, s.deadline) = ("done", Some(result), None, None);
                    s.generation = s.generation.wrapping_add(1);
                }
            }
            respond(&mut stream, "200 OK", "application/json; charset=utf-8", &body);
            true
        }
        _ => {
            not_found(&mut stream);
            false
        }
    }
}

fn check(cfg: &ShieldConfig, report: &PhoneReport) -> PhoneCheckResult {
    let mac = mac_exit(cfg);
    let intel = report
        .ip
        .as_deref()
        .and_then(|ip| {
            let parsed = ip.parse::<std::net::IpAddr>().ok()?;
            if !crate::fs_atomic::is_public_global_ip(parsed) {
                return None;
            }
            if let Some(cached) = crate::purity_intel::get_cached_phase2_intel(ip) {
                return Some(intel_from_phase2(ip, &cached));
            }
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
            rt.block_on(async { tokio::time::timeout(SCORE_TIMEOUT, score_ip(cfg, ip)).await.ok() })
        })
        .unwrap_or_default();
    evaluate(report, &mac, &intel, now_ts())
}

#[cfg(test)]
pub(crate) fn test_lock() -> &'static Mutex<()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ttl_is_at_most_five_minutes_and_tokens_are_128_bit_unique() {
        const { assert!(PHONE_CHECK_TTL_SECS <= 300) };
        let a = csprng_token().expect("urandom");
        let b = csprng_token().expect("urandom");
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn token_compare_is_exact() {
        assert!(constant_time_eq("abc123", "abc123"));
        assert!(!constant_time_eq("abc123", "abc124"));
        assert!(!constant_time_eq("abc", "abc123"));
    }

    fn http(addr: &str, raw: &str) -> String {
        let mut s = TcpStream::connect(addr).expect("connect");
        s.write_all(raw.as_bytes()).expect("write");
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn loopback_server_serves_only_token_paths_and_is_single_use() {
        let _guard = test_lock().lock().unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!("cs-phone-{}-{}", std::process::id(), now_ts()));
        let cfg = ShieldConfig::from_home(home.clone());
        let session = start_on(&cfg, Ipv4Addr::LOCALHOST);
        assert_eq!(session.phase, "waiting");
        assert!(session.remaining_secs > 290 && session.remaining_secs <= PHONE_CHECK_TTL_SECS);
        let url = session.url.expect("url");
        let rest = url.strip_prefix("http://").expect("scheme");
        let (addr, path) = rest.split_at(rest.find('/').expect("path"));

        assert!(http(addr, "GET / HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 404"));
        assert!(http(addr, "GET /c/00000000000000000000000000000000 HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 404"));
        assert!(http(addr, &format!("DELETE {} HTTP/1.1\r\n\r\n", path)).starts_with("HTTP/1.1 404"));
        let page = http(addr, &format!("GET {} HTTP/1.1\r\n\r\n", path));
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("Content-Security-Policy"));
        assert!(http(addr, &format!("POST {} HTTP/1.1\r\nContent-Length: 3\r\n\r\nxyz", path)).starts_with("HTTP/1.1 400"));

        let body = r#"{"webrtc_status":"unsupported","languages":["en-US"]}"#;
        let ok = http(addr, &format!("POST {} HTTP/1.1\r\nContent-Length: {}\r\n\r\n{}", path, body.len(), body));
        assert!(ok.starts_with("HTTP/1.1 200") && ok.contains("\"grade\":\"?\""));
        let done = snapshot();
        assert_eq!(done.phase, "done");
        assert!(done.url.is_none() && done.result.is_some());
        assert!(TcpStream::connect(addr).map(|mut s| {
            let _ = s.write_all(format!("GET {} HTTP/1.1\r\n\r\n", path).as_bytes());
            let mut o = String::new();
            let _ = s.read_to_string(&mut o);
            !o.contains("200 OK")
        }).unwrap_or(true));
        stop();
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn page_never_maps_unknown_to_pass() {
        assert!(PAGE_HTML.contains("status: \"unknown\""));
        assert!(PAGE_HTML.contains(".edns.ip-api.com/json"));
        assert!(!PAGE_HTML.contains("<script src"));
        assert!(!PAGE_HTML.contains("http://") || !PAGE_HTML.contains("cdn"));
    }

    #[test]
    fn windows_lan_selector_skips_tun_virtual_and_fake_ip_adapters() {
        let candidates = [
            (6, true, "Wintun Userspace Tunnel Clash", Ipv4Addr::new(198, 18, 0, 1)),
            (6, true, "sing-box TUN Adapter", Ipv4Addr::new(172, 19, 0, 1)),
            (6, true, "Hyper-V Virtual Ethernet Adapter vEthernet (WSL)", Ipv4Addr::new(172, 24, 16, 1)),
            (71, false, "Intel Wi-Fi 6E AX211", Ipv4Addr::new(192, 168, 1, 9)),
            (71, true, "Intel Wi-Fi 6E AX211", Ipv4Addr::new(192, 168, 31, 42)),
            (6, true, "Realtek PCIe GbE Family Controller", Ipv4Addr::new(10, 0, 0, 12)),
        ];
        assert_eq!(
            select_best_windows_lan_ipv4(&candidates),
            Some(Ipv4Addr::new(192, 168, 31, 42))
        );
        assert_eq!(select_best_windows_lan_ipv4(&candidates[..3]), None);
    }
}
