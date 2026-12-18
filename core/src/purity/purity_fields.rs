//! The ONE place that maps raw provider JSON (ip-api, IPPure, ProxyCheck, IPinfo, IPQuery,
//! Scamalytics) to report fields. Desktop `purity` and mobile `probe_mobile` both read through
//! [`IntelView`], so geo fallbacks and classification signals can never drift between platforms.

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
/// `status == "success"`, `pc` is the ProxyCheck entry for the exit IP, `info` is IPinfo `data`.
#[derive(Clone, Copy, Default)]
pub(crate) struct IntelView<'a> {
    pub trace_loc: Option<&'a str>,
    pub ipapi: Option<&'a Value>,
    pub ippure: Option<&'a Value>,
    pub pc: Option<&'a Value>,
    pub info: Option<&'a Value>,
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
    pub fn geo(&self) -> IpGeo {
        let (api, pure, pc, info, q) = (self.ipapi, self.ippure, self.pc, self.info, self.ipquery);
        let country_code = self
            .trace_loc
            .or_else(|| s(api, "/countryCode"))
            .or_else(|| s(pure, "/countryCode"))
            .or_else(|| s(pc, "/isocode"))
            .or_else(|| s(q, "/location/country_code"))
            .or_else(|| s(info, "/country"))
            .unwrap_or("??")
            .to_uppercase();
        let country = s(api, "/country")
            .or_else(|| s(pure, "/country"))
            .or_else(|| s(pc, "/country"))
            .or_else(|| s(q, "/location/country"))
            .unwrap_or("Unknown");
        let region = s(api, "/regionName")
            .or_else(|| s(pure, "/region"))
            .or_else(|| s(info, "/region"))
            .or_else(|| s(q, "/location/state"))
            .unwrap_or("");
        let city = s(api, "/city")
            .or_else(|| s(pure, "/city"))
            .or_else(|| s(info, "/city"))
            .or_else(|| s(q, "/location/city"))
            .unwrap_or("Unknown");
        let isp = s(api, "/isp")
            .or_else(|| s(pure, "/asOrganization"))
            .or_else(|| s(pc, "/provider"))
            .or_else(|| s(info, "/asn/name"))
            .or_else(|| s(q, "/isp/isp"))
            .or_else(|| s(info, "/org"))
            .unwrap_or("Unknown ISP");
        let asn = s(pc, "/asn")
            .or_else(|| s(info, "/asn/asn"))
            .or_else(|| s(q, "/isp/asn"))
            .map(String::from)
            .or_else(|| u(pure, "/asn").map(|n| format!("AS{n}")))
            .unwrap_or_else(|| "Unknown".to_string());
        let ip_timezone = s(api, "/timezone")
            .or_else(|| s(pure, "/timezone"))
            .or_else(|| s(pc, "/timezone"))
            .or_else(|| s(info, "/timezone"))
            .or_else(|| s(q, "/location/timezone"))
            .map(String::from);
        IpGeo {
            country_code,
            country: country.to_string(),
            region: region.to_string(),
            city: city.to_string(),
            isp: isp.to_string(),
            asn,
            ip_timezone,
        }
    }

    pub fn classification(&self) -> IpClassificationInput<'a> {
        let (api, pc, info, q, scam) = (self.ipapi, self.pc, self.info, self.ipquery, self.scam);
        IpClassificationInput {
            ippure_res: b(self.ippure, "/isResidential"),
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
            info_tor: b(info, "/privacy/tor"),
            info_hosting: b(info, "/privacy/hosting"),
            ipquery_vpn: b(q, "/risk/is_vpn"),
            ipquery_proxy: b(q, "/risk/is_proxy"),
            ipquery_tor: b(q, "/risk/is_tor"),
            ipquery_datacenter: b(q, "/risk/is_datacenter"),
            ipquery_mobile: b(q, "/risk/is_mobile"),
            scamalytics_vpn: scam.map(|s| s.is_vpn).unwrap_or(false),
            scamalytics_proxy: scam.map(|s| s.is_proxy).unwrap_or(false),
            scamalytics_tor: scam.map(|s| s.is_tor).unwrap_or(false),
            scamalytics_server: scam.map(|s| s.is_server).unwrap_or(false),
        }
    }

    pub fn scamalytics_score(&self) -> Option<u64> {
        self.scam.and_then(|s| s.score)
    }
    pub fn is_blacklisted(&self) -> bool {
        self.scam.map(|s| s.is_blacklisted_external).unwrap_or(false)
    }
    pub fn ippure_fraud_score(&self) -> Option<u64> {
        u(self.ippure, "/fraudScore")
    }
    pub fn proxycheck_risk(&self) -> Option<u64> {
        u(self.pc, "/risk")
    }
    pub fn ipquery_risk(&self) -> Option<u64> {
        u(self.ipquery, "/risk/risk_score")
    }
    pub fn is_broadcast(&self) -> bool {
        b(self.ippure, "/isBroadcast")
    }
    pub fn is_anycast(&self) -> bool {
        b(self.info, "/is_anycast")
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
        let view = IntelView { ippure: Some(&pure), ipquery: Some(&q), ..Default::default() };
        let geo = view.geo();
        assert_eq!(geo.country_code, "US");
        assert_eq!(geo.city, "Seattle");
        assert_eq!(geo.asn, "AS7922");
        assert_eq!(geo.ip_timezone.as_deref(), Some("America/Los_Angeles"));
        assert_eq!((geo.isp.as_str(), geo.region.as_str()), ("Unknown ISP", ""));
        let c = view.classification();
        assert!(c.ippure_res && c.ipquery_vpn && !c.pc_proxy);
        assert_eq!(view.ippure_fraud_score(), Some(12));
        assert!(!view.is_blacklisted());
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
}
