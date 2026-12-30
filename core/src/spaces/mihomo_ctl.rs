//! Local-only mihomo controller client for same-region node failover.
//!
//! Modern Clash Verge Rev runs mihomo as a root service with the TCP controller DISABLED
//! (`external-controller: ''`) and exposes it only on a per-user Unix socket passed via
//! `-ext-ctl-unix` (e.g. `/var/run/clash-verge-service/users/<uid>/verge-mihomo.sock`). URLSession
//! cannot speak HTTP over a Unix socket, so the transport lives here.
//!
//! MIHOMO_LOOPBACK_ONLY contract:
//! - Unix sockets must be owned by the current user; TCP controllers must be 127.0.0.1 / ::1 /
//!   localhost. Nothing else is ever dialled.
//! - Only `GET` and `PUT`, only `/version`, `/configs` + `/connections` (read) and `/proxies…`. No traffic is
//!   forwarded; responses are capped at 4 MiB.

use crate::config::ShieldConfig;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const IO_TIMEOUT: Duration = Duration::from_secs(6);
const PROBE_TIMEOUT: Duration = Duration::from_millis(800);
const MAX_RESPONSE: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    #[cfg(unix)]
    Unix(PathBuf),
    #[cfg(windows)]
    Pipe(String),
    Tcp(SocketAddr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controller {
    pub transport: Transport,
    pub secret: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MihomoResponse {
    pub ok: bool,
    pub status: u16,
    pub body: String,
    pub error: Option<String>,
}

#[cfg(unix)]
extern "C" {
    fn getuid() -> u32;
}

#[cfg(unix)]
fn current_uid() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { getuid() }
}

fn strip_scalar(raw: &str) -> String {
    let v = raw.trim();
    if let Some(q) = v.chars().next().filter(|&c| c == '\'' || c == '"') {
        let rest = &v[q.len_utf8()..];
        if let Some(end) = rest.find(q) {
            return rest[..end].to_string();
        }
    }
    let v = v.split(" #").next().unwrap_or(v).trim();
    v.trim_matches(|c| c == '\'' || c == '"').to_string()
}

/// Top-level `external-controller`, `external-controller-unix` and `secret` of one YAML file.
pub fn parse_controller_yaml(text: &str) -> (Option<String>, Option<String>, Option<String>) {
    parse_transport_yaml(text,"external-controller-unix:")
}
pub(crate) fn parse_transport_yaml(text: &str, transport_key: &str) -> (Option<String>, Option<String>, Option<String>) {
    let (mut tcp, mut unix, mut secret) = (None, None, None);
    for line in text.lines() {
        if line.starts_with([' ', '\t', '#']) {
            continue;
        }
        let set = |slot: &mut Option<String>, key: &str| {
            if let Some(rest) = line.strip_prefix(key) {
                let v = strip_scalar(rest);
                if slot.is_none() && !v.is_empty() {
                    *slot = Some(v);
                }
            }
        };
        set(&mut tcp, "external-controller:");
        set(&mut unix, transport_key);
        set(&mut secret, "secret:");
    }
    (tcp, unix, secret)
}

/// Accept only literal loopback TCP controllers (`:9097`, `0.0.0.0:9097`, `localhost:9097`
/// rewrite to `127.0.0.1` with zero DNS resolution).
pub fn loopback_addr(host_port: &str) -> Option<SocketAddr> {
    let hp = host_port
        .trim()
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let normalized = if let Some(p) = hp.strip_prefix(':') {
        format!("127.0.0.1:{}", p)
    } else if let Some(p) = hp.strip_prefix("0.0.0.0:") {
        format!("127.0.0.1:{}", p)
    } else if let Some(p) = hp.strip_prefix("[::]:") {
        format!("[::1]:{}", p)
    } else if let Some(p) = hp.strip_prefix("localhost:").or_else(|| hp.strip_prefix("LOCALHOST:")) {
        format!("127.0.0.1:{}", p)
    } else {
        hp.to_string()
    };
    let addr = normalized.parse::<SocketAddr>().ok()?;
    (addr.port() > 0 && addr.ip().is_loopback()).then_some(addr)
}

/// Only a non-symlink socket owned by the current user.
#[cfg(unix)]
fn owned_socket(path: &Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::fs::symlink_metadata(path).map(|m| m.uid() == current_uid() && m.file_type().is_socket()).unwrap_or(false)
}

#[cfg(unix)]
fn socket_identity(path: &Path) -> Option<(u64, u64)> {
    std::fs::symlink_metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

#[cfg(unix)]
fn verify_unix_peer_uid(fd: libc::c_int) -> bool {
    #[cfg(target_os = "macos")]
    {
        let (mut euid, mut egid): (libc::uid_t, libc::gid_t) = (u32::MAX, u32::MAX);
        if unsafe { libc::getpeereid(fd, &mut euid, &mut egid) } != 0 { return false; }
        euid == current_uid() || euid == 0
    }
    #[cfg(target_os = "linux")]
    {
        let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        if unsafe { libc::getsockopt(fd, libc::SOL_SOCKET, libc::SO_PEERCRED, (&mut cred as *mut libc::ucred).cast(), &mut len) } != 0 {
            return false;
        }
        cred.uid == current_uid() || cred.uid == 0
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    { let _ = fd; true }
}

/// Every place a user's mihomo controller may live, most specific first.
#[cfg(windows)]
use crate::platform::windows::mihomo_win::candidates;
#[cfg(unix)]
fn push_parsed_controllers(out: &mut Vec<Controller>, tcp: Option<String>, unix: Option<String>, secret: Option<String>) {
    let addr = tcp.as_deref().and_then(loopback_addr);
    match (unix, addr) {
        (Some(u), Some(a)) => {
            out.push(Controller { transport: Transport::Unix(PathBuf::from(u)), secret: secret.clone() });
            out.push(Controller { transport: Transport::Tcp(a), secret });
        }
        (Some(u), None) => out.push(Controller { transport: Transport::Unix(PathBuf::from(u)), secret }),
        (None, Some(a)) => out.push(Controller { transport: Transport::Tcp(a), secret }),
        (None, None) => {}
    }
}

#[cfg(unix)]
fn candidates(cfg: &ShieldConfig) -> Vec<Controller> {
    let home = &cfg.home_dir;
    let verge = home.join("Library/Application Support/io.github.clash-verge-rev.clash-verge-rev");
    let yamls = [
        verge.join("clash-verge.yaml"),
        verge.join("config.yaml"),
        home.join("Library/Application Support/mihomo-party/config.yaml"),
        home.join("Library/Application Support/flclash/config.yaml"),
        home.join("Library/Application Support/sparkle/config.yaml"),
        home.join("Library/Application Support/com.metacubex.ClashX.Meta/config.yaml"),
        home.join(".config/mihomo/config.yaml"),
        home.join(".config/clash.meta/config.yaml"),
        home.join(".config/clash/config.yaml"),
    ];
    let mut out = Vec::new();
    let mut verge_secret = None;
    let mut parsed = Vec::new();
    for (idx, p) in yamls.iter().enumerate() {
        let Some(t) = crate::fs_atomic::read_bounded_string(p, 256 * 1024) else { continue };
        let row = parse_controller_yaml(&t);
        if idx < 2 && verge_secret.is_none() { verge_secret.clone_from(&row.2); }
        parsed.push(row);
    }
    if crate::aegis_install::is_real_home(cfg) {
        let service_sock = PathBuf::from(format!("/var/run/clash-verge-service/users/{}/verge-mihomo.sock", current_uid()));
        out.push(Controller { transport: Transport::Unix(service_sock), secret: verge_secret });
    }
    for (tcp, unix, secret) in parsed {
        push_parsed_controllers(&mut out, tcp, unix, secret);
    }
    out.retain(|c| match &c.transport {
        Transport::Unix(p) => owned_socket(p),
        Transport::Tcp(a) => a.port() > 0 && a.ip().is_loopback(),
    });
    out.dedup();
    out
}

pub(crate) fn verge_socket_present(cfg: &ShieldConfig) -> bool {
    #[cfg(unix)]
    return crate::aegis_install::is_real_home(cfg) && owned_socket(&PathBuf::from(format!("/var/run/clash-verge-service/users/{}/verge-mihomo.sock", current_uid())));
    #[cfg(not(unix))]
    { let _ = cfg; false }
}
const NEGATIVE_CACHE_TTL: Duration = Duration::from_secs(30);
const POSITIVE_CACHE_TTL: Duration = Duration::from_secs(60);

enum DiscoveryCache {
    Found(Controller, Instant, Option<(u64, u64)>),
    Missing(Instant),
}

fn cache() -> &'static Mutex<Option<(PathBuf, DiscoveryCache)>> {
    static C: OnceLock<Mutex<Option<(PathBuf, DiscoveryCache)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

fn known_tcp_ports() -> &'static Mutex<std::collections::BTreeSet<u16>> {
    static P: OnceLock<Mutex<std::collections::BTreeSet<u16>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(std::collections::BTreeSet::new()))
}

fn record_tcp_controller_ports(list: &[Controller]) {
    let Ok(mut set) = known_tcp_ports().lock() else { return };
    for c in list {
        if let Transport::Tcp(addr) = c.transport {
            if addr.port() > 0 && addr.ip().is_loopback() { set.insert(addr.port()); }
        }
    }
}

pub(crate) fn is_known_tcp_controller_port(port: u16) -> bool {
    known_tcp_ports().lock().map(|set| set.contains(&port)).unwrap_or(false)
}

/// First controller that answers `GET /version` (cached per home; TTL + Unix socket inode verified).
pub fn discover(cfg: &ShieldConfig) -> Option<Controller> {
    if let Ok(g) = cache().lock() {
        match g.as_ref() {
            Some((h, DiscoveryCache::Found(c, at, sock_id))) if h == &cfg.home_dir && at.elapsed() < POSITIVE_CACHE_TTL => {
                #[cfg(unix)]
                let fresh = match &c.transport { Transport::Unix(p) => socket_identity(p) == *sock_id, _ => true };
                #[cfg(not(unix))]
                let fresh = { let _ = sock_id; true };
                if fresh { return Some(c.clone()); }
            }
            Some((h, DiscoveryCache::Missing(at))) if h == &cfg.home_dir && at.elapsed() < NEGATIVE_CACHE_TTL && !verge_socket_present(cfg) => return None,
            _ => {}
        }
    }
    let cands = candidates(cfg);
    record_tcp_controller_ports(&cands);
    let found = cands.into_iter().find(|c| send(c, "GET", "/version", None, PROBE_TIMEOUT).map(|(s, _)| s == 200).unwrap_or(false));
    if let Ok(mut g) = cache().lock() {
        let entry = match found.as_ref() {
            Some(c) => {
                #[cfg(unix)]
                let sid = match &c.transport { Transport::Unix(p) => socket_identity(p), _ => None };
                #[cfg(not(unix))]
                let sid = None;
                DiscoveryCache::Found(c.clone(), Instant::now(), sid)
            }
            None => DiscoveryCache::Missing(Instant::now()),
        };
        *g = Some((cfg.home_dir.clone(), entry));
    }
    found
}

fn percent_decode(raw: &str) -> Option<String> {
    let (bytes, mut out, mut i) = (raw.as_bytes(), Vec::with_capacity(raw.len()), 0);
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let (hi, lo) = ((*bytes.get(i + 1)? as char).to_digit(16)?, (*bytes.get(i + 2)? as char).to_digit(16)?);
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn delay_query_safe(query: &str) -> bool {
    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else { return false };
        match k {
            "timeout" => if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) { return false; },
            "url" => {
                let Some(decoded) = percent_decode(v) else { return false };
                let Ok(parsed) = reqwest::Url::parse(&decoded) else { return false };
                if !matches!(parsed.scheme(), "http" | "https") { return false; }
                let Some(host) = parsed.host_str() else { return false };
                let low = host.trim_end_matches('.').to_ascii_lowercase();
                if low.is_empty() || low == "localhost" || low.ends_with(".localhost") || low.ends_with(".local") || low.ends_with(".internal") { return false; }
                if let Ok(ip) = low.trim_start_matches('[').trim_end_matches(']').parse::<std::net::IpAddr>() {
                    if !crate::fs_atomic::is_public_global_ip(ip) { return false; }
                }
            }
            _ => return false,
        }
    }
    true
}

