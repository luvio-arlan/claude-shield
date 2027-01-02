use super::*;
use claude_shield_core::gate_supervisor::verify_exit_for_restore;

#[tokio::test]
async fn route_guard_never_sends_proxy_probes_on_known_direct() {
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = proxy.local_addr().unwrap().port();
    let (cfg, _home) = temp_cfg("direct-probe", port, 17897);
    let (trace_port, trace) = spawn_trace_server(Arc::new(Mutex::new(DIRECT_ISP_IP.into()))).await;
    let (ctl, server) = spawn_mock_mihomo(Arc::new(Mutex::new(MockMihomoState {
        mode: "global".into(), proxy_now: "US-LA-01".into(), global_now: "DIRECT".into(),
    }))).await;
    let verifier = GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some(format!("http://127.0.0.1:{trace_port}/cdn-cgi/trace")),
        mihomo_override: Some(ctl),
        utun_override: Some(Arc::new(BTreeMap::new)),
    };
    tokio::select! {
        _ = proxy.accept() => panic!("DIRECT must not be used to probe the service"),
        result = verify_exit_for_restore(&verifier, port) => {
            assert_eq!(result.unwrap_err().reason, "direct_mode");
        }
    }
    trace.abort();
    server.abort();
}

#[tokio::test]
async fn route_guard_fresh_lease_does_not_hide_a_new_direct_selection() {
    let (cfg, _home) = temp_cfg("cached", 7897, 17897);
    let (ctl, server) = spawn_mock_mihomo(Arc::new(Mutex::new(MockMihomoState {
        mode: "global".into(), proxy_now: "US-LA-01".into(), global_now: "DIRECT".into(),
    }))).await;
    let (trace_port, trace) = spawn_trace_server(Arc::new(Mutex::new(EXPECTED_IP.into()))).await;
    let rt = GateRuntime::new_for_config(&cfg);
    rt.set_verifier(Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some(format!("http://127.0.0.1:{trace_port}/cdn-cgi/trace")),
        mihomo_override: Some(ctl),
        utun_override: Some(Arc::new(BTreeMap::new)),
    }));
    rt.set_mode(claude_shield_core::gate_policy::GateMode::Open, None);
    rt.anomaly().mark_exit_verified();
    assert!(!claude_shield_core::gate_sentinel::fence_claude_pre_connect(&rt, 7897).await);
    assert_eq!(rt.status_brief().reason.as_deref(), Some("direct_mode"));
    trace.abort();
    server.abort();
}

#[tokio::test]
async fn route_guard_controller_loss_cannot_authorize_restore() {
    let (port, stop, proxy) = spawn_mock_proxy(0, Arc::new(Mutex::new(EXPECTED_IP.into()))).await;
    let (cfg, _home) = temp_cfg("offline-control", port, 17897);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let verifier = GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some("http://probe.invalid/cdn-cgi/trace".into()),
        mihomo_override: Some(Controller { transport: Transport::Tcp(addr), secret: None }),
        utun_override: Some(Arc::new(BTreeMap::new)),
    };
    let verdict = verify_exit_for_restore(&verifier, port).await;
    assert!(matches!(verdict, Err(f) if f.reason == "network_unverified"));
    drop(stop);
    proxy.abort();
}

#[tokio::test]
async fn route_guard_short_safe_interval_does_not_reopen_after_direct() {
    let (port, stop, proxy) = spawn_mock_proxy(0, Arc::new(Mutex::new(EXPECTED_IP.into()))).await;
    let (cfg, _home) = temp_cfg("flap", port, 17897);
    let state = Arc::new(Mutex::new(MockMihomoState {
        mode: "rule".into(), proxy_now: "US-LA-01".into(), global_now: "DIRECT".into(),
    }));
    let (ctl, server) = spawn_mock_mihomo(Arc::clone(&state)).await;
    let (trace_port, trace) = spawn_trace_server(Arc::new(Mutex::new(EXPECTED_IP.into()))).await;
    let rt = GateRuntime::new_for_config(&cfg);
    rt.set_verifier(Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some(format!("http://127.0.0.1:{trace_port}/cdn-cgi/trace")),
        mihomo_override: Some(ctl),
        utun_override: Some(Arc::new(BTreeMap::new)),
    }));
    rt.set_mode(claude_shield_core::gate_policy::GateMode::TrippedDrift, Some("direct_mode".into()));
    let (verdict, ()) = tokio::join!(
        claude_shield_core::gate_supervisor::verify_before_ipc_open(&rt, None, true),
        async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            state.lock().unwrap().mode = "global".into();
        }
    );
    assert!(verdict.is_err(), "a momentary safe sample must not authorize recovery");
    trace.abort();
    server.abort();
    drop(stop);
    proxy.abort();
}

