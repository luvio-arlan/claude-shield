//! Concurrent multi-source GeoIP voting & outlier exclusion.
//!
//! Single GeoIP databases routinely carry stale records after IP block reallocations (e.g. an
//! AS2914 Los Angeles residential exit still listed as New York in one legacy database). All
//! consumers (purity audit, mobile probe, phone check, environment detect, space exit measure)
//! vote through this module so `country_code`, `ip_timezone`, `region`, `city`, `isp`, `asn`,
//! and outlier filtering stay consistent with zero single-source dictatorship.

use crate::purity_intel::{is_provider_circuit_open, trip_provider_circuit};
use crate::purity_score::normalize_timezone;
use reqwest::Client;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum GeoProvider {
    IpInfo,
    IpWho,
    IpApiIs,
    IpQuery,
    IpApiCom,
    IpPure,
    ProxyCheck,
}

impl GeoProvider {
    /// Collision-free power-of-2 trust weight for deterministic tie-breaking across any subset
    /// of primary GeoIP voters (`ipinfo.io > ipwho.is > ipapi.is > ipquery.io > ip-api.com`).
    pub(crate) fn trust_weight(self) -> u32 {
        match self {
            Self::IpInfo => 16,
            Self::IpWho => 8,
            Self::IpApiIs => 4,
            Self::IpQuery => 2,
            Self::IpApiCom => 1,
            Self::IpPure | Self::ProxyCheck => 0,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::IpInfo => "ipinfo.io",
            Self::IpWho => "ipwho.is",
            Self::IpApiIs => "ipapi.is",
            Self::IpQuery => "ipquery.io",
            Self::IpApiCom => "ip-api.com",
            Self::IpPure => "ippure",
            Self::ProxyCheck => "proxycheck",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GeoSample {
    pub provider: GeoProvider,
    pub country_code: Option<String>,
    pub country: Option<String>,
    pub region: Option<String>,
    pub city: Option<String>,
    pub timezone: Option<String>,
    pub isp: Option<String>,
    pub asn: Option<String>,
}

impl GeoSample {
    fn has_any_geo(&self) -> bool {
        self.country_code.is_some()
            || self.timezone.is_some()
            || self.city.is_some()
            || self.region.is_some()
    }

    fn has_any_field(&self) -> bool {
        self.has_any_geo() || self.asn.is_some() || self.isp.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ColoHint {
    pub country: &'static str,
    pub timezone: &'static str,
    pub city: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GeoOutlier {
    pub provider: GeoProvider,
    pub country_code: Option<String>,
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GeoVoteOutcome {
    pub country_code: String,
    pub country: String,
    pub region: String,
    pub city: String,
    pub isp: String,
    pub asn: String,
    pub ip_timezone: Option<String>,
    pub primary_sources: usize,
    pub degraded: bool,
    pub country_consensus: bool,
    pub timezone_consensus: bool,
    pub outliers: Vec<GeoOutlier>,
    pub geo_mismatch_detail: Option<String>,
}

impl GeoVoteOutcome {
    pub(crate) fn is_outlier(&self, provider: GeoProvider) -> bool {
        self.outliers.iter().any(|o| o.provider == provider)
    }

    /// True only when a provider's reported country conflicts with the voted country (not merely
    /// within-country city/timezone lag, so authoritative Tor/VPN/Proxy/risk signals stay intact).
    pub(crate) fn is_country_outlier(&self, provider: GeoProvider) -> bool {
        self.outliers.iter().any(|o| {
            o.provider == provider
                && o.country_code.as_deref().is_some_and(|cc| cc != self.country_code)
        })
    }

    pub(crate) fn log_diagnostics(&self, ip: &str) {
        if self.degraded {
            eprintln!(
                "[claude-shield][geo-vote] degraded ip={} primary_sources={} (<2) voted={}/{}/{}",
                ip, self.primary_sources, self.country_code, self.city,
                self.ip_timezone.as_deref().unwrap_or("unknown")
            );
        }
        if !self.outliers.is_empty() {
            let excluded = self.outliers.iter().map(|o| format!(
                "{}({}/{})", o.provider.label(),
                o.country_code.as_deref().unwrap_or("-"), o.timezone.as_deref().unwrap_or("-")
            )).collect::<Vec<_>>().join(", ");
            eprintln!(
                "[claude-shield][geo-vote] ip={} voted={}/{}/{} (sources={}) excluded_outliers=[{}]",
                ip, self.country_code, self.city, self.ip_timezone.as_deref().unwrap_or("unknown"),
                self.primary_sources, excluded
            );
        }
    }
}

/// Cloudflare IATA PoP table used strictly for tie-breaking & consensus corroboration (never to
/// fabricate geography when zero GeoIP sources answered).
const COLO_TABLE: &[(&str, &str, &str, &str)] = &[
    // US West
    ("LAX", "US", "America/Los_Angeles", "Los Angeles"), ("SJC", "US", "America/Los_Angeles", "San Jose"),
    ("SFO", "US", "America/Los_Angeles", "San Francisco"), ("SEA", "US", "America/Los_Angeles", "Seattle"),
    ("SMF", "US", "America/Los_Angeles", "Sacramento"), ("SAN", "US", "America/Los_Angeles", "San Diego"),
    ("PDX", "US", "America/Los_Angeles", "Portland"), ("LAS", "US", "America/Los_Angeles", "Las Vegas"),
    ("ONT", "US", "America/Los_Angeles", "Ontario"),
    // US Mountain / Arizona
    ("PHX", "US", "America/Phoenix", "Phoenix"), ("DEN", "US", "America/Denver", "Denver"),
    ("SLC", "US", "America/Denver", "Salt Lake City"), ("ABQ", "US", "America/Denver", "Albuquerque"),
    // US Central
    ("DFW", "US", "America/Chicago", "Dallas"), ("IAH", "US", "America/Chicago", "Houston"),
    ("ORD", "US", "America/Chicago", "Chicago"), ("MSP", "US", "America/Chicago", "Minneapolis"),
    ("MCI", "US", "America/Chicago", "Kansas City"), ("STL", "US", "America/Chicago", "St. Louis"),
    ("AUS", "US", "America/Chicago", "Austin"), ("MEM", "US", "America/Chicago", "Memphis"),
    ("BNA", "US", "America/Chicago", "Nashville"), ("OMA", "US", "America/Chicago", "Omaha"),
    ("SAT", "US", "America/Chicago", "San Antonio"), ("OKC", "US", "America/Chicago", "Oklahoma City"),
    // US East
    ("EWR", "US", "America/New_York", "Newark"), ("JFK", "US", "America/New_York", "New York"),
    ("IAD", "US", "America/New_York", "Ashburn"), ("MIA", "US", "America/New_York", "Miami"),
    ("ATL", "US", "America/New_York", "Atlanta"), ("BOS", "US", "America/New_York", "Boston"),
    ("PHL", "US", "America/New_York", "Philadelphia"), ("CLT", "US", "America/New_York", "Charlotte"),
    ("DTW", "US", "America/New_York", "Detroit"), ("BUF", "US", "America/New_York", "Buffalo"),
    ("RDU", "US", "America/New_York", "Raleigh"), ("TPA", "US", "America/New_York", "Tampa"),
    ("JAX", "US", "America/New_York", "Jacksonville"), ("PIT", "US", "America/New_York", "Pittsburgh"),
    ("CMH", "US", "America/New_York", "Columbus"), ("IND", "US", "America/New_York", "Indianapolis"),
    ("RIC", "US", "America/New_York", "Richmond"), ("ORF", "US", "America/New_York", "Norfolk"),
    ("MCO", "US", "America/New_York", "Orlando"), ("TLH", "US", "America/New_York", "Tallahassee"),
    ("HNL", "US", "Pacific/Honolulu", "Honolulu"), ("ANC", "US", "America/Anchorage", "Anchorage"),
    // Canada
    ("YVR", "CA", "America/Vancouver", "Vancouver"), ("YYC", "CA", "America/Edmonton", "Calgary"),
    ("YWG", "CA", "America/Winnipeg", "Winnipeg"), ("YYZ", "CA", "America/Toronto", "Toronto"),
    ("YUL", "CA", "America/Toronto", "Montreal"), ("YOW", "CA", "America/Toronto", "Ottawa"),
    // Asia-Pacific
    ("NRT", "JP", "Asia/Tokyo", "Tokyo"), ("HND", "JP", "Asia/Tokyo", "Tokyo"),
    ("KIX", "JP", "Asia/Tokyo", "Osaka"), ("FUK", "JP", "Asia/Tokyo", "Fukuoka"),
    ("OKA", "JP", "Asia/Tokyo", "Naha"), ("SIN", "SG", "Asia/Singapore", "Singapore"),
    ("HKG", "HK", "Asia/Hong_Kong", "Hong Kong"), ("TPE", "TW", "Asia/Taipei", "Taipei"),
    ("KHH", "TW", "Asia/Taipei", "Kaohsiung"), ("ICN", "KR", "Asia/Seoul", "Seoul"),
    ("SYD", "AU", "Australia/Sydney", "Sydney"), ("MEL", "AU", "Australia/Melbourne", "Melbourne"),
    ("BNE", "AU", "Australia/Brisbane", "Brisbane"), ("PER", "AU", "Australia/Perth", "Perth"),
    ("ADL", "AU", "Australia/Adelaide", "Adelaide"), ("AKL", "NZ", "Pacific/Auckland", "Auckland"),
    ("BOM", "IN", "Asia/Kolkata", "Mumbai"), ("DEL", "IN", "Asia/Kolkata", "New Delhi"),
    ("MAA", "IN", "Asia/Kolkata", "Chennai"), ("BLR", "IN", "Asia/Kolkata", "Bengaluru"),
    ("HYD", "IN", "Asia/Kolkata", "Hyderabad"), ("BKK", "TH", "Asia/Bangkok", "Bangkok"),
    ("SGN", "VN", "Asia/Ho_Chi_Minh", "Ho Chi Minh City"), ("HAN", "VN", "Asia/Ho_Chi_Minh", "Hanoi"),
    ("KUL", "MY", "Asia/Kuala_Lumpur", "Kuala Lumpur"), ("MNL", "PH", "Asia/Manila", "Manila"),
    ("CGK", "ID", "Asia/Jakarta", "Jakarta"),
    // Europe
    ("LHR", "GB", "Europe/London", "London"), ("MAN", "GB", "Europe/London", "Manchester"),
    ("EDI", "GB", "Europe/London", "Edinburgh"), ("DUB", "IE", "Europe/Dublin", "Dublin"),
    ("FRA", "DE", "Europe/Berlin", "Frankfurt"), ("DUS", "DE", "Europe/Berlin", "Dusseldorf"),
    ("MUC", "DE", "Europe/Berlin", "Munich"), ("TXL", "DE", "Europe/Berlin", "Berlin"),
    ("BER", "DE", "Europe/Berlin", "Berlin"), ("HAM", "DE", "Europe/Berlin", "Hamburg"),
    ("STR", "DE", "Europe/Berlin", "Stuttgart"), ("AMS", "NL", "Europe/Amsterdam", "Amsterdam"),
    ("CDG", "FR", "Europe/Paris", "Paris"), ("MRS", "FR", "Europe/Paris", "Marseille"),
    ("LYS", "FR", "Europe/Paris", "Lyon"), ("MAD", "ES", "Europe/Madrid", "Madrid"),
    ("BCN", "ES", "Europe/Madrid", "Barcelona"), ("MXP", "IT", "Europe/Rome", "Milan"),
    ("FCO", "IT", "Europe/Rome", "Rome"), ("ZRH", "CH", "Europe/Zurich", "Zurich"),
    ("GVA", "CH", "Europe/Zurich", "Geneva"), ("VIE", "AT", "Europe/Vienna", "Vienna"),
    ("WAW", "PL", "Europe/Warsaw", "Warsaw"), ("PRG", "CZ", "Europe/Prague", "Prague"),
    ("ARN", "SE", "Europe/Stockholm", "Stockholm"), ("OSL", "NO", "Europe/Oslo", "Oslo"),
    ("CPH", "DK", "Europe/Copenhagen", "Copenhagen"), ("HEL", "FI", "Europe/Helsinki", "Helsinki"),
    ("LIS", "PT", "Europe/Lisbon", "Lisbon"), ("BRU", "BE", "Europe/Brussels", "Brussels"),
    ("LUX", "LU", "Europe/Luxembourg", "Luxembourg"), ("ATH", "GR", "Europe/Athens", "Athens"),
    ("IST", "TR", "Europe/Istanbul", "Istanbul"), ("OTP", "RO", "Europe/Bucharest", "Bucharest"),
    ("SOF", "BG", "Europe/Sofia", "Sofia"), ("BUD", "HU", "Europe/Budapest", "Budapest"),
    ("KBP", "UA", "Europe/Kyiv", "Kyiv"),
    // Americas / Middle East / Africa
    ("GRU", "BR", "America/Sao_Paulo", "Sao Paulo"), ("GIG", "BR", "America/Sao_Paulo", "Rio de Janeiro"),
    ("EZE", "AR", "America/Argentina/Buenos_Aires", "Buenos Aires"), ("SCL", "CL", "America/Santiago", "Santiago"),
    ("BOG", "CO", "America/Bogota", "Bogota"), ("LIM", "PE", "America/Lima", "Lima"),
    ("MEX", "MX", "America/Mexico_City", "Mexico City"), ("QRO", "MX", "America/Mexico_City", "Queretaro"),
    ("DXB", "AE", "Asia/Dubai", "Dubai"), ("DOH", "QA", "Asia/Qatar", "Doha"),
    ("TLV", "IL", "Asia/Jerusalem", "Tel Aviv"), ("JNB", "ZA", "Africa/Johannesburg", "Johannesburg"),
    ("CPT", "ZA", "Africa/Johannesburg", "Cape Town"),
];

pub(crate) fn colo_hint(raw: &str) -> Option<ColoHint> {
    let code = raw.trim();
    COLO_TABLE
        .iter()
        .find(|(k, ..)| k.eq_ignore_ascii_case(code))
        .map(|(_, country, timezone, city)| ColoHint { country, timezone, city })
}

const COUNTRY_NAMES: &[(&str, &str)] = &[
    ("Argentina", "AR"), ("Australia", "AU"), ("Austria", "AT"), ("Belgium", "BE"),
    ("Brazil", "BR"), ("Bulgaria", "BG"), ("Canada", "CA"), ("Chile", "CL"),
    ("China", "CN"), ("Colombia", "CO"), ("Czechia", "CZ"), ("Czech Republic", "CZ"),
    ("Denmark", "DK"), ("Estonia", "EE"), ("Finland", "FI"), ("France", "FR"),
    ("Germany", "DE"), ("Greece", "GR"), ("Hong Kong", "HK"), ("Hungary", "HU"),
    ("Iceland", "IS"), ("India", "IN"), ("Indonesia", "ID"), ("Ireland", "IE"),
    ("Israel", "IL"), ("Italy", "IT"), ("Japan", "JP"), ("Latvia", "LV"),
    ("Lithuania", "LT"), ("Luxembourg", "LU"), ("Macao", "MO"), ("Macau", "MO"),
    ("Malaysia", "MY"), ("Mexico", "MX"), ("Netherlands", "NL"), ("The Netherlands", "NL"),
    ("New Zealand", "NZ"), ("Norway", "NO"), ("Peru", "PE"), ("Philippines", "PH"),
    ("Poland", "PL"), ("Portugal", "PT"), ("Qatar", "QA"), ("Romania", "RO"),
    ("Russia", "RU"), ("Russian Federation", "RU"), ("Saudi Arabia", "SA"),
    ("Singapore", "SG"), ("Slovakia", "SK"), ("Slovenia", "SI"), ("South Africa", "ZA"),
    ("South Korea", "KR"), ("Korea, Republic of", "KR"), ("Spain", "ES"), ("Sweden", "SE"),
    ("Switzerland", "CH"), ("Taiwan", "TW"), ("Thailand", "TH"), ("Turkey", "TR"),
    ("Turkiye", "TR"), ("Ukraine", "UA"), ("United Arab Emirates", "AE"),
    ("United Kingdom", "GB"), ("United States", "US"), ("United States of America", "US"),
    ("Vietnam", "VN"), ("Viet Nam", "VN"),
];

pub(crate) fn normalize_cc(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.len() == 2 && s.bytes().all(|b| b.is_ascii_alphabetic()) {
        let up = s.to_ascii_uppercase();
        (up != "XX" && up != "??").then_some(up)
    } else {
        None
    }
}

fn country_name_to_code(name: Option<&str>) -> Option<String> {
    let n = name?.trim();
    COUNTRY_NAMES.iter().find(|(l, _)| l.eq_ignore_ascii_case(n)).map(|(_, cc)| (*cc).to_string())
}

fn country_code_to_name(cc: &str) -> Option<&'static str> {
    COUNTRY_NAMES.iter().find(|(_, code)| code.eq_ignore_ascii_case(cc)).map(|(l, _)| *l)
}

fn clean_str(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("unknown") || s == "-" || s == "N/A" {
        None
    } else {
        Some(s.to_string())
    }
}

fn ptr_str(v: &Value, ptr: &str) -> Option<String> {
    clean_str(v.pointer(ptr).and_then(Value::as_str))
}

fn parse_asn_token(raw: &str) -> Option<String> {
    let token = raw.split_whitespace().next()?;
    let digits = token.strip_prefix("AS").or_else(|| token.strip_prefix("as")).unwrap_or(token);
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| format!("AS{digits}"))
}

fn split_as_org(raw: Option<&str>) -> (Option<String>, Option<String>) {
    let Some(trimmed) = clean_str(raw) else { return (None, None) };
    if let Some((first, rest)) = trimmed.split_once(' ') {
        if let Some(asn) = parse_asn_token(first) {
            return (Some(asn), clean_str(Some(rest)));
        }
    }
    match parse_asn_token(&trimmed) {
        Some(asn) => (Some(asn), None),
        None => (None, Some(trimmed)),
    }
}

/// Canonicalize legacy POSIX/ICU aliases (`US/Pacific` -> `America/Los_Angeles`) while keeping
/// modern regional IANA names (`America/Toronto`, `Australia/Melbourne`) intact.
fn canonicalize_emitted_tz(raw: &str) -> String {
    let t = raw.trim();
    let legacy = matches!(
        t,
        "US/Pacific" | "PST8PDT" | "US/Eastern" | "EST5EDT" | "US/East-Indiana" | "US/Michigan"
        | "US/Central" | "CST6CDT" | "US/Mountain" | "MST7MDT" | "US/Arizona" | "US/Alaska"
        | "US/Hawaii" | "Asia/Calcutta" | "Asia/Saigon" | "Asia/Katmandu" | "Asia/Rangoon"
        | "Asia/Ulan_Bator" | "Asia/Dacca" | "Asia/Thimbu" | "Atlantic/Faeroe" | "America/Godthab"
        | "America/Buenos_Aires" | "PRC" | "Hongkong" | "Japan" | "Singapore" | "ROK" | "ROC"
        | "GB" | "GB-Eire" | "Europe/Kiev" | "Etc/UTC" | "Etc/GMT" | "Etc/UCT" | "Etc/Universal"
        | "Etc/Zulu" | "GMT" | "UCT" | "Universal"
    );
    if legacy { normalize_timezone(t).to_string() } else { t.to_string() }
}

pub(crate) fn ipinfo_data_node(v: &Value) -> &Value {
    v.get("data").filter(|d| d.is_object()).unwrap_or(v)
}

pub(crate) fn parse_ipinfo(v: &Value) -> Option<GeoSample> {
    let d = ipinfo_data_node(v);
    let (org_asn, org_name) = split_as_org(d.get("org").and_then(Value::as_str));
    let asn = ptr_str(d, "/asn/asn").and_then(|s| parse_asn_token(&s)).or(org_asn);
    let isp = ptr_str(d, "/asn/name").or_else(|| ptr_str(d, "/company/name")).or(org_name);
    let cc = normalize_cc(d.get("country").and_then(Value::as_str))
        .or_else(|| normalize_cc(d.get("countryCode").and_then(Value::as_str)));
    let sample = GeoSample {
        provider: GeoProvider::IpInfo,
        country: cc.as_deref().and_then(country_code_to_name).map(String::from),
        country_code: cc,
        region: ptr_str(d, "/region"),
        city: ptr_str(d, "/city"),
        timezone: ptr_str(d, "/timezone"),
        isp,
        asn,
    };
    sample.has_any_geo().then_some(sample)
}

pub(crate) fn parse_ipwho(v: &Value) -> Option<GeoSample> {
    if v.get("success").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let asn = v.pointer("/connection/asn").and_then(|a| {
        a.as_u64().filter(|&n| n > 0).map(|n| format!("AS{n}"))
            .or_else(|| a.as_str().and_then(parse_asn_token))
    });
    let sample = GeoSample {
        provider: GeoProvider::IpWho,
        country_code: normalize_cc(v.get("country_code").and_then(Value::as_str)),
        country: ptr_str(v, "/country"),
        region: ptr_str(v, "/region"),
        city: ptr_str(v, "/city"),
        timezone: ptr_str(v, "/timezone/id").or_else(|| ptr_str(v, "/timezone")),
        isp: ptr_str(v, "/connection/isp").or_else(|| ptr_str(v, "/connection/org")),
        asn,
    };
    sample.has_any_geo().then_some(sample)
}

pub(crate) fn parse_ipapi_is(v: &Value) -> Option<GeoSample> {
    if v.get("error").is_some() {
        return None;
    }
    let nested_asn = v.pointer("/asn/asn").and_then(|a| {
        a.as_u64().filter(|&n| n > 0).map(|n| format!("AS{n}"))
            .or_else(|| a.as_str().and_then(parse_asn_token))
    });
    let (flat_asn, flat_asn_org) = split_as_org(v.get("asn").and_then(Value::as_str));
    let country = ptr_str(v, "/location/country").or_else(|| ptr_str(v, "/country"));
    let country_code = normalize_cc(v.pointer("/location/country_code").and_then(Value::as_str))
        .or_else(|| country_name_to_code(country.as_deref()));
    let sample = GeoSample {
        provider: GeoProvider::IpApiIs,
        country_code,
        country,
        region: ptr_str(v, "/location/state").or_else(|| ptr_str(v, "/region")),
        city: ptr_str(v, "/location/city").or_else(|| ptr_str(v, "/city")),
        timezone: ptr_str(v, "/location/timezone").or_else(|| ptr_str(v, "/timezone")),
        isp: ptr_str(v, "/asn/org")
            .or_else(|| ptr_str(v, "/company/name"))
            .or_else(|| ptr_str(v, "/company"))
            .or(flat_asn_org),
        asn: nested_asn.or(flat_asn),
    };
    sample.has_any_geo().then_some(sample)
}

pub(crate) fn parse_ipquery(v: &Value) -> Option<GeoSample> {
    let asn = v.pointer("/isp/asn").and_then(|a| {
        a.as_u64().filter(|&n| n > 0).map(|n| format!("AS{n}"))
            .or_else(|| a.as_str().and_then(parse_asn_token))
    });
    let sample = GeoSample {
        provider: GeoProvider::IpQuery,
        country_code: normalize_cc(v.pointer("/location/country_code").and_then(Value::as_str)),
        country: ptr_str(v, "/location/country"),
        region: ptr_str(v, "/location/state"),
        city: ptr_str(v, "/location/city"),
        timezone: ptr_str(v, "/location/timezone"),
        isp: ptr_str(v, "/isp/isp").or_else(|| ptr_str(v, "/isp/org")),
        asn,
    };
    sample.has_any_geo().then_some(sample)
}

pub(crate) fn parse_ipapi_com(v: &Value) -> Option<GeoSample> {
    if v.get("status").and_then(Value::as_str) != Some("success") {
        return None;
    }
    let (asn, _) = split_as_org(v.get("as").and_then(Value::as_str));
    let sample = GeoSample {
        provider: GeoProvider::IpApiCom,
        country_code: normalize_cc(v.get("countryCode").and_then(Value::as_str)),
        country: ptr_str(v, "/country"),
        region: ptr_str(v, "/regionName"),
        city: ptr_str(v, "/city"),
        timezone: ptr_str(v, "/timezone"),
        isp: ptr_str(v, "/isp").or_else(|| ptr_str(v, "/org")),
        asn,
    };
    sample.has_any_geo().then_some(sample)
}

pub(crate) fn parse_ippure(v: &Value) -> Option<GeoSample> {
    let asn = v.get("asn").and_then(|a| {
        a.as_u64().filter(|&n| n > 0).map(|n| format!("AS{n}"))
            .or_else(|| a.as_str().and_then(parse_asn_token))
    });
    let sample = GeoSample {
        provider: GeoProvider::IpPure,
        country_code: normalize_cc(v.get("countryCode").and_then(Value::as_str)),
        country: ptr_str(v, "/country"),
        region: ptr_str(v, "/region"),
        city: ptr_str(v, "/city"),
        timezone: ptr_str(v, "/timezone"),
        isp: ptr_str(v, "/asOrganization"),
        asn,
    };
    sample.has_any_field().then_some(sample)
}

pub(crate) fn parse_proxycheck(v: &Value) -> Option<GeoSample> {
    let sample = GeoSample {
        provider: GeoProvider::ProxyCheck,
        country_code: normalize_cc(v.get("isocode").and_then(Value::as_str)),
        country: ptr_str(v, "/country"),
        region: ptr_str(v, "/region"),
        city: ptr_str(v, "/city"),
        timezone: ptr_str(v, "/timezone"),
        isp: ptr_str(v, "/provider").or_else(|| ptr_str(v, "/organisation")),
        asn: ptr_str(v, "/asn").and_then(|s| parse_asn_token(&s)),
    };
    sample.has_any_field().then_some(sample)
}

fn vote_string_bucket(
    votes: &[(String, String, u32)],
    prefer_key: Option<&str>,
    fallback_prefer_key: Option<&str>,
) -> Option<(String, String, usize, usize)> {
    if votes.is_empty() {
        return None;
    }
    let mut tally: HashMap<&str, (usize, u32, &str, u32)> = HashMap::new();
    for (norm, display, weight) in votes {
        let entry = tally.entry(norm.as_str()).or_insert((0, 0, display.as_str(), *weight));
        entry.0 += 1;
        entry.1 = entry.1.saturating_add(*weight);
        if *weight > entry.3 {
            entry.2 = display.as_str();
            entry.3 = *weight;
        }
    }
    let max_votes = tally.values().map(|v| v.0).max()?;
    let runner_up = tally.values().map(|v| v.0).filter(|&c| c < max_votes).max().unwrap_or(0);
    let tied: Vec<(&str, usize, u32, &str)> = tally
        .iter()
        .filter(|(_, v)| v.0 == max_votes)
        .map(|(k, v)| (*k, v.0, v.1, v.2))
        .collect();
    let effective_runner_up = if tied.len() >= 2 { max_votes } else { runner_up };

    let chosen = prefer_key
        .and_then(|pref| tied.iter().find(|(k, ..)| *k == pref).copied())
        .or_else(|| fallback_prefer_key.and_then(|pref| tied.iter().find(|(k, ..)| *k == pref).copied()))
        .or_else(|| tied.into_iter().max_by(|a, b| a.2.cmp(&b.2).then_with(|| b.0.cmp(a.0))))?;
    Some((chosen.0.to_string(), chosen.3.to_string(), chosen.1, effective_runner_up))
}

/// Majority-vote geography across independent GeoIP sources, break ties via Cloudflare `colo`
/// and source trust order, and exclude country/timezone outliers from city/region/classification.
pub(crate) fn vote_geo<'a>(
    primary: &'a [GeoSample],
    secondary: &'a [GeoSample],
    trace_loc: Option<&str>,
    claude_colo: Option<&str>,
) -> GeoVoteOutcome {
    let hint = claude_colo.and_then(colo_hint);
    let trace_cc = normalize_cc(trace_loc);
    let primary_sources = primary.iter().filter(|s| s.has_any_geo()).count();
    let degraded = primary_sources < 2;
    let voters: &[GeoSample] = if !primary.is_empty() { primary } else { secondary };

    // 1. Country code vote; ties break via Cloudflare trace_loc -> colo -> trust order.
    let cc_votes: Vec<(String, String, u32)> = voters
        .iter()
        .filter_map(|s| s.country_code.as_ref().map(|cc| (cc.clone(), cc.clone(), s.provider.trust_weight())))
        .collect();
    let (voted_cc, cc_win_votes, cc_runner_up) =
        match vote_string_bucket(&cc_votes, trace_cc.as_deref(), hint.map(|h| h.country)) {
            Some((cc, _, wins, runner)) => (Some(cc), wins, runner),
            None => (trace_cc.clone().or_else(|| secondary.iter().find_map(|s| s.country_code.clone())), 0, 0),
        };
    let country_code = voted_cc.unwrap_or_else(|| "??".to_string());
    let country_consensus = cc_win_votes >= 2
        || (cc_win_votes >= 1 && trace_cc.as_deref().is_some_and(|t| t == country_code.as_str()));

    // 2. Timezone vote among voters not contradicting voted country.
    let cc_ok = |s: &GeoSample| {
        country_code == "??" || s.country_code.as_deref().is_none_or(|cc| cc == country_code.as_str())
    };
    let tz_votes_from = |slice: &[GeoSample]| -> Vec<(String, String, u32)> {
        slice.iter().filter(|s| cc_ok(s)).filter_map(|s| {
            let raw = s.timezone.as_deref()?;
            Some((normalize_timezone(raw).to_string(), canonicalize_emitted_tz(raw), s.provider.trust_weight()))
        }).collect()
    };
    let mut tz_votes = tz_votes_from(voters);
    if tz_votes.is_empty() && !primary.is_empty() {
        tz_votes = tz_votes_from(secondary);
    }
    let hint_norm_tz = hint.map(|h| normalize_timezone(h.timezone));
    let (voted_norm_tz, ip_timezone, tz_win_votes) = match vote_string_bucket(&tz_votes, hint_norm_tz, None) {
        Some((norm, emitted, wins, _)) => (Some(norm), Some(emitted), wins),
        None => (None, None, 0),
    };
    let tz_colo_corroborated = hint_norm_tz.zip(voted_norm_tz.as_deref()).is_some_and(|(h, v)| h == v);
    let timezone_consensus = tz_win_votes >= 2 || (tz_win_votes >= 1 && tz_colo_corroborated);

    // 3. Flag country/timezone outliers across primary and secondary providers.
    let mut outliers = Vec::new();
    for s in primary.iter().chain(secondary.iter()) {
        let cc_bad = country_consensus && s.country_code.as_deref().is_some_and(|cc| cc != country_code.as_str());
        let tz_bad = timezone_consensus && voted_norm_tz.as_deref().is_some_and(|vtz| {
            s.timezone.as_deref().is_some_and(|stz| normalize_timezone(stz) != vtz)
        });
        if cc_bad || tz_bad {
            outliers.push(GeoOutlier {
                provider: s.provider,
                country_code: s.country_code.clone(),
                timezone: s.timezone.clone(),
            });
        }
    }
    let is_out = |p: GeoProvider| outliers.iter().any(|o| o.provider == p);

    // 4. Vote city & region strictly from non-outlier sources matching voted country + timezone.
    let aligned_pool = |slice: &'a [GeoSample], require_tz_match: bool| -> Vec<&'a GeoSample> {
        slice.iter().filter(|s| !is_out(s.provider) && cc_ok(s)).filter(|s| {
            !require_tz_match || match voted_norm_tz.as_deref() {
                Some(vtz) => s.timezone.as_deref().is_some_and(|stz| normalize_timezone(stz) == vtz),
                None => true,
            }
        }).collect()
    };
    let mut city_pool = aligned_pool(voters, true);
    if city_pool.iter().all(|s| s.city.is_none()) {
        city_pool = aligned_pool(voters, false);
    }
    if city_pool.iter().all(|s| s.city.is_none()) && !primary.is_empty() {
        city_pool = aligned_pool(secondary, true);
        if city_pool.iter().all(|s| s.city.is_none()) {
            city_pool = aligned_pool(secondary, false);
        }
    }
    let city_votes: Vec<(String, String, u32)> = city_pool.iter().filter_map(|s| {
        s.city.as_ref().map(|c| (c.to_ascii_lowercase(), c.clone(), s.provider.trust_weight()))
    }).collect();
    let hint_city_lower = hint.map(|h| h.city.to_ascii_lowercase());
    let (voted_city_lower, city) = match vote_string_bucket(&city_votes, hint_city_lower.as_deref(), None) {
        Some((low, display, _, _)) => (Some(low), display),
        None => (None, "Unknown".to_string()),
    };
    let region_pool: Vec<&GeoSample> = if let Some(ref c_low) = voted_city_lower {
        let matched: Vec<&GeoSample> = city_pool.iter().copied()
            .filter(|s| s.city.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(c_low)))
            .collect();
        if matched.iter().any(|s| s.region.is_some()) { matched } else { city_pool.clone() }
    } else {
        city_pool.clone()
    };
    let region_votes: Vec<(String, String, u32)> = region_pool.iter().filter_map(|s| {
        s.region.as_ref().map(|r| (r.to_ascii_lowercase(), r.clone(), s.provider.trust_weight()))
    }).collect();
    let region = vote_string_bucket(&region_votes, None, None).map(|(_, d, _, _)| d).unwrap_or_default();

    let mut ranked_aligned: Vec<&GeoSample> = primary.iter().chain(secondary.iter())
        .filter(|s| !is_out(s.provider) && cc_ok(s))
        .collect();
    ranked_aligned.sort_by_key(|a| std::cmp::Reverse(a.provider.trust_weight()));

    let country = ranked_aligned.iter().find_map(|s| s.country.clone())
        .or_else(|| country_code_to_name(&country_code).map(String::from))
        .unwrap_or_else(|| "Unknown".to_string());
    let isp = ranked_aligned.iter().find_map(|s| s.isp.clone())
        .or_else(|| primary.iter().chain(secondary.iter()).filter(|s| cc_ok(s)).find_map(|s| s.isp.clone()))
        .unwrap_or_else(|| "Unknown ISP".to_string());
    let asn = ranked_aligned.iter().find_map(|s| s.asn.clone())
        .or_else(|| primary.iter().chain(secondary.iter()).filter(|s| cc_ok(s)).find_map(|s| s.asn.clone()))
        .unwrap_or_else(|| "Unknown".to_string());

    // 5. Flag genuine multi-source country split (never a single stale outlier).
    let cf_disagrees = country_consensus && trace_cc.as_deref().is_some_and(|t| t != country_code.as_str());
    let geo_mismatch_detail = (cc_runner_up >= 2 || cf_disagrees).then(|| {
        let mut parts = Vec::new();
        if let Some(ref t) = trace_cc { parts.push(format!("Cloudflare: {t}")); }
        for s in primary {
            if let Some(ref cc) = s.country_code { parts.push(format!("{}: {}", s.provider.label(), cc)); }
        }
        format!("多源地区标注存在分歧（{}），可能为跨区广播段", parts.join(" / "))
    });

    GeoVoteOutcome {
        country_code, country, region, city, isp, asn, ip_timezone,
        primary_sources, degraded, country_consensus, timezone_consensus,
        outliers, geo_mismatch_detail,
    }
}

pub(crate) async fn fetch_json_with_breaker(
    client: &Client,
    url: &str,
    provider: Option<&'static str>,
) -> Option<Value> {
    if provider.is_some_and(is_provider_circuit_open) {
        return None;
    }
    let mut req = client.get(url);
    if url.contains("ipinfo.io/widget") {
        req = req.header("Referer", "https://ipinfo.io/");
    }
    let resp = req.send().await.ok()?;
    let status = resp.status().as_u16();
    if status == 429 || status == 403 {
        if let Some(p) = provider {
            trip_provider_circuit(p);
        }
        return None;
    }
    if !resp.status().is_success() {
        return None;
    }
    let body = crate::probe::read_bounded_bytes(resp, crate::probe::MAX_INTEL_BODY_BYTES).await?;
    serde_json::from_slice::<Value>(&body).ok()
}

/// Rich IPinfo lookup for Phase-2 purity: tries widget demo first, falls back to free `/json`.
pub(crate) async fn fetch_ipinfo_with_fallback(client: &Client, ip: &str) -> Option<Value> {
    let widget_url = format!("https://ipinfo.io/widget/demo/{}", ip);
    if let Some(v) = fetch_json_with_breaker(client, &widget_url, Some("ipinfo")).await {
        if v.get("data").is_some_and(Value::is_object) {
            return Some(v);
        }
    }
    let json_url = format!("https://ipinfo.io/{}/json", ip);
    fetch_json_with_breaker(client, &json_url, Some("ipinfo_json")).await
}

async fn fetch_across_clients(clients: &[&Client], url: &str, provider: &'static str) -> Option<Value> {
    for client in clients {
        if let Some(v) = fetch_json_with_breaker(client, url, Some(provider)).await {
            return Some(v);
        }
    }
    None
}

/// Concurrent 4-source HTTPS-only GeoIP lookup + voting for `detect::lookup_ip_geo` and
/// `space_exit::probe_exit` (never sends exit metadata over plaintext HTTP).
pub(crate) async fn fetch_and_vote_https_geo(
    clients: &[&Client],
    ip: &str,
    trace_loc: Option<&str>,
    claude_colo: Option<&str>,
) -> GeoVoteOutcome {
    let ipinfo_url = format!("https://ipinfo.io/{}/json", ip);
    let ipwho_url = format!("https://ipwho.is/{}", ip);
    let ipapi_is_url = format!("https://api.ipapi.is/?q={}", ip);
    let ipquery_url = format!("https://api.ipquery.io/{}", ip);
    let (raw_info, raw_who, raw_api_is, raw_query) = tokio::join!(
        fetch_across_clients(clients, &ipinfo_url, "ipinfo_json"),
        fetch_across_clients(clients, &ipwho_url, "ipwho"),
        fetch_across_clients(clients, &ipapi_is_url, "ipapi_is"),
        fetch_across_clients(clients, &ipquery_url, "ipquery"),
    );
    let mut primary = Vec::with_capacity(4);
    if let Some(s) = raw_info.as_ref().and_then(parse_ipinfo) { primary.push(s); }
    if let Some(s) = raw_who.as_ref().and_then(parse_ipwho) { primary.push(s); }
    if let Some(s) = raw_api_is.as_ref().and_then(parse_ipapi_is) { primary.push(s); }
    if let Some(s) = raw_query.as_ref().and_then(parse_ipquery) { primary.push(s); }
    let outcome = vote_geo(&primary, &[], trace_loc, claude_colo);
    outcome.log_diagnostics(ip);
    outcome
}

#[cfg(test)]
#[path = "geo_vote_tests.rs"]
mod tests;
