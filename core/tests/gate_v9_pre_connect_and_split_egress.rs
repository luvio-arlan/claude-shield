//! v9.0 End-to-end hermetic proof tests:
//! 1. Zero-Byte Pre-Connect Singleflight Fence (0 upstream CONNECTs on single-socket silent node switch).
//! 2. Transparent single-socket recovery when upstream exit IP remains verified.
//! 3. Safe-SNI two-stage split-egress decision & atomic `reason|observed_ip` IPC delivery.

mod common;

use claude_shield_core::config::ShieldConfig;
use claude_shield_core::gate_ipc::send_gate_control;
use claude_shield_core::gate_supervisor::GateVerifierConfig;
use claude_shield_core::probe::{should_confirm_split_egress_claude, ChannelProbe};
use claude_shield_core::proxy_gate::{run_gate_daemon_with_listeners, GateRuntime};
use common::TempPath;
use std::collections::BTreeMap;
use std::fs;
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
#[cfg(unix)]
use tokio::net::UnixListener as ControlListener;
#[cfg(windows)]
use claude_shield_core::platform::windows::ipc_win::ControlListener;

const BOUND_IP: &str = "198.51.100.10";
const DRIFTED_IP: &str = "203.0.113.88";

fn temp_cfg(tag: &str, proxy_port: u16, gate_port: u16) -> (ShieldConfig, TempPath) {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    #[cfg(unix)]
    let base = PathBuf::from("/tmp");
    #[cfg(not(unix))]
    let base = std::env::temp_dir();
    let home = TempPath(base.join(format!(
        "cs-v9-{}-{}-{}",
        tag,
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    )));
    let _ = fs::remove_dir_all(&home);
    let cfg_dir = home.join(".config/claude-guard");
    fs::create_dir_all(&cfg_dir).unwrap();
    fs::write(cfg_dir.join("expected_ip"), format!("{BOUND_IP}\n")).unwrap();
    fs::write(cfg_dir.join("proxy_port"), format!("{proxy_port}\n")).unwrap();
    fs::write(cfg_dir.join("gate_port"), format!("{gate_port}\n")).unwrap();
    (ShieldConfig::from_home(home.to_path_buf()), home)
}

async fn send_ipc_async(
    cfg: ShieldConfig,
    cmd: &'static str,
    reason: Option<String>,
) -> Result<claude_shield_core::gate_ipc::ProxyGateStatus, String> {
    tokio::task::spawn_blocking(move || send_gate_control(&cfg, cmd, reason.as_deref()))
        .await
        .unwrap()
}

