//! v9.0 End-to-end hermetic proof tests:
//! 1. Zero-Byte Pre-Connect Singleflight Fence (0 upstream CONNECTs on single-socket silent node switch).
//! 2. Transparent single-socket recovery when upstream exit IP remains verified.
//! 3. Safe-SNI two-stage split-egress decision & atomic `reason|observed_ip` IPC delivery.

mod common;

use claude_shield_core::config::ShieldConfig;
use claude_shield_core::gate_ipc::send_gate_control;
use claude_shield_core::gate_supervisor::GateVerifierConfig;
use claude_shield_core::node_reputation::{self, NodeReputation};
use claude_shield_core::node_switch::{self, NodeCandidate, PlanInput, SwitchSignals};
use claude_shield_core::probe::{
    should_confirm_split_egress_claude, should_confirm_split_egress_claude_on_route, ChannelProbe,
};
use claude_shield_core::proxy_gate::{run_gate_daemon_with_listeners, GateRuntime};
use claude_shield_core::{purify_history, setup, space_exit};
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

#[test]
fn route_guarded_split_egress_never_emits_claude_sni_when_tun_is_inactive() {
    let mut stage1_us = ChannelProbe::unreachable();
    stage1_us.reachable = true;
    stage1_us.ip = "198.51.100.2".into();
    stage1_us.loc = Some("US".into());
    assert!(
        !should_confirm_split_egress_claude_on_route(&stage1_us, Some(BOUND_IP), false),
        "physical NIC without active TUN must NEVER trigger Stage-2 SNI=claude.ai probe"
    );
    assert!(should_confirm_split_egress_claude_on_route(&stage1_us, Some(BOUND_IP), true));

    let mut stage1_hk = ChannelProbe::unreachable();
    stage1_hk.reachable = true;
    stage1_hk.ip = "203.0.113.19".into();
    stage1_hk.loc = Some("HK".into());
    assert!(
        !should_confirm_split_egress_claude_on_route(&stage1_hk, Some(BOUND_IP), false),
        "HK Stage-1 without TUN must never emit Stage-2 SNI=claude.ai"
    );
    assert!(
        should_confirm_split_egress_claude_on_route(&stage1_hk, Some(BOUND_IP), true),
        "active TUN with HK front-hop transit must confirm split-egress residential Claude landing IP"
    );

    let mut stage1_cn = ChannelProbe::unreachable();
    stage1_cn.reachable = true;
    stage1_cn.ip = "203.0.113.5".into();
    stage1_cn.loc = Some("CN".into());
    assert!(!should_confirm_split_egress_claude_on_route(&stage1_cn, Some(BOUND_IP), true));
}

#[tokio::test]
async fn flap_guard_surfaces_cooldown_remaining_secs_over_ipc_and_clears_on_manual_open() {
    let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gate_port = tcp_listener.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("cooldown-ipc", 7897, gate_port);
    let sock_path = cfg.gate_socket_path();
    let ipc_listener = ControlListener::bind(&sock_path).unwrap();
    let rt = GateRuntime::new_for_config(&cfg);
    let rt_srv = Arc::clone(&rt);
    let srv_sock = sock_path.clone();
    let srv = tokio::spawn(async move {
        run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_sock, rt_srv).await;
    });

    for reason in ["ip_drift", "transit_hop", "backend_restart"] {
        let _ = send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap();
        let st = send_ipc_async(cfg.clone(), "trip_if_open", Some(reason.to_string()))
            .await
            .unwrap();
        assert_eq!(st.mode, "tripped_drift");
        if reason == "backend_restart" {
            let cd = st.cooldown_remaining_secs.expect("3rd protective trip must arm FlapGuard cooldown");
            assert!((1..=30).contains(&cd), "expected 1..=30s cooldown, got {cd}");
        }
    }

    let reopened = send_ipc_async(cfg.clone(), "open", None).await.unwrap();
    assert_eq!(reopened.mode, "open");
    assert_eq!(reopened.cooldown_remaining_secs, None);

    rt.trigger_shutdown();
    let _ = srv.await;
}

#[test]
fn burned_exits_and_invalid_ip_literals_are_rejected_across_spaces_and_failover() {
    for bad in [
        "0.0.0.0",
        "127.0.0.1",
        "169.254.1.1",
        "224.0.0.1",
        "198.18.0.1",
        "198.19.255.254",
        "::",
        "::1",
        "fe80::1",
        "ff02::1",
    ] {
        assert!(setup::validate_ip_input(bad).is_err(), "{bad} must be rejected as expected_ip");
    }
    assert_eq!(setup::validate_ip_input("198.51.100.42").unwrap(), "198.51.100.42");
    assert_eq!(setup::validate_ip_input("2001:db8::42").unwrap(), "2001:db8::42");

    let (cfg, _home) = temp_cfg("burned-guard", 7897, 17897);
    let burned_ip = "198.51.100.77";
    let clean_ip = "198.51.100.88";
    space_exit::remember_measured(burned_ip);
    space_exit::remember_measured(clean_ip);
    purify_history::record_purify_event(&cfg, "p-old", "Old Space", burned_ip);

    let err = space_exit::guard_upsert(&cfg, None, burned_ip).unwrap_err();
    assert!(err.contains("净尘淘汰"), "burned exit must be blocked on space creation: {err}");
    assert!(space_exit::guard_upsert(&cfg, None, clean_ip).is_ok());

    node_reputation::record(
        &cfg,
        NodeReputation {
            node_name: "US-Burned-01".into(),
            exit_ip: burned_ip.into(),
            country: "US".into(),
            score: 96,
            ts: 1_700_000_000,
        },
    );
    node_reputation::record(
        &cfg,
        NodeReputation {
            node_name: "US-Clean-02".into(),
            exit_ip: clean_ip.into(),
            country: "US".into(),
            score: 91,
            ts: 1_700_000_001,
        },
    );
    let plan = node_switch::plan(
        &cfg,
        &PlanInput {
            group: "Proxy".into(),
            current: "US-Current-00".into(),
            candidates: vec![
                NodeCandidate { name: "US-Burned-01".into(), delay_ms: Some(80) },
                NodeCandidate { name: "US-Clean-02".into(), delay_ms: Some(140) },
            ],
            exit_country: Some("US".into()),
            auto_enabled: true,
            signals: SwitchSignals {
                purity_score: Some(35),
                purity_complete: true,
                exit_verified: true,
                ..Default::default()
            },
            stage: "decide".into(),
        },
    );
    assert_eq!(plan.action, "switch");
    assert_eq!(
        plan.target.as_deref(),
        Some("US-Clean-02"),
        "node failover must skip burned exit IP even when its latency/reputation was higher"
    );
}