/// Whitelist: GET /version, /configs, /connections, /proxies…; PUT /proxies/<group> only.
pub fn allowed(method: &str, path: &str) -> bool {
    if !path.starts_with('/') || path.bytes().any(|b| b <= 0x20 || b == 0x7f || b == b'#' || b == b'\\') {
        return false;
    }
    let (p, query) = match path.split_once('?') { Some((p, q)) => (p, Some(q)), None => (path, None) };
    let lower_p = p.to_ascii_lowercase();
    if lower_p.contains("%2e") || lower_p.contains("%5c") { return false; }
    if lower_p.contains("%2f") && !p.starts_with("/proxies/") { return false; }
    if p.split('/').any(|seg| seg == "." || seg == "..") { return false; }
    match method {
        "GET" => {
            if let Some(q) = query {
                if !p.starts_with("/proxies/") || !p.ends_with("/delay") || !delay_query_safe(q) { return false; }
            }
            p == "/version" || p == "/configs" || p == "/connections" || p == "/proxies" || p.starts_with("/proxies/")
        }
        "PUT" => query.is_none() && p.starts_with("/proxies/") && p.matches('/').count() == 2 && !p["/proxies/".len()..].is_empty(),
        _ => false,
    }
}

trait Duplex: Read + Write {}
impl<T: Read + Write> Duplex for T {}

