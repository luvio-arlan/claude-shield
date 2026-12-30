//! The ONE place that maps raw provider JSON (IPinfo, IPWho, IPapi.is, IPQuery, ip-api.com,
//! IPPure, ProxyCheck, Scamalytics) to report fields via multi-source GeoIP voting and outlier
//! exclusion. Desktop `purity`, `phone_check_verdict`, and mobile `probe_mobile` all read through
//! [`IntelView`] so geo voting and classification signals can never drift between platforms.

use crate::geo_vote::{
    ipinfo_data_node, parse_ipapi_com, parse_ipapi_is, parse_ipinfo, parse_ippure, parse_ipquery,
    parse_ipwho, parse_proxycheck, vote_geo, GeoProvider, GeoVoteOutcome,
};
use crate::purity_intel::{IpClassificationInput, ScamalyticsInfo};
use serde_json::Value;

/// True only when an IPPure payload explicitly reports the same IP as `exit_ip`.
/// On split-egress residential nodes (`claude.ai` -> residential landing IP, `my.ippure.com` ->
/// transit VPS IP), IPPure answers for the transit server and MUST be discarded so transit
/// fraud/geo/hosting signals never pollute the exit report.
pub(crate) fn ippure_matches_exit(val: &Value, exit_ip: &str) -> bool {
    let Some(raw) = val.get("ip").and_then(Value::as_str).map(str::trim) else {
        return false;
    };
    if raw.is_empty() {
        return false;
    }
    if raw == exit_ip {
        return true;
    }
    match (
        raw.parse::<std::net::IpAddr>(),
        exit_ip.parse::<std::net::IpAddr>(),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub(crate) fn filter_ippure_for_exit(val: Option<Value>, exit_ip: &str) -> Option<Value> {
    val.filter(|v| ippure_matches_exit(v, exit_ip))
}

/// Borrowed view over one exit IP's provider responses. `ipapi` must already be filtered to
/// `status == "success"`, `pc` is the ProxyCheck entry for the exit IP, `info` is either the
/// raw IPinfo payload (widget `{"data":...}` or flat `/json`) or the inner `data` object.
#[derive(Clone, Copy, Default)]
pub(crate) struct IntelView<'a> {
    pub trace_loc: Option<&'a str>,
    pub claude_colo: Option<&'a str>,
    pub ipapi: Option<&'a Value>,
    pub ippure: Option<&'a Value>,
    pub pc: Option<&'a Value>,
    pub info: Option<&'a Value>,
    pub ipwho: Option<&'a Value>,
    pub ipapi_is: Option<&'a Value>,
    pub ipquery: Option<&'a Value>,
    pub scam: Option<&'a ScamalyticsInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IpGeo {
    pub country_code: String,
    pub country: String,
    pub region: String,
    pub city: String,
    pub isp: String,
    pub asn: String,
    pub ip_timezone: Option<String>,
}

/// Voted intelligence view with outlier providers stripped from classification/broadcast/risk.
pub(crate) struct ResolvedIntel<'a> {
    view: IntelView<'a>,
    vote: GeoVoteOutcome,
}

fn s<'a>(v: Option<&'a Value>, ptr: &str) -> Option<&'a str> {
    v.and_then(|v| v.pointer(ptr)).and_then(Value::as_str)
}

fn b(v: Option<&Value>, ptr: &str) -> bool {
    v.and_then(|v| v.pointer(ptr)).and_then(Value::as_bool).unwrap_or(false)
}

fn u(v: Option<&Value>, ptr: &str) -> Option<u64> {
    v.and_then(|v| v.pointer(ptr)).and_then(Value::as_u64)
}

