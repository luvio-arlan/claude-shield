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
const PAGE_HTML: &str = include_str!("../assets/phone-check.html");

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
    relay_cleanup: Option<crate::phone_check_relay::RelayCleanup>,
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
            relay_cleanup: None,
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
    use std::ffi::{c_char, c_void, CStr};

    #[repr(C)]
    struct SockAddr {
        sa_len: u8,
        sa_family: u8,
        sa_data: [c_char; 14],
    }

    #[repr(C)]
    struct SockAddrIn {
        sin_len: u8,
        sin_family: u8,
        sin_port: u16,
        sin_addr: u32,
        sin_zero: [c_char; 8],
    }

    #[repr(C)]
    struct IfAddrs {
        ifa_next: *mut IfAddrs,
        ifa_name: *mut c_char,
        ifa_flags: u32,
        ifa_addr: *mut SockAddr,
        ifa_netmask: *mut SockAddr,
        ifa_dstaddr: *mut SockAddr,
        ifa_data: *mut c_void,
    }

    extern "C" {
        fn getifaddrs(ifap: *mut *mut IfAddrs) -> i32;
        fn freeifaddrs(ifa: *mut IfAddrs);
    }

    const AF_INET: u8 = 2;
    const IFF_UP: u32 = 0x1;
    const IFF_RUNNING: u32 = 0x40;

    let mut head: *mut IfAddrs = std::ptr::null_mut();
    if unsafe { getifaddrs(&mut head) } != 0 || head.is_null() {
        return None;
    }

    let mut best: Option<(u32, Ipv4Addr)> = None;
    let mut cur = head;
    while !cur.is_null() {
        let ifa = unsafe { &*cur };
        cur = ifa.ifa_next;
        if ifa.ifa_name.is_null() || ifa.ifa_addr.is_null() {
            continue;
        }
        if (ifa.ifa_flags & (IFF_UP | IFF_RUNNING)) != (IFF_UP | IFF_RUNNING) {
            continue;
        }
        let sa = unsafe { &*ifa.ifa_addr };
        if sa.sa_family != AF_INET {
            continue;
        }
        let Ok(name) = unsafe { CStr::from_ptr(ifa.ifa_name) }.to_str() else {
            continue;
        };
        let Some(en_idx) = name.strip_prefix("en").and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let sin = unsafe { &*(ifa.ifa_addr as *const SockAddrIn) };
        let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr));
        if ip.is_private() && best.map(|(b, _)| en_idx < b).unwrap_or(true) {
            best = Some((en_idx, ip));
        }
    }
    unsafe { freeifaddrs(head) };
    best.map(|(_, ip)| ip)
}

#[cfg(not(target_os = "macos"))]
fn lan_ipv4() -> Option<Ipv4Addr> {
    None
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

pub(crate) fn mint_csprng_token() -> Option<String> {
    csprng_token()
}

pub(crate) fn register_relay_session(
    url: String,
    deadline: Instant,
    cleanup: crate::phone_check_relay::RelayCleanup,
) -> Option<u64> {
    let mut s = state().lock().ok()?;
    s.generation = s.generation.wrapping_add(1);
    s.token = None;
    s.phase = "waiting";
    s.url = Some(url);
    s.expires_at = now_ts() + PHONE_CHECK_TTL_SECS as i64;
    s.deadline = Some(deadline);
    s.error = None;
    s.result = None;
    s.relay_cleanup = Some(cleanup);
    Some(s.generation)
}

pub(crate) fn is_session_current(generation: u64) -> bool {
    is_current(generation)
}

pub(crate) fn mark_checking(generation: u64) -> bool {
    state()
        .lock()
        .ok()
        .map(|mut s| {
            let ok = s.generation == generation && s.phase == "waiting";
            if ok {
                s.phase = "checking";
            }
            ok
        })
        .unwrap_or(false)
}

pub(crate) fn finish_session(generation: u64, result: PhoneCheckResult) {
    if let Ok(mut s) = state().lock() {
        if s.generation == generation {
            (s.phase, s.result, s.url, s.deadline, s.relay_cleanup) =
                ("done", Some(result), None, None, None);
            s.generation = s.generation.wrapping_add(1);
        }
    }
}

pub(crate) fn expire_session(generation: u64) {
    if let Ok(mut s) = state().lock() {
        if s.generation == generation && matches!(s.phase, "waiting" | "checking") {
            (s.phase, s.token, s.url, s.deadline, s.relay_cleanup) =
                ("expired", None, None, None, None);
            s.generation = s.generation.wrapping_add(1);
        }
    }
}

pub(crate) fn run_check(cfg: &ShieldConfig, report: &PhoneReport) -> PhoneCheckResult {
    check(cfg, report)
}

/// Start (or restart) a session: prefers the ephemeral HTTPS relay (works across corporate Wi‑Fi
/// AP isolation, 4G/5G cellular, macOS & Windows) and automatically falls back to a local LAN
/// listener when the relay is unavailable.
pub fn start(cfg: &ShieldConfig) -> PhoneCheckSession {
    stop();
    if let Some(session) = crate::phone_check_relay::try_start_relay(cfg) {
        return session;
    }
    match lan_ipv4() {
        Some(ip) => start_on(cfg, ip),
        None => fail_start("无法连接云端体检通道，且当前没有可用的局域网地址，请检查网络后重试"),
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

/// Stop immediately (sheet closed). Drops the local socket or cancels the relay session.
pub fn stop() {
    let cleanup = if let Ok(mut s) = state().lock() {
        s.generation = s.generation.wrapping_add(1);
        (s.token, s.url, s.deadline) = (None, None, None);
        if matches!(s.phase, "waiting" | "checking") {
            s.phase = "idle";
        }
        s.relay_cleanup.take()
    } else {
        None
    };
    if let Some(c) = cleanup {
        c.delete_async();
    }
}

fn is_current(generation: u64) -> bool {
    state().lock().map(|s| s.generation == generation).unwrap_or(false)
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
                active.fetch_add(1, Ordering::AcqRel);
                let active_c = Arc::clone(&active);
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
            Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(50)),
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
    let rem = deadline.saturating_duration_since(Instant::now());
    if rem.is_zero() {
        return None;
    }
    let _ = stream.set_read_timeout(Some(rem));
    stream.read(buf).ok()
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
            break scan_from + pos + 4;
        }
        scan_from = buf.len().saturating_sub(3);
        if buf.len() > MAX_HEAD_BYTES {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut first = head.lines().next()?.split_whitespace();
    let method = first.next()?.to_string();
    let path = first.next()?.split('?').next()?.to_string();
    let mut content_length = 0usize;
    let mut chunked = false;
    for (k, v) in head.lines().skip(1).filter_map(|l| l.split_once(':')) {
        if k.trim().eq_ignore_ascii_case("content-length") {
            content_length = v.trim().parse::<usize>().ok()?;
        } else if k.trim().eq_ignore_ascii_case("transfer-encoding")
            && v.to_ascii_lowercase().contains("chunked")
        {
            chunked = true;
        }
    }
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
}