fn connect(c: &Controller, timeout: Duration) -> std::io::Result<(Box<dyn Duplex>, Option<u32>)> {
    match &c.transport {
        #[cfg(windows)]
        Transport::Pipe(name) => Ok((Box::new(crate::platform::windows::mihomo_win::connect(name, timeout)?), None)),
        #[cfg(unix)]
        Transport::Unix(p) => {
            use std::os::unix::io::AsRawFd;
            let s = UnixStream::connect(p)?;
            if !verify_unix_peer_uid(s.as_raw_fd()) {
                return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "controller peer uid mismatch"));
            }
            s.set_read_timeout(Some(timeout))?;
            s.set_write_timeout(Some(timeout))?;
            let peer_pid = crate::gate_net_watch::unix_peer_pid(s.as_raw_fd());
            Ok((Box::new(s), peer_pid))
        }
        Transport::Tcp(a) => {
            let s = TcpStream::connect_timeout(a, timeout)?;
            s.set_read_timeout(Some(timeout))?;
            s.set_write_timeout(Some(timeout))?;
            Ok((Box::new(s), None))
        }
    }
}

struct ParsedHead { status: u16, header_end: usize, chunked: bool, content_length: Option<usize> }

fn parse_head(raw: &[u8]) -> Option<ParsedHead> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head.lines().next()?.split_whitespace().nth(1)?.parse::<u16>().ok()?;
    let (mut chunked, mut content_length) = (false, None);
    for (k, v) in head.lines().skip(1).filter_map(|l| l.split_once(':')) {
        if k.trim().eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked") {
            chunked = true;
        } else if k.trim().eq_ignore_ascii_case("content-length") {
            let vt = v.trim();
            if vt.is_empty() || !vt.bytes().all(|b| b.is_ascii_digit()) { return None; }
            let n = vt.parse::<usize>().ok()?;
            if content_length.is_some_and(|prev| prev != n) { return None; }
            content_length = Some(n);
        }
    }
    if chunked && content_length.is_some() { return None; }
    if matches!(status, 204 | 304) || (100..200).contains(&status) {
        chunked = false;
        content_length = Some(0);
    }
    Some(ParsedHead { status, header_end: split + 4, chunked, content_length })
}

