//! End-to-end hermetic integration tests for event-driven leak hardening, mandatory pre-restore
//! exit-IP verification, lease revocation, and forensic audit log completeness (`gate-audit.jsonl`).

mod common;

use common::TempPath;
use claude_shield_core::config::ShieldConfig;
use claude_shield_core::exit_lease::{check_verified_exit_lease, record_verified_exit_lease};
use claude_shield_core::gate_audit::load_records;
use claude_shield_core::gate_ipc::{send_gate_control, GateControlRequest, GateControlResponse};
use claude_shield_core::gate_supervisor::{spawn_gate_supervisor, GateVerifierConfig};
use claude_shield_core::mihomo_ctl::{Controller, Transport};
use claude_shield_core::proxy_gate::{run_gate_daemon_with_listeners, GateRuntime};
use std::collections::BTreeMap;
use std::fs;
use std::net::{Ipv4Addr, SocketAddr};
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
#[cfg(unix)]
use tokio::net::UnixListener as ControlListener;
#[cfg(windows)]
use claude_shield_core::platform::windows::ipc_win::ControlListener;

const EXPECTED_IP: &str = "192.220.27.106";
const DIRECT_ISP_IP: &str = "114.114.114.99";

fn temp_cfg(tag: &str, proxy_port: u16, gate_port: u16) -> (ShieldConfig, TempPath) {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    #[cfg(unix)]
    let base = PathBuf::from("/tmp");
    #[cfg(not(unix))]
    let base = std::env::temp_dir();
    let home = TempPath(base.join(format!(
        "cs-h-{}-{}-{}",
        tag,
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    )));
    let _ = fs::remove_dir_all(&home);
    let cfg_dir = home.join(".config/claude-guard");
    fs::create_dir_all(&cfg_dir).unwrap();
    fs::write(cfg_dir.join("expected_ip"), format!("{}\n", EXPECTED_IP)).unwrap();
    fs::write(cfg_dir.join("proxy_port"), format!("{}\n", proxy_port)).unwrap();
    fs::write(cfg_dir.join("gate_port"), format!("{}\n", gate_port)).unwrap();
    (ShieldConfig::from_home(home.to_path_buf()), home)
}

async fn spawn_trace_server(ip: Arc<Mutex<String>>) -> (u16, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let ip_c = Arc::clone(&ip);
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await;
                let cur = ip_c.lock().unwrap().clone();
                let body = format!("ip={}\nloc=US\ncolo=LAX\n", cur);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    (port, handle)
}

/// Mock upstream HTTP proxy that serves `/cdn-cgi/trace` requests with `proxy_ip` (proving the
/// verifier actually routed through `proxy_port`) and echoes `CONNECT` tunnels.
async fn spawn_mock_proxy(
    bind_port: u16,
    proxy_ip: Arc<Mutex<String>>,
) -> (u16, tokio::sync::oneshot::Sender<()>, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", bind_port)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (stop_tx, mut stop_rx) = tokio::sync::oneshot::channel::<()>();
    let handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                acc = listener.accept() => {
                    let Ok((mut s, _)) = acc else { break; };
                    let ip_c = Arc::clone(&proxy_ip);
                    tokio::spawn(async move {
                        let mut buf = [0u8; 2048];
                        let Ok(n) = s.read(&mut buf).await else { return; };
                        if n == 0 { return; }
                        let head = String::from_utf8_lossy(&buf[..n]);
                        if head.starts_with("CONNECT ") {
                            let _ = s.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await;
                            let mut echo = [0u8; 256];
                            while let Ok(m) = s.read(&mut echo).await {
                                if m == 0 || s.write_all(&echo[..m]).await.is_err() { break; }
                            }
                        } else if head.contains("/cdn-cgi/trace") {
                            let cur = ip_c.lock().unwrap().clone();
                            let body = format!("ip={}\nloc=US\ncolo=LAX\n", cur);
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                body.len(),
                                body
                            );
                            let _ = s.write_all(resp.as_bytes()).await;
                        }
                    });
                }
            }
        }
    });
    (port, stop_tx, handle)
}