impl<'a> IntelView<'a> {
    pub fn resolve(self) -> ResolvedIntel<'a> {
        let mut primary = Vec::with_capacity(5);
        if let Some(sample) = self.info.and_then(parse_ipinfo) {
            primary.push(sample);
        }
        if let Some(sample) = self.ipwho.and_then(parse_ipwho) {
            primary.push(sample);
        }
        if let Some(sample) = self.ipapi_is.and_then(parse_ipapi_is) {
            primary.push(sample);
        }
        if let Some(sample) = self.ipquery.and_then(parse_ipquery) {
            primary.push(sample);
        }
        if let Some(sample) = self.ipapi.and_then(parse_ipapi_com) {
            primary.push(sample);
        }
        let mut secondary = Vec::with_capacity(2);
        if let Some(sample) = self.ippure.and_then(parse_ippure) {
            secondary.push(sample);
        }
        if let Some(sample) = self.pc.and_then(parse_proxycheck) {
            secondary.push(sample);
        }
        let vote = vote_geo(&primary, &secondary, self.trace_loc, self.claude_colo);
        ResolvedIntel { view: self, vote }
    }
}

impl<'a> ResolvedIntel<'a> {
    pub fn vote(&self) -> &GeoVoteOutcome {
        &self.vote
    }

    pub fn geo(&self) -> IpGeo {
        IpGeo {
            country_code: self.vote.country_code.clone(),
            country: self.vote.country.clone(),
            region: self.vote.region.clone(),
            city: self.vote.city.clone(),
            isp: self.vote.isp.clone(),
            asn: self.vote.asn.clone(),
            ip_timezone: self.vote.ip_timezone.clone(),
        }
    }

