#[cfg(test)]
mod tests {
    use crate::probe::{is_connection_fresh, is_valid_ip_str, parse_cf_trace, ChannelProbe, WARM_CONN_TTL};
    use std::time::{Duration, Instant};

    #[tokio::test]
    async fn trace_does_not_follow_redirects_to_another_endpoint() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let url = format!("http://{}/trace", listener.local_addr().unwrap());
        let client = crate::probe::build_direct_v4_client(2).unwrap();
        let server = async {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 1024];
            assert!(socket.read(&mut request).await.unwrap() > 0);
            socket.write_all(b"HTTP/1.1 302 Found\r\nLocation: /other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
        };
        let ((), response) = tokio::join!(server, client.get(&url).send());
        assert_eq!(response.unwrap().status(), reqwest::StatusCode::FOUND);
    }

    #[tokio::test]
    async fn listening_http_proxy_does_not_prove_target_availability() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = crate::probe::configure_h2_client(crate::vpn::client(port).unwrap(), 2).unwrap();
        let server = async {
            for host in ["claude.ai", "claude.com"] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut lines = BufReader::new(&mut socket).lines();
                assert_eq!(lines.next_line().await.unwrap().unwrap(), format!("CONNECT {host}:443 HTTP/1.1"));
                while lines.next_line().await.unwrap().is_some_and(|line| !line.is_empty()) {}
                socket.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await.unwrap();
            }
        };
        let probe = crate::probe::probe_trace_channel_with_provenance(&client, "https://claude.ai/cdn-cgi/trace", false);
        let ((), (trace, primary)) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(server, probe)
        }).await.unwrap();
        assert!(!trace.reachable && !primary);
    }

    #[tokio::test]
    async fn failed_primary_does_not_wait_for_stalled_system_probe() {
        use tokio::net::TcpListener;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let proxy = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let system = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let local = |listener: &TcpListener| crate::vpn::client(listener.local_addr().unwrap().port())
            .unwrap().timeout(Duration::from_secs(10)).build().unwrap();
        let pc = local(&proxy);
        let dc = local(&system);
        let reject_both = async {
            let (stalled, _) = system.accept().await.unwrap();
            for _ in 0..2 {
                let (mut socket, _) = proxy.accept().await.unwrap();
                let mut buf = [0; 2048];
                assert!(socket.read(&mut buf).await.unwrap() > 0);
                socket.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await.unwrap();
            }
            stalled
        };
        let check = crate::service_route::ServiceCheck::new(proxy.local_addr().unwrap().port());
        let (_, (p, t, edge)) = tokio::time::timeout(Duration::from_secs(2), async {
            tokio::join!(reject_both, crate::probe::gate_probe_with_clients(&pc, &dc, &check))
        }).await.expect("a failed proxy should not wait for the system channel");
        assert!(!p.reachable && !t.reachable && !edge.reachable);
    }

    #[test]
    fn connection_freshness_expires_after_warm_ttl() {
        let t0 = Instant::now();
        assert!(!is_connection_fresh(None, t0));
        assert!(is_connection_fresh(Some(t0), t0 + Duration::from_secs(15)));
        assert!(!is_connection_fresh(Some(t0), t0 + WARM_CONN_TTL));
    }

    #[test]
    fn parse_cf_trace_extracts_fields_and_validates_ip() {
        let trace = parse_cf_trace(
            "ip=45.77.12.34\ncolo=LAX\nloc=US\ntls=TLSv1.3\nhttp=http/2\nwarp=off\n",
        );
        assert_eq!(trace.ip, "45.77.12.34");
        assert_eq!(trace.colo.as_deref(), Some("LAX"));
        assert_eq!(trace.loc.as_deref(), Some("US"));
        assert_eq!(trace.tls.as_deref(), Some("TLSv1.3"));
        assert_eq!(trace.http.as_deref(), Some("http/2"));
        assert_eq!(trace.warp.as_deref(), Some("off"));
        assert!(is_valid_ip_str(&trace.ip));
        assert!(is_valid_ip_str("2001:db8::1"));
        assert!(!is_valid_ip_str("45.77.12.34/bad"));
        assert!(!is_valid_ip_str("<html>error</html>"));
        assert_eq!(ChannelProbe::unreachable().ip, "无法连通");
    }

    #[test]
    fn live_trace_budgets_prevent_keepalive_and_single_attempt_starvation() {
        assert!(crate::probe::HTTP2_KEEPALIVE_TIMEOUT < crate::probe::LIVE_TRACE_ATTEMPT_BUDGET);
        assert!(crate::probe::LIVE_TRACE_ATTEMPT_BUDGET * 2 <= crate::probe::LIVE_TRACE_TOTAL_BUDGET);
        assert_eq!(
            crate::probe::live_trace_attempt_timeout(crate::probe::LIVE_TRACE_TOTAL_BUDGET, crate::probe::LIVE_TRACE_ATTEMPT_BUDGET),
            crate::probe::LIVE_TRACE_ATTEMPT_BUDGET
        );
        assert_eq!(
            crate::probe::live_trace_attempt_timeout(Duration::from_millis(500), crate::probe::LIVE_TRACE_ATTEMPT_BUDGET),
            Duration::from_millis(500)
        );
        for primary in ["https://claude.ai/cdn-cgi/trace", "https://1.1.1.1/cdn-cgi/trace"] {
            let cands = crate::probe::trace_url_candidates(primary);
            assert!(cands.iter().all(|u| !u.contains("www.cloudflare.com") && !u.contains("ipify") && !u.contains("ifconfig")));
        }
        assert_eq!(
            crate::probe::trace_url_candidates("https://1.1.1.1/cdn-cgi/trace"),
            ["https://1.1.1.1/cdn-cgi/trace", "https://1.0.0.1/cdn-cgi/trace"]
        );
        assert_eq!(
            crate::probe::trace_url_candidates("https://claude.ai/cdn-cgi/trace"),
            ["https://claude.ai/cdn-cgi/trace", "https://claude.com/cdn-cgi/trace"]
        );
        let cn_leak = ChannelProbe { ip: "114.114.114.114".into(), latency_ms: Some(12), colo: Some("SHA".into()), loc: Some("CN".into()), tls: None, http: None, warp: None, reachable: true };
        assert!(!crate::probe::should_confirm_split_egress_claude(&cn_leak, Some("198.51.100.1")), "banned direct region must never touch claude.ai");
        let split_us = ChannelProbe { ip: "198.51.100.2".into(), loc: Some("US".into()), ..cn_leak };
        assert!(crate::probe::should_confirm_split_egress_claude(&split_us, Some("198.51.100.1")));
        assert!(!crate::probe::should_confirm_split_egress_claude(&split_us, Some("198.51.100.2")));
    }

    #[test]
    fn fallback_trace_answer_never_spoofs_claude_edge_probe() {
        let fallback_proxy = ChannelProbe {
            ip: "45.77.12.34".into(),
            latency_ms: Some(42),
            colo: Some("LAX".into()),
            loc: Some("US".into()),
            tls: Some("TLSv1.3".into()),
            http: Some("http/2".into()),
            warp: Some("off".into()),
            reachable: true,
        };
        let verified_edge = crate::probe::split_primary_edge_probe(&fallback_proxy, true);
        assert!(verified_edge.reachable);
        assert_eq!(verified_edge.ip, "45.77.12.34");

        let unverified_edge = crate::probe::split_primary_edge_probe(&fallback_proxy, false);
        assert!(!unverified_edge.reachable);
        assert_eq!(unverified_edge.ip, "无法连通");
    }
}