struct MockMihomoState {
    mode: String,
    proxy_now: String,
    global_now: String,
}

async fn spawn_mock_mihomo(state: Arc<Mutex<MockMihomoState>>) -> (Controller, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let st = Arc::clone(&state);
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let Ok(n) = s.read(&mut buf).await else { return; };
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
                let body = {
                    let g = st.lock().unwrap();
                    match path {
                        "/version" => r#"{"version":"1.19.0"}"#.to_string(),
                        "/configs" => format!(r#"{{"mode":"{}","mixed-port":7897}}"#, g.mode),
                        "/proxies" => format!(
                            r#"{{"proxies":{{"GLOBAL":{{"now":"{}"}},"PROXY":{{"now":"{}"}},"🎯 全球直连":{{"now":"DIRECT"}}}}}}"#,
                            g.global_now, g.proxy_now
                        ),
                        "/connections" => r#"{"connections":[]}"#.to_string(),
                        _ => "{}".to_string(),
                    }
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    (Controller { transport: Transport::Tcp(addr), secret: None }, handle)
}

async fn wait_for_lease_revoked(cfg: &ShieldConfig, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if check_verified_exit_lease(cfg).is_none() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    check_verified_exit_lease(cfg).is_none()
}

async fn wait_for_mode(rt: &GateRuntime, expected_mode: &str, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if rt.status_brief().mode == expected_mode {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    rt.status_brief().mode == expected_mode
}

async fn send_ipc_async(cfg: ShieldConfig, cmd: &'static str, reason: Option<&'static str>) -> Result<claude_shield_core::gate_ipc::ProxyGateStatus, String> {
    tokio::task::spawn_blocking(move || send_gate_control(&cfg, cmd, reason))
        .await
        .unwrap()
}

#[tokio::test]
async fn mihomo_direct_mode_and_selected_direct_trip_immediately_and_write_complete_audit() {
    let direct_ip = Arc::new(Mutex::new(DIRECT_ISP_IP.to_string()));
    let proxy_ip = Arc::new(Mutex::new(EXPECTED_IP.to_string()));
    let (trace_port, trace_task) = spawn_trace_server(Arc::clone(&direct_ip)).await;
    let (proxy_port, proxy_stop, proxy_task) = spawn_mock_proxy(0, Arc::clone(&proxy_ip)).await;
    let mihomo_state = Arc::new(Mutex::new(MockMihomoState {
        mode: "rule".into(),
        proxy_now: "US-LA-01".into(),
        global_now: "PROXY".into(),
    }));
    let (mihomo_ctl, mihomo_task) = spawn_mock_mihomo(Arc::clone(&mihomo_state)).await;

    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("dir", proxy_port, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();

    let rt = GateRuntime::new_for_config(&cfg);
    assert_eq!(rt.status_brief().mode, "frozen_sleep");

    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some(format!("http://127.0.0.1:{}/cdn-cgi/trace", trace_port)),
        mihomo_override: Some(mihomo_ctl),
        utun_override: Some(Arc::new(BTreeMap::new)),
    });
    rt.set_verifier(Arc::clone(&verifier));

    let sup = spawn_gate_supervisor(Arc::clone(&rt), Arc::clone(&verifier), Duration::from_millis(50));
    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock_path.clone();
    let srv = tokio::spawn(async move {
        run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_sock, rt_srv).await;
    });

    // 1. Mandatory pre-restore exit-IP check via proxy_port succeeds -> gate_restore audited.
    let opened = send_ipc_async(cfg.clone(), "open_auto", Some("test_verified")).await.unwrap();
    assert_eq!(opened.mode, "open");
    assert!(check_verified_exit_lease(&cfg).is_some(), "verified restore refreshes exit lease");

    // 2. Establish an active Claude tunnel while open.
    let mut tunnel = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    tunnel.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n").await.unwrap();
    let mut resp = [0u8; 256];
    let n = tunnel.read(&mut resp).await.unwrap();
    assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));

    // 3. Flip Mihomo to `direct` mode and expose local ISP IP on proxy.
    let t0 = Instant::now();
    *proxy_ip.lock().unwrap() = DIRECT_ISP_IP.to_string();
    mihomo_state.lock().unwrap().mode = "direct".into();

    assert!(wait_for_mode(&rt, "tripped_drift", Duration::from_secs(1)).await, "must trip within 1s on direct mode");
    assert!(wait_for_lease_revoked(&cfg, Duration::from_millis(500)).await, "lease must be revoked immediately on trip");
    assert!(t0.elapsed() < Duration::from_secs(1), "direct-mode trip must be sub-second");
    // The supervisor samples Mihomo, then probes the live exit. A probe in flight across the flip
    // sees the ISP IP first and trips `ip_drift`; both are the same fail-closed cut.
    let trip_reason = rt.status_brief().reason;
    assert!(
        matches!(trip_reason.as_deref(), Some("direct_mode" | "ip_drift")),
        "unexpected trip reason: {trip_reason:?}"
    );

    // Live tunnel must receive 0ms RST/EOF.
    let cut = tokio::time::timeout(Duration::from_millis(300), tunnel.read(&mut resp)).await;
    assert!(matches!(cut, Ok(Ok(0)) | Ok(Err(_))), "active tunnel must be severed on direct_mode");

    // 4. Attempting to reopen while in direct mode must be refused.
    assert!(send_ipc_async(cfg.clone(), "open", None).await.is_err());
    assert!(send_ipc_async(cfg.clone(), "open_auto", None).await.is_err());
    assert_eq!(rt.status_brief().mode, "tripped_drift");

    // 5. New Claude request while tripped must be blocked with 503 and audited with target + source PID.
    let mut blocked = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    blocked.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n").await.unwrap();
    let m = blocked.read(&mut resp).await.unwrap();
    assert!(String::from_utf8_lossy(&resp[..m]).contains("503 Service Unavailable"));

    // Wait briefly for post-trip observation to enqueue, then flush audit ring to gate-audit.jsonl.
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(rt.audit_ring().flush(&cfg));
    let records = load_records(&cfg, 0);

    let restore = records.iter().find(|r| r.kind == "gate_restore").expect("gate_restore record");
    assert_eq!(restore.exit_ip.as_deref(), Some(EXPECTED_IP));
    assert_eq!(restore.expected_ip.as_deref(), Some(EXPECTED_IP));
    let restore_backend = restore.backend.as_ref().expect("restore backend info");
    assert_eq!(restore_backend.upstream_port, proxy_port);
    assert_eq!(restore_backend.mihomo_mode.as_deref(), Some("rule"));
    #[cfg(target_os = "macos")]
    assert_eq!(restore_backend.pid, Some(std::process::id()));

    let trip = records
        .iter()
        .find(|r| r.kind == "gate_trip" && r.reason == trip_reason)
        .expect("direct-mode gate_trip record");
    assert_eq!(trip.observed_exit_ip.as_deref(), Some(DIRECT_ISP_IP));
    assert_eq!(trip.expected_ip.as_deref(), Some(EXPECTED_IP));

    let leak = records.iter().find(|r| r.kind == "leak_blocked").expect("leak_blocked record");
    assert_eq!(leak.target.as_deref(), Some("api.anthropic.com:443"));
    assert_eq!(leak.protocol.as_deref(), Some("CONNECT"));
    let src = leak.source_process.as_ref().expect("source process info");
    #[cfg(target_os = "macos")]
    {
        assert_eq!(src.pid, std::process::id());
        assert!(!src.process.is_empty());
    }
    assert!(src.peer_addr.is_some());

    // 6. Switch back to rule + valid exit IP -> restore succeeds -> then select `DIRECT` node in rule mode.
    *proxy_ip.lock().unwrap() = EXPECTED_IP.to_string();
    mihomo_state.lock().unwrap().mode = "rule".into();
    let reopened = send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap();
    assert_eq!(reopened.mode, "open");

    mihomo_state.lock().unwrap().proxy_now = "DIRECT".into();
    assert!(wait_for_mode(&rt, "tripped_drift", Duration::from_secs(1)).await, "selected DIRECT node must trip within 1s");
    assert_eq!(rt.status_brief().reason.as_deref(), Some("direct_mode"));

    rt.trigger_shutdown();
    let _ = proxy_stop.send(());
    let _ = tokio::join!(sup, srv, proxy_task);
    trace_task.abort();
    mihomo_task.abort();
}