#[tokio::test]
async fn pre_connect_zero_byte_fence_blocks_single_socket_silent_switch_with_zero_connects() {
    let proxy_ip = Arc::new(Mutex::new(BOUND_IP.to_string()));
    let connect_count = Arc::new(AtomicUsize::new(0));
    let drop_active_tunnel = Arc::new(AtomicBool::new(false));

    let proxy_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_port = proxy_listener.local_addr().unwrap().port();
    let ip_srv = Arc::clone(&proxy_ip);
    let cnt_srv = Arc::clone(&connect_count);
    let drop_srv = Arc::clone(&drop_active_tunnel);
    let proxy_task = tokio::spawn(async move {
        while let Ok((mut s, _)) = proxy_listener.accept().await {
            let ip_c = Arc::clone(&ip_srv);
            let cnt_c = Arc::clone(&cnt_srv);
            let drop_c = Arc::clone(&drop_srv);
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let Ok(n) = s.read(&mut buf).await else { return };
                if n == 0 {
                    return;
                }
                let head = String::from_utf8_lossy(&buf[..n]);
                if head.starts_with("CONNECT ") {
                    cnt_c.fetch_add(1, Ordering::SeqCst);
                    let _ = s
                        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                        .await;
                    let mut echo = [0u8; 128];
                    loop {
                        if drop_c.load(Ordering::Acquire) {
                            break;
                        }
                        match tokio::time::timeout(Duration::from_millis(15), s.read(&mut echo)).await {
                            Ok(Ok(0)) | Ok(Err(_)) => break,
                            Ok(Ok(m)) => {
                                if s.write_all(&echo[..m]).await.is_err() {
                                    break;
                                }
                            }
                            Err(_) => continue,
                        }
                    }
                } else {
                    let cur = ip_c.lock().unwrap().clone();
                    let body = format!("ip={cur}\nloc=US\ncolo=LAX\n");
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = s.write_all(resp.as_bytes()).await;
                }
            });
        }
    });

    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("fence", proxy_port, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();

    let rt = GateRuntime::new_for_config(&cfg);
    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some(format!("http://127.0.0.1:{proxy_port}/cdn-cgi/trace")),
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

    // 1. Open ONE single HTTP/2-style tunnel to Claude (< WAVE_THRESHOLD = 2) and pass initial payload.
    let mut t1 = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    t1.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n")
        .await
        .unwrap();
    let mut buf = [0u8; 256];
    let n = t1.read(&mut buf).await.unwrap();
    assert!(String::from_utf8_lossy(&buf[..n]).contains("200 Connection Established"));
    t1.write_all(b"ping").await.unwrap();
    let n = t1.read(&mut buf).await.unwrap();
    assert_eq!(&buf[..n], b"ping");
    assert_eq!(connect_count.load(Ordering::SeqCst), 1);

    // 2. Upstream proxy silently switches exit IP and closes that single tunnel with FIN/EOF.
    *proxy_ip.lock().unwrap() = DRIFTED_IP.to_string();
    drop_active_tunnel.store(true, Ordering::Release);
    let _ = t1.read(&mut buf).await;
    tokio::time::sleep(Duration::from_millis(25)).await;
    connect_count.store(0, Ordering::SeqCst);

    // 3. Claude immediately reconnects (<5ms): Pre-Connect Fence MUST verify BEFORE dialing upstream!
    let mut t2 = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    t2.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n")
        .await
        .unwrap();
    let n2 = t2.read(&mut buf).await.unwrap();
    let reply = String::from_utf8_lossy(&buf[..n2]);
    assert!(reply.contains("503 Service Unavailable"), "expected 503 block, got: {reply}");
    assert_eq!(
        connect_count.load(Ordering::SeqCst),
        0,
        "ZERO upstream CONNECT requests may reach the proxy after silent exit drift"
    );
    let st = rt.status_brief();
    assert_eq!(st.mode, "tripped_drift");
    assert_eq!(st.reason.as_deref(), Some("ip_drift"));
    assert_eq!(st.observed_exit_ip.as_deref(), Some(DRIFTED_IP));

    // 4. Restore bound IP + verify_now -> single-socket drop on clean IP passes fence seamlessly.
    drop_active_tunnel.store(false, Ordering::Release);
    *proxy_ip.lock().unwrap() = BOUND_IP.to_string();
    assert_eq!(send_ipc_async(cfg.clone(), "verify_now", None).await.unwrap().mode, "open");
    rt.anomaly().request_reverify();
    let mut t3 = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
    t3.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n")
        .await
        .unwrap();
    let n3 = t3.read(&mut buf).await.unwrap();
    assert!(String::from_utf8_lossy(&buf[..n3]).contains("200 Connection Established"));
    assert_eq!(connect_count.load(Ordering::SeqCst), 1);

    rt.trigger_shutdown();
    let _ = srv.await;
    proxy_task.abort();
}

#[tokio::test]
async fn ipc_observed_ip_and_safe_sni_split_egress_guards_never_leak_domestic_sni() {
    let mut cn = ChannelProbe::unreachable();
    cn.reachable = true;
    cn.ip = "203.0.113.5".into();
    cn.loc = Some("CN".into());
    assert!(
        !should_confirm_split_egress_claude(&cn, Some(BOUND_IP)),
        "domestic Stage-1 exit must NEVER trigger Stage-2 SNI=claude.ai probe"
    );

    let mut transit_us = ChannelProbe::unreachable();
    transit_us.reachable = true;
    transit_us.ip = "198.51.100.2".into();
    transit_us.loc = Some("US".into());
    assert!(
        should_confirm_split_egress_claude(&transit_us, Some(BOUND_IP)),
        "supported overseas transit exit differing from landing IP must run Stage-2 confirmation"
    );
    assert!(
        !should_confirm_split_egress_claude(&transit_us, Some("198.51.100.2")),
        "already-matching Stage-1 exit needs no extra Stage-2 RTT"
    );

    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("obs-ipc", 7897, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();
    let rt = GateRuntime::new_for_config(&cfg);
    let _ = rt.set_mode_async(claude_shield_core::gate_policy::GateMode::Open, None).await;
    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock_path.clone();
    let srv = tokio::spawn(async move {
        run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_sock, rt_srv).await;
    });

    let tripped = send_ipc_async(
        cfg.clone(),
        "trip_if_open",
        Some(format!("ip_drift|{DRIFTED_IP}")),
    )
    .await
    .unwrap();
    assert_eq!(tripped.mode, "tripped_drift");
    assert_eq!(tripped.reason.as_deref(), Some("ip_drift"));
    assert_eq!(tripped.observed_exit_ip.as_deref(), Some(DRIFTED_IP));

    rt.trigger_shutdown();
    let _ = srv.await;
}
