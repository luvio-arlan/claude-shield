//! Service-route evidence. A successful request to one hostname says nothing about
//! another hostname under rule routing. Neither RTT nor a neutral IP echo is proof.
use crate::gate_sentinel::build_warm_proxy_client;
use crate::probe::{fetch_trace_body, is_valid_ip_str, parse_cf_trace, CfTrace, ChannelProbe};
use crate::purity_score::is_region_supported;
use std::time::{Duration, Instant};

pub(crate) const WEB_TRACE: &str = "https://claude.ai/cdn-cgi/trace";
pub(crate) const API_TRACE: &str = "https://api.anthropic.com/cdn-cgi/trace";
const SERVICE_TIMEOUT: Duration = Duration::from_millis(3200);

impl ChannelProbe {
    pub(crate) fn verified_for(&self, expected: &str) -> bool {
        self.reachable && self.ip == expected && self.loc.as_deref().is_some_and(is_region_supported)
    }
}

/// Cloudflare includes the hostname in its trace. Reject ambiguous or misdirected
/// responses, including an HTTP 200 page with unrelated trace fields embedded in it.
pub(crate) fn trace_for_url(body: &str, url: &str) -> Option<CfTrace> {
    let url = reqwest::Url::parse(url).ok()?;
    let mut hosts = body.lines().filter_map(|l| l.strip_prefix("h="));
    if let Some(host) = hosts.next() {
        if !host.eq_ignore_ascii_case(url.host_str()?) || hosts.next().is_some() {
            return None;
        }
    } else if url.scheme() == "https" {
        return None;
    }
    for key in ["ip=", "loc="] {
        if body.lines().filter(|line| line.starts_with(key)).nth(1).is_some() {
            return None;
        }
    }
    let trace = parse_cf_trace(body);
    is_valid_ip_str(&trace.ip).then_some(trace)
}

async fn fresh_service_trace(port: u16, url: &str) -> ChannelProbe {
    let Ok(client) = build_warm_proxy_client(port, SERVICE_TIMEOUT) else {
        return ChannelProbe::unreachable();
    };
    read_service_trace(&client, url).await
}

pub(crate) async fn read_service_trace(client: &reqwest::Client, url: &str) -> ChannelProbe {
    let deadline = Instant::now() + SERVICE_TIMEOUT;
    let Ok((body, _)) = fetch_trace_body(client, url, deadline, SERVICE_TIMEOUT).await else {
        return ChannelProbe::unreachable();
    };
    let Some(t) = trace_for_url(&body, url) else { return ChannelProbe::unreachable() };
    // Never mix a cold handshake into a calibrated RTT series.
    ChannelProbe::from_trace(t, None)
}

/// A neutral proxy sample exposes rule-based routing. It cannot substitute for
/// the web or API trace, nor does a different transit IP alone imply a leak.
pub(crate) async fn probe_proxy_canary(port: u16) -> Option<ChannelProbe> {
    if port == 0 { return None; } // the VPN already has a bound system canary
    Some(fresh_service_trace(port, crate::gate_sentinel::DIRECT_SAFE_TRACE_URL).await)
}

// A positive mismatch is conclusive in either direction. A timeout is not:
// the other path can still supply the specific drift evidence for the audit.
async fn paired_api(
    proxy: impl std::future::Future<Output = ChannelProbe>,
    system: impl std::future::Future<Output = ChannelProbe>,
    expected: &str,
) -> ChannelProbe {
    let checked = |p: ChannelProbe| {
        if p.reachable && p.ip != expected { Err(Box::new(p)) } else { Ok(p) }
    };
    match tokio::try_join!(async { checked(proxy.await) }, async { checked(system.await) }) {
        Err(drift) => *drift,
        Ok((proxy, system)) => api_verdict(proxy, system, expected),
    }
}

// Preserve a confirmed mismatch even when the other path timed out.
fn api_verdict(proxy: ChannelProbe, system: ChannelProbe, expected: &str) -> ChannelProbe {
    if system.reachable && system.ip != expected || proxy.verified_for(expected) { system } else { proxy }
}

