//! DNS / ECS leak probe against `edns.ip-api.com` (one probe per channel: proxy + system/TUN).
//!
//! The endpoint answers only after its authoritative nameserver observes the resolver lookup for
//! a never-seen-before random subdomain, so a single answer routinely takes 1.6–6s. Retrying with a
//! fresh nonce restarts that slow chain, so instead of "timeout then retry" we run a **hedged
//! request**: the first lookup stays alive, a second nonce is fired after `HEDGE_AFTER`, and the
//! first valid payload wins inside `TOTAL_BUDGET`. No answer ⇒ "unverified" (never a fake green).

use crate::purity::{fetch_json, DnsProbeInfo};
use crate::purity_score::is_dns_leaked;
use reqwest::Client;
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static EDNS_NONCE_SEQ: AtomicU64 = AtomicU64::new(0);
/// Fire the hedge once the first lookup is past the fast half of the observed latency spread.
const HEDGE_AFTER: Duration = Duration::from_millis(2200);
/// Overall per-channel budget (observed p95 ≈ 5–6s; client hard cap is 8s).
const TOTAL_BUDGET: Duration = Duration::from_millis(7500);

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}

/// `edns.ip-api.com` strictly requires a 32-character `[a-z0-9]{32}` subdomain; shorter labels
/// return HTTP 404. Emit two independent 64-bit SplitMix64 halves (`32` lowercase hex chars)
/// so every probe resolves in a single HTTP hop with zero 404/302 overhead.
pub(crate) fn fresh_edns_url() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = EDNS_NONCE_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = u64::from(std::process::id());
    let hi = splitmix64((nanos as u64) ^ seq.wrapping_mul(0x9e3779b97f4a7c15));
    let lo = splitmix64(((nanos >> 64) as u64) ^ pid.rotate_left(17) ^ hi.wrapping_add(seq));
    format!("https://{hi:016x}{lo:016x}.edns.ip-api.com/json")
}

/// Classify resolver IP, resolver geography, and optional EDNS Client Subnet (ECS) geography
/// using the shared `is_dns_leaked` rules. Shared by Mac/Windows probes and phone check verdicts.
pub(crate) fn classify_edns(
    ip: Option<String>,
    geo: Option<String>,
    ecs_geo: Option<&str>,
) -> Option<(DnsProbeInfo, bool)> {
    let ip = ip.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let geo = geo.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let ecs_geo = ecs_geo.map(str::trim).filter(|s| !s.is_empty());
    if ip.is_none() && geo.is_none() && ecs_geo.is_none() {
        return None;
    }
    let dns_leaked = geo.as_deref().map(is_dns_leaked).unwrap_or(false);
    let ecs_leaked = ecs_geo.map(is_dns_leaked).unwrap_or(false);
    let display_geo = match (geo, ecs_geo) {
        (Some(g), Some(eg)) if ecs_leaked => Some(format!("{} [ECS: {}]", g, eg)),
        (Some(g), _) => Some(g),
        // Resolver geography unseen: a leaking ECS subnet is still a leak, but a clean ECS alone
        // never proves the resolver is overseas — leave `geo` empty so the check stays 未完成.
        (None, Some(eg)) if ecs_leaked => Some(format!("[ECS: {}]", eg)),
        (None, _) => None,
    };
    Some((DnsProbeInfo { ip, geo: display_geo, leaked: dns_leaked || ecs_leaked }, ecs_leaked))
}

