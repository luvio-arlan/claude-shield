use crate::config::ShieldConfig;
use crate::gate_ipc::{GateAuditEntry, GateControlRequest, GateControlResponse, ProxyGateStatus};
use crate::gate_policy::{
    extract_http_target_host_port, format_connect_authority, is_blocked_telemetry_host,
};
use chrono::Local;
use std::collections::VecDeque;
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UnixListener, UnixStream};
use tokio::sync::watch;

const MAX_HTTP_HEAD_BYTES: usize = 16 * 1024;
const MAX_AUDIT_ENTRIES: usize = 120;
const STATUS_AUDIT_RETURN_LIMIT: usize = 30;
const UPSTREAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateMode {
    Open,
    FrozenSleep,
    TrippedDrift,
    Paused,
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

    pub fn is_open(&self) -> bool {
        matches!(self, GateMode::Open)
    }
}

struct GateControlState {
    mode: GateMode,
    reason: Option<String>,
    upstream_port: u16,
    telemetry_block_enabled: bool,
}

pub struct GateRuntime {
    gate_port: u16,
    state: RwLock<GateControlState>,
    cut_tx: watch::Sender<u64>,
    shutdown_tx: watch::Sender<bool>,
    active_tunnels: AtomicUsize,
    total_allowed: AtomicU64,
    blocked_telemetry: AtomicU64,
    blocked_fail_closed: AtomicU64,
    audit_log: Mutex<VecDeque<GateAuditEntry>>,
}

impl GateRuntime {
    pub fn new(gate_port: u16, upstream_port: u16, telemetry_block_enabled: bool) -> Arc<Self> {
        let (cut_tx, _) = watch::channel(0u64);
        let (shutdown_tx, _) = watch::channel(false);
        Arc::new(Self {
            gate_port,
            state: RwLock::new(GateControlState {
                mode: GateMode::Open,
                reason: None,
                upstream_port,
                telemetry_block_enabled,
            }),
            cut_tx,
            shutdown_tx,
            active_tunnels: AtomicUsize::new(0),
            total_allowed: AtomicU64::new(0),
            blocked_telemetry: AtomicU64::new(0),
            blocked_fail_closed: AtomicU64::new(0),
            audit_log: Mutex::new(VecDeque::with_capacity(MAX_AUDIT_ENTRIES)),
        })
    }

    fn snapshot_control(&self) -> (GateMode, Option<String>, u16, bool) {
        match self.state.read() {
            Ok(g) => (g.mode, g.reason.clone(), g.upstream_port, g.telemetry_block_enabled),
            Err(_) => (GateMode::Paused, Some("lock_poisoned".to_string()), 0, true),
        }
    }

    pub fn set_mode(&self, mode: GateMode, reason: Option<String>) {
        let should_cut = !mode.is_open();
        if let Ok(mut g) = self.state.write() {
            g.mode = mode;
            g.reason = if mode.is_open() { None } else { reason };
        }
        if should_cut {
            let next = self.cut_tx.borrow().wrapping_add(1);
            let _ = self.cut_tx.send(next);
        }
    }

    pub fn reload_policy(&self, upstream_port: Option<u16>, telemetry_block: Option<bool>) {
        if let Ok(mut g) = self.state.write() {
            if let Some(p) = upstream_port {
                if p > 0 && p != self.gate_port {
                    g.upstream_port = p;
                }
            }
            if let Some(tb) = telemetry_block {
                g.telemetry_block_enabled = tb;
            }
        }
    }

    pub fn trigger_shutdown(&self) {
        self.set_mode(GateMode::Paused, Some("shutdown".to_string()));
        let _ = self.shutdown_tx.send(true);
    }

    pub fn record_audit(&self, host: &str, port: u16, protocol: &str, action: &str) {
        if let Ok(mut q) = self.audit_log.lock() {
            if q.len() >= MAX_AUDIT_ENTRIES {
                q.pop_front();
            }
            q.push_back(GateAuditEntry {
                timestamp: Local::now().format("%H:%M:%S").to_string(),
                host: host.to_string(),
                port,
                proto: protocol.to_string(),
                action: action.to_string(),
            });
        }
    }