#[derive(Debug)]
pub(crate) struct ApiFailure {
    pub reason: &'static str,
    pub observed_ip: Option<String>,
    pub message: String,
}

pub(crate) fn check_api(api: &ChannelProbe, expected: &str) -> Result<(), ApiFailure> {
    if !api.reachable {
        return Err(ApiFailure { reason: "api_unverified", observed_ip: None,
            message: "未能核验 Claude API 出口，请检查分流规则后重试。".into() });
    }
    if api.ip != expected {
        return Err(ApiFailure { reason: "api_drift", observed_ip: Some(api.ip.clone()),
            message: format!("Claude API 出口 {} 与绑定出口 {} 不一致，请检查分流规则。", api.ip, expected) });
    }
    if !api.verified_for(expected) {
        return Err(ApiFailure { reason: "api_unverified", observed_ip: Some(api.ip.clone()),
            message: "Claude API 出口地区未通过核验，请检查线路后重试。".into() });
    }
    Ok(())
}

/// Scoped to a single verification. Only the resolver transport can be shared.
/// A change of tunnel cannot turn a required two-path check into a proxy-only one.
pub(crate) struct ServiceCheck {
    upstream: u16,
    route: crate::vpn::Route,
    #[cfg(target_os = "macos")]
    dns: Option<crate::vpn::ServiceDns>,
}

impl ServiceCheck {
    pub(crate) fn new(upstream: u16) -> Self {
        let route = crate::gate_net_watch::snapshot_utun_ipv4();
        #[cfg(target_os = "macos")]
        let dns = if upstream != 0 && !route.is_empty() {
            crate::vpn::ServiceDns::new(&route)
        } else { None };
        Self {
            upstream, route,
            #[cfg(target_os = "macos")]
            dns,
        }
    }

    pub(crate) fn has_tunnel(&self) -> bool {
        !self.route.is_empty()
    }

    fn current(&self) -> bool {
        if self.route != crate::gate_net_watch::snapshot_utun_ipv4() { return false; }
        #[cfg(target_os = "macos")]
        if self.upstream != 0 && !self.route.is_empty() {
            return self.dns.as_ref().is_some_and(|dns| dns.current(&self.route));
        }
        true
    }

    /// Only the neutral DoH endpoint is eligible for speculation. The warmup
    /// is owned by the calling future and must never hold up a failed check.
    pub(crate) async fn warm_during<F: std::future::Future>(&self, probe: F) -> F::Output {
        #[cfg(target_os = "macos")]
        if let Some(dns) = self.dns.as_ref().filter(|_| self.current()) {
            return overlap(probe, dns.warm()).await;
        }
        probe.await
    }

    pub(crate) async fn confirm_system_web(&self) -> ChannelProbe {
        self.confirm_system_service(WEB_TRACE).await
    }

    async fn confirm_system_service(&self, url: &str) -> ChannelProbe {
        if self.route.is_empty() || !self.current() { return ChannelProbe::unreachable(); }
        let web = if self.upstream == 0 {
            fresh_service_trace(0, url).await
        } else {
            #[cfg(target_os = "macos")]
            let confirmation = match &self.dns {
                Some(dns) => tokio::time::timeout(SERVICE_TIMEOUT,
                    crate::vpn::confirm_default_service(dns, &self.route, url, SERVICE_TIMEOUT)).await.ok().flatten(),
                None => None,
            };
            #[cfg(not(target_os = "macos"))]
            let confirmation = None;
            confirmation.unwrap_or_else(ChannelProbe::unreachable)
        };
        if !self.current() { return ChannelProbe::unreachable(); }
        web
    }

