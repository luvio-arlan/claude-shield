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
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const IO_TIMEOUT: Duration = Duration::from_secs(6);
const PROBE_TIMEOUT: Duration = Duration::from_millis(800);
const MAX_RESPONSE: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    Unix(PathBuf),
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

extern "C" {
    fn getuid() -> u32;
}

fn current_uid() -> u32 {
    // SAFETY: getuid has no preconditions and cannot fail.
    unsafe { getuid() }
}

fn strip_scalar(raw: &str) -> String {
    let v = raw.trim();
    let v = v.split(" #").next().unwrap_or(v).trim();
    v.trim_matches(|c| c == '\'' || c == '"').to_string()
}

/// Top-level `external-controller`, `external-controller-unix` and `secret` of one YAML file.
pub fn parse_controller_yaml(text: &str) -> (Option<String>, Option<String>, Option<String>) {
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
        set(&mut unix, "external-controller-unix:");
        set(&mut secret, "secret:");
    }
    (tcp, unix, secret)
}

/// Accept only loopback TCP controllers (`:9097`, `0.0.0.0:9097` are rewritten to 127.0.0.1).
pub fn loopback_addr(host_port: &str) -> Option<SocketAddr> {
    let hp = host_port.trim().trim_start_matches("http://");
    let hp = if let Some(p) = hp.strip_prefix(':') { format!("127.0.0.1:{}", p) } else { hp.replace("0.0.0.0:", "127.0.0.1:").replace("[::]:", "[::1]:") };
    let hp = hp.replace("localhost:", "127.0.0.1:");
    hp.to_socket_addrs().ok()?.find(|a| a.ip().is_loopback())
}

/// Only a socket owned by the current user (never another account's or a planted file).
fn owned_socket(path: &Path) -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::fs::metadata(path).map(|m| m.uid() == current_uid() && m.file_type().is_socket()).unwrap_or(false)
}

/// Every place a user's mihomo controller may live, most specific first.
fn candidates(cfg: &ShieldConfig) -> Vec<Controller> {
    let home = &cfg.home_dir;
    let verge = home.join("Library/Application Support/io.github.clash-verge-rev.clash-verge-rev");
    let yamls = [verge.join("clash-verge.yaml"), verge.join("config.yaml"), home.join(".config/mihomo/config.yaml"), home.join(".config/clash/config.yaml")];
    let mut out = Vec::new();
    let service_sock = PathBuf::from(format!("/var/run/clash-verge-service/users/{}/verge-mihomo.sock", current_uid()));
    let mut secret_any = None;
    let parsed: Vec<_> = yamls.iter().filter_map(|p| std::fs::read_to_string(p).ok()).map(|t| parse_controller_yaml(&t)).collect();
    for (_, _, s) in &parsed {
        if secret_any.is_none() {
            secret_any.clone_from(s);
        }
    }
    out.push(Controller { transport: Transport::Unix(service_sock), secret: secret_any.clone() });
    for (tcp, unix, secret) in &parsed {
        let secret = secret.clone().or_else(|| secret_any.clone());
        if let Some(u) = unix {
            out.push(Controller { transport: Transport::Unix(PathBuf::from(u)), secret: secret.clone() });
        }
        if let Some(addr) = tcp.as_deref().and_then(loopback_addr) {
            out.push(Controller { transport: Transport::Tcp(addr), secret });
        }
    }
    out.retain(|c| match &c.transport {
        Transport::Unix(p) => owned_socket(p),
        Transport::Tcp(a) => a.ip().is_loopback(),
    });
    out.dedup();
    out
}

fn cache() -> &'static Mutex<Option<Controller>> {
    static C: OnceLock<Mutex<Option<Controller>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

/// First controller that answers `GET /version` (cached; re-discovered on failure).
pub fn discover(cfg: &ShieldConfig) -> Option<Controller> {
    if let Some(c) = cache().lock().ok().and_then(|g| g.clone()) {
        return Some(c);
    }
    let found = candidates(cfg).into_iter().find(|c| send(c, "GET", "/version", None, PROBE_TIMEOUT).map(|(s, _)| s == 200).unwrap_or(false));
    if let (Some(ref c), Ok(mut g)) = (&found, cache().lock()) {
        *g = Some(c.clone());
    }
    found
}

/// Whitelist: GET /version, /proxies…, /connections; PUT /proxies/<group> only.
pub fn allowed(method: &str, path: &str) -> bool {
    let p = path.split('?').next().unwrap_or("");
    let safe = !path.contains(['\r', '\n', ' ']) && path.starts_with('/');
    safe && match method {
        "GET" => p == "/version" || p == "/configs" || p == "/connections" || p == "/proxies" || p.starts_with("/proxies/"),
        "PUT" => p.starts_with("/proxies/") && p.matches('/').count() == 2,
        _ => false,
    }
}

trait Duplex: Read + Write {}
impl<T: Read + Write> Duplex for T {}

