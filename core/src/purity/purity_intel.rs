use reqwest::Client;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const BROWSER_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ScamalyticsInfo {
    pub score: Option<u64>,
    pub is_blacklisted_external: bool,
    pub is_vpn: bool,
    pub is_tor: bool,
    pub is_server: bool,
    pub is_proxy: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct CachedPhase2Intel {
    pub scamalytics: Option<ScamalyticsInfo>,
    pub proxycheck: Option<Value>,
    pub ipapi: Option<Value>,
    pub ipinfo: Option<Value>,
    pub ipwho: Option<Value>,
    pub ipapi_is: Option<Value>,
    pub ipquery: Option<Value>,
    pub cached_at: Instant,
}

const INTEL_CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const CIRCUIT_OPEN_TTL: Duration = Duration::from_secs(10 * 60);

fn intel_cache() -> &'static Mutex<HashMap<String, CachedPhase2Intel>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedPhase2Intel>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn provider_circuit_breakers() -> &'static Mutex<HashMap<&'static str, Instant>> {
    static CB: OnceLock<Mutex<HashMap<&'static str, Instant>>> = OnceLock::new();
    CB.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn is_provider_circuit_open(provider: &'static str) -> bool {
    provider_circuit_breakers()
        .lock()
        .ok()
        .and_then(|g| g.get(provider).map(|t| t.elapsed() < CIRCUIT_OPEN_TTL))
        .unwrap_or(false)
}

pub(crate) fn trip_provider_circuit(provider: &'static str) {
    if let Ok(mut g) = provider_circuit_breakers().lock() {
        g.insert(provider, Instant::now());
    }
}

pub(crate) fn get_cached_phase2_intel(exit_ip: &str) -> Option<CachedPhase2Intel> {
    let g = intel_cache().lock().ok()?;
    let entry = g.get(exit_ip)?;
    (entry.cached_at.elapsed() < INTEL_CACHE_TTL).then(|| entry.clone())
}

/// Only cache Phase-2 intel when it is complete enough to avoid pinning a transient wake-up /
/// single-source blip for 15 minutes: require >= 2 GeoIP voters (or >= 1 when >= 2 geo breakers
/// are open) AND >= 2 fraud engines (or >= 1 when >= 2 fraud breakers are open).
pub(crate) fn is_phase2_cacheable(intel: &CachedPhase2Intel) -> bool {
    let geo_hits = usize::from(intel.ipinfo.as_ref().and_then(crate::geo_vote::parse_ipinfo).is_some())
        + usize::from(intel.ipwho.as_ref().and_then(crate::geo_vote::parse_ipwho).is_some())
        + usize::from(intel.ipapi_is.as_ref().and_then(crate::geo_vote::parse_ipapi_is).is_some())
        + usize::from(intel.ipquery.as_ref().and_then(crate::geo_vote::parse_ipquery).is_some())
        + usize::from(intel.ipapi.as_ref().and_then(crate::geo_vote::parse_ipapi_com).is_some());
    let open_geo_breakers = usize::from(is_provider_circuit_open("ipinfo") && is_provider_circuit_open("ipinfo_json"))
        + usize::from(is_provider_circuit_open("ipwho"))
        + usize::from(is_provider_circuit_open("ipapi_is"))
        + usize::from(is_provider_circuit_open("ipquery"))
        + usize::from(is_provider_circuit_open("ipapi"));
    let min_geo = if open_geo_breakers >= 3 { 1 } else { 2 };
    if geo_hits < min_geo {
        return false;
    }
    let pc_valid = intel.proxycheck.as_ref().is_some_and(|v| {
        v.get("status").and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case("ok"))
    });
    let iq_valid = intel.ipquery.as_ref().is_some_and(|v| {
        v.pointer("/risk/risk_score").and_then(Value::as_u64).is_some()
    });
    let fraud_hits = usize::from(intel.scamalytics.as_ref().is_some_and(|s| s.score.is_some()))
        + usize::from(pc_valid)
        + usize::from(iq_valid);
    let open_breakers = usize::from(is_provider_circuit_open("scamalytics"))
        + usize::from(is_provider_circuit_open("proxycheck"))
        + usize::from(is_provider_circuit_open("ipquery"));
    let min_hits = if open_breakers >= 2 { 1 } else { 2 };
    fraud_hits >= min_hits
}