    /// Called only after the primary web and effective system paths are verified.
    pub(crate) async fn probe_api_exit(&self, expected: &str) -> ChannelProbe {
        if !self.current() { return ChannelProbe::unreachable(); }
        let primary = fresh_service_trace(self.upstream, API_TRACE);
        let api = if self.upstream == 0 || self.route.is_empty() {
            primary.await
        } else {
            paired_api(primary, self.confirm_system_service(API_TRACE), expected).await
        };
        if api.verified_for(expected) && !self.current() { return ChannelProbe::unreachable(); }
        api
    }

    /// Test endpoints substitute the live URLs, never the verdict.
    pub(crate) async fn verify_api(&self, expected: &str, override_url: Option<&str>) -> Result<(), ApiFailure> {
        let api = match override_url {
            Some(url) => fresh_service_trace(self.upstream, url).await,
            None => self.probe_api_exit(expected).await,
        };
        check_api(&api, expected)
    }
}

#[cfg(any(target_os = "macos", test))]
async fn overlap<F: std::future::Future>(probe: F, warm: impl std::future::Future<Output = ()>) -> F::Output {
    tokio::pin!(probe);
    tokio::select! {
        biased;
        result = &mut probe => result,
        _ = warm => probe.await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ShieldConfig;
    use crate::gate_sentinel::{SentinelProbePool, SentinelVerdict};
    use crate::gate_supervisor::{verify_exit_for_restore, GateVerifierConfig};
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const BOUND: &str = "192.0.2.1";
    const WEB: &str = "ip=192.0.2.1\nloc=US\ncolo=LAX\n";
    const SPLIT: &str = "ip=198.51.100.2\nloc=US\ncolo=LAX\n";

    fn temp_home() -> crate::TestTempPath {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!("cs-api-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&dir).unwrap();
        crate::TestTempPath(dir)
    }

    #[tokio::test]
    async fn resolver_warmup_never_supplies_or_delays_a_verdict() {
        use std::future::{pending, ready};
        use std::time::Duration;
        let (dropped, signal) = tokio::sync::oneshot::channel::<()>();
        let warm = async move {
            let _hold = dropped;
            pending::<()>().await;
        };
        let failed = async {
            tokio::task::yield_now().await;
            false
        };
        let verdict = tokio::time::timeout(Duration::from_secs(1), overlap(failed, warm)).await;
        assert!(!verdict.unwrap());
        assert!(signal.await.is_err());
        // A completed warmup cannot unblock an unfinished mandatory probe.
        let stalled = overlap(pending::<bool>(), ready(()));
        assert!(tokio::time::timeout(Duration::from_millis(10), stalled).await.is_err());
    }

    #[tokio::test]
    async fn lost_tunnel_cannot_downgrade_to_a_proxy_only_api_check() {
        let proxy = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let mut check = ServiceCheck::new(proxy.local_addr().unwrap().port());
        // This interface is only in the initial snapshot, never on the host.
        check.route.insert("missing".into(), vec!["10.0.0.1".parse().unwrap()]);
        assert!(check.has_tunnel() && !check.current());
        assert!(!check.confirm_system_web().await.reachable);
        let result = check.verify_api(BOUND, None).await.unwrap_err();
        assert_eq!(result.reason, "api_unverified");
        assert!(tokio::time::timeout(Duration::from_millis(10), proxy.accept()).await.is_err());
    }

    #[test]
    fn service_trace_requires_unambiguous_host_and_address() {
        let good = format!("h=api.anthropic.com\n{WEB}");
        assert!(trace_for_url(&good, API_TRACE).is_some());
        assert!(trace_for_url(&good, WEB_TRACE).is_none());
        for wrong in [WEB.into(), format!("{good}h=claude.ai\n"), format!("{good}ip=192.0.2.7\n"),
            format!("{good}loc=CA\n"), "h=api.anthropic.com\nip=invalid\n".into()] {
            assert!(trace_for_url(&wrong, API_TRACE).is_none());
        }
    }

    #[test]
    fn system_service_drift_blocks_even_when_both_canaries_and_proxy_match() {
        let mut good = ChannelProbe::unreachable();
        good.reachable = true;
        good.ip = BOUND.into();
        good.loc = Some("US".into());
        assert!(crate::probe::should_confirm_split_egress_claude_on_route(&good, Some(BOUND), true));
        let mut split = good.clone();
        split.ip = "198.51.100.2".into();
        split.loc = Some("SG".into());
        let home = temp_home();
        let mut cfg = ShieldConfig::from_home(home.to_path_buf());
        cfg.expected_ip = BOUND.into();
        assert!(!crate::evaluate_gate_with_probes(&cfg, good.clone(), split.clone(), good.clone(), 0).ok);
        for (proxy, system) in [(good.clone(), split.clone()), (split.clone(), good.clone()), (ChannelProbe::unreachable(), split)] {
            assert_eq!(check_api(&api_verdict(proxy, system, BOUND), BOUND).unwrap_err().reason, "api_drift");
        }
        assert!(!api_verdict(good.clone(), ChannelProbe::unreachable(), BOUND).reachable);
        assert!(api_verdict(good.clone(), good, BOUND).verified_for(BOUND));
    }

    #[tokio::test]
    async fn confirmed_api_drift_does_not_wait_for_a_stalled_peer() {
        use std::future::{pending, ready};
        let drift = || ChannelProbe { ip: "198.51.100.2".into(), reachable: true, ..ChannelProbe::unreachable() };
        for proxy_first in [true, false] {
            let result = tokio::time::timeout(Duration::from_millis(100), async {
                if proxy_first { paired_api(ready(drift()), pending(), BOUND).await }
                else { paired_api(pending(), ready(drift()), BOUND).await }
            }).await.unwrap();
            assert_eq!(check_api(&result, BOUND).unwrap_err().reason, "api_drift");
        }
        let good = ChannelProbe { ip: BOUND.into(), loc: Some("US".into()), ..drift() };
        let waiting = paired_api(ready(good.clone()), pending(), BOUND);
        assert!(tokio::time::timeout(Duration::from_millis(10), waiting).await.is_err());
        assert!(paired_api(ready(good.clone()), ready(good), BOUND).await.verified_for(BOUND));
    }

    /// Each accepted connection is a separate, fresh trace through the mock upstream.
    /// Give web the bound address on every test and vary only the API response.
    #[tokio::test]
    async fn same_web_different_api_blocks_restore_and_live_connect() {
        let home = temp_home();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let dir = home.join(".config/claude-guard");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("expected_ip"), BOUND).unwrap();
        fs::write(dir.join("proxy_port"), port.to_string()).unwrap();
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        let mut verifier = GateVerifierConfig::live(cfg);
        verifier.trace_url_override = Some("http://probe.invalid/cdn-cgi/trace".into());
        let mut pool = SentinelProbePool::new(port);
        for (body, expected) in [(SPLIT, Some("api_drift")), ("ip=192.0.2.1\n", Some("api_unverified")),
            ("ip=192.0.2.1\nloc=XX\n", Some("api_unverified")), ("no trace", Some("api_unverified")), (WEB, None)] {
            let mock = async {
                for response in [WEB, body, WEB, body] {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let mut buf = [0; 2048];
                    assert!(stream.read(&mut buf).await.unwrap() > 0);
                    let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len());
                    stream.write_all(reply.as_bytes()).await.unwrap();
                }
            };
            let checks = async {
                let restored = verify_exit_for_restore(&verifier, port).await;
                assert_eq!(restored.as_ref().err().map(|e| e.reason), expected);
                let live = pool.verify_live(&verifier, port, BOUND, false, None).await;
                match live {
                    SentinelVerdict::Trip { reason, observed_ip } => {
                        assert_eq!(Some(reason), expected);
                        if body == SPLIT { assert_eq!(observed_ip.as_deref(), Some("198.51.100.2")); }
                    }
                    SentinelVerdict::Ok { .. } => assert_eq!(expected, None),
                }
            };
            tokio::time::timeout(Duration::from_secs(5), async { tokio::join!(mock, checks) }).await.unwrap();
        }
    }
}