    pub fn status(&self) -> ProxyGateStatus {
        let (mode, reason, upstream_port, telemetry_block_enabled) = self.snapshot_control();
        let recent_audit = self
            .audit_log
            .lock()
            .map(|q| {
                q.iter()
                    .rev()
                    .take(STATUS_AUDIT_RETURN_LIMIT)
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        ProxyGateStatus {
            running: true,
            mode: mode.as_str().to_string(),
            reason,
            gate_port: self.gate_port,
            upstream_port,
            active_tunnels: self.active_tunnels.load(Ordering::Relaxed),
            total_allowed: self.total_allowed.load(Ordering::Relaxed),
            blocked_telemetry: self.blocked_telemetry.load(Ordering::Relaxed),
            blocked_fail_closed: self.blocked_fail_closed.load(Ordering::Relaxed),
            telemetry_block_enabled,
            daemon_pid: Some(std::process::id()),
            recent_audit,
        }
    }

    fn subscribe_cut(&self) -> watch::Receiver<u64> {
        self.cut_tx.subscribe()
    }
}

async fn dial_upstream_connect(upstream_port: u16, host: &str, port: u16) -> Result<TcpStream, String> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, upstream_port));
    let mut upstream = tokio::time::timeout(UPSTREAM_CONNECT_TIMEOUT, TcpStream::connect(addr))
        .await
        .map_err(|_| "上游代理连接超时".to_string())?
        .map_err(|e| format!("无法连接上游本地代理 127.0.0.1:{}: {}", upstream_port, e))?;
    let _ = upstream.set_nodelay(true);

    let auth = format_connect_authority(host, port);
    let req = format!(
        "CONNECT {} HTTP/1.1\r\nHost: {}\r\nProxy-Connection: Keep-Alive\r\n\r\n",
        auth, auth
    );
    upstream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| format!("向上游发送 CONNECT 失败: {}", e))?;

    let mut resp_buf = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    loop {
        if resp_buf.len() >= 4096 {
            return Err("上游代理响应头超长".to_string());
        }
        let n = tokio::time::timeout(UPSTREAM_CONNECT_TIMEOUT, upstream.read(&mut byte))
            .await
            .map_err(|_| "读取上游 CONNECT 响应超时".to_string())?
            .map_err(|e| format!("读取上游 CONNECT 响应失败: {}", e))?;
        if n == 0 {
            return Err("上游代理提前关闭连接".to_string());
        }
        resp_buf.push(byte[0]);
        if resp_buf.ends_with(b"\r\n\r\n") {
            break;
        }
    }

    let first_line = String::from_utf8_lossy(&resp_buf)
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    let status_ok = first_line
        .split_whitespace()
        .nth(1)
        .map(|code| code == "200")
        .unwrap_or(false);
    if !status_ok {
        return Err(format!("上游代理拒绝隧道: {}", first_line));
    }
    Ok(upstream)
}

async fn relay_with_zero_ms_cut(
    rt: Arc<GateRuntime>,
    mut client: TcpStream,
    mut upstream: TcpStream,
) {
    let mut cut_rx = rt.subscribe_cut();
    // Re-check mode after subscribing so a freeze racing with setup still aborts immediately
    let (mode, _, _, _) = rt.snapshot_control();
    if !mode.is_open() {
        let _ = client.shutdown().await;
        let _ = upstream.shutdown().await;
        return;
    }

    rt.active_tunnels.fetch_add(1, Ordering::Relaxed);
    tokio::select! {
        _ = tokio::io::copy_bidirectional(&mut client, &mut upstream) => {}
        _ = cut_rx.changed() => {
            let _ = client.shutdown().await;
            let _ = upstream.shutdown().await;
        }
    }
    rt.active_tunnels.fetch_sub(1, Ordering::Relaxed);
}