#[tokio::test]
async fn simultaneous_connections_share_only_a_probe_that_started_after_they_arrived() {
    use claude_shield_core::gate_sentinel::fence_claude_pre_connect;
    let (port, stop, proxy) = spawn_mock_proxy(0, Arc::new(Mutex::new(EXPECTED_IP.into()))).await;
    let (cfg, _home) = temp_cfg("burst", port, 17897);
    let rt = GateRuntime::new_for_config(&cfg);
    let snapshots = Arc::new(AtomicU64::new(0));
    let in_progress = Arc::new(tokio::sync::Notify::new());
    let (counter, signal) = (Arc::clone(&snapshots), Arc::clone(&in_progress));
    rt.set_verifier(Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some("http://probe.invalid/cdn-cgi/trace".into()),
        mihomo_override: None,
        utun_override: Some(Arc::new(move || {
            if counter.fetch_add(1, Ordering::SeqCst) == 2 {
                signal.notify_one();
            }
            BTreeMap::new()
        })),
    }));
    rt.set_mode(claude_shield_core::gate_policy::GateMode::Open, None);
    let connect = || fence_claude_pre_connect(&rt, port);
    // Each complete verification snapshots the route before and after the live traces.
    assert_eq!(tokio::join!(connect(), connect(), connect()), (true, true, true));
    assert_eq!(snapshots.load(Ordering::SeqCst), 2, "one verification for a ready burst");

    let late = async {
        tokio::time::timeout(Duration::from_secs(2), in_progress.notified()).await.unwrap();
        connect().await
    };
    assert_eq!(tokio::join!(connect(), late), (true, true));
    assert_eq!(snapshots.load(Ordering::SeqCst), 6, "late arrivals need fresh evidence");
    drop(stop);
    proxy.abort();
}

#[tokio::test]
async fn fresh_open_cannot_authorize_a_silent_switch_without_eof() {
    let ip = Arc::new(Mutex::new(EXPECTED_IP.into()));
    let (port, stop, proxy) = spawn_mock_proxy(0, Arc::clone(&ip)).await;
    let (cfg, _home) = temp_cfg("silent", port, 17897);
    let rt = GateRuntime::new_for_config(&cfg);
    rt.set_verifier(Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some("http://probe.invalid/cdn-cgi/trace".into()),
        mihomo_override: None,
        utun_override: Some(Arc::new(BTreeMap::new)),
    }));
    rt.set_mode(claude_shield_core::gate_policy::GateMode::Open, None);
    use claude_shield_core::gate_sentinel::fence_claude_pre_connect;
    assert!(fence_claude_pre_connect(&rt, port).await);
    *ip.lock().unwrap() = DIRECT_ISP_IP.into();
    assert!(!fence_claude_pre_connect(&rt, port).await);
    assert_eq!(rt.status_brief().reason.as_deref(), Some("ip_drift"));
    drop(stop);
    proxy.abort();
}