fn connect(c: &Controller, timeout: Duration) -> std::io::Result<Box<dyn Duplex>> {
    match &c.transport {
        Transport::Unix(p) => {
            let s = UnixStream::connect(p)?;
            s.set_read_timeout(Some(timeout))?;
            s.set_write_timeout(Some(timeout))?;
            Ok(Box::new(s))
        }
        Transport::Tcp(a) => {
            let s = TcpStream::connect_timeout(a, timeout)?;
            s.set_read_timeout(Some(timeout))?;
            s.set_write_timeout(Some(timeout))?;
            Ok(Box::new(s))
        }
    }
}

/// Decode an HTTP/1.1 response (Content-Length, chunked, or read-to-close).
pub fn parse_response(raw: &[u8]) -> Option<(u16, Vec<u8>)> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let status = head.lines().next()?.split_whitespace().nth(1)?.parse::<u16>().ok()?;
    let body = &raw[split + 4..];
    let chunked = head.lines().any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked"));
    if !chunked {
        return Some((status, body.to_vec()));
    }
    let (mut out, mut rest) = (Vec::new(), body);
    loop {
        let line_end = rest.windows(2).position(|w| w == b"\r\n")?;
        let size = usize::from_str_radix(String::from_utf8_lossy(&rest[..line_end]).split(';').next()?.trim(), 16).ok()?;
        rest = &rest[line_end + 2..];
        if size == 0 {
            return Some((status, out));
        }
        if rest.len() < size {
            return None;
        }
        out.extend_from_slice(&rest[..size]);
        rest = rest.get(size + 2..).unwrap_or(&[]);
    }
}

fn send(c: &Controller, method: &str, path: &str, body: Option<&str>, timeout: Duration) -> Result<(u16, String), String> {
    if !allowed(method, path) {
        return Err("不允许的控制器请求".into());
    }
    let mut s = connect(c, timeout).map_err(|e| format!("无法连接代理软件控制器: {}", e))?;
    let body = body.unwrap_or("");
    let auth = c.secret.as_deref().filter(|x| !x.is_empty()).map(|x| format!("Authorization: Bearer {}\r\n", x)).unwrap_or_default();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > MAX_RESPONSE {
                    return Err("控制器响应过大".into());
                }
                if let Some((st, b)) = parse_response(&raw) {
                    if complete_enough(&raw) {
                        return Ok((st, String::from_utf8_lossy(&b).into_owned()));
                    }
                }
            }
            Err(e) if raw.is_empty() => return Err(e.to_string()),
            Err(_) => break,
        }
    }
    parse_response(&raw).map(|(st, b)| (st, String::from_utf8_lossy(&b).into_owned())).ok_or_else(|| "控制器响应不完整".into())
}

/// A chunked body ends with the zero chunk; a sized body is complete at its length.
fn complete_enough(raw: &[u8]) -> bool {
    let Some(split) = raw.windows(4).position(|w| w == b"\r\n\r\n") else { return false };
    let head = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    if head.contains("transfer-encoding: chunked") {
        return raw.ends_with(b"0\r\n\r\n");
    }
    head.lines()
        .find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()))
        .map(|len| raw.len() >= split + 4 + len)
        .unwrap_or(false)
}

/// FFI entry: one whitelisted request to the user's own mihomo controller.
pub fn request(cfg: &ShieldConfig, method: &str, path: &str, body: Option<&str>) -> MihomoResponse {
    let Some(ctl) = discover(cfg) else {
        return MihomoResponse { ok: false, status: 0, body: String::new(), error: Some("没有找到代理软件的本机控制接口".into()) };
    };
    match send(&ctl, method, path, body, IO_TIMEOUT) {
        Ok((status, body)) => MihomoResponse { ok: (200..300).contains(&status), status, body, error: None },
        Err(e) => {
            if let Ok(mut g) = cache().lock() {
                *g = None; // controller restarted / moved: rediscover next time
            }
            MihomoResponse { ok: false, status: 0, body: String::new(), error: Some(e) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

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
        assert!(allowed("GET", "/proxies/%F0%9F%87%BA%F0%9F%87%B8/delay?url=x&timeout=3000"));
        assert!(allowed("PUT", "/proxies/Proxy"));
        assert!(allowed("GET", "/configs"));
        assert!(!allowed("PUT", "/configs"));
        assert!(!allowed("DELETE", "/connections"));
        assert!(!allowed("PATCH", "/configs"));
        assert!(!allowed("GET", "/configs\r\nX: y"));
        assert!(!allowed("PUT", "/proxies/a/b"));
    }

    #[test]
    fn chunked_and_sized_responses_decode() {
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        assert_eq!(parse_response(chunked), Some((200, b"hello world".to_vec())));
        assert!(complete_enough(chunked));
        let sized = b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n";
        assert_eq!(parse_response(sized), Some((204, Vec::new())));
        assert!(complete_enough(sized));
    }

    #[test]
    fn talks_http_over_an_owned_unix_socket() {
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
}