/// Parse BOTH `/dns` (recursive resolver) and `/edns` (EDNS Client Subnet) payloads from
/// `edns.ip-api.com` so resolvers forwarding a blocked-region ECS subnet are caught too.
pub(crate) fn parse_edns_response(v: &Value) -> Option<(DnsProbeInfo, bool)> {
    let field = |ptr: &str| {
        v.pointer(ptr)
            .and_then(|x| x.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let ip = field("/dns/ip").map(String::from);
    let geo = field("/dns/geo").map(String::from);
    let ecs_geo = field("/edns/geo");
    classify_edns(ip, geo, ecs_geo)
}

fn unverified() -> (DnsProbeInfo, bool) {
    (DnsProbeInfo { ip: None, geo: None, leaked: false }, false)
}

async fn edns_once(client: &Client) -> Option<(DnsProbeInfo, bool)> {
    let url = fresh_edns_url();
    fetch_json(client, &url)
        .await
        .and_then(|v| parse_edns_response(&v))
        .filter(|(info, ecs)| info.geo.is_some() || info.leaked || *ecs)
}

/// Hedged DNS-leak probe: first valid answer wins; both legs failing or the budget expiring
/// yields an explicit "unverified" result.
pub(crate) async fn probe_edns(client: &Client, stagger_ms: u64) -> (DnsProbeInfo, bool) {
    if stagger_ms > 0 {
        tokio::time::sleep(Duration::from_millis(stagger_ms)).await;
    }
    hedged_first_some(edns_once(client), async {
        tokio::time::sleep(HEDGE_AFTER).await;
        edns_once(client).await
    }, TOTAL_BUDGET)
    .await
    .unwrap_or_else(unverified)
}

/// Race `primary` against a delayed `hedge`; return the first `Some`, or `None` once both legs
/// returned `None` or `budget` elapsed.
async fn hedged_first_some<T>(
    primary: impl std::future::Future<Output = Option<T>>,
    hedge: impl std::future::Future<Output = Option<T>>,
    budget: Duration,
) -> Option<T> {
    let deadline = tokio::time::sleep(budget);
    tokio::pin!(primary, hedge, deadline);
    let (mut primary_done, mut hedge_done) = (false, false);
    while !(primary_done && hedge_done) {
        tokio::select! {
            _ = &mut deadline => return None,
            r = &mut primary, if !primary_done => match r {
                Some(v) => return Some(v),
                None => primary_done = true,
            },
            r = &mut hedge, if !hedge_done => match r {
                Some(v) => return Some(v),
                None => hedge_done = true,
            },
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_edns_url_generates_unique_32_char_hex_subdomains() {
        let u1 = fresh_edns_url();
        let u2 = fresh_edns_url();
        assert_ne!(u1, u2);
        for url in [&u1, &u2] {
            let rest = url
                .strip_prefix("https://")
                .and_then(|s| s.strip_suffix(".edns.ip-api.com/json"))
                .expect("expected edns.ip-api.com URL format");
            assert_eq!(rest.len(), 32, "edns.ip-api.com requires a 32-char nonce");
            assert!(
                rest.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
                "nonce must be lowercase hex"
            );
        }
    }

    #[test]
    fn parse_edns_response_validates_payload_and_detects_dns_and_ecs_leaks() {
        assert!(parse_edns_response(&serde_json::json!({})).is_none());
        let blank = serde_json::json!({ "dns": { "ip": "  ", "geo": "" } });
        assert!(parse_edns_response(&blank).is_none());

        let clean = serde_json::json!({
            "dns": { "ip": "104.22.194.86", "geo": "United States - Cloudflare, Inc." }
        });
        let (info, ecs_leaked) = parse_edns_response(&clean).expect("valid clean edns");
        assert_eq!(info.ip.as_deref(), Some("104.22.194.86"));
        assert!(!info.leaked);
        assert!(!ecs_leaked);

        let leaked = serde_json::json!({
            "dns": { "ip": "202.96.128.86", "geo": "China - China Telecom" }
        });
        assert!(parse_edns_response(&leaked).expect("valid leaked edns").0.leaked);

        // ECS leak: overseas Cloudflare resolver forwarding a China Telecom client subnet
        let ecs_only = serde_json::json!({
            "dns": { "ip": "104.22.194.86", "geo": "United States - Cloudflare, Inc." },
            "edns": { "ip": "114.114.114.0", "geo": "China - China Telecom" }
        });
        let (ecs_info, ecs_flag) = parse_edns_response(&ecs_only).expect("valid ecs leak");
        assert!(ecs_flag);
        assert!(ecs_info.leaked);
        assert!(ecs_info.geo.as_deref().unwrap_or("").contains("ECS:"));

        // Only a clean ECS subnet, no resolver geography: not enough to claim "no DNS leak".
        let ecs_clean_only = serde_json::json!({ "edns": { "ip": "203.0.113.0", "geo": "United States - Example" } });
        let (info, flag) = parse_edns_response(&ecs_clean_only).expect("payload present");
        assert!(!flag && !info.leaked);
        assert!(info.geo.is_none(), "resolver geo unknown must stay unverified");
        // Only a leaking ECS subnet: still a leak, labelled as ECS (bracketed for the title split).
        let ecs_leak_only = serde_json::json!({ "edns": { "ip": "203.0.113.0", "geo": "China - China Telecom" } });
        let (info, flag) = parse_edns_response(&ecs_leak_only).expect("payload present");
        assert!(flag && info.leaked);
        assert!(info.geo.as_deref().unwrap_or("").starts_with("[ECS:"));
    }

    #[tokio::test(start_paused = true)]
    async fn hedge_keeps_slow_primary_alive_and_respects_budget() {
        // Slow primary (4s) must still win — the old 2.5s timeout + fresh-nonce retry lost it.
        let slow_primary = async {
            tokio::time::sleep(Duration::from_millis(4000)).await;
            Some(1)
        };
        let never = std::future::pending::<Option<i32>>();
        assert_eq!(hedged_first_some(slow_primary, never, TOTAL_BUDGET).await, Some(1));

        // Failed primary, hedge answers.
        let hedge = async {
            tokio::time::sleep(HEDGE_AFTER).await;
            Some(2)
        };
        assert_eq!(hedged_first_some(async { None }, hedge, TOTAL_BUDGET).await, Some(2));

        // Both legs fail fast -> None without waiting for the budget.
        let t0 = tokio::time::Instant::now();
        assert_eq!(hedged_first_some(async { None::<i32> }, async { None }, TOTAL_BUDGET).await, None);
        assert!(t0.elapsed() < Duration::from_millis(10));

        // Budget expiry -> None (never a fake answer).
        let late = async {
            tokio::time::sleep(Duration::from_secs(30)).await;
            Some(3)
        };
        assert_eq!(hedged_first_some(late, std::future::pending(), TOTAL_BUDGET).await, None);
    }
}