#[tokio::test]
async fn api_only_switch_blocks_before_connect_and_recovers_without_ipc() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let gate = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = gate.local_addr().unwrap();
    let (cfg, _home) = temp_cfg("api-only", port, addr.port());
    let sock = cfg.gate_socket_path();
    let ipc = ControlListener::bind(&sock).unwrap();
    let rt = GateRuntime::new_for_config(&cfg);
    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some("http://probe.invalid/cdn-cgi/trace".into()),
        mihomo_override: None,
        utun_override: Some(Arc::new(BTreeMap::new)),
    });
    rt.set_verifier(Arc::clone(&verifier));
    let split = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let connects = Arc::new(AtomicU64::new(0));
    let (bad, count) = (Arc::clone(&split), Arc::clone(&connects));
    let upstream = tokio::spawn(async move {
        // The test override substitutes one URL for web then API, in that order.
        let mut api = false;
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buf = [0; 2048];
            let Ok(n) = stream.read(&mut buf).await else { continue };
            if n == 0 { continue; }
            if buf[..n].starts_with(b"CONNECT ") {
                count.fetch_add(1, Ordering::SeqCst);
                let _ = stream.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await;
                continue;
            }
            let ip = if api && bad.load(Ordering::SeqCst) { DIRECT_ISP_IP } else { EXPECTED_IP };
            api = !api;
            let body = format!("ip={ip}\nloc=US\ncolo=LAX\n");
            let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = stream.write_all(reply.as_bytes()).await;
        }
    });
    let server_rt = Arc::clone(&rt);
    let server = tokio::spawn(async move {
        run_gate_daemon_with_listeners(gate, ipc, &sock, server_rt).await;
    });
    let request = || async {
        let mut client = TcpStream::connect(addr).await.unwrap();
        client.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n").await.unwrap();
        let mut buf = [0; 256];
        let n = tokio::time::timeout(Duration::from_secs(2), client.read(&mut buf)).await.unwrap().unwrap();
        String::from_utf8_lossy(&buf[..n]).into_owned()
    };
    assert_eq!(send_ipc_async(cfg.clone(), "open_auto", None).await.unwrap().mode, "open");
    split.store(true, Ordering::SeqCst);
    assert!(request().await.starts_with("HTTP/1.1 503"));
    assert_eq!(rt.status_brief().reason.as_deref(), Some("api_drift"));
    assert_eq!(connects.load(Ordering::SeqCst), 0);
    assert!(check_verified_exit_lease(&cfg).is_none());
    let supervisor = spawn_gate_supervisor(Arc::clone(&rt), verifier, Duration::from_millis(40));
    assert!(!wait_for_mode(&rt, "open", Duration::from_millis(600)).await);
    split.store(false, Ordering::SeqCst);
    assert!(wait_for_mode(&rt, "open", Duration::from_secs(3)).await);
    assert!(rt.status_brief().observed_exit_ip.is_none());
    assert!(request().await.starts_with("HTTP/1.1 200"));
    assert_eq!(connects.load(Ordering::SeqCst), 1);
    rt.trigger_shutdown();
    let _ = tokio::join!(server, supervisor);
    upstream.abort();
}

#[tokio::test]
async fn switch_before_first_supervisor_sample_cannot_become_the_baseline() {
    let (port, stop, proxy) = spawn_mock_proxy(0, Arc::new(Mutex::new(EXPECTED_IP.into()))).await;
    let (cfg, _home) = temp_cfg("first-sample", port, 17897);
    let rt = GateRuntime::new_for_config(&cfg);
    let route = Arc::new(Mutex::new(BTreeMap::from([("utun5".into(), vec![Ipv4Addr::new(10,0,0,1)])])));
    let current = Arc::clone(&route);
    let verifier = Arc::new(GateVerifierConfig {
        home_dir: cfg.home_dir.clone(),
        trace_url_override: Some("http://probe.invalid/cdn-cgi/trace".into()),
        mihomo_override: None,
        utun_override: Some(Arc::new(move || current.lock().unwrap().clone())),
    });
    rt.set_verifier(Arc::clone(&verifier));
    let req = GateControlRequest {
        cmd: "open".into(), reason: None, upstream_port: None,
        telemetry_block_enabled: None, observed_exit_ip: None,
    };
    assert!(claude_shield_core::gate_supervisor::apply_ipc_open(&rt, &req, false).await.0);
    route.lock().unwrap().clear();
    let supervisor = spawn_gate_supervisor(Arc::clone(&rt), verifier, Duration::from_secs(1));
    assert!(wait_for_mode(&rt, "tripped_drift", Duration::from_millis(500)).await);
    assert_eq!(rt.status_brief().reason.as_deref(), Some("utun_changed"));
    assert!(wait_for_mode(&rt, "open", Duration::from_secs(3)).await);
    rt.trigger_shutdown();
    supervisor.await.unwrap();
    drop(stop);
    proxy.abort();
}