async fn handle_http_proxy(mut client: TcpStream, rt: Arc<GateRuntime>) {
    let mut head = Vec::with_capacity(512);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        if head.len() >= MAX_HTTP_HEAD_BYTES {
            let _ = client
                .write_all(b"HTTP/1.1 431 Request Header Fields Too Large\r\nConnection: close\r\n\r\n")
                .await;
            return;
        }
        let n = match tokio::time::timeout(Duration::from_secs(10), client.read(&mut chunk)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => return,
        };
        head.extend_from_slice(&chunk[..n]);
        if let Some(pos) = head.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };

    let head_str = String::from_utf8_lossy(&head[..header_end]).to_string();
    let first_line = head_str.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method.is_empty() || target.is_empty() {
        let _ = client
            .write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }

    let (host, port) = extract_http_target_host_port(method, target, &head_str);
    let protocol = if method.eq_ignore_ascii_case("CONNECT") {
        "CONNECT"
    } else {
        "HTTP"
    };
    let (mode, reason, upstream_port, telemetry_block) = rt.snapshot_control();

    if !mode.is_open() {
        rt.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, protocol, mode.as_str());
        let why = reason.unwrap_or_else(|| mode.as_str().to_string());
        let resp = format!(
            "HTTP/1.1 503 Service Unavailable\r\nX-Claude-Shield: {}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            why
        );
        let _ = client.write_all(resp.as_bytes()).await;
        return;
    }

    if telemetry_block && is_blocked_telemetry_host(&host) {
        rt.blocked_telemetry.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, protocol, "blocked_telemetry");
        let _ = client
            .write_all(
                b"HTTP/1.1 403 Forbidden\r\nX-Claude-Shield: telemetry-blocked\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            )
            .await;
        return;
    }

    if method.eq_ignore_ascii_case("CONNECT") {
        match dial_upstream_connect(upstream_port, &host, port).await {
            Ok(mut upstream) => {
                if client
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await
                    .is_err()
                {
                    return;
                }
                if head.len() > header_end && upstream.write_all(&head[header_end..]).await.is_err() {
                    return;
                }
                rt.total_allowed.fetch_add(1, Ordering::Relaxed);
                rt.record_audit(&host, port, "CONNECT", "allowed");
                relay_with_zero_ms_cut(rt, client, upstream).await;
            }
            Err(_) => {
                rt.record_audit(&host, port, "CONNECT", "upstream_error");
                let _ = client
                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nX-Claude-Shield: upstream-unreachable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
                    .await;
            }
        }
    } else {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, upstream_port));
        let upstream = match tokio::time::timeout(UPSTREAM_CONNECT_TIMEOUT, TcpStream::connect(addr)).await {
            Ok(Ok(s)) => s,
            _ => {
                rt.record_audit(&host, port, "HTTP", "upstream_error");
                let _ = client
                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nX-Claude-Shield: upstream-unreachable\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
                    .await;
                return;
            }
        };
        let _ = upstream.set_nodelay(true);
        let mut upstream = upstream;
        if upstream.write_all(&head).await.is_err() {
            rt.record_audit(&host, port, "HTTP", "upstream_error");
            return;
        }
        rt.total_allowed.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, "HTTP", "allowed");
        relay_with_zero_ms_cut(rt, client, upstream).await;
    }
}

async fn send_socks5_reply(client: &mut TcpStream, rep: u8) {
    let reply = [0x05, rep, 0x00, 0x01, 0, 0, 0, 0, 0, 0];
    let _ = client.write_all(&reply).await;
}

async fn handle_socks5(mut client: TcpStream, rt: Arc<GateRuntime>) {
    let mut greeting = [0u8; 2];
    if client.read_exact(&mut greeting).await.is_err() || greeting[0] != 0x05 {
        return;
    }
    let nmethods = greeting[1] as usize;
    let mut methods = vec![0u8; nmethods];
    if client.read_exact(&mut methods).await.is_err() {
        return;
    }
    if !methods.contains(&0x00) {
        let _ = client.write_all(&[0x05, 0xFF]).await;
        return;
    }
    if client.write_all(&[0x05, 0x00]).await.is_err() {
        return;
    }

    let mut req_hdr = [0u8; 4];
    if client.read_exact(&mut req_hdr).await.is_err() || req_hdr[0] != 0x05 {
        return;
    }
    if req_hdr[1] != 0x01 {
        send_socks5_reply(&mut client, 0x07).await;
        return;
    }

    let host = match req_hdr[3] {
        0x01 => {
            let mut ip = [0u8; 4];
            if client.read_exact(&mut ip).await.is_err() {
                return;
            }
            Ipv4Addr::from(ip).to_string()
        }
        0x03 => {
            let mut len = [0u8; 1];
            if client.read_exact(&mut len).await.is_err() {
                return;
            }
            let mut domain = vec![0u8; len[0] as usize];
            if client.read_exact(&mut domain).await.is_err() {
                return;
            }
            String::from_utf8_lossy(&domain).to_string()
        }
        0x04 => {
            let mut ip = [0u8; 16];
            if client.read_exact(&mut ip).await.is_err() {
                return;
            }
            Ipv6Addr::from(ip).to_string()
        }
        _ => {
            send_socks5_reply(&mut client, 0x08).await;
            return;
        }
    };

    let mut port_buf = [0u8; 2];
    if client.read_exact(&mut port_buf).await.is_err() {
        return;
    }
    let port = u16::from_be_bytes(port_buf);

    let (mode, _, upstream_port, telemetry_block) = rt.snapshot_control();
    if !mode.is_open() {
        rt.blocked_fail_closed.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, "SOCKS5", mode.as_str());
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }
    if telemetry_block && is_blocked_telemetry_host(&host) {
        rt.blocked_telemetry.fetch_add(1, Ordering::Relaxed);
        rt.record_audit(&host, port, "SOCKS5", "blocked_telemetry");
        send_socks5_reply(&mut client, 0x02).await;
        return;
    }

    match dial_upstream_connect(upstream_port, &host, port).await {
        Ok(upstream) => {
            send_socks5_reply(&mut client, 0x00).await;
            rt.total_allowed.fetch_add(1, Ordering::Relaxed);
            rt.record_audit(&host, port, "SOCKS5", "allowed");
            relay_with_zero_ms_cut(rt, client, upstream).await;
        }
        Err(_) => {
            rt.record_audit(&host, port, "SOCKS5", "upstream_error");
            send_socks5_reply(&mut client, 0x04).await;
        }
    }
}