fn evict_oldest_intel_entry(map: &mut HashMap<String, CachedPhase2Intel>) -> bool {
    let oldest = map.iter().min_by_key(|(_, v)| v.cached_at).map(|(k, _)| k.to_owned());
    match oldest {
        Some(k) => map.remove(&k).is_some(),
        None => false,
    }
}

pub(crate) fn put_cached_phase2_intel(exit_ip: &str, entry: CachedPhase2Intel) {
    const MAX_INTEL_CACHE: usize = 32;
    if let Ok(mut g) = intel_cache().lock() {
        if g.len() >= 16 {
            g.retain(|_, v| v.cached_at.elapsed() < INTEL_CACHE_TTL);
        }
        while g.len() >= MAX_INTEL_CACHE {
            if !evict_oldest_intel_entry(&mut g) {
                break;
            }
        }
        g.insert(exit_ip.to_string(), entry);
    }
}

fn extract_json_u64_field(blob: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{}\"", key);
    let idx = blob.find(&needle)?;
    let after = &blob[idx + needle.len()..];
    let colon = after.find(':')?;
    let rest = after[colon + 1..].trim_start();
    let trimmed = rest.strip_prefix('"').unwrap_or(rest);
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u64>().ok()
}

fn extract_json_bool_field(blob: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{}\"", key);
    let idx = blob.find(&needle)?;
    let after = &blob[idx + needle.len()..];
    let colon = after.find(':')?;
    let rest = after[colon + 1..].trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn extract_scamalytics_table_yes(html: &str, label: &str) -> bool {
    let needle = format!("{}</th>", label);
    let Some(idx) = html.find(&needle) else {
        return false;
    };
    let rest = &html[idx + needle.len()..];
    let Some(td_start) = rest.find("<td") else {
        return false;
    };
    let after_td = &rest[td_start..];
    let Some(td_end) = after_td.find("</td>") else {
        return false;
    };
    let cell = &after_td[..td_end];
    let mut plain = String::with_capacity(16);
    let mut in_tag = false;
    for ch in cell.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => plain.push(ch),
            _ => {}
        }
    }
    plain.trim().eq_ignore_ascii_case("yes")
}

pub(crate) fn parse_scamalytics_html(html: &str) -> Option<ScamalyticsInfo> {
    let pre_block = html.find("<pre").and_then(|start| {
        let after = &html[start..];
        let gt = after.find('>')?;
        let body = &after[gt + 1..];
        let end = body.find("</pre>")?;
        Some(&body[..end])
    });

    let score = pre_block
        .and_then(|b| extract_json_u64_field(b, "score"))
        .or_else(|| {
            let marker = "Fraud Score:";
            let idx = html.find(marker)?;
            let rest = html[idx + marker.len()..].trim_start();
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().ok()
        })
        .map(|s| s.min(100));

    let is_blacklisted_external = pre_block
        .and_then(|b| extract_json_bool_field(b, "is_blacklisted_external"))
        .unwrap_or(false);
    let is_vpn = extract_scamalytics_table_yes(html, "Anonymizing VPN");
    let is_tor = extract_scamalytics_table_yes(html, "Tor Exit Node");
    let is_server = extract_scamalytics_table_yes(html, "Server");
    let is_proxy = extract_scamalytics_table_yes(html, "Public Proxy")
        || extract_scamalytics_table_yes(html, "Web Proxy");

    if score.is_none() && !is_blacklisted_external && !is_vpn && !is_tor && !is_proxy {
        return None;
    }

    Some(ScamalyticsInfo {
        score,
        is_blacklisted_external,
        is_vpn,
        is_tor,
        is_server,
        is_proxy,
    })
}