    fn clean(&self, provider: GeoProvider, val: Option<&'a Value>) -> Option<&'a Value> {
        (!self.vote.is_outlier(provider)).then_some(val).flatten()
    }

    fn clean_threat(&self, provider: GeoProvider, val: Option<&'a Value>) -> Option<&'a Value> {
        (!self.vote.is_country_outlier(provider)).then_some(val).flatten()
    }

    pub fn classification(&self) -> IpClassificationInput<'a> {
        let api = self.clean(GeoProvider::IpApiCom, self.view.ipapi);
        let pure = self.clean(GeoProvider::IpPure, self.view.ippure);
        let pc = self.clean_threat(GeoProvider::ProxyCheck, self.view.pc);
        let info = self.clean_threat(GeoProvider::IpInfo, self.view.info).map(ipinfo_data_node);
        let info_raw = self.view.info.map(ipinfo_data_node);
        let who = self.clean_threat(GeoProvider::IpWho, self.view.ipwho);
        let api_is = self.clean_threat(GeoProvider::IpApiIs, self.view.ipapi_is);
        let q = self.clean_threat(GeoProvider::IpQuery, self.view.ipquery);
        let scam = self.view.scam;
        IpClassificationInput {
            ippure_res: b(pure, "/isResidential"),
            pc_proxy: s(pc, "/proxy").map(|p| p.eq_ignore_ascii_case("yes")).unwrap_or(false),
            pc_type: s(pc, "/type").unwrap_or(""),
            ipapi_hosting: b(api, "/hosting"),
            ipapi_proxy: b(api, "/proxy"),
            ipapi_mobile: b(api, "/mobile"),
            info_asn_type: s(info, "/asn/type").unwrap_or(""),
            info_company_type: s(info, "/company/type").unwrap_or(""),
            info_vpn: b(info, "/privacy/vpn"),
            info_proxy: b(info, "/privacy/proxy"),
            info_relay: b(info, "/privacy/relay"),
            info_tor: b(info_raw, "/privacy/tor"),
            info_hosting: b(info, "/privacy/hosting"),
            ipwho_conn_type: s(who, "/connection/type").unwrap_or(""),
            ipapi_is_asn_type: s(api_is, "/asn/type").unwrap_or(""),
            ipapi_is_company_type: s(api_is, "/company/type").unwrap_or(""),
            ipapi_is_datacenter: b(api_is, "/is_datacenter"),
            ipapi_is_vpn: b(api_is, "/is_vpn"),
            ipapi_is_proxy: b(api_is, "/is_proxy"),
            ipapi_is_tor: b(self.view.ipapi_is, "/is_tor"),
            ipquery_vpn: b(q, "/risk/is_vpn"),
            ipquery_proxy: b(q, "/risk/is_proxy"),
            ipquery_tor: b(self.view.ipquery, "/risk/is_tor"),
            ipquery_datacenter: b(q, "/risk/is_datacenter"),
            ipquery_mobile: b(q, "/risk/is_mobile"),
            scamalytics_vpn: scam.map(|s| s.is_vpn).unwrap_or(false),
            scamalytics_proxy: scam.map(|s| s.is_proxy).unwrap_or(false),
            scamalytics_tor: scam.map(|s| s.is_tor).unwrap_or(false),
            scamalytics_server: scam.map(|s| s.is_server).unwrap_or(false),
        }
    }

    pub fn scamalytics_score(&self) -> Option<u64> {
        self.view.scam.and_then(|s| s.score)
    }
    pub fn is_blacklisted(&self) -> bool {
        self.view.scam.map(|s| s.is_blacklisted_external).unwrap_or(false)
    }
    pub fn ippure_fraud_score(&self) -> Option<u64> {
        u(self.clean(GeoProvider::IpPure, self.view.ippure), "/fraudScore")
    }
    pub fn proxycheck_risk(&self) -> Option<u64> {
        u(self.clean_threat(GeoProvider::ProxyCheck, self.view.pc), "/risk")
    }
    pub fn ipquery_risk(&self) -> Option<u64> {
        u(self.clean_threat(GeoProvider::IpQuery, self.view.ipquery), "/risk/risk_score")
    }
    pub fn is_broadcast(&self) -> bool {
        b(self.clean(GeoProvider::IpPure, self.view.ippure), "/isBroadcast")
    }
    pub fn is_anycast(&self) -> bool {
        b(self.view.info.map(ipinfo_data_node), "/is_anycast")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn geo_falls_back_across_providers_and_reads_classification() {
        let pure = json!({"asn": 7922, "isResidential": true, "fraudScore": 12});
        let q = json!({"location": {"country_code": "us", "city": "Seattle", "timezone": "America/Los_Angeles"}, "risk": {"is_vpn": true}});
        let resolved = IntelView { ippure: Some(&pure), ipquery: Some(&q), ..Default::default() }.resolve();
        let geo = resolved.geo();
        assert_eq!(geo.country_code, "US");
        assert_eq!(geo.city, "Seattle");
        assert_eq!(geo.asn, "AS7922");
        assert_eq!(geo.ip_timezone.as_deref(), Some("America/Los_Angeles"));
        assert_eq!((geo.isp.as_str(), geo.region.as_str()), ("Unknown ISP", ""));
        let c = resolved.classification();
        assert!(c.ippure_res && c.ipquery_vpn && !c.pc_proxy);
        assert_eq!(resolved.ippure_fraud_score(), Some(12));
        assert!(!resolved.is_blacklisted());
    }

    #[test]
    fn stale_outlier_source_is_excluded_from_geo_classification_broadcast_and_risk() {
        let info = json!({"data": {"city": "Los Angeles", "region": "California", "country": "US", "timezone": "America/Los_Angeles", "asn": {"asn": "AS2914", "name": "NTT America, Inc.", "type": "isp"}, "company": {"type": "isp"}}});
        let who = json!({"success": true, "country": "United States", "country_code": "US", "region": "California", "city": "Los Angeles", "timezone": {"id": "America/Los_Angeles"}, "connection": {"asn": 2914, "isp": "NTT America Inc", "type": "isp"}});
        let api_is = json!({"country": "United States", "region": "California", "city": "Los Angeles", "timezone": "America/Los_Angeles", "asn": "AS2914 NTT America, Inc.", "company": "NTT America, Inc."});
        // Stale ip-api.com claims New York + hosting/proxy; stale ippure claims New York + broadcast/high fraud.
        let stale_api = json!({"status": "success", "country": "United States", "countryCode": "US", "regionName": "New York", "city": "New York", "timezone": "America/New_York", "hosting": true, "proxy": true});
        let stale_pure = json!({"countryCode": "US", "city": "New York", "timezone": "America/New_York", "isBroadcast": true, "fraudScore": 88, "isResidential": false});
        let resolved = IntelView {
            trace_loc: Some("US"),
            claude_colo: Some("LAX"),
            ipapi: Some(&stale_api),
            ippure: Some(&stale_pure),
            info: Some(&info),
            ipwho: Some(&who),
            ipapi_is: Some(&api_is),
            ..Default::default()
        }
        .resolve();
        let geo = resolved.geo();
        assert_eq!(geo.city, "Los Angeles");
        assert_eq!(geo.region, "California");
        assert_eq!(geo.ip_timezone.as_deref(), Some("America/Los_Angeles"));
        assert!(!resolved.is_broadcast(), "stale outlier ippure must not flag broadcast");
        assert_eq!(resolved.ippure_fraud_score(), None, "stale outlier ippure must not pollute fraud score");
        let cls = resolved.classification();
        assert!(!cls.ipapi_hosting && !cls.ipapi_proxy, "stale outlier ip-api.com must not pollute classification");
        let prof = crate::purity_intel::classify_ip_profile(&cls);
        assert!(prof.is_residential && !prof.is_hosting && !prof.is_proxy_or_vpn);
    }

    #[test]
    fn ippure_filter_discards_split_egress_transit_and_missing_ips() {
        let same_v4 = json!({"ip": "192.220.61.94", "fraudScore": 12});
        assert!(filter_ippure_for_exit(Some(same_v4), "192.220.61.94").is_some());

        let same_v6 = json!({"ip": "2001:0db8::0001", "fraudScore": 12});
        assert!(filter_ippure_for_exit(Some(same_v6), "2001:db8::1").is_some());

        let transit_vps = json!({"ip": "38.59.240.230", "fraudScore": 52, "isResidential": false});
        assert!(filter_ippure_for_exit(Some(transit_vps), "192.220.61.94").is_none());

        let missing_ip = json!({"fraudScore": 52});
        assert!(filter_ippure_for_exit(Some(missing_ip), "192.220.61.94").is_none());
    }

    #[test]
    fn within_country_timezone_lag_preserves_authoritative_tor_vpn_anycast_and_risk() {
        let info = json!({"data": {"country": "US", "city": "New York", "timezone": "America/New_York", "is_anycast": true, "privacy": {"tor": true}}});
        let who = json!({"success": true, "country_code": "US", "city": "Los Angeles", "timezone": {"id": "America/Los_Angeles"}});
        let api_is = json!({"country": "United States", "city": "Los Angeles", "timezone": "America/Los_Angeles"});
        let q = json!({"location": {"country_code": "US", "city": "New York", "timezone": "America/New_York"}, "risk": {"is_vpn": true, "risk_score": 88}});
        let pc = json!({"isocode": "US", "timezone": "America/New_York", "proxy": "yes", "risk": 91});
        let resolved = IntelView {
            trace_loc: Some("US"),
            claude_colo: Some("LAX"),
            info: Some(&info),
            ipwho: Some(&who),
            ipapi_is: Some(&api_is),
            ipquery: Some(&q),
            pc: Some(&pc),
            ..Default::default()
        }
        .resolve();
        assert!(resolved.is_anycast());
        assert_eq!(resolved.ipquery_risk(), Some(88));
        assert_eq!(resolved.proxycheck_risk(), Some(91));
        let cls = resolved.classification();
        assert!(cls.info_tor && cls.ipquery_vpn && cls.pc_proxy);
    }
}