#[tokio::test]
async fn backend_restart_and_port_rebind_trips_and_blocks_until_reverified() {
    let direct_ip = Arc::new(Mutex::new(DIRECT_ISP_IP.to_string()));
    let proxy_ip = Arc::new(Mutex::new(EXPECTED_IP.to_string()));
    let (trace_port, trace_task) = spawn_trace_server(Arc::clone(&direct_ip)).await;
    let (proxy_port, proxy_stop, proxy_task) = spawn_mock_proxy(0, Arc::clone(&proxy_ip)).await;

    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("rst", proxy_port, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();

    let rt = GateRuntime::new_for_config(&cfg);
    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some(format!("http://127.0.0.1:{}/cdn-cgi/trace", trace_port)),
        mihomo_override: None,
        utun_override: Some(Arc::new(BTreeMap::new)),
    });
    rt.set_verifier(Arc::clone(&verifier));

    let sup = spawn_gate_supervisor(Arc::clone(&rt), Arc::clone(&verifier), Duration::from_millis(50));
    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock_path.clone();
    let srv = tokio::spawn(async move {
        run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_sock, rt_srv).await;
    });

    assert_eq!(send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap().mode, "open");
    record_verified_exit_lease(&cfg, Some("US"), Some("LAX"));
    assert!(check_verified_exit_lease(&cfg).is_some());

    // Stop the mock upstream proxy (simulates Clash Verge / ClearPath shutting down / restarting).
    let _ = proxy_stop.send(());
    let _ = proxy_task.await;

    assert!(wait_for_mode(&rt, "tripped_drift", Duration::from_secs(1)).await, "backend stop must trip within 1s");
    assert_eq!(rt.status_brief().reason.as_deref(), Some("backend_restart"));
    assert!(wait_for_lease_revoked(&cfg, Duration::from_millis(500)).await, "lease must be invalidated on backend_restart");

    // Rebind a fresh mock proxy on the exact same port (now returning a drifted IP!):
    // traffic MUST remain blocked until live exit verification passes.
    *proxy_ip.lock().unwrap() = DIRECT_ISP_IP.to_string();
    let (_same_port, proxy_stop2, proxy_task2) = spawn_mock_proxy(proxy_port, Arc::clone(&proxy_ip)).await;

    let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    c.write_all(b"CONNECT claude.ai:443 HTTP/1.1\r\nHost: claude.ai:443\r\n\r\n").await.unwrap();
    let mut resp = [0u8; 256];
    let n = c.read(&mut resp).await.unwrap();
    assert!(String::from_utf8_lossy(&resp[..n]).contains("503 Service Unavailable"));

    // Reopen MUST be refused while proxy returns wrong IP, and succeed once proxy returns expected_ip.
    assert!(send_ipc_async(cfg.clone(), "open_auto", None).await.is_err());
    assert_eq!(rt.status_brief().mode, "tripped_drift");

    *proxy_ip.lock().unwrap() = EXPECTED_IP.to_string();
    assert_eq!(send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap().mode, "open");

    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(rt.audit_ring().flush(&cfg));
    let records = load_records(&cfg, 0);
    assert!(records.iter().any(|r| r.kind == "gate_trip" && r.reason.as_deref() == Some("backend_restart")));
    assert!(records.iter().any(|r| r.kind == "gate_trip" && r.reason.as_deref() == Some("drift") && r.observed_exit_ip.as_deref() == Some(DIRECT_ISP_IP)));
    assert!(records.iter().any(|r| r.kind == "leak_blocked" && r.target.as_deref() == Some("claude.ai:443")));

    rt.trigger_shutdown();
    let _ = proxy_stop2.send(());
    let _ = tokio::join!(sup, srv, proxy_task2);
    trace_task.abort();
}

