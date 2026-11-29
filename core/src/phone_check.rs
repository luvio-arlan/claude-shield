//! 扫码给手机体检: a tiny, short-lived LAN web page the phone opens by scanning a QR code.
//!
//! Security contract (enforced by scripts/garden-guard.py):
//! - Runs ONLY while the Console sheet is open, bound to this Mac's private LAN IPv4 on a random port.
//! - Path carries a 128-bit one-time token from the OS CSPRNG (`/dev/urandom`, no weak fallback).
//! - Closes itself after `PHONE_CHECK_TTL_SECS` (≤ 300s), after ONE submitted result, or on `stop()`.
//! - Exactly two endpoints — `GET /c/<token>` (page) and `POST /c/<token>` (result); everything else
//!   is 404. It never forwards or proxies traffic. Hand-rolled std `TcpListener`, no new deps.

use crate::config::ShieldConfig;
use crate::phone_check_verdict::{evaluate, mac_exit, score_ip, PhoneCheckResult, PhoneReport};
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const PHONE_CHECK_TTL_SECS: u64 = 300;
const MAX_HEAD_BYTES: usize = 8 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024;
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
}

fn state() -> &'static Mutex<Shared> {
    static S: OnceLock<Mutex<Shared>> = OnceLock::new();
    S.get_or_init(|| {
        Mutex::new(Shared { generation: 0, token: None, phase: "idle", url: None, expires_at: 0, deadline: None, error: None, result: None })
    })
}

fn now_ts() -> i64 {
    crate::shield_events::now_ts()
}

/// 128-bit one-time token straight from the OS CSPRNG. No fallback: if `/dev/urandom` is
/// unavailable the check refuses to start rather than issuing a guessable token.
fn csprng_token() -> Option<String> {
    let mut b = [0u8; 16];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).ok()?;
    Some(b.iter().map(|x| format!("{:02x}", x)).collect())
}

/// This Mac's private Wi-Fi/Ethernet IPv4 (never the TUN `utun*` address, never a public IP).
fn lan_ipv4() -> Option<Ipv4Addr> {
    (0..9).find_map(|n| {
        let out = std::process::Command::new("/usr/sbin/ipconfig").args(["getifaddr", &format!("en{}", n)]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse::<Ipv4Addr>().ok().filter(|ip| ip.is_private())
    })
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

/// Start (or restart) a session: new token, new random port, fresh 5-minute window.
pub fn start(cfg: &ShieldConfig) -> PhoneCheckSession {
    stop();
    match lan_ipv4() {
        Some(ip) => start_on(cfg, ip),
        None => fail_start("这台 Mac 没有连接局域网（Wi‑Fi 或有线网络），手机无法访问"),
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

/// Stop immediately (sheet closed). The server thread notices within 100ms and drops the socket.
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

fn serve(listener: TcpListener, generation: u64, deadline: Instant, cfg: &ShieldConfig) {
    while is_current(generation) && Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => {
                if handle(stream, generation, cfg) {
                    return;
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    let _ = snapshot(); // flips `waiting` → `expired` once the window has passed
}

struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_HEAD_BYTES {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut first = head.lines().next()?.split_whitespace();
    let method = first.next()?.to_string();
    let path = first.next()?.split('?').next()?.to_string();
    let content_length = head
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    if content_length > MAX_BODY_BYTES {
        return None;
    }
    let mut body = buf[head_end..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    Some(Request { method, path, body })
}

fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src 'self' https://api.ipify.org https://api64.ipify.org; base-uri 'none'; form-action 'none'\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn not_found(stream: &mut TcpStream) {
    respond(stream, "404 Not Found", "text/plain; charset=utf-8", b"Not Found");
}

/// Returns `true` once a result was accepted (server shuts down: the token is single-use).
fn handle(mut stream: TcpStream, generation: u64, cfg: &ShieldConfig) -> bool {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let Some(req) = read_request(&mut stream) else {
        return false;
    };
    let token_ok = state()
        .lock()
        .ok()
        .and_then(|s| (s.generation == generation && s.phase == "waiting").then(|| s.token.clone()).flatten())
        .map(|t| req.path.strip_prefix("/c/").map(|p| constant_time_eq(p, &t)).unwrap_or(false))
        .unwrap_or(false);
    if !token_ok {
        not_found(&mut stream);
        return false;
    }
    match req.method.as_str() {
        "GET" => {
            respond(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE_HTML.as_bytes());
            false
        }
        "POST" => {
            let Ok(report) = serde_json::from_slice::<PhoneReport>(&req.body) else {
                respond(&mut stream, "400 Bad Request", "application/json", b"{\"error\":\"bad_report\"}");
                return false;
            };
            if let Ok(mut s) = state().lock() {
                (s.phase, s.token) = ("checking", None); // single use from here on
            }
            let result = check(cfg, &report);
            let body = serde_json::to_vec(&result).unwrap_or_default();
            if let Ok(mut s) = state().lock() {
                if s.generation == generation {
                    (s.phase, s.result, s.url, s.deadline) = ("done", Some(result), None, None);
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
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
            rt.block_on(async { tokio::time::timeout(SCORE_TIMEOUT, score_ip(cfg, ip)).await.ok() })
        })
        .unwrap_or_default();
    evaluate(report, &mac, &intel, now_ts())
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
        assert!(ok.starts_with("HTTP/1.1 200") && ok.contains("\"overall\":\"unknown\""));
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
        assert!(!PAGE_HTML.contains("<script src"));
        assert!(!PAGE_HTML.contains("http://") || !PAGE_HTML.contains("cdn"));
    }
}
