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