fn decode_chunked_complete(body: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut rest) = (Vec::new(), body);
    loop {
        let line_end = rest.windows(2).position(|w| w == b"\r\n")?;
        let size = usize::from_str_radix(String::from_utf8_lossy(&rest[..line_end]).split(';').next()?.trim(), 16).ok()?;
        rest = &rest[line_end + 2..];
        if size == 0 {
            return (rest.starts_with(b"\r\n") || rest.windows(4).any(|w| w == b"\r\n\r\n")).then_some(out);
        }
        let end = size.checked_add(2)?;
        if rest.get(size..end) != Some(b"\r\n") { return None; }
        out.extend_from_slice(&rest[..size]);
        rest = &rest[end..];
    }
}

/// Decode an HTTP/1.1 response (strict Content-Length, chunked with CRLF validation, or read-to-close).
pub fn parse_response(raw: &[u8]) -> Option<(u16, Vec<u8>)> {
    let head = parse_head(raw)?;
    let body = &raw[head.header_end..];
    if head.chunked { return decode_chunked_complete(body).map(|b| (head.status, b)); }
    if let Some(cl) = head.content_length {
        return (body.len() >= cl).then(|| (head.status, body[..cl].to_vec()));
    }
    Some((head.status, body.to_vec()))
}

fn send(c: &Controller, method: &str, path: &str, body: Option<&str>, timeout: Duration) -> Result<(u16, String), String> {
    send_with_peer_pid(c, method, path, body, timeout).map(|(st, body, _)| (st, body))
}