#[tokio::test]
async fn utun_interface_state_change_trips_immediately_and_revokes_lease() {
    let direct_ip = Arc::new(Mutex::new(DIRECT_ISP_IP.to_string()));
    let proxy_ip = Arc::new(Mutex::new(EXPECTED_IP.to_string()));
    let (trace_port, trace_task) = spawn_trace_server(Arc::clone(&direct_ip)).await;
    let (proxy_port, proxy_stop, proxy_task) = spawn_mock_proxy(0, Arc::clone(&proxy_ip)).await;

    let utun_state: Arc<Mutex<BTreeMap<String, Vec<Ipv4Addr>>>> = Arc::new(Mutex::new(BTreeMap::from([(
        "utun1024".to_string(),
        vec![Ipv4Addr::new(198, 18, 0, 1)],
    )])));
    let utun_seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let utun_reader = Arc::clone(&utun_state);
    let utun_seen_cb = Arc::clone(&utun_seen);

    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("tun", proxy_port, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();

    let rt = GateRuntime::new_for_config(&cfg);
    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some(format!("http://127.0.0.1:{}/cdn-cgi/trace", trace_port)),
        mihomo_override: None,
        utun_override: Some(Arc::new(move || {
            utun_seen_cb.store(true, std::sync::atomic::Ordering::Release);
            utun_reader.lock().unwrap().clone()
        })),
    });
    rt.set_verifier(Arc::clone(&verifier));

    let sup = spawn_gate_supervisor(Arc::clone(&rt), Arc::clone(&verifier), Duration::from_millis(40));
    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock_path.clone();
    let srv = tokio::spawn(async move {
        run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_sock, rt_srv).await;
    });

    assert_eq!(send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap().mode, "open");
    assert!(check_verified_exit_lease(&cfg).is_some());
    // Wait until the supervisor captures the initial open baseline before mutating utun.
    let wait_deadline = Instant::now() + Duration::from_secs(1);
    while !utun_seen.load(std::sync::atomic::Ordering::Acquire) && Instant::now() < wait_deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // Simulate utun1024 going down (Clash TUN turned off or interface recreated).
    utun_state.lock().unwrap().clear();

    assert!(wait_for_mode(&rt, "tripped_drift", Duration::from_secs(1)).await, "utun change must trip within 1s");
    assert_eq!(rt.status_brief().reason.as_deref(), Some("utun_changed"));
    assert!(wait_for_lease_revoked(&cfg, Duration::from_millis(500)).await, "lease must be revoked on utun_changed");

    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(rt.audit_ring().flush(&cfg));
    assert_eq!(rt.status_brief().observed_exit_ip, None, "neutral system IP is not the service exit");
    assert!(load_records(&cfg, 0).iter().any(|r| r.kind == "gate_trip" && r.reason.as_deref() == Some("utun_changed")));

    rt.trigger_shutdown();
    let _ = proxy_stop.send(());
    let _ = tokio::join!(sup, srv, proxy_task);
    trace_task.abort();
}

