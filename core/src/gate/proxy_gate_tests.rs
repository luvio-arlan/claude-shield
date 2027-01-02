//! Desktop gate tests (split from `proxy_gate.rs` to keep the module under the line ratchet).

#[cfg(test)]
pub(crate) mod suite {
    use super::super::*;
    use tokio::net::TcpListener;
    #[cfg(unix)] use tokio::net::UnixListener as ControlListener;
    #[cfg(windows)] use crate::platform::windows::ipc_win::ControlListener;

    fn unique_sock(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("claude-shield-gate-{}-{}.sock", tag, nanos));
        #[cfg(windows)]
        return crate::platform::windows::ipc_win::pipe_path(&path);
        #[cfg(not(windows))]
        path
    }

    async fn spawn_mock_upstream_proxy() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    if matches!(s.read(&mut buf).await, Ok(n) if n > 0) {
                        let _ = s.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await;
                        let mut echo = [0u8; 256];
                        while let Ok(m) = s.read(&mut echo).await {
                            if m == 0 || s.write_all(&echo[..m]).await.is_err() { break; }
                        }
                    }
                });
            }
        });
        port
    }

    async fn spawn_gate_for_test(tag: &str) -> (u16, Arc<GateRuntime>, tokio::task::JoinHandle<()>) {
        let (gate_port, rt, srv, _) = spawn_gate_with_socket(tag).await;
        (gate_port, rt, srv)
    }

    pub(crate) async fn spawn_gate_with_socket(tag: &str) -> (u16, Arc<GateRuntime>, tokio::task::JoinHandle<()>, PathBuf) {
        let upstream_port = spawn_mock_upstream_proxy().await;
        let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gate_port = tcp_listener.local_addr().unwrap().port();
        let sock_path = unique_sock(tag);
        let ipc_listener = ControlListener::bind(&sock_path).unwrap();
        let rt = GateRuntime::new(gate_port, upstream_port, true);
        let rt_srv = Arc::clone(&rt);
        let srv_path = sock_path.clone();
        let srv = tokio::spawn(async move {
            run_gate_daemon_with_listeners(tcp_listener, ipc_listener, &srv_path, rt_srv).await;
        });
        (gate_port, rt, srv, sock_path)
    }

    #[test]
    fn rapid_switch_pushed_and_polled_snapshots_have_a_shared_sequence() {
        let rt = GateRuntime::new(17897, 7897, true);
        let revision = |status| serde_json::to_value(status).unwrap()["status_revision"].as_u64().expect("monotonic gate update");
        let initial = revision(rt.status());
        rt.set_mode(GateMode::TrippedDrift, Some("offline".into()));
        let closed = revision(rt.status_brief());
        assert!(closed > initial);
        assert_eq!(closed, revision(rt.status()));
        rt.set_mode(GateMode::Open, None);
        assert!(revision(rt.status_brief()) > closed);
    }

    #[tokio::test]
    #[cfg(unix)]
    async fn incomplete_ipc_frames_cannot_change_policy() {
        for len in [64, MAX_IPC_LINE_BYTES] {
            let rt = GateRuntime::new(17897, 7897, true);
            let (mut client, server) = ControlStream::pair().expect("control sockets");
            let mut bytes = br#"{"cmd":"telemetry_off"}"#.to_vec();
            bytes.resize(len, b' ');
            client.write_all(&bytes).await.expect("send");
            client.shutdown().await.expect("end of stream");
            handle_ipc_client(server, rt.clone()).await;
            assert!(rt.status_brief().telemetry_block_enabled);
        }
    }

    #[test]
    #[cfg(unix)]
    fn incomplete_ipc_responses_cannot_confirm_a_mode_change() {
        use std::io::{BufRead, BufReader, Write};
        let path = crate::TestTempPath(unique_sock("cut"));
        let listener = std::os::unix::net::UnixListener::bind(&path).expect("listen");
        let peer = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("client");
            BufReader::new(&stream).read_line(&mut String::new()).expect("request");
            let response = GateControlResponse { ok: true, error: None, status: GateRuntime::new(17897, 7897, true).status() };
            stream.write_all(&serde_json::to_vec(&response).expect("response")).expect("write");
        });
        let request = GateControlRequest { cmd: "open".into(), reason: None, upstream_port: None, telemetry_block_enabled: None, observed_exit_ip: None };
        let result = crate::gate_ipc::ipc_roundtrip(&path, &request);
        peer.join().expect("worker");
        assert!(result.is_err());
    }

    #[test]
    fn rejected_targets_do_not_fill_the_status_frame_or_retain_invalid_input() {
        let rt = GateRuntime::new(17897, 7897, true);
        let invalid = "invalid/request".repeat(700);
        for _ in 0..STATUS_AUDIT_RETURN_LIMIT {
            rt.record_audit(&invalid, 80, "HTTP", "blocked_invalid");
        }
        let full = rt.status();
        assert_eq!(full.recent_audit.len(), STATUS_AUDIT_RETURN_LIMIT);
        assert!(full.recent_audit.iter().all(|row| !row.host.contains("invalid/request")));
        assert!(serde_json::to_vec(&full).expect("status").len() < 128 * 1024);
    }

    #[tokio::test]
    async fn rapid_switch_daemon_restart_does_not_trust_an_open_file() {
        let dir = crate::TestTempPath(std::env::temp_dir().join(format!("cs-restart-{}", std::process::id())));
        let cfg = ShieldConfig::from_home(dir.to_path_buf());
        std::fs::create_dir_all(&cfg.config_dir).unwrap();
        GateRuntime::new_for_config(&cfg).set_mode(GateMode::Open, None);
        let rt = GateRuntime::new_for_config(&cfg);
        rt.set_verifier(Arc::new(crate::gate_supervisor::GateVerifierConfig::live(cfg)));
        assert!(!rt.fast_control().0.is_open(), "a daemon restart requires fresh exit verification");
        assert_eq!(rt.current_reason().as_deref(), Some("exit_verifying"));
    }

    #[tokio::test]
    async fn manual_pause_survives_a_new_boot_and_blocks_automatic_restore() {
        let dir = crate::TestTempPath(std::env::temp_dir().join(format!("cs-pause-{}", std::process::id())));
        let cfg = ShieldConfig::from_home(dir.to_path_buf());
        std::fs::create_dir_all(&cfg.config_dir).unwrap();
        std::fs::write(cfg.config_dir.join("gate_mode.state"), "boot=prior|paused:manual_pause\n").unwrap();
        let rt = GateRuntime::new_for_config(&cfg);
        assert_eq!(rt.fast_control().0, GateMode::Paused);
        assert_eq!(rt.current_reason().as_deref(), Some("manual_pause"));
        assert!(!rt.try_open_auto_async(None, None).await.unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn gate_state_requires_a_bounded_regular_file() {
        let dir = crate::TestTempPath(std::env::temp_dir().join(format!("cs-state-{}", std::process::id())));
        let cfg = ShieldConfig::from_home(dir.to_path_buf());
        std::fs::create_dir_all(&cfg.config_dir).unwrap();
        let path = cfg.config_dir.join("gate_mode.state");
        let other = dir.join("other");
        std::fs::write(&other, "frozen_sleep:exit_verifying").unwrap();
        std::os::unix::fs::symlink(other, &path).unwrap();
        assert_eq!(GateRuntime::new_for_config(&cfg).current_reason().as_deref(), Some("state_corrupt"));
        std::fs::remove_file(&path).unwrap();
        std::fs::write(path, format!("frozen_sleep:exit_verifying{}", " ".repeat(16384))).unwrap();
        assert_eq!(GateRuntime::new_for_config(&cfg).current_reason().as_deref(), Some("state_corrupt"));
    }

    #[tokio::test]
    async fn rapid_switch_shutdown_before_first_accept_is_sticky() {
        let (_, rt, srv) = spawn_gate_for_test("shutdown").await;
        rt.trigger_shutdown();
        tokio::time::timeout(Duration::from_secs(1), srv).await.expect("shutdown lost").unwrap();
    }

    #[tokio::test]
    async fn rapid_switch_cancels_incomplete_handshake_even_after_reopen() {
        let (port, rt, srv) = spawn_gate_for_test("half").await;
        let mut c = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        c.write_all(&[5, 1, 0]).await.unwrap();
        let mut greeting = [0; 2];
        c.read_exact(&mut greeting).await.unwrap();
        assert_eq!(greeting, [5, 0]);
        rt.set_mode(GateMode::FrozenSleep, Some("exit_verifying".into()));
        rt.set_mode(GateMode::Open, None);
        let closed = tokio::time::timeout(Duration::from_millis(500), c.read(&mut greeting)).await;
        assert!(matches!(closed, Ok(Ok(0)) | Ok(Err(_))), "a pre-cut handshake survived");
        rt.trigger_shutdown();
        srv.await.unwrap();
    }

    #[tokio::test]
    async fn rapid_switch_releases_queued_verification_before_lock_is_free() {
        let rt = GateRuntime::new(17897, 7897, true);
        let cfg = ShieldConfig::from_home(std::env::temp_dir().join("shield-queued-verification"));
        rt.set_verifier(Arc::new(crate::gate_supervisor::GateVerifierConfig::live(cfg)));
        rt.anomaly().request_reverify();
        let _held = rt.pre_connect_lock().lock().await;
        let old = rt.current_mode_seq();
        let pending = crate::gate_sentinel::fence_claude_pre_connect(&rt, 7897);
        tokio::pin!(pending);
        assert!(tokio::time::timeout(Duration::from_millis(100), &mut pending).await.is_err());
        rt.set_mode(GateMode::FrozenSleep, Some("system_sleep".into()));
        rt.set_mode(GateMode::Open, None);
        rt.anomaly().request_reverify();
        assert!(!rt.mark_verified_if_open(old));
        assert!(rt.anomaly().needs_pre_connect_fence());
        assert!(!tokio::time::timeout(Duration::from_millis(500), pending).await.expect("queued request survived cut"));
    }

    #[tokio::test]
    async fn rapid_switch_cut_beats_a_ready_write() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = TcpStream::connect(l.local_addr().unwrap()).await.unwrap();
        let (_server, _) = l.accept().await.unwrap();
        client.writable().await.unwrap();
        for _ in 0..64 {
            let (tx, mut rx) = watch::channel(0);
            tx.send(1).unwrap();
            let result = write_all_or_cut(&mut client, b"x", &mut rx, Duration::from_secs(1)).await;
            assert_eq!(result, Err(true));
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn vpn_requires_a_verified_route_before_forwarding() {
        let rt = GateRuntime::new(17897, 7897, true);
        assert!(!rt.try_open_auto_async(Some(0), None).await.unwrap());
        assert_eq!(rt.fast_control().1, 7897);
        assert!(rt.connect_selected(0, "example.invalid", 443).await.is_err());
        let stale = [("utun999999".to_owned(), vec![Ipv4Addr::LOCALHOST])].into_iter().collect();
        assert!(crate::vpn::dial("example.invalid", 443, Duration::from_secs(1), stale).await.is_err());
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn vpn_ipc_reload_keeps_zero_and_cuts_old_listener() {
        let (_, rt, srv, socket) = spawn_gate_with_socket("vpn-reload").await;
        let old = rt.current_mode_seq();
        let response = tokio::task::spawn_blocking(move || {
            crate::gate_ipc::ipc_roundtrip(&socket, &GateControlRequest {
                cmd: "reload".into(), reason: None, upstream_port: Some(0),
                telemetry_block_enabled: Some(true), observed_exit_ip: None,
            }).unwrap()
        }).await.unwrap();
        assert!(response.ok);
        assert_eq!(response.status.upstream_port, 0);
        assert_ne!(response.status.mode, "open");
        assert!(!rt.try_open_checked_async(Some(old), true, None, None).await.unwrap());
        rt.trigger_shutdown();
        srv.await.unwrap();
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn vpn_restore_rejects_stale_loopback_before_probing() {
        let dir = crate::TestTempPath(std::env::temp_dir().join(format!("cs-vpn-{}", std::process::id())));
        let cfg = ShieldConfig::from_home(dir.to_path_buf());
        std::fs::create_dir_all(&cfg.config_dir).unwrap();
        std::fs::write(cfg.config_dir.join("proxy_port"), "0").unwrap();
        let verifier = crate::gate_supervisor::GateVerifierConfig::live(cfg);
        assert_eq!(verifier.fresh_config().proxy_port, 0);
        let failure = crate::gate_supervisor::verify_exit_for_restore(&verifier, 7897).await.err().unwrap();
        assert_eq!(failure.reason, "network_unverified");
    }

    #[tokio::test]
    async fn rapid_switch_reload_closes_before_rebinding_and_invalidates_inflight_open() {
        let (_, rt, srv, socket) = spawn_gate_with_socket("reload").await;
        let old = rt.current_mode_seq();
        let new_port = spawn_mock_upstream_proxy().await;
        let response = tokio::task::spawn_blocking(move || {
            crate::gate_ipc::ipc_roundtrip(&socket, &GateControlRequest {
                cmd: "reload".into(), reason: None, upstream_port: Some(new_port),
                telemetry_block_enabled: Some(true), observed_exit_ip: None,
            }).unwrap()
        }).await.unwrap();
        assert!(response.ok);
        assert_eq!(response.status.upstream_port, new_port);
        assert_ne!(response.status.mode, "open", "new port is not verified yet");
        assert!(!rt.try_open_checked_async(Some(old), true, None, None).await.unwrap());
        rt.trigger_shutdown();
        srv.await.unwrap();
    }

    #[tokio::test]
    async fn rapid_switch_rebind_stops_old_traffic_before_network_check() {
        let dir = crate::TestTempPath(std::env::temp_dir().join(format!("cs-port-{}", std::process::id())));
        let cfg = ShieldConfig::from_home(dir.to_path_buf());
        let pending = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = pending.local_addr().unwrap().port();
        std::fs::create_dir_all(&cfg.config_dir).unwrap();
        std::fs::write(cfg.config_dir.join("expected_ip"), "192.0.2.4").unwrap();
        std::fs::write(cfg.config_dir.join("proxy_port"), port.to_string()).unwrap();
        let rt = GateRuntime::new(17897, 7897, true);
        let mut verifier = crate::gate_supervisor::GateVerifierConfig::live(cfg);
        verifier.trace_url_override = Some("http://probe.invalid/trace".into());
        rt.set_verifier(Arc::new(verifier));
        let check = crate::gate_supervisor::verify_before_ipc_open(&rt, Some(port), false);
        tokio::pin!(check);
        tokio::select! {
            _ = &mut check => panic!("probe should still be pending"),
            _ = pending.accept() => assert!(!rt.fast_control().0.is_open()),
        }
    }

    #[tokio::test]
    async fn rapid_switch_late_observation_cannot_replace_a_newer_trip() {
        let rt = GateRuntime::new(17897, 7897, true);
        rt.set_mode(GateMode::TrippedDrift, Some("offline".into()));
        crate::gate_supervisor::spawn_post_trip_audit(Arc::clone(&rt), rt.current_mode_seq(), Some("offline".into()), Some("192.0.2.1".into()));
        rt.cut_checked_with_observed(GateMode::TrippedDrift, Some("ip_drift".into()), None, None, true, Some("192.0.2.2".into())).await.unwrap();
        assert_eq!(rt.status_brief().observed_exit_ip.as_deref(), Some("192.0.2.2"));
    }

    #[tokio::test]
    async fn http_connect_tunnel_forwards_blocks_telemetry_and_cuts_in_zero_ms() {
        let (gate_port, rt, srv) = spawn_gate_for_test("connect").await;

        let mut t = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        t.write_all(b"CONNECT statsig.anthropic.com:443 HTTP/1.1\r\nHost: statsig.anthropic.com:443\r\n\r\n").await.unwrap();
        let mut resp = [0u8; 256];
        let n = t.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("403 Forbidden"));

        let mut lp = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        let req = format!("CONNECT 127.0.0.1:{} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", gate_port, gate_port);
        lp.write_all(req.as_bytes()).await.unwrap();
        let n = lp.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("403 Forbidden"));

        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        c.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n").await.unwrap();
        let n = c.read(&mut resp).await.unwrap();
        assert!(String::from_utf8_lossy(&resp[..n]).contains("200 Connection Established"));

        c.write_all(b"ping-claude").await.unwrap();
        let mut echo = [0u8; 32];
        let m = c.read(&mut echo).await.unwrap();
        assert_eq!(&echo[..m], b"ping-claude");
        rt.set_mode(GateMode::TrippedDrift, Some("ip_drift".to_string()));
        let cut_res = tokio::time::timeout(Duration::from_millis(250), c.read(&mut echo)).await;
        assert!(matches!(cut_res, Ok(Ok(0)) | Ok(Err(_))));
        rt.trigger_shutdown();
        let _ = srv.await;
    }

    #[tokio::test]
    async fn socks5_blocks_crlf_smuggling_and_forwards_clean_domains() {
        let (gate_port, rt, srv) = spawn_gate_for_test("socks5").await;
        let (mut mrep, mut srep) = ([0u8; 2], [0u8; 10]);

        let mut bad = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        bad.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        bad.read_exact(&mut mrep).await.unwrap();
        let smuggled = b"evil.com\r\nX-Smuggle: 1";
        let mut req = vec![0x05, 0x01, 0x00, 0x03, smuggled.len() as u8];
        req.extend_from_slice(smuggled);
        req.extend_from_slice(&443u16.to_be_bytes());
        bad.write_all(&req).await.unwrap();
        bad.read_exact(&mut srep).await.unwrap();
        assert_eq!(srep[1], 0x02);

        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        c.write_all(&[0x05, 0x01, 0x00]).await.unwrap();
        c.read_exact(&mut mrep).await.unwrap();
        let dom = b"claude.ai";
        let mut req = vec![0x05, 0x01, 0x00, 0x03, dom.len() as u8];
        req.extend_from_slice(dom);
        req.extend_from_slice(&443u16.to_be_bytes());
        c.write_all(&req).await.unwrap();
        c.read_exact(&mut srep).await.unwrap();
        assert_eq!(srep[1], 0x00);

        rt.trigger_shutdown();
        let _ = srv.await;
    }

    #[tokio::test]
    async fn both_tunnel_handshakes_forward_early_bytes_in_order() {
        let (gate_port, rt, srv) = spawn_gate_for_test("early").await;
        let cases: &[(&[u8], &[u8])] = &[
            (b"CONNECT example.org:443 HTTP/1.1\r\nHost: example.org:443\r\n\r\nfirst",
             b"HTTP/1.1 200 Connection Established\r\n\r\nfirst"),
            (b"\x05\x01\x00\x05\x01\x00\x03\x0bexample.org\x01\xbbfirst",
             b"\x05\x00\x05\x00\x00\x01\x00\x00\x00\x00\x00\x00first"),
        ];
        for &(request, expected) in cases {
            let mut client = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
            client.write_all(request).await.unwrap();
            let mut reply = vec![0; expected.len()];
            tokio::time::timeout(Duration::from_secs(2), client.read_exact(&mut reply))
                .await.expect("handshake or first payload timed out").unwrap();
            assert_eq!(reply, expected);
        }
        assert_eq!(rt.status_brief().total_allowed, 2);
        rt.trigger_shutdown();
        srv.await.unwrap();
    }

    #[tokio::test]
    async fn open_fails_closed_when_mode_persistence_fails() {
        let dir = crate::TestTempPath(std::env::temp_dir().join(format!(
            "claude-shield-gate-persist-err-{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        )));
        std::fs::create_dir_all(&dir).unwrap();
        let blocked_state_path = dir.join("mode_as_dir");
        std::fs::create_dir_all(&blocked_state_path).unwrap();

        let rt = GateRuntime::new_with_state(18080, 7897, true, GateMode::TrippedDrift, Some("ip_drift".into()), Some(blocked_state_path));
        let res = rt.set_mode_async(GateMode::Open, None).await;
        assert!(res.is_err());
        assert_eq!(rt.status().mode, "tripped_drift");
    }

    #[tokio::test]
    async fn switch_ipc_cannot_override_a_new_manual_pause_or_another_owner() {
        let (_, rt, srv, sock_path) = spawn_gate_with_socket("owned").await;
        let send = |cmd: &'static str, owner: &'static str| {
            let path = sock_path.clone();
            tokio::task::spawn_blocking(move || {
                crate::gate_ipc::ipc_roundtrip(&path, &GateControlRequest {
                    cmd: cmd.into(), reason: Some(owner.into()), upstream_port: None,
                    telemetry_block_enabled: None, observed_exit_ip: None,
                }).unwrap()
            })
        };
        for owner in ["node_switch", "space_switch", "space_purify"] {
            assert!(!send("trip_switch", owner).await.unwrap().ok);
            assert!(send("pause_switch", owner).await.unwrap().ok);
            assert!(!send("open_switch", "space_probe").await.unwrap().ok);
            assert!(!send("resume_manual", "space_switch").await.unwrap().ok);
            assert!(!send("trip_switch", "space_probe").await.unwrap().ok);
            assert!(send("open_switch", owner).await.unwrap().ok);
            assert!(send("pause_switch", owner).await.unwrap().ok);
            let seq = rt.owned_pause_seq(owner).unwrap();
            assert!(send("pause", "manual_pause").await.unwrap().ok);
            assert!(!rt.try_open_checked_async(Some(seq), false, None, None).await.unwrap());
            for cmd in ["trip_switch", "open_switch", "pause_switch"] {
                let denied = send(cmd, owner).await.unwrap();
                assert!(!denied.ok);
                assert_eq!(denied.status.reason.as_deref(), Some("manual_pause"));
            }
            assert!(send("resume", "manual").await.unwrap().ok);
        }
        rt.trigger_shutdown();
        let _ = srv.await;
    }

    #[tokio::test]
    async fn open_auto_ipc_refuses_paused_gate_but_reopens_tripped_gate() {
        let (_gate_port, rt, srv, sock_path) = spawn_gate_with_socket("open-auto").await;
        let send_cmd = |cmd: &str| {
            let p = sock_path.clone();
            let c = cmd.to_string();
            tokio::task::spawn_blocking(move || {
                crate::gate_ipc::ipc_roundtrip(
                    &p,
                    &GateControlRequest {
                        cmd: c,
                        reason: None,
                        upstream_port: None,
                        telemetry_block_enabled: None,
                        observed_exit_ip: None,
                    },
                )
            })
        };

        let paused = send_cmd("pause").await.unwrap().unwrap();
        assert!(paused.ok);
        assert_eq!(paused.status.mode, "paused");

        let manual = send_cmd("verify_now").await.unwrap().unwrap();
        assert!(!manual.ok);
        assert_eq!(manual.status.mode, "paused");

        let denied = send_cmd("open_auto").await.unwrap().unwrap();
        assert!(!denied.ok);
        assert_eq!(denied.status.mode, "paused");

        let tripped = send_cmd("trip").await.unwrap().unwrap();
        assert!(tripped.ok);
        assert_eq!(tripped.status.mode, "tripped_drift");

        let reopened = send_cmd("open_auto").await.unwrap().unwrap();
        assert!(reopened.ok);
        assert_eq!(reopened.status.mode, "open");
        assert!(send_cmd("freeze_if_open").await.unwrap().unwrap().ok);
        let manual = send_cmd("verify_now").await.unwrap().unwrap();
        assert!(manual.ok);
        assert_eq!(manual.status.mode, "open");
        assert_eq!(reopened.status.core_version.as_deref(), Some(env!("CARGO_PKG_VERSION")));

        rt.trigger_shutdown();
        let _ = srv.await;
    }

    #[tokio::test]
    async fn cut_checked_and_if_open_ipc_do_not_clobber_paused_or_stale_seq() {
        let (_gate_port, rt, srv, sock_path) = spawn_gate_with_socket("if-open").await;
        let open_seq = rt.current_mode_seq();
        let send = |cmd: &'static str, reason: &'static str| {
            let p = sock_path.clone();
            tokio::task::spawn_blocking(move || {
                crate::gate_ipc::ipc_roundtrip(
                    &p,
                    &GateControlRequest {
                        cmd: cmd.into(),
                        reason: Some(reason.into()),
                        upstream_port: None,
                        telemetry_block_enabled: None,
                        observed_exit_ip: None,
                    },
                )
                .unwrap()
            })
        };

        assert!(send("pause_switch", "space_switch").await.unwrap().ok);
        // Stale supervisor seq or automatic *_if_open must never overwrite active Paused switch.
        assert!(!rt.cut_checked(GateMode::TrippedDrift, Some("route_changed".into()), None, Some(open_seq), true).await.unwrap());
        assert!(!send("trip_if_open", "ip_drift").await.unwrap().ok);
        assert!(!send("freeze_if_open", "exit_verifying").await.unwrap().ok);
        assert_eq!(rt.status_brief().mode, "paused");
        assert!(rt.owned_pause_seq("space_switch").is_some());

        // Switching back to Open allows *_if_open to trip atomically.
        assert!(send("open_switch", "space_switch").await.unwrap().ok);
        assert!(send("trip_if_open", "ip_drift").await.unwrap().ok);
        assert_eq!(rt.status_brief().mode, "tripped_drift");

        rt.trigger_shutdown();
        let _ = srv.await;
    }

    #[tokio::test]
    async fn claude_host_local_backend_error_increments_upstream_errors_once() {
        let (gate_port, rt, srv, _sock_path) = spawn_gate_with_socket("ue").await;
        let dead = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dead_port = dead.local_addr().unwrap().port();
        drop(dead);
        rt.reload_policy(Some(dead_port), None);
        let mut c = TcpStream::connect(("127.0.0.1", gate_port)).await.unwrap();
        c.write_all(b"CONNECT api.anthropic.com:443 HTTP/1.1\r\nHost: api.anthropic.com:443\r\n\r\n").await.unwrap();
        let mut buf = [0u8; 256];
        let _ = c.read(&mut buf).await;
        assert_eq!(rt.status_brief().upstream_errors, 1);
        rt.trigger_shutdown();
        let _ = srv.await;
    }
}