pub(crate) async fn fetch_scamalytics(client: &Client, ip: &str) -> Option<ScamalyticsInfo> {
    if is_provider_circuit_open("scamalytics") {
        return None;
    }
    let url = format!("https://scamalytics.com/ip/{}", ip);
    let resp = client
        .get(&url)
        .header("User-Agent", BROWSER_UA)
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await
        .ok()?;
    let status = resp.status().as_u16();
    if status == 429 || status == 403 {
        trip_provider_circuit("scamalytics");
        return None;
    }
    if !resp.status().is_success() {
        return None;
    }
    let html = crate::probe::read_bounded_text(resp, crate::probe::MAX_INTEL_BODY_BYTES).await?;
    let parsed = parse_scamalytics_html(&html);
    if parsed.is_none() && (html.contains("Just a moment") || html.contains("cf-challenge")) {
        trip_provider_circuit("scamalytics");
    }
    parsed
}

#[derive(Debug, Clone, Default)]
pub(crate) struct IpClassificationInput<'a> {
    pub ippure_res: bool,
    pub pc_proxy: bool,
    pub pc_type: &'a str,
    pub ipapi_hosting: bool,
    pub ipapi_proxy: bool,
    pub ipapi_mobile: bool,
    pub info_asn_type: &'a str,
    pub info_company_type: &'a str,
    pub info_vpn: bool,
    pub info_proxy: bool,
    pub info_relay: bool,
    pub info_tor: bool,
    pub info_hosting: bool,
    pub ipwho_conn_type: &'a str,
    pub ipapi_is_asn_type: &'a str,
    pub ipapi_is_company_type: &'a str,
    pub ipapi_is_datacenter: bool,
    pub ipapi_is_vpn: bool,
    pub ipapi_is_proxy: bool,
    pub ipapi_is_tor: bool,
    pub ipquery_vpn: bool,
    pub ipquery_proxy: bool,
    pub ipquery_tor: bool,
    pub ipquery_datacenter: bool,
    pub ipquery_mobile: bool,
    pub scamalytics_vpn: bool,
    pub scamalytics_proxy: bool,
    pub scamalytics_tor: bool,
    pub scamalytics_server: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IpProfile {
    pub is_tor: bool,
    pub is_proxy_or_vpn: bool,
    pub is_hosting: bool,
    pub is_residential: bool,
    pub ip_type: String,
}

/// Multi-source weighted consensus IP classifier:
/// - Fail-safe OR for Tor / VPN / Proxy / Relay signals across all intelligence providers.
/// - Weighted voting for Datacenter/Hosting vs Residential/ISP/Mobile so a single mislabeled
///   provider can neither hide a cloud VPS nor falsely flag a clean Tier-1 ISP line.
pub(crate) fn classify_ip_profile(input: &IpClassificationInput<'_>) -> IpProfile {
    let is_tor = input.info_tor || input.ipapi_is_tor || input.ipquery_tor || input.scamalytics_tor;
    let is_proxy_or_vpn = input.pc_proxy
        || input.ipapi_proxy
        || input.info_vpn
        || input.info_proxy
        || input.info_relay
        || input.ipapi_is_vpn
        || input.ipapi_is_proxy
        || input.ipquery_vpn
        || input.ipquery_proxy
        || input.scamalytics_vpn
        || input.scamalytics_proxy;
    let is_mobile = input.ipapi_mobile || input.ipquery_mobile;

    let mut hosting_votes: u32 = 0;
    if input.ipapi_hosting {
        hosting_votes += 2;
    }
    if input.info_hosting {
        hosting_votes += 2;
    }
    if input.info_asn_type.eq_ignore_ascii_case("hosting") {
        hosting_votes += 2;
    }
    if input.info_company_type.eq_ignore_ascii_case("hosting") {
        hosting_votes += 1;
    }
    if input.ipwho_conn_type.eq_ignore_ascii_case("hosting") {
        hosting_votes += 2;
    }
    if input.ipapi_is_datacenter || input.ipapi_is_asn_type.eq_ignore_ascii_case("hosting") {
        hosting_votes += 2;
    }
    if input.ipquery_datacenter {
        hosting_votes += 2;
    }
    if input.pc_type.eq_ignore_ascii_case("Hosting") {
        hosting_votes += 2;
    }
    if input.scamalytics_server {
        hosting_votes += 1;
    }

    let mut isp_res_votes: u32 = 0;
    if input.ippure_res {
        isp_res_votes += 2;
    }
    if input.pc_type.eq_ignore_ascii_case("Residential") {
        isp_res_votes += 2;
    }
    if input.info_asn_type.eq_ignore_ascii_case("isp") {
        isp_res_votes += 2;
    }
    if input.info_company_type.eq_ignore_ascii_case("isp") {
        isp_res_votes += 1;
    }
    if input.ipwho_conn_type.eq_ignore_ascii_case("isp") {
        isp_res_votes += 2;
    }
    if input.ipapi_is_asn_type.eq_ignore_ascii_case("isp") {
        isp_res_votes += 2;
    }
    if input.ipapi_is_company_type.eq_ignore_ascii_case("isp") {
        isp_res_votes += 1;
    }
    if is_mobile {
        isp_res_votes += 2;
    }

    let is_isp_asn = input.info_asn_type.eq_ignore_ascii_case("isp")
        || input.ipwho_conn_type.eq_ignore_ascii_case("isp")
        || input.ipapi_is_asn_type.eq_ignore_ascii_case("isp");
    let is_hosting = hosting_votes >= 2 && hosting_votes >= isp_res_votes;
    let is_residential = !is_hosting && !is_tor && !is_proxy_or_vpn && isp_res_votes >= 2;

    let ip_type = if is_tor {
        "Tor 匿名节点".to_string()
    } else if is_proxy_or_vpn {
        "代理 / VPN".to_string()
    } else if is_hosting {
        "数据中心 / 机房".to_string()
    } else if is_mobile {
        "移动蜂窝网络".to_string()
    } else if input.ippure_res && is_isp_asn {
        "原生家宽 / ISP".to_string()
    } else if input.ippure_res {
        "住宅 IP".to_string()
    } else if is_isp_asn {
        if input.pc_type.eq_ignore_ascii_case("Residential") {
            "原生静态 ISP".to_string()
        } else {
            "原生 ISP 专线".to_string()
        }
    } else if input.pc_type.eq_ignore_ascii_case("Residential") {
        "住宅 IP".to_string()
    } else if input.info_asn_type.eq_ignore_ascii_case("business")
        || input.info_company_type.eq_ignore_ascii_case("business")
        || input.ipwho_conn_type.eq_ignore_ascii_case("business")
    {
        "商业宽带".to_string()
    } else {
        "普通宽带".to_string()
    };

    IpProfile {
        is_tor,
        is_proxy_or_vpn,
        is_hosting,
        is_residential,
        ip_type,
    }
}