#[tokio::test]
async fn data_plane_connect_refused_trips_at_zero_ms_without_waiting_for_poll() {
    let direct_ip = Arc::new(Mutex::new(DIRECT_ISP_IP.to_string()));
    let proxy_ip = Arc::new(Mutex::new(EXPECTED_IP.to_string()));
    let (trace_port, trace_task) = spawn_trace_server(Arc::clone(&direct_ip)).await;
    let (proxy_port, proxy_stop, proxy_task) = spawn_mock_proxy(0, Arc::clone(&proxy_ip)).await;

    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("dp0", proxy_port, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();

    let rt = GateRuntime::new_for_config(&cfg);
    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some(format!("http://127.0.0.1:{}/cdn-cgi/trace", trace_port)),
        mihomo_override: None,
        utun_override: Some(Arc::new(BTreeMap::new)),
    });
    rt.set_verifier(Arc::clone(&verifier));

    // Deliberately do NOT spawn the polling supervisor: proves data-plane connect refusal alone trips immediately.
    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock_path.clone();
    let srv = tokio::spawn(async move {
        run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_sock, rt_srv).await;
    });

    assert_eq!(send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap().mode, "open");
    assert!(check_verified_exit_lease(&cfg).is_some());

    // Kill backend proxy.
    let _ = proxy_stop.send(());
    let _ = proxy_task.await;

    // First client request sees upstream refused -> 502 AND immediate fail-closed trip + lease revocation.
    let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    c.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n").await.unwrap();
    let mut resp = [0u8; 256];
    let n = c.read(&mut resp).await.unwrap();
    assert!(String::from_utf8_lossy(&resp[..n]).contains("502 Bad Gateway"));
    assert_eq!(rt.status_brief().mode, "tripped_drift");
    assert_eq!(rt.status_brief().reason.as_deref(), Some("backend_restart"));
    assert!(check_verified_exit_lease(&cfg).is_none());

    // Keep unused imports checked via a quick JSON schema sanity check on GateControlRequest/Response.
    let sample_req = GateControlRequest {
        cmd: "trip".into(),
        reason: Some("ip_drift".into()),
        upstream_port: None,
        telemetry_block_enabled: None,
        observed_exit_ip: Some(DIRECT_ISP_IP.into()),
    };
    let encoded = serde_json::to_string(&sample_req).unwrap();
    assert!(encoded.contains(DIRECT_ISP_IP));
    let _dummy_type: Option<GateControlResponse> = None;

    rt.trigger_shutdown();
    let _ = srv.await;
    trace_task.abort();
}