async fn dispatch_client(client: TcpStream, rt: Arc<GateRuntime>) {
    let _ = client.set_nodelay(true);
    let mut first = [0u8; 1];
    match tokio::time::timeout(Duration::from_secs(5), client.peek(&mut first)).await {
        Ok(Ok(1)) if first[0] == 0x05 => handle_socks5(client, rt).await,
        Ok(Ok(1)) => handle_http_proxy(client, rt).await,
        _ => {}
    }
}

async fn handle_ipc_client(stream: UnixStream, rt: Arc<GateRuntime>) {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    if reader.read_line(&mut line).await.is_err() || line.trim().is_empty() {
        return;
    }

    let resp = match serde_json::from_str::<GateControlRequest>(line.trim()) {
        Ok(req) => {
            let mut ok = true;
            let mut err = None;
            match req.cmd.as_str() {
                "status" => {}
                "freeze" | "freeze_sleep" => {
                    rt.set_mode(
                        GateMode::FrozenSleep,
                        Some(req.reason.unwrap_or_else(|| "system_sleep".to_string())),
                    );
                }
                "trip" | "trip_drift" => {
                    rt.set_mode(
                        GateMode::TrippedDrift,
                        Some(req.reason.unwrap_or_else(|| "ip_drift".to_string())),
                    );
                }
                "pause" => {
                    rt.set_mode(
                        GateMode::Paused,
                        Some(req.reason.unwrap_or_else(|| "manual_pause".to_string())),
                    );
                }
                "open" | "resume" => {
                    rt.reload_policy(req.upstream_port, req.telemetry_block_enabled);
                    rt.set_mode(GateMode::Open, None);
                }
                "reload" => {
                    let fresh = ShieldConfig::load();
                    rt.reload_policy(
                        Some(req.upstream_port.unwrap_or(fresh.proxy_port)),
                        Some(req.telemetry_block_enabled.unwrap_or(fresh.gate_block_telemetry)),
                    );
                }
                "telemetry_on" => rt.reload_policy(None, Some(true)),
                "telemetry_off" => rt.reload_policy(None, Some(false)),
                "shutdown" => rt.trigger_shutdown(),
                other => {
                    ok = false;
                    err = Some(format!("未知闸门控制指令: {}", other));
                }
            }
            GateControlResponse {
                ok,
                error: err,
                status: rt.status(),
            }
        }
        Err(e) => GateControlResponse {
            ok: false,
            error: Some(format!("无效 IPC JSON: {}", e)),
            status: rt.status(),
        },
    };

    if let Ok(json) = serde_json::to_string(&resp) {
        let _ = write_half.write_all(format!("{}\n", json).as_bytes()).await;
        let _ = write_half.flush().await;
    }
}