fn send_with_peer_pid(c: &Controller, method: &str, path: &str, body: Option<&str>, timeout: Duration) -> Result<(u16, String, Option<u32>), String> {
    if !allowed(method, path) { return Err("不允许的控制器请求".into()); }
    let (mut s, peer_pid) = connect(c, timeout).map_err(|e| format!("无法连接代理软件控制器: {}", e))?;
    let body = body.unwrap_or("");
    let auth = c.secret.as_deref()
        .map(|x| x.chars().filter(|&ch| !ch.is_control()).collect::<String>())
        .filter(|x| !x.is_empty())
        .map(|x| format!("Authorization: Bearer {}\r\n", x))
        .unwrap_or_default();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let (mut raw, mut buf, mut parsed_head, mut scan_from) = (Vec::new(), [0u8; 16 * 1024], None::<ParsedHead>, 0usize);
    let deadline = Instant::now() + timeout;
    loop {
        if Instant::now() > deadline { return Err("控制器响应超时".into()); }
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > MAX_RESPONSE { return Err("控制器响应过大".into()); }
                if parsed_head.is_none() {
                    if raw[scan_from..].windows(4).any(|w| w == b"\r\n\r\n") {
                        parsed_head = Some(parse_head(&raw).ok_or_else(|| "控制器响应头无效".to_string())?);
                    } else {
                        scan_from = raw.len().saturating_sub(3);
                    }
                }
                if let Some(ref h) = parsed_head {
                    let body_slice = &raw[h.header_end..];
                    if let Some(cl) = h.content_length {
                        if body_slice.len() >= cl {
                            return Ok((h.status, String::from_utf8_lossy(&body_slice[..cl]).into_owned(), peer_pid));
                        }
                    } else if h.chunked && body_slice.ends_with(b"\r\n\r\n") {
                        if let Some(decoded) = decode_chunked_complete(body_slice) {
                            return Ok((h.status, String::from_utf8_lossy(&decoded).into_owned(), peer_pid));
                        }
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    parse_response(&raw)
        .map(|(st, b)| (st, String::from_utf8_lossy(&b).into_owned(), peer_pid))
        .ok_or_else(|| "控制器响应不完整".into())
}

#[cfg(test)]
fn complete_enough(raw: &[u8]) -> bool { parse_response(raw).is_some() }

/// Mode, TUN state, and active local proxy port parsed from mihomo's `GET /configs`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MihomoRuntimeConfig { pub mode: Option<String>, pub tun_enabled: Option<bool>, pub listen_port: Option<u16> }

/// Parse normalized `mode` (`global` | `rule` | `direct` | `script`), `tun.enable`, and active port from `/configs`.
pub(crate) fn parse_runtime_config(body: &str) -> MihomoRuntimeConfig {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else { return MihomoRuntimeConfig::default(); };
    let mode = val.get("mode").and_then(|m| m.as_str()).map(|m| m.trim().to_ascii_lowercase())
        .filter(|m| matches!(m.as_str(), "global" | "rule" | "direct" | "script"));
    let tun_enabled = val.pointer("/tun/enable").and_then(|v| v.as_bool());
    let listen_port = ["mixed-port", "port", "socks-port"].into_iter()
        .find_map(|k| val.get(k).and_then(|v| v.as_u64()).and_then(|p| u16::try_from(p).ok()).filter(|&p| p > 0));
    MihomoRuntimeConfig { mode, tun_enabled, listen_port }
}

pub(crate) fn parse_mode_from_configs(body: &str) -> Option<String> { parse_runtime_config(body).mode }

pub fn runtime_config(cfg: &ShieldConfig) -> Option<MihomoRuntimeConfig> {
    let r = request(cfg, "GET", "/configs", None);
    if !r.ok { return None; }
    let parsed = parse_runtime_config(&r.body);
    (parsed.mode.is_some() || parsed.tun_enabled.is_some() || parsed.listen_port.is_some()).then_some(parsed)
}

pub fn current_proxy_mode(cfg: &ShieldConfig) -> Option<String> {
    if !crate::aegis_install::is_real_home(cfg) { return None; }
    let ctl = discover(cfg)?;
    let body = match send(&ctl, "GET", "/configs", None, PROBE_TIMEOUT) {
        Ok((status, body)) if (200..300).contains(&status) => body,
        _ => {
            if let Ok(mut g) = cache().lock() { *g = None; }
            let fresh = discover(cfg)?;
            let (status, body) = send(&fresh, "GET", "/configs", None, PROBE_TIMEOUT).ok()?;
            if !(200..300).contains(&status) { return None; }
            body
        }
    };
    parse_mode_from_configs(&body)
}

pub(crate) fn selected_nodes(cfg: &ShieldConfig) -> Option<BTreeMap<String, String>> {
    let response = request(cfg, "GET", "/proxies", None);
    if !response.ok { return None; }
    parse_selected_nodes(&response.body)
}

fn parse_selected_nodes(body: &str) -> Option<BTreeMap<String, String>> {
    #[derive(Deserialize)] struct Proxy { now: Option<String> }
    #[derive(Deserialize)] struct Response { proxies: BTreeMap<String, Proxy> }
    let response: Response = serde_json::from_str(body).ok()?;
    Some(response.proxies.into_iter().filter_map(|(name, proxy)| proxy.now.map(|node| (name, node))).collect())
}

pub fn route_chain(selections: &BTreeMap<String, String>, bound_group: Option<&str>, global_mode: bool) -> Vec<String> {
    let mut chain = Vec::new();
    let Some(mut cur) = (if global_mode { Some("GLOBAL") } else { bound_group.filter(|g| !g.is_empty()) }) else { return chain; };
    let mut seen = std::collections::BTreeSet::new();
    while let Some(next) = selections.get(cur).filter(|n| !n.is_empty()) {
        if !seen.insert(cur) || chain.len() >= 8 { break; }
        chain.push(format!("{}={}", cur, next));
        cur = next;
    }
    chain
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MihomoControlState {
    pub mode: String,
    pub selections: BTreeMap<String, String>,
    pub peer_pid: Option<u32>,
    pub direct_claude_connection: bool,
}

#[derive(Deserialize)]
struct ConnectionsPayload<'a> { #[serde(borrow, default)] connections: Vec<ConnItem<'a>> }
#[derive(Deserialize)]
struct ConnItem<'a> {
    #[serde(borrow, default)] metadata: ConnMeta<'a>,
    #[serde(borrow, default)] chains: Vec<std::borrow::Cow<'a, str>>,
}
#[derive(Deserialize, Default)]
struct ConnMeta<'a> {
    #[serde(borrow, default)] host: Option<std::borrow::Cow<'a, str>>,
    #[serde(borrow, rename = "sniffHost", default)] sniff_host: Option<std::borrow::Cow<'a, str>>,
    #[serde(borrow, rename = "destinationIP", default)] dest_ip: Option<std::borrow::Cow<'a, str>>,
}

/// Detect whether any active mihomo connection to a Claude host/SNI/IP is routed via DIRECT/PASS/COMPATIBLE.
fn parse_direct_claude_connection(body: &str) -> Result<bool, serde_json::Error> {
    let payload: ConnectionsPayload<'_> = serde_json::from_str(body)?;
    Ok(payload.connections.iter().any(|c| {
        [c.metadata.host.as_deref(), c.metadata.sniff_host.as_deref(), c.metadata.dest_ip.as_deref()]
            .into_iter().flatten().any(crate::gate_policy::is_claude_service_host)
            && c.chains.iter().any(|hop| matches!(hop.trim().to_ascii_uppercase().as_str(), "DIRECT" | "PASS" | "COMPATIBLE"))
    }))
}

pub fn has_direct_claude_connection(body: &str) -> bool {
    parse_direct_claude_connection(body).unwrap_or(false)
}

fn check_direct_connections(ctl: &Controller) -> bool {
    match send(ctl, "GET", "/connections", None, PROBE_TIMEOUT) {
        Ok((s, b)) if (200..300).contains(&s) => parse_direct_claude_connection(&b).unwrap_or(true),
        Err(ref e) if e.contains("过大") => true,
        _ => false,
    }
}

pub fn fetch_control_state(cfg: &ShieldConfig, controller_override: Option<&Controller>, check_connections: bool) -> Option<MihomoControlState> {
    let discovered;
    let ctl = match controller_override {
        Some(c) => c,
        None => { discovered = discover(cfg)?; &discovered }
    };
    let (cfg_body, peer_pid) = match send_with_peer_pid(ctl, "GET", "/configs", None, PROBE_TIMEOUT) {
        Ok((st, body, pid)) if (200..300).contains(&st) => (body, pid),
        _ => {
            if controller_override.is_none() {
                if let Ok(mut g) = cache().lock() { *g = None; }
                let fresh = discover(cfg)?;
                let (st, body, fresh_pid) = send_with_peer_pid(&fresh, "GET", "/configs", None, PROBE_TIMEOUT).ok()?;
                if !(200..300).contains(&st) { return None; }
                let selections = send(&fresh, "GET", "/proxies", None, PROBE_TIMEOUT).ok()
                    .filter(|(s, _)| (200..300).contains(s)).and_then(|(_, b)| parse_selected_nodes(&b))?;
                return Some(MihomoControlState {
                    mode: parse_mode_from_configs(&body)?, selections, peer_pid: fresh_pid,
                    direct_claude_connection: check_connections && check_direct_connections(&fresh),
                });
            }
            return None;
        }
    };
    let mode = parse_mode_from_configs(&cfg_body)?;
    let selections = send(ctl, "GET", "/proxies", None, PROBE_TIMEOUT).ok()
        .filter(|(s, _)| (200..300).contains(s)).and_then(|(_, b)| parse_selected_nodes(&b))?;
    Some(MihomoControlState {
        mode, selections, peer_pid,
        direct_claude_connection: check_connections && check_direct_connections(ctl),
    })
}

/// FFI entry: one whitelisted request to the user's own mihomo controller.
pub fn request(cfg: &ShieldConfig, method: &str, path: &str, body: Option<&str>) -> MihomoResponse {
    let Some(ctl) = discover(cfg) else {
        return MihomoResponse { ok: false, status: 0, body: String::new(), error: Some("没有找到代理软件的本机控制接口".into()) };
    };
    match send(&ctl, method, path, body, IO_TIMEOUT) {
        Ok((status @ (401 | 403), old_body)) => {
            if let Ok(mut g) = cache().lock() { *g = None; }
            if let Some(fresh) = discover(cfg) {
                if let Ok((s2, b2)) = send(&fresh, method, path, body, IO_TIMEOUT) {
                    return MihomoResponse { ok: (200..300).contains(&s2), status: s2, body: b2, error: None };
                }
            }
            MihomoResponse { ok: false, status, body: old_body, error: None }
        }
        Ok((status, resp_body)) => MihomoResponse { ok: (200..300).contains(&status), status, body: resp_body, error: None },
        Err(e) => {
            if let Ok(mut g) = cache().lock() { *g = None; }
            // Never auto-replay mutating PUT requests on transport/timeout errors.
            if method == "GET" {
                if let Some(fresh) = discover(cfg) {
                    if let Ok((status, resp_body)) = send(&fresh, method, path, body, IO_TIMEOUT) {
                        return MihomoResponse { ok: (200..300).contains(&status), status, body: resp_body, error: None };
                    }
                }
            }
            MihomoResponse { ok: false, status: 0, body: String::new(), error: Some(e) }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn monitor_only_exports_group_selections() {
        let body = r#"{"proxies":{"GLOBAL":{"now":"DIRECT","all":["DIRECT"]},"地区":{"now":"香港"},"node":{"history":[{"delay":42}]}}}"#;
        let nodes = super::parse_selected_nodes(body).unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes["GLOBAL"], "DIRECT");
        assert_eq!(nodes["地区"], "香港");
        assert!(super::parse_selected_nodes("{}").is_none());
    }
    use super::*;
    #[cfg(unix)] use std::os::unix::net::UnixListener;

    #[test]
    fn windows_controller_pipe_is_distinct_from_unix_socket() {
        assert_eq!(parse_transport_yaml("external-controller-unix: /tmp/test\nexternal-controller-pipe: '\\\\.\\pipe\\mihomo'\nsecret: token", "external-controller-pipe:"), (None,Some(r"\\.\pipe\mihomo".into()),Some("token".into())));
    }

    #[test]
    fn yaml_parsing_reads_top_level_keys_and_skips_disabled_tcp() {
        let y = "mode: rule\nexternal-controller: ''\nexternal-controller-unix: /tmp/x.sock\nsecret: \"abc\" # c\n  secret: nested\n";
        assert_eq!(parse_controller_yaml(y), (None, Some("/tmp/x.sock".into()), Some("abc".into())));
    }

    #[test]
    fn only_loopback_tcp_is_accepted() {
        assert!(loopback_addr(":9097").is_some());
        assert!(loopback_addr("0.0.0.0:9097").is_some());
        assert!(loopback_addr("127.0.0.1:9097").is_some());
        assert!(loopback_addr("192.168.1.5:9097").is_none());
        assert!(loopback_addr("10.0.0.1:9090").is_none());
    }

    #[test]
    fn whitelist_blocks_everything_but_read_and_select() {
        assert!(allowed("GET", "/proxies/%F0%9F%87%BA%F0%9F%87%B8/delay?url=https%3A%2F%2Fcp.cloudflare.com%2Fgenerate_204&timeout=3000"));
        let sel: BTreeMap<String, String> = [("PROXY", "Auto"), ("Auto", "LA-1"), ("Netflix", "HK"), ("GLOBAL", "PROXY")]
            .into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        assert_eq!(route_chain(&sel, Some("PROXY"), false), ["PROXY=Auto", "Auto=LA-1"]);
        assert_eq!(route_chain(&sel, None, true), ["GLOBAL=PROXY", "PROXY=Auto", "Auto=LA-1"]);
        assert!(route_chain(&sel, None, false).is_empty(), "unknown binding must ignore unrelated groups");
        assert!(allowed("GET", "/proxies/AI%20%2F%20Claude"));
        assert!(allowed("PUT", "/proxies/AI%20%2F%20Claude"));
        assert!(!allowed("GET", "/configs%2f.."));
        assert!(allowed("PUT", "/proxies/Proxy"));
        assert!(allowed("GET", "/configs"));
        assert!(!allowed("PUT", "/configs"));
        assert!(!allowed("DELETE", "/connections"));
        assert!(!allowed("PATCH", "/configs"));
        assert!(!allowed("GET", "/configs\r\nX: y"));
        assert!(!allowed("PUT", "/proxies/a/b"));
        assert!(!allowed("GET", "/proxies/../configs"));
        assert!(!allowed("GET", "/proxies/%2e%2e/logs"));
        assert!(!allowed("PUT", "/proxies/.."));
        assert!(!allowed("PUT", "/proxies/"));
        assert!(!allowed("PUT", "/proxies/Proxy?x=1"));
        assert!(parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc").is_none());
    }

    #[test]
    fn chunked_and_sized_responses_decode() {
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        assert_eq!(parse_response(chunked), Some((200, b"hello world".to_vec())));
        assert!(complete_enough(chunked));
        let sized = b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n";
        assert_eq!(parse_response(sized), Some((204, Vec::new())));
        assert!(complete_enough(sized));
        let overflow = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\nabc\r\n0\r\n\r\n";
        assert_eq!(parse_response(overflow), None);
        let overflow2 = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nfffffffffffffffe\r\nabc\r\n0\r\n\r\n";
        assert_eq!(parse_response(overflow2), None);
    }

    #[test]
    #[cfg(unix)] fn talks_http_over_an_owned_unix_socket() {
        let path = std::env::temp_dir().join(format!("cs-mihomo-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("bind");
        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().expect("accept");
            let mut buf = [0u8; 1024];
            let n = s.read(&mut buf).expect("read");
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nf\r\n{\"version\":\"x\"}\r\n0\r\n\r\n");
            req
        });
        assert!(owned_socket(&path));
        let c = Controller { transport: Transport::Unix(path.clone()), secret: Some("s3".into()) };
        let (st, body) = send(&c, "GET", "/version", None, IO_TIMEOUT).expect("send");
        assert_eq!((st, body.as_str()), (200, "{\"version\":\"x\"}"));
        let req = srv.join().expect("join");
        assert!(req.starts_with("GET /version HTTP/1.1") && req.contains("Authorization: Bearer s3"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn configs_mode_parser_normalizes_known_modes_and_rejects_unknown() {
        assert_eq!(parse_mode_from_configs(r#"{"mode":"Global"}"#).as_deref(), Some("global"));
        assert_eq!(parse_mode_from_configs(r#"{"mode":" rule "}"#).as_deref(), Some("rule"));
        assert_eq!(parse_mode_from_configs(r#"{"mode":"DIRECT"}"#).as_deref(), Some("direct"));
        assert_eq!(parse_mode_from_configs(r#"{"mode":"script"}"#).as_deref(), Some("script"));
        assert_eq!(parse_mode_from_configs(r#"{"mode":"custom"}"#), None);
        assert_eq!(parse_mode_from_configs(r#"{"port":7897}"#), None);
        assert_eq!(parse_mode_from_configs("not json"), None);
        assert_eq!(
            parse_runtime_config(r#"{"mode":"rule","mixed-port":7900,"port":0,"tun":{"enable":true}}"#),
            MihomoRuntimeConfig { mode: Some("rule".into()), tun_enabled: Some(true), listen_port: Some(7900) }
        );
        assert_eq!(
            parse_runtime_config(r#"{"mode":"global","mixed-port":0,"port":7890,"tun":{"enable":false}}"#),
            MihomoRuntimeConfig { mode: Some("global".into()), tun_enabled: Some(false), listen_port: Some(7890) }
        );
        assert_eq!(parse_runtime_config(r#"{"mixed-port":0,"socks-port":70000}"#).listen_port, None);
    }

    #[test]
    fn direct_claude_connection_detector_flags_only_claude_direct_chains() {
        let leaked = r#"{"connections":[{"metadata":{"host":"api.anthropic.com"},"chains":["DIRECT"]}]}"#;
        let proxied = r#"{"connections":[{"metadata":{"host":"api.anthropic.com"},"chains":["PROXY","US-LA-01"]}]}"#;
        let unrelated = r#"{"connections":[{"metadata":{"host":"example.com"},"chains":["DIRECT"]}]}"#;
        assert!(has_direct_claude_connection(leaked));
        assert!(!has_direct_claude_connection(proxied));
        assert!(!has_direct_claude_connection(unrelated));
        assert!(!has_direct_claude_connection("not json"));
        assert!(has_direct_claude_connection(r#"{"connections":[{"metadata":{"host":"","sniffHost":"claude.ai"},"chains":["DIRECT"]}]}"#));
        assert!(has_direct_claude_connection(r#"{"connections":[{"metadata":{"host":"","destinationIP":"160.79.104.12"},"chains":["DIRECT"]}]}"#));
        assert!(has_direct_claude_connection(r#"{"connections":[{"metadata":{"host":"","destinationIP":"2607:6bc0::1"},"chains":["DIRECT"]}]}"#));
        assert_eq!(parse_response(b"HTTP/1.1 204 No Content\r\n\r\n"), Some((204, Vec::new())));
        assert_eq!(parse_response(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n0\r\n\r\n"), None);
        assert!(!allowed("GET", "/proxies/US/delay?url=http%3A%2F%2F127.0.0.1%3A9090&timeout=3000"));
        assert!(!allowed("GET", "/proxies/US/delay?url=http%3A%2F%2F10.0.0.1&timeout=3000"));
        assert!(!allowed("GET", "/proxies/US/delay?url=http%3A%2F%2F192.168.1.1&timeout=3000"));
        assert!(!allowed("GET", "/proxies/US/delay?url=http%3A%2F%2F127%2E0%2E0%2E1&timeout=3000"));
        assert!(!allowed("GET", "/proxies/US/delay?url=http%3A%2F%2F%5B::ffff:127.0.0.1%5D&timeout=3000"));
        assert!(allowed("GET", "/proxies/US/delay?url=https%3A%2F%2Fapi.anthropic.com&timeout=3000"));
    }
}