#[tokio::test]
async fn remote_connect_eof_returns_502_without_tripping_live_gate() {
    // Proxy stays alive: serves trace GET cleanly, but immediately closes CONNECT tunnels with EOF
    // (simulating Clash/Mihomo dropping a failed remote dial such as `registry.npmjs.org:443`).
    let proxy_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_port = proxy_listener.local_addr().unwrap().port();
    let proxy_task = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = proxy_listener.accept().await else { break };
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 {
                    return;
                }
                let head = String::from_utf8_lossy(&buf[..n]);
                if head.starts_with("CONNECT ") {
                    drop(sock); // Immediate EOF on CONNECT while proxy remains alive
                    return;
                }
                let body = format!("ip={}\ncolo=LAX\nloc=US\n", EXPECTED_IP);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });

    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("eof", proxy_port, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();

    let rt = GateRuntime::new_for_config(&cfg);
    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some("http://claude.ai/cdn-cgi/trace".to_string()),
        mihomo_override: None,
        utun_override: Some(Arc::new(BTreeMap::new)),
    });
    rt.set_verifier(Arc::clone(&verifier));

    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock_path.clone();
    let srv = tokio::spawn(async move {
        run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_sock, rt_srv).await;
    });

    assert_eq!(send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap().mode, "open");
    assert!(check_verified_exit_lease(&cfg).is_some());

    let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    c.write_all(b"CONNECT registry.npmjs.org:443 HTTP/1.1\r\nHost: registry.npmjs.org:443\r\n\r\n").await.unwrap();
    let mut resp = [0u8; 256];
    let n = c.read(&mut resp).await.unwrap();
    assert!(String::from_utf8_lossy(&resp[..n]).contains("502 Bad Gateway"));
    assert_eq!(rt.status_brief().mode, "open", "single remote CONNECT EOF must NOT trip live gate");
    assert!(check_verified_exit_lease(&cfg).is_some(), "exit lease must remain intact on remote EOF");

    rt.trigger_shutdown();
    let _ = srv.await;
    proxy_task.abort();
}