pub async fn run_gate_daemon_with_listeners(
    tcp_listener: TcpListener,
    ipc_listener: UnixListener,
    socket_path: &Path,
    rt: Arc<GateRuntime>,
) {
    let mut shutdown_rx = rt.shutdown_tx.subscribe();
    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            accept_tcp = tcp_listener.accept() => {
                if let Ok((stream, _)) = accept_tcp {
                    let rt_clone = Arc::clone(&rt);
                    tokio::spawn(async move {
                        dispatch_client(stream, rt_clone).await;
                    });
                }
            }
            accept_ipc = ipc_listener.accept() => {
                if let Ok((stream, _)) = accept_ipc {
                    let rt_clone = Arc::clone(&rt);
                    tokio::spawn(async move {
                        handle_ipc_client(stream, rt_clone).await;
                    });
                }
            }
        }
    }
    let _ = fs::remove_file(socket_path);
}

pub async fn run_gate_daemon(cfg: &ShieldConfig) -> Result<(), String> {
    let _ = fs::create_dir_all(&cfg.config_dir);
    let bind_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, cfg.gate_port));
    let tcp_listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|e| format!("无法绑定 0ms 安全闸门端口 127.0.0.1:{}: {}", cfg.gate_port, e))?;

    let sock_path = cfg.gate_socket_path();
    if sock_path.exists() {
        let _ = fs::remove_file(&sock_path);
    }
    let ipc_listener = UnixListener::bind(&sock_path)
        .map_err(|e| format!("无法创建闸门 IPC 套接字 {}: {}", sock_path.display(), e))?;
    let _ = fs::set_permissions(&sock_path, fs::Permissions::from_mode(0o600));

    let rt = GateRuntime::new(cfg.gate_port, cfg.proxy_port, cfg.gate_block_telemetry);
    run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &sock_path, rt).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_sock(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "cs-gate-{}-{}-{}.sock",
            tag,
            std::process::id(),
            nanos
        ))
    }

    async fn spawn_mock_upstream_proxy() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind upstream");
        let port = listener.local_addr().expect("upstream addr").port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let n = s.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    if req.starts_with("CONNECT ") {
                        let _ = s.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await;
                        let mut echo = [0u8; 256];
                        while let Ok(k) = s.read(&mut echo).await {
                            if k == 0 {
                                break;
                            }
                            if s.write_all(&echo[..k]).await.is_err() {
                                break;
                            }
                        }
                    }
                });
            }
        });
        port
    }

    #[tokio::test]
    async fn http_connect_tunnel_forwards_blocks_telemetry_and_cuts_in_zero_ms() {
        let upstream_port = spawn_mock_upstream_proxy().await;
        let tcp = TcpListener::bind("127.0.0.1:0").await.expect("bind gate");
        let gate_port = tcp.local_addr().expect("gate addr").port();
        let sock = unique_sock("http");
        let ipc = UnixListener::bind(&sock).expect("bind ipc");
        let rt = GateRuntime::new(gate_port, upstream_port, true);

        let rt_bg = Arc::clone(&rt);
        let sock_bg = sock.clone();
        let server = tokio::spawn(async move {
            run_gate_daemon_with_listeners(tcp, ipc, &sock_bg, rt_bg).await;
        });

        // 1) Normal CONNECT to api.anthropic.com succeeds and echoes through upstream
        let mut c1 = TcpStream::connect(("127.0.0.1", gate_port)).await.expect("connect c1");
        c1.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n")
            .await
            .expect("send connect");
        let mut resp = [0u8; 64];
        let n = c1.read(&mut resp).await.expect("read 200");
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));

        c1.write_all(b"ping-claude").await.expect("write ping");
        let n2 = c1.read(&mut resp).await.expect("read echo");
        assert_eq!(&resp[..n2], b"ping-claude");

        // 2) Telemetry domain is blocked with 403
        let mut c_tel = TcpStream::connect(("127.0.0.1", gate_port)).await.expect("connect tel");
        c_tel
            .write_all(b"CONNECT statsig.anthropic.com:443 HTTP/1.1\r\nHost: statsig.anthropic.com:443\r\n\r\n")
            .await
            .expect("send tel");
        let nt = c_tel.read(&mut resp).await.expect("read 403");
        assert!(String::from_utf8_lossy(&resp[..nt]).contains("403 Forbidden"));

        // 3) Freeze cuts active tunnel c1 immediately and rejects new connections with 503
        rt.set_mode(GateMode::FrozenSleep, Some("system_sleep".to_string()));
        tokio::time::sleep(Duration::from_millis(30)).await;
        let cut_read = tokio::time::timeout(Duration::from_millis(200), c1.read(&mut resp)).await;
        assert!(matches!(cut_read, Ok(Ok(0)) | Ok(Err(_))));

        let mut c_frozen = TcpStream::connect(("127.0.0.1", gate_port)).await.expect("connect frozen");
        c_frozen
            .write_all(b"CONNECT claude.ai:443 HTTP/1.1\r\nHost: claude.ai:443\r\n\r\n")
            .await
            .expect("send frozen");
        let nf = c_frozen.read(&mut resp).await.expect("read 503");
        assert!(String::from_utf8_lossy(&resp[..nf]).contains("503 Service Unavailable"));

        let st = rt.status();
        assert_eq!(st.total_allowed, 1);
        assert_eq!(st.blocked_telemetry, 1);
        assert_eq!(st.blocked_fail_closed, 1);
        assert_eq!(st.mode, "frozen_sleep");

        // 4) Open restores traffic
        rt.set_mode(GateMode::Open, None);
        let mut c_ok = TcpStream::connect(("127.0.0.1", gate_port)).await.expect("connect open");
        c_ok.write_all(b"CONNECT claude.ai:443 HTTP/1.1\r\nHost: claude.ai:443\r\n\r\n")
            .await
            .expect("send open");
        let no = c_ok.read(&mut resp).await.expect("read 200 again");
        assert!(String::from_utf8_lossy(&resp[..no]).contains("200 Connection Established"));

        rt.trigger_shutdown();
        let _ = server.await;
        let _ = fs::remove_file(&sock);
    }

    #[tokio::test]
    async fn socks5_tunnel_forwards_via_upstream_and_blocks_telemetry() {
        let upstream_port = spawn_mock_upstream_proxy().await;
        let tcp = TcpListener::bind("127.0.0.1:0").await.expect("bind gate");
        let gate_port = tcp.local_addr().expect("gate addr").port();
        let sock = unique_sock("socks5");
        let ipc = UnixListener::bind(&sock).expect("bind ipc");
        let rt = GateRuntime::new(gate_port, upstream_port, true);

        let rt_bg = Arc::clone(&rt);
        let sock_bg = sock.clone();
        let server = tokio::spawn(async move {
            run_gate_daemon_with_listeners(tcp, ipc, &sock_bg, rt_bg).await;
        });

        // Allowed SOCKS5 domain connect
        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.expect("connect s5");
        c.write_all(&[0x05, 0x01, 0x00]).await.expect("greeting");
        let mut m = [0u8; 2];
        c.read_exact(&mut m).await.expect("method");
        assert_eq!(m, [0x05, 0x00]);

        let domain = b"claude.ai";
        let mut req = vec![0x05, 0x01, 0x00, 0x03, domain.len() as u8];
        req.extend_from_slice(domain);
        req.extend_from_slice(&443u16.to_be_bytes());
        c.write_all(&req).await.expect("s5 req");
        let mut rep = [0u8; 10];
        c.read_exact(&mut rep).await.expect("s5 rep");
        assert_eq!(rep[1], 0x00);

        c.write_all(b"hello-s5").await.expect("write s5");
        let mut echo = [0u8; 16];
        let k = c.read(&mut echo).await.expect("read s5");
        assert_eq!(&echo[..k], b"hello-s5");

        // Blocked telemetry SOCKS5 connect
        let mut c2 = TcpStream::connect(("127.0.0.1", gate_port)).await.expect("connect s5 tel");
        c2.write_all(&[0x05, 0x01, 0x00]).await.expect("greeting2");
        c2.read_exact(&mut m).await.expect("method2");
        let bad = b"sentry.io";
        let mut req2 = vec![0x05, 0x01, 0x00, 0x03, bad.len() as u8];
        req2.extend_from_slice(bad);
        req2.extend_from_slice(&443u16.to_be_bytes());
        c2.write_all(&req2).await.expect("s5 req2");
        c2.read_exact(&mut rep).await.expect("s5 rep2");
        assert_eq!(rep[1], 0x02);

        rt.trigger_shutdown();
        let _ = server.await;
        let _ = fs::remove_file(&sock);
    }
}