fn weighted_median(items: &[(f64, f64)]) -> f64 {
    let mut sorted: Vec<(f64, f64)> = items.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total_w: f64 = sorted.iter().map(|(_, w)| *w).sum();
    if total_w <= 0.0 {
        return 0.0;
    }
    let half = total_w * 0.5;
    let mut acc = 0.0;
    for (idx, (val, w)) in sorted.iter().enumerate() {
        acc += *w;
        if (acc - half).abs() < 1e-9 {
            if let Some((next_val, _)) = sorted.get(idx + 1) {
                return (*val + *next_val) * 0.5;
            }
            return *val;
        }
        if acc > half {
            return *val;
        }
    }
    sorted.last().map(|(v, _)| *v).unwrap_or(0.0)
}

/// Symmetric 3-iteration Huber IRLS multi-source fraud risk fusion + fail-safe critical floor:
/// - Tie-free weights: Scamalytics (0.34), ProxyCheck (0.30), IPQuery (0.21), IPPure (0.15).
/// - Uses symmetric |residual| IRLS (`delta_high = 15`, `delta_low = 20`) over 3 iterations
///   so both isolated false-positive spikes AND stale false-negative zeros are damped.
pub(crate) fn fuse_fraud_scores(
    scamalytics: Option<u64>,
    proxycheck: Option<u64>,
    ipquery: Option<u64>,
    ippure: Option<u64>,
    is_blacklisted: bool,
    hard_proxy_or_tor: bool,
) -> Option<u64> {
    let mut entries: Vec<(f64, f64, bool)> = Vec::with_capacity(4);
    if let Some(s) = scamalytics {
        entries.push((s.min(100) as f64, 0.34, true));
    }
    if let Some(s) = proxycheck {
        entries.push((s.min(100) as f64, 0.30, true));
    }
    if let Some(s) = ipquery {
        entries.push((s.min(100) as f64, 0.21, true));
    }
    if let Some(s) = ippure {
        entries.push((s.min(100) as f64, 0.15, false));
    }
    if entries.is_empty() {
        return if is_blacklisted { Some(70) } else { None };
    }

    let pairs: Vec<(f64, f64)> = entries.iter().map(|(s, w, _)| (*s, *w)).collect();
    let mut estimate = weighted_median(&pairs);
    let allow_damping = entries.len() >= 3 && !is_blacklisted && !hard_proxy_or_tor;
    const DELTA_HIGH: f64 = 15.0;
    const DELTA_LOW: f64 = 20.0;

    let iters = if allow_damping { 3 } else { 1 };
    for _ in 0..iters {
        let mut weighted_sum = 0.0;
        let mut weight_total = 0.0;
        for &(score, base_w, is_auth) in &entries {
            let diff = score - estimate;
            let eff_w = if !allow_damping {
                base_w
            } else if diff > DELTA_HIGH && !(is_auth && score >= 75.0) {
                base_w * (DELTA_HIGH / diff)
            } else if diff < -DELTA_LOW {
                base_w * (DELTA_LOW / diff.abs())
            } else {
                base_w
            };
            weighted_sum += score * eff_w;
            weight_total += eff_w;
        }
        if weight_total > 0.0 {
            estimate = weighted_sum / weight_total;
        }
    }

    let mut fused = estimate;
    if is_blacklisted {
        fused = fused.max(70.0);
    }
    let max_auth = [scamalytics, proxycheck, ipquery]
        .into_iter()
        .flatten()
        .map(|v| v.min(100))
        .max()
        .unwrap_or(0);
    if max_auth >= 75 {
        fused = fused.max((max_auth as f64) * 0.75);
    }
    Some(fused.round().clamp(0.0, 100.0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_scamalytics_html_extracts_score_blacklist_and_table_flags() {
        let html = r#"
        <pre class="json">
          "ip":"198.51.100.42",
          "score":"8",
          "risk":"low",
          "is_blacklisted_external": false
        </pre>
        <tr><th>Anonymizing VPN</th><td><div class="risk no">No</div></td></tr>
        <tr><th>Tor Exit Node</th><td><div class="risk no">No</div></td></tr>
        <tr><th>Server</th><td><div class="risk yes">Yes</div></td></tr>
        <tr><th>Public Proxy</th><td><div class="risk no">No</div></td></tr>
        <tr><th>Web Proxy</th><td><div class="risk no">No</div></td></tr>
        "#;
        let parsed = parse_scamalytics_html(html).expect("parse scamalytics");
        assert_eq!(parsed.score, Some(8));
        assert!(!parsed.is_blacklisted_external);
        assert!(!parsed.is_vpn);
        assert!(!parsed.is_tor);
        assert!(parsed.is_server);
        assert!(!parsed.is_proxy);

        let bad_html = r#"
        <pre>{"score":"95","is_blacklisted_external": true}</pre>
        <tr><th>Anonymizing VPN</th><td><div>Yes</div></td></tr>
        <tr><th>Tor Exit Node</th><td><div>Yes</div></td></tr>
        "#;
        let bad = parse_scamalytics_html(bad_html).expect("parse bad scamalytics");
        assert_eq!(bad.score, Some(95));
        assert!(bad.is_blacklisted_external);
        assert!(bad.is_vpn);
        assert!(bad.is_tor);
    }

    #[test]
    fn huber_fraud_fusion_damps_isolated_heuristic_outlier_and_preserves_real_threats() {
        let ntt = fuse_fraud_scores(Some(8), Some(0), Some(0), Some(33), false, false);
        assert!(matches!(ntt, Some(v) if v <= 10), "expected <= 10, got {:?}", ntt);

        let comcast = fuse_fraud_scores(Some(16), Some(0), Some(0), Some(5), false, false);
        assert!(matches!(comcast, Some(v) if v <= 12), "expected <= 12, got {:?}", comcast);

        let do_vpn = fuse_fraud_scores(Some(49), Some(66), Some(0), Some(60), false, true);
        assert!(matches!(do_vpn, Some(v) if v >= 42), "expected >= 42, got {:?}", do_vpn);

        let bl = fuse_fraud_scores(Some(10), Some(0), Some(0), Some(0), true, false);
        assert!(matches!(bl, Some(v) if v >= 70), "expected >= 70, got {:?}", bl);

        let crit = fuse_fraud_scores(Some(92), Some(0), Some(0), Some(0), false, false);
        assert!(matches!(crit, Some(v) if v >= 69), "expected >= 69, got {:?}", crit);
    }

    #[test]
    fn weighted_ip_classification_handles_ntt_isp_comcast_and_vps_accurately() {
        let ntt = classify_ip_profile(&IpClassificationInput {
            ippure_res: false,
            pc_type: "Residential",
            info_asn_type: "isp",
            info_company_type: "isp",
            scamalytics_server: true,
            ..Default::default()
        });
        assert!(!ntt.is_hosting);
        assert!(ntt.is_residential);
        assert_eq!(ntt.ip_type, "原生静态 ISP");

        let vps = classify_ip_profile(&IpClassificationInput {
            ipapi_hosting: true,
            info_hosting: true,
            info_asn_type: "isp",
            ipquery_datacenter: true,
            scamalytics_server: true,
            ..Default::default()
        });
        assert!(vps.is_hosting);
        assert!(!vps.is_residential);
        assert_eq!(vps.ip_type, "数据中心 / 机房");

        let relay = classify_ip_profile(&IpClassificationInput {
            info_relay: true,
            ..Default::default()
        });
        assert!(relay.is_proxy_or_vpn);
        assert_eq!(relay.ip_type, "代理 / VPN");
    }

    #[test]
    fn phase2_cache_rejects_incomplete_wake_blips_and_accepts_healthy_intel() {
        let ok_geo = Some(serde_json::json!({ "status": "success", "countryCode": "US" }));
        let ok_who = Some(serde_json::json!({ "success": true, "country_code": "US", "timezone": { "id": "America/Los_Angeles" } }));
        let ok_pc = Some(serde_json::json!({ "status": "ok" }));
        let ok_iq = Some(serde_json::json!({ "location": { "country_code": "US" }, "risk": { "risk_score": 0 } }));
        let now = Instant::now();

        let no_geo = CachedPhase2Intel {
            scamalytics: Some(ScamalyticsInfo { score: Some(10), ..Default::default() }),
            proxycheck: ok_pc.clone(),
            ipapi: None,
            ipinfo: None,
            ipwho: None,
            ipapi_is: None,
            ipquery: None,
            cached_at: now,
        };
        assert!(!is_phase2_cacheable(&no_geo), "geo-less result must not poison 15m cache");

        let single_geo_only = CachedPhase2Intel {
            scamalytics: Some(ScamalyticsInfo { score: Some(10), ..Default::default() }),
            proxycheck: ok_pc.clone(),
            ipapi: ok_geo.clone(),
            ipinfo: None,
            ipwho: None,
            ipapi_is: None,
            ipquery: None,
            cached_at: now,
        };
        assert!(!is_phase2_cacheable(&single_geo_only), "single geo source must not poison 15m cache");

        let single_source = CachedPhase2Intel {
            scamalytics: None,
            proxycheck: ok_pc.clone(),
            ipapi: ok_geo.clone(),
            ipinfo: None,
            ipwho: ok_who.clone(),
            ipapi_is: None,
            ipquery: None,
            cached_at: now,
        };
        assert!(!is_phase2_cacheable(&single_source), "single-fraud-source blip must not poison 15m cache");

        let healthy = CachedPhase2Intel {
            scamalytics: None,
            proxycheck: ok_pc,
            ipapi: ok_geo.clone(),
            ipinfo: None,
            ipwho: ok_who.clone(),
            ipapi_is: None,
            ipquery: ok_iq,
            cached_at: now,
        };
        assert!(is_phase2_cacheable(&healthy));

        let poisoned = CachedPhase2Intel {
            scamalytics: None,
            proxycheck: Some(serde_json::json!({ "status": "denied", "message": "rate limit" })),
            ipapi: ok_geo,
            ipinfo: None,
            ipwho: ok_who,
            ipapi_is: None,
            ipquery: Some(serde_json::json!({ "error": "too many requests" })),
            cached_at: now,
        };
        assert!(!is_phase2_cacheable(&poisoned), "rate-limit error JSON must not poison 15m cache");
    }
}