#[tokio::test]
async fn proxy_agnostic_silent_exit_drift_trips_without_any_controller() {
    let direct_ip = Arc::new(Mutex::new(DIRECT_ISP_IP.to_string()));
    let proxy_ip = Arc::new(Mutex::new(EXPECTED_IP.to_string()));
    let (trace_port, trace_task) = spawn_trace_server(Arc::clone(&direct_ip)).await;
    let (proxy_port, proxy_stop, proxy_task) = spawn_mock_proxy(0, Arc::clone(&proxy_ip)).await;

    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("v8-drift", proxy_port, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();

    let rt = GateRuntime::new_for_config(&cfg);
    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some(format!("http://127.0.0.1:{}/cdn-cgi/trace", trace_port)),
        mihomo_override: None,
        utun_override: Some(Arc::new(BTreeMap::new)),
    });
    rt.set_verifier(Arc::clone(&verifier));

    let sup = spawn_gate_supervisor(Arc::clone(&rt), Arc::clone(&verifier), Duration::from_millis(40));
    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock_path.clone();
    let srv = tokio::spawn(async move {
        run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_sock, rt_srv).await;
    });

    assert_eq!(send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap().mode, "open");
    let mut tunnel = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    tunnel.write_all(b"CONNECT bridge.claudeusercontent.com:443 HTTP/1.1\r\nHost: bridge.claudeusercontent.com:443\r\n\r\n").await.unwrap();
    let mut resp = [0u8; 256];
    let n = tunnel.read(&mut resp).await.unwrap();
    assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));

    // Silently change exit IP on the SAME proxy PID/socket with ZERO controller integration.
    *proxy_ip.lock().unwrap() = DIRECT_ISP_IP.to_string();
    assert!(wait_for_mode(&rt, "tripped_drift", Duration::from_secs(2)).await, "autonomous sentinel must trip without any proxy controller");
    assert_eq!(rt.status_brief().reason.as_deref(), Some("ip_drift"));
    assert_eq!(rt.status_brief().observed_exit_ip.as_deref(), Some(DIRECT_ISP_IP));
    assert!(wait_for_lease_revoked(&cfg, Duration::from_millis(500)).await);
    let cut = tokio::time::timeout(Duration::from_millis(300), tunnel.read(&mut resp)).await;
    assert!(matches!(cut, Ok(Ok(0)) | Ok(Err(_))), "live tunnel must be severed on silent exit drift");

    // Restoring the valid exit IP reopens autonomously inside gate-daemon (zero external open_auto call).
    *proxy_ip.lock().unwrap() = EXPECTED_IP.to_string();
    assert!(wait_for_mode(&rt, "open", Duration::from_secs(3)).await, "gate must autonomously re-verify and reopen");
    assert_eq!(rt.status_brief().observed_exit_ip, None);

    rt.trigger_shutdown();
    let _ = proxy_stop.send(());
    let _ = tokio::join!(sup, srv, proxy_task);
    trace_task.abort();
}

#[tokio::test]
async fn upstream_disconnect_wave_on_claude_tunnels_trips_immediately() {
    let proxy_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_port = proxy_listener.local_addr().unwrap().port();
    let proxy_task = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = proxy_listener.accept().await else { break };
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                let Ok(n) = sock.read(&mut buf).await else { return };
                if n == 0 { return; }
                let head = String::from_utf8_lossy(&buf[..n]);
                if head.starts_with("CONNECT ") {
                    drop(sock); // Simulates proxy calling close_connections during node switch
                    return;
                }
                let body = format!("ip={}\ncolo=LAX\nloc=US\n", EXPECTED_IP);
                let resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });

    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("v8-wave", proxy_port, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();

    let rt = GateRuntime::new_for_config(&cfg);
    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some("http://claude.ai/cdn-cgi/trace".to_string()),
        mihomo_override: None,
        utun_override: Some(Arc::new(BTreeMap::new)),
    });
    rt.set_verifier(Arc::clone(&verifier));

    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock_path.clone();
    let srv = tokio::spawn(async move {
        run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_sock, rt_srv).await;
    });

    assert_eq!(send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap().mode, "open");
    let mut resp = [0u8; 256];
    for host in ["bridge.claudeusercontent.com:443", "api.anthropic.com:443"] {
        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        let req = format!("CONNECT {host} HTTP/1.1\r\nHost: {host}\r\n\r\n");
        c.write_all(req.as_bytes()).await.unwrap();
        let n = c.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("502 Bad Gateway"));
    }
    assert_eq!(rt.status_brief().mode, "tripped_drift", "2nd Claude drop in 1.5s must trip fail-closed");
    assert_eq!(rt.status_brief().reason.as_deref(), Some("upstream_wave_drop"));
    assert!(wait_for_lease_revoked(&cfg, Duration::from_millis(500)).await);

    let mut blocked = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    blocked.write_all(b"CONNECT claude.ai:443 HTTP/1.1\r\nHost: claude.ai:443\r\n\r\n").await.unwrap();
    let n = blocked.read(&mut resp).await.unwrap();
    assert!(String::from_utf8_lossy(&resp[..n]).contains("503 Service Unavailable"));

    rt.trigger_shutdown();
    let _ = srv.await;
    proxy_task.abort();
}

