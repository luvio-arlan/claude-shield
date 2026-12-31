#[cfg(test)]
mod suite {
    use super::super::*;

    #[test]
    fn idle_polling_cannot_round_the_heartbeat_up_to_the_lease_expiry() {
        let poll = Duration::from_secs(1);
        let mut age = Duration::from_millis(550);
        for expected in [4000, 4000, 1450] {
            let wait = supervisor_wait(poll, true, 0, false, Some(age));
            assert_eq!(wait, Duration::from_millis(expected));
            age += wait;
        }
        assert_eq!(age, IDLE_HEARTBEAT_INTERVAL);
        assert!(age < crate::exit_lease::FAST_VERIFY_LEASE_TTL);
        assert_eq!(supervisor_wait(poll, true, 0, false, Some(age)), Duration::ZERO);
        assert_eq!(supervisor_wait(poll, true, 1, true, None), Duration::from_millis(250));
        assert_eq!(supervisor_wait(poll, true, 0, true, Some(Duration::from_millis(2750))), Duration::from_millis(250));
        assert_eq!(supervisor_wait(poll, false, 0, false, None), poll);
    }

    #[tokio::test]
    async fn rapid_switch_probe_must_use_a_new_transport_and_reject_redirects() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let serve = tokio::spawn(async move {
            for n in 1..=4 {
                let (mut socket, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut buf = [0; 1024];
                    while matches!(socket.read(&mut buf).await, Ok(b) if b > 0) {
                        let reply = if n == 3 && !String::from_utf8_lossy(&buf).contains("/next") {
                            "HTTP/1.1 302 Found\r\nLocation: http://probe.invalid/next\r\nContent-Length: 0\r\n\r\n".into()
                        } else {
                            format!("HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n192.0.2.{n}")
                        };
                        if socket.write_all(reply.as_bytes()).await.is_err() { break; }
                    }
                });
            }
        });
        let client = build_warm_proxy_client(port, Duration::from_secs(1)).unwrap();
        let probe = || fetch_trace(&client, Some("http://probe.invalid/trace"), &[], Instant::now() + Duration::from_secs(1));
        assert_eq!(probe().await.unwrap().0, "192.0.2.1");
        assert_eq!(probe().await.unwrap().0, "192.0.2.2", "pooled sockets can remain on an old route indefinitely");
        assert!(probe().await.is_none());
        let cfg = crate::config::ShieldConfig::from_home(std::env::temp_dir());
        let mut verifier = GateVerifierConfig::live(cfg);
        verifier.trace_url_override = Some("http://probe.invalid/trace".into());
        let mut pool = SentinelProbePool::new(port);
        let verdict = pool.verify_live(&verifier, port, "192.0.2.4", false, None).await;
        assert!(matches!(verdict, SentinelVerdict::Trip { .. }), "a matching IP without region proof is insufficient");
        serve.abort();
    }

    #[test]
    fn anomaly_tracker_cuts_on_abrupt_reset_or_synchronized_wave_only() {
        let tracker = UpstreamAnomalyTracker::new();
        tracker.last_verified_ms.store(u64::MAX, Ordering::Release);
        assert!(tracker.needs_pre_connect_fence(), "clock rollback must require fresh verification");
        tracker.mark_exit_verified();
        assert!(!tracker.needs_pre_connect_fence());
        assert!(!tracker.record_upstream_anomaly(false), "single clean EOF must not false-trip");
        assert!(tracker.take_reverify_requested(), "single EOF still requests immediate exit reverify");
        assert!(tracker.record_upstream_anomaly(false), "second drop inside 1.5s wave must cut");
        tracker.reset();
        assert!(tracker.record_upstream_anomaly(true), "explicit upstream TCP RST must cut immediately");
    }

    #[test]
    fn flap_guard_latches_after_three_protective_trips_and_ignores_sleep_pause() {
        let (fg, t0) = (FlapGuard::new(), Instant::now());
        for r in ["system_sleep", "manual_pause", "space_switch"] {
            assert!(!fg.record_trip_at(Some(r), t0));
        }
        assert!(fg.auto_reopen_cooldown_at(t0).is_none());
        assert!(!fg.record_trip_at(Some("backend_restart"), t0));
        assert!(!fg.record_trip_at(Some("transit_hop"), t0 + Duration::from_secs(10)));
        assert!(fg.record_trip_at(Some("ip_drift"), t0 + Duration::from_secs(20)));
        assert!(fg.auto_reopen_cooldown_at(t0 + Duration::from_secs(25)).is_some());
        assert!(fg.auto_reopen_cooldown_at(t0 + Duration::from_secs(55)).is_none());
        assert!(fg.record_trip_at(Some("upstream_wave_drop"), t0 + Duration::from_secs(25)));
        fg.clear_cooldown();
        assert!(fg.auto_reopen_cooldown_at(t0 + Duration::from_secs(26)).is_none());
    }

    #[test]
    fn auto_reverify_blocks_premature_open_while_tun_differs() {
        assert!(!direct_tun_compatible("192.220.61.94", Some(&("120.229.199.6".into(), Some("CN".into()), None))));
        assert!(!direct_tun_compatible("192.220.61.94", Some(&("192.220.61.94".into(), Some("CN".into()), None))));
        assert!(direct_tun_compatible("192.220.61.94", Some(&("192.220.61.94".into(), Some("US".into()), None))));
        assert!(direct_tun_compatible("192.220.61.94", None));
    }

    fn trace_fixture() -> GateVerifierConfig {
        let cfg = crate::config::ShieldConfig::from_home(std::env::temp_dir());
        let mut verifier = GateVerifierConfig::live(cfg);
        verifier.trace_url_override = Some("http://probe.invalid/trace".into());
        verifier
    }

    #[tokio::test]
    async fn a_closed_proxy_during_the_heartbeat_is_a_backend_restart() {
        // The route sample saw an actual listener, then it exited before the trace.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut pool = SentinelProbePool::new(port);
        drop(listener);
        for url in ["http://probe.invalid/trace", "https://probe.invalid/trace"] {
            let mut verifier = trace_fixture();
            verifier.trace_url_override = Some(url.into());
            let verdict = pool.verify_live(&verifier, port, "192.0.2.1", false, None).await;
            let SentinelVerdict::Trip { reason, .. } = verdict else { panic!("closed proxy was accepted") };
            assert_eq!(reason, "backend_restart");
        }
    }

    #[tokio::test]
    async fn a_direct_refusal_is_not_a_backend_restart() {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/trace", socket.local_addr().unwrap());
        drop(socket);
        let client = build_warm_direct_client(Duration::from_secs(1)).unwrap();
        let cap = Duration::from_secs(1);
        let deadline = Instant::now() + cap;
        assert_eq!(fetch_trace_body(&client, &url, deadline, cap).await, Err(TraceFailure::ConnectionRefused));
        assert_eq!(fetch_route_trace(&client, Some(&url), &[], deadline, 0).await, Err(TraceFailure::Unavailable));
    }

    #[tokio::test]
    async fn a_live_proxy_returning_an_http_failure_is_not_a_backend_restart() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let serve = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0; 1024];
                assert!(socket.read(&mut buf).await.unwrap() > 0);
                socket.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
            }
            listener
        });
        let mut pool = SentinelProbePool::new(port);
        let verdict = pool.verify_live(&trace_fixture(), port, "192.0.2.1", false, None).await;
        let SentinelVerdict::Trip { reason, .. } = verdict else { panic!("upstream error was accepted") };
        assert_eq!(reason, "offline");
        tokio::time::timeout(Duration::from_secs(2), serve).await.unwrap().unwrap();
    }
}