#[tokio::test]
async fn flap_guard_blocks_auto_reopen_after_three_rapid_protective_trips() {
    let direct_ip = Arc::new(Mutex::new(DIRECT_ISP_IP.to_string()));
    let proxy_ip = Arc::new(Mutex::new(EXPECTED_IP.to_string()));
    let (trace_port, trace_task) = spawn_trace_server(Arc::clone(&direct_ip)).await;
    let (proxy_port, proxy_stop, proxy_task) = spawn_mock_proxy(0, Arc::clone(&proxy_ip)).await;

    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("v8-flap", proxy_port, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();

    let rt = GateRuntime::new_for_config(&cfg);
    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some(format!("http://127.0.0.1:{}/cdn-cgi/trace", trace_port)),
        mihomo_override: None,
        utun_override: Some(Arc::new(BTreeMap::new)),
    });
    rt.set_verifier(Arc::clone(&verifier));

    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock_path.clone();
    let srv = tokio::spawn(async move {
        run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_sock, rt_srv).await;
    });

    for reason in ["backend_restart", "transit_hop", "ip_drift"] {
        assert_eq!(send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap().mode, "open");
        assert_eq!(send_ipc_async(cfg.clone(), "trip", Some(reason)).await.unwrap().mode, "tripped_drift");
    }
    let auto_err = send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap_err();
    assert!(auto_err.contains("锁定自动放行"), "3 rapid trips must latch open_auto: {auto_err}");
    assert_eq!(rt.status_brief().mode, "tripped_drift");

    // Explicit manual open still succeeds after live exit verification and clears cooldown.
    assert_eq!(send_ipc_async(cfg.clone(), "open", None).await.unwrap().mode, "open");

    rt.trigger_shutdown();
    let _ = proxy_stop.send(());
    let _ = tokio::join!(srv, proxy_task);
    trace_task.abort();
}

#[tokio::test]
async fn rapid_switch_restore_rejects_binding_changed_during_trace() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("changed", port, 17897);
    let config_path = cfg.config_dir.join("expected_ip");
    let mut verifier = GateVerifierConfig::live(cfg);
    verifier.trace_url_override = Some("http://probe.invalid/cdn-cgi/trace".into());
    let answer = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = [0; 2048];
        socket.read_exact(&mut buf[..4]).await.unwrap();
        fs::write(config_path, "192.0.2.99\n").unwrap();
        let body = format!("ip={EXPECTED_IP}\nloc=US\ncolo=LAX\n");
        let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        socket.write_all(reply.as_bytes()).await.unwrap();
    });
    let result = claude_shield_core::gate_supervisor::verify_exit_for_restore(&verifier, port).await;
    answer.await.unwrap();
    assert!(result.is_err(), "old proof authorized a different expected IP");
}

#[tokio::test]
async fn rapid_switch_missing_region_cannot_authorize_a_restore() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("region", port, 17897);
    let mut verifier = GateVerifierConfig::live(cfg);
    verifier.trace_url_override = Some("http://probe.invalid/cdn-cgi/trace".into());
    let answer = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = [0; 2048];
        let _ = socket.read(&mut buf).await.unwrap();
        let body = format!("ip={EXPECTED_IP}\n");
        let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        socket.write_all(reply.as_bytes()).await.unwrap();
    });
    let result = claude_shield_core::gate_supervisor::verify_exit_for_restore(&verifier, port).await;
    answer.await.unwrap();
    assert!(result.is_err(), "incomplete proof authorized a restore");
}

#[path = "common/route_guard.rs"]
mod route_guard;
