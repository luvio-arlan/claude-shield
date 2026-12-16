//! In-Engine Self-Test & Privacy Shield Integrity Model.
//!
//! CRITICAL ZERO-JS-SHIMS CONTRACT:
//! - NEVER inject JS shims to spoof `Date`, `Intl.DateTimeFormat`, or delete/overwrite
//!   `window.RTCPeerConnection`!
//! - The self-test script below is strictly READ-ONLY observational measurement inside WebView2:
//!   1. Main-thread `Intl.DateTimeFormat().resolvedOptions().timeZone`
//!   2. Web Worker `Intl.DateTimeFormat().resolvedOptions().timeZone` (verifies `Target.setAutoAttach`)
//!   3. `navigator.language` & `Intl.DateTimeFormat().resolvedOptions().locale`
//!   4. Real `RTCPeerConnection` ICE candidate gathering — verifies ZERO host / local IPv4/IPv6
//!      leak candidates (validates Chromium `--force-webrtc-ip-handling-policy=disable_non_proxied_udp`).
//!   5. Local-port scan check — verifies a fetch to `http://127.0.0.1:17897/` is blocked by the
//!      0ms WebResourceRequested filter.
//! - Never count a shield as verified green before the in-engine self-test completes!

use crate::cli::is_canonical_uuid;
use crate::rules::is_private_or_loopback_host;
use crate::tz_alias::same_tz;
use serde::{Deserialize, Serialize};

pub const PINNED_LANGUAGE: &str = "en-US";

/// Chromium's W3C mDNS ICE host obfuscation (`<canonical-uuid>.local`) conceals real LAN IPs
/// with a random per-connection UUIDv4 (zero IP/hostname bits). Real private IPs and non-UUID
/// `.local` hostnames (e.g. `my-pc.local`) remain flagged as leaks.
pub fn is_mdns_obfuscated_ice_host(candidate_ip: &str) -> bool {
    let clean = candidate_ip.trim().trim_end_matches('.').to_ascii_lowercase();
    clean.strip_suffix(".local").is_some_and(is_canonical_uuid)
}

pub fn is_leaked_ice_candidate(ip: &str) -> bool {
    !is_mdns_obfuscated_ice_host(ip) && is_private_or_loopback_host(ip)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SelfTestReport {
    pub timezone: String,
    pub worker_timezone: String,
    pub language: String,
    pub intl_locale: String,
    /// Raw ICE candidate IP addresses observed during real `RTCPeerConnection` gathering.
    pub ice_candidate_ips: Vec<String>,
    /// True if ANY observed ICE candidate leaked a local / private / link-local / mDNS host IP.
    pub webrtc_local_ip_leaked: bool,
    /// True if a probe to `http://127.0.0.1:17897/` from a remote origin was blocked.
    pub local_port_scan_blocked: bool,
}

impl SelfTestReport {
    /// Evaluate leaked IPs conservatively: flag any raw private/loopback/link-local IP or non-UUID
    /// hostname (allowing only Chromium's randomized W3C `<uuid>.local` mDNS concealment tokens).
    pub fn has_webrtc_leak(&self) -> bool {
        if self.webrtc_local_ip_leaked {
            return true;
        }
        self.ice_candidate_ips
            .iter()
            .any(|ip| is_leaked_ice_candidate(ip))
    }

    pub fn failure_summary(&self, expected_timezone: &str) -> Vec<String> {
        let mut issues = Vec::new();
        if expected_timezone.is_empty() || !same_tz(&self.timezone, expected_timezone) {
            issues.push(format!("主时区={}≠{}", self.timezone, expected_timezone));
        }
        if expected_timezone.is_empty() || !same_tz(&self.worker_timezone, expected_timezone) {
            issues.push(format!("Worker时区={}≠{}", self.worker_timezone, expected_timezone));
        }
        if self.language != PINNED_LANGUAGE {
            issues.push(format!("语言={}≠{}", self.language, PINNED_LANGUAGE));
        }
        let locale_ok = self.intl_locale.is_empty()
            || self.intl_locale.to_ascii_lowercase().starts_with("en-us");
        if !locale_ok {
            issues.push(format!("区域={}", self.intl_locale));
        }
        if self.has_webrtc_leak() {
            issues.push(format!("WebRTC候选={:?}", self.ice_candidate_ips));
        }
        if !self.local_port_scan_blocked {
            issues.push("本地端口探测未拦截".to_string());
        }
        issues
    }

    pub fn is_coherent(&self, expected_timezone: &str) -> bool {
        if expected_timezone.is_empty() || self.timezone.is_empty() {
            return false;
        }
        let locale_ok = self.intl_locale.is_empty()
            || self.intl_locale.to_ascii_lowercase().starts_with("en-us");
        same_tz(&self.timezone, expected_timezone)
            && same_tz(&self.worker_timezone, expected_timezone)
            && self.language == PINNED_LANGUAGE
            && locale_ok
            && !self.has_webrtc_leak()
            && self.local_port_scan_blocked
    }
}

/// 6-shield integrity state matching macOS `AegisIntegrity` (`browser/Sources/AegisEngine.swift`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AegisIntegrity {
    pub timezone_pinned: bool,
    pub webrtc_policy_configured: bool,
    pub proxy_pinned: bool,
    pub local_port_scan_filter_active: bool,
    pub tracker_blocker_active: bool,
    pub https_first_enabled: bool,
    pub self_test: Option<SelfTestReport>,
}

impl AegisIntegrity {
    pub fn new() -> Self {
        Self {
            https_first_enabled: true,
            ..Self::default()
        }
    }

    /// WebRTC is ONLY counted green after the in-engine self-test completes with zero local IP leaks.
    pub fn webrtc_verified_safe(&self) -> bool {
        self.self_test
            .as_ref()
            .map(|t| !t.has_webrtc_leak())
            .unwrap_or(false)
    }

    /// Timezone is ONLY counted green when both CDP pin succeeded AND self-test verified main+worker TZ.
    pub fn timezone_verified(&self, expected_tz: &str) -> bool {
        if !self.timezone_pinned || expected_tz.is_empty() {
            return false;
        }
        self.self_test
            .as_ref()
            .map(|t| same_tz(&t.timezone, expected_tz) && same_tz(&t.worker_timezone, expected_tz))
            .unwrap_or(false)
    }

    /// Local-port scan shield is ONLY verified green once both filter is attached and self-test observed block.
    pub fn local_port_scan_verified(&self) -> bool {
        self.local_port_scan_filter_active
            && self
                .self_test
                .as_ref()
                .map(|t| t.local_port_scan_blocked)
                .unwrap_or(false)
    }

    /// Total verified green shields out of 6 (mirrors macOS `activeShieldCount`, never fakes green before self-test).
    pub fn active_shield_count(&self, expected_tz: &str) -> usize {
        [
            self.timezone_verified(expected_tz),
            self.webrtc_verified_safe(),
            self.proxy_pinned,
            self.local_port_scan_verified(),
            self.tracker_blocker_active,
            self.https_first_enabled,
        ]
        .into_iter()
        .filter(|&ok| ok)
        .count()
    }

    pub fn is_coherent(&self, expected_tz: &str) -> bool {
        self.proxy_pinned
            && self.timezone_pinned
            && self.local_port_scan_filter_active
            && self.tracker_blocker_active
            && self
                .self_test
                .as_ref()
                .map(|t| t.is_coherent(expected_tz))
                .unwrap_or(false)
    }
}

/// Extract IP literals from a WebRTC ICE candidate SDP attribute string.
/// Example: `"candidate:842163049 1 udp 1677729535 192.168.1.42 54321 typ host generation 0"`
pub fn extract_ice_candidate_ip(candidate: &str) -> Option<String> {
    let parts: Vec<&str> = candidate.split_whitespace().collect();
    // Standard RFC 5245 layout: candidate:<foundation> <component> <protocol> <priority> <ip> <port> typ <type>
    if parts.len() >= 6 && parts[0].starts_with("candidate:") {
        return Some(parts[4].to_string());
    }
    None
}

/// Read-only observational self-test JavaScript executed inside WebView2.
/// ZERO mutations to any DOM/JS prototype (`Date`, `Intl`, `RTCPeerConnection` untouched).
pub const SELF_TEST_PROBE_JS: &str = r#"(function() {
  return (async function() {
    const mainTz = Intl.DateTimeFormat().resolvedOptions().timeZone || "";
    const intlLocale = Intl.DateTimeFormat().resolvedOptions().locale || "";
    const lang = navigator.language || "";
    const workerTz = await new Promise(resolve => {
      let done = false;
      const finish = v => { if (!done) { done = true; resolve(v || ""); } };
      try {
        const src = "postMessage(Intl.DateTimeFormat().resolvedOptions().timeZone || '')";
        const u = URL.createObjectURL(new Blob([src], { type: "text/javascript" }));
        const w = new Worker(u);
        w.onmessage = e => { w.terminate(); URL.revokeObjectURL(u); finish(String(e.data || "")); };
        w.onerror = () => { w.terminate(); URL.revokeObjectURL(u); finish(""); };
        setTimeout(() => { try { w.terminate(); } catch (_) {} URL.revokeObjectURL(u); finish(""); }, 1800);
      } catch (_) {
        finish("");
      }
    });
    const iceIps = await new Promise(resolve => {
      const found = [];
      let done = false;
      const finish = () => { if (!done) { done = true; try { if (pc) pc.close(); } catch (_) {} resolve(found); } };
      if (typeof RTCPeerConnection === "undefined") { finish(); return; }
      let pc = null;
      try {
        pc = new RTCPeerConnection({ iceServers: [] });
        pc.createDataChannel("aegis-probe");
        pc.onicecandidate = ev => {
          if (!ev.candidate) { finish(); return; }
          const c = ev.candidate.candidate || "";
          const parts = c.split(/\s+/);
          if (parts.length >= 6 && parts[4]) {
            found.push(parts[4]);
          }
        };
        pc.onicegatheringstatechange = () => {
          if (pc && pc.iceGatheringState === "complete") { finish(); }
        };
        pc.createOffer().then(o => pc.setLocalDescription(o)).catch(() => finish());
      } catch (_) {
        finish();
      }
      setTimeout(() => { try { if (pc) pc.close(); } catch (_) {} finish(); }, 1500);
    });
    let localBlocked = false;
    try {
      const resp = await fetch("http://127.0.0.1:17897/__aegis_scan_probe");
      localBlocked = resp.status === 403 && resp.headers.get("X-Aegis-Blocked") === "1";
    } catch (_) {
      localBlocked = true;
    }
    const payload = {
      timezone: mainTz,
      worker_timezone: workerTz,
      language: lang,
      intl_locale: intlLocale,
      ice_candidate_ips: iceIps,
      webrtc_local_ip_leaked: false,
      local_port_scan_blocked: localBlocked
    };
    if (window.chrome && window.chrome.webview) {
      window.chrome.webview.postMessage({ type: "aegis_self_test", payload });
    }
    return JSON.stringify(payload);
  })();
})();"#;

/// Observational smoke-test probe JS matching macOS `AegisSmokeTest.probeJS`,
/// plus ICE candidate local-IP leak and local-port scan checks.
pub const SMOKE_TEST_PROBE_JS: &str = r#"(function() {
  return (async function() {
    const mainTz = Intl.DateTimeFormat().resolvedOptions().timeZone || "";
    const intlLocale = Intl.DateTimeFormat().resolvedOptions().locale || "";
    const lang = navigator.language || "";
    const worker = await new Promise(resolve => {
      let done = false;
      const finish = v => { if (!done) { done = true; resolve(v); } };
      try {
        const src = "postMessage({tz: Intl.DateTimeFormat().resolvedOptions().timeZone, locale: Intl.DateTimeFormat().resolvedOptions().locale, lang: navigator.language})";
        const u = URL.createObjectURL(new Blob([src], { type: "text/javascript" }));
        const w = new Worker(u);
        w.onmessage = e => { w.terminate(); URL.revokeObjectURL(u); finish(e.data); };
        w.onerror = () => { w.terminate(); URL.revokeObjectURL(u); finish(null); };
        setTimeout(() => { try { w.terminate(); } catch (_) {} URL.revokeObjectURL(u); finish(null); }, 1500);
      } catch (_) {
        finish(null);
      }
    });
    const iceIps = await new Promise(resolve => {
      const found = [];
      let done = false;
      const finish = () => { if (!done) { done = true; try { if (pc) pc.close(); } catch (_) {} resolve(found); } };
      if (typeof RTCPeerConnection === "undefined") { finish(); return; }
      let pc = null;
      try {
        pc = new RTCPeerConnection({ iceServers: [] });
        pc.createDataChannel("aegis-smoke");
        pc.onicecandidate = ev => {
          if (!ev.candidate) { finish(); return; }
          const parts = (ev.candidate.candidate || "").split(/\s+/);
          if (parts.length >= 6 && parts[4]) { found.push(parts[4]); }
        };
        pc.onicegatheringstatechange = () => {
          if (pc && pc.iceGatheringState === "complete") { finish(); }
        };
        pc.createOffer().then(o => pc.setLocalDescription(o)).catch(() => finish());
      } catch (_) {
        finish();
      }
      setTimeout(() => { try { if (pc) pc.close(); } catch (_) {} finish(); }, 1500);
    });
    let localPortBlocked = false;
    try {
      const resp = await fetch("http://127.0.0.1:17897/__aegis_scan_probe");
      localPortBlocked = resp.status === 403 && resp.headers.get("X-Aegis-Blocked") === "1";
    } catch (_) {
      localPortBlocked = true;
    }
    const payload = {
      url: location.href,
      tz: mainTz,
      locale: intlLocale,
      lang: lang,
      langs: navigator.languages || [],
      date: new Date(2026, 0, 1).toString(),
      ua: navigator.userAgent,
      worker: worker,
      ice_candidate_ips: iceIps,
      local_port_scan_blocked: localPortBlocked,
      text: (document.body ? document.body.innerText : "").slice(0, 400)
    };
    if (window.chrome && window.chrome.webview) {
      window.chrome.webview.postMessage({ type: "aegis_smoke_result", payload });
    }
    return JSON.stringify(payload);
  })();
})();"#;

/// Structured JSON output printed by `Aegis.exe --smoke-test <url>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmokeTestOutput {
    pub ok: bool,
    pub url: String,
    pub expected_tz: String,
    pub tz: String,
    pub worker_tz: String,
    pub lang: String,
    pub locale: String,
    pub ice_candidate_ips: Vec<String>,
    pub webrtc_local_ip_leaked: bool,
    pub local_port_scan_blocked: bool,
    pub ua: String,
    pub text: String,
    pub error: Option<String>,
}

/// Evaluate raw smoke-test JSON payload against the expected timezone and anti-leak invariants.
pub fn evaluate_smoke_payload(
    raw_json: &str,
    expected_tz: &str,
) -> Result<SmokeTestOutput, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("invalid smoke JSON: {}", e))?;
    let url = val
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let tz = val
        .get("tz")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let worker_tz = val
        .pointer("/worker/tz")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let lang = val
        .get("lang")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let locale = val
        .get("locale")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let ice_ips: Vec<String> = val
        .get("ice_candidate_ips")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let local_port_scan_blocked = val
        .get("local_port_scan_blocked")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let ua = val
        .get("ua")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let text = val
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();

    let leaked = ice_ips.iter().any(|ip| is_leaked_ice_candidate(ip));
    let report = SelfTestReport {
        timezone: tz.clone(),
        worker_timezone: worker_tz.clone(),
        language: lang.clone(),
        intl_locale: locale.clone(),
        ice_candidate_ips: ice_ips.clone(),
        webrtc_local_ip_leaked: leaked,
        local_port_scan_blocked,
    };
    let ok = report.is_coherent(expected_tz);
    let error = if ok {
        None
    } else {
        Some(format!(
            "self-test failed: tz={} worker_tz={} expected_tz={} lang={} leaked={} local_blocked={}",
            tz, worker_tz, expected_tz, lang, leaked, local_port_scan_blocked
        ))
    };

    Ok(SmokeTestOutput {
        ok,
        url,
        expected_tz: expected_tz.to_string(),
        tz,
        worker_tz,
        lang,
        locale,
        ice_candidate_ips: ice_ips,
        webrtc_local_ip_leaked: leaked,
        local_port_scan_blocked,
        ua,
        text,
        error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_counts_shields_green_before_self_test_completes() {
        let mut integrity = AegisIntegrity::new();
        integrity.timezone_pinned = true;
        integrity.webrtc_policy_configured = true;
        integrity.proxy_pinned = true;
        integrity.local_port_scan_filter_active = true;
        integrity.tracker_blocker_active = true;

        // Before self-test completes: timezone, webrtc, and local-port-scan MUST NOT be verified green!
        assert!(!integrity.webrtc_verified_safe());
        assert!(!integrity.timezone_verified("America/Los_Angeles"));
        assert!(!integrity.local_port_scan_verified());
        assert!(!integrity.is_coherent("America/Los_Angeles"));
        assert_eq!(integrity.active_shield_count("America/Los_Angeles"), 3);

        // Once self-test completes cleanly -> all 6 shields verified green
        integrity.self_test = Some(SelfTestReport {
            timezone: "America/Los_Angeles".to_string(),
            worker_timezone: "America/Los_Angeles".to_string(),
            language: "en-US".to_string(),
            intl_locale: "en-US".to_string(),
            ice_candidate_ips: vec![],
            webrtc_local_ip_leaked: false,
            local_port_scan_blocked: true,
        });
        assert!(integrity.is_coherent("America/Los_Angeles"));
        assert_eq!(integrity.active_shield_count("America/Los_Angeles"), 6);
    }

    #[test]
    fn chromium_legacy_tz_name_is_coherent_for_hanoi_space() {
        let mut integrity = AegisIntegrity::new();
        integrity.timezone_pinned = true;
        integrity.proxy_pinned = true;
        integrity.local_port_scan_filter_active = true;
        integrity.tracker_blocker_active = true;
        let mut report = SelfTestReport {
            timezone: "Asia/Saigon".to_string(),
            worker_timezone: "Asia/Saigon".to_string(),
            language: "en-US".to_string(),
            intl_locale: "en-US".to_string(),
            ice_candidate_ips: vec![],
            webrtc_local_ip_leaked: false,
            local_port_scan_blocked: true,
        };
        integrity.self_test = Some(report.clone());
        assert!(integrity.is_coherent("Asia/Ho_Chi_Minh"));
        assert_eq!(integrity.active_shield_count("Asia/Ho_Chi_Minh"), 6);

        report.worker_timezone = "Asia/Bangkok".to_string();
        assert!(!report.is_coherent("Asia/Ho_Chi_Minh"));
    }

    #[test]
    fn flags_webrtc_local_ip_leak_in_ice_candidates() {
        let leaked_ip = extract_ice_candidate_ip(
            "candidate:842163049 1 udp 1677729535 192.168.1.42 54321 typ host generation 0",
        )
        .expect("extract ip");
        assert_eq!(leaked_ip, "192.168.1.42");

        let report = SelfTestReport {
            timezone: "America/New_York".to_string(),
            worker_timezone: "America/New_York".to_string(),
            language: "en-US".to_string(),
            intl_locale: "en-US".to_string(),
            ice_candidate_ips: vec![leaked_ip],
            webrtc_local_ip_leaked: false,
            local_port_scan_blocked: true,
        };
        assert!(report.has_webrtc_leak());
        assert!(!report.is_coherent("America/New_York"));

        // Chromium's random UUIDv4 mDNS concealment token (`<uuid>.local`) is NOT a local IP leak,
        // while a non-UUID hostname (`my-pc.local`) or any private IP MUST still fail closed.
        let mdns_report = SelfTestReport {
            ice_candidate_ips: vec!["d3599ab8-fc3d-463b-a66a-f0fe574dc083.local".to_string()],
            ..report.clone()
        };
        assert!(!mdns_report.has_webrtc_leak());
        assert!(mdns_report.is_coherent("America/New_York"));

        let host_local_report = SelfTestReport {
            ice_candidate_ips: vec!["desktop-home.local".to_string()],
            ..report
        };
        assert!(host_local_report.has_webrtc_leak());
        assert!(!host_local_report.is_coherent("America/New_York"));
    }

    #[test]
    fn zero_js_shims_in_probe_scripts() {
        for script in [SELF_TEST_PROBE_JS, SMOKE_TEST_PROBE_JS] {
            assert!(!script.contains("delete window"));
            assert!(!script.contains("Object.defineProperty"));
            assert!(!script.contains("Date.prototype"));
            assert!(!script.contains("Intl.DateTimeFormat ="));
        }
    }

    #[test]
    fn smoke_payload_evaluation_detects_worker_tz_mismatch() {
        let raw = r#"{
            "url": "https://claude.ai/cdn-cgi/trace",
            "tz": "Asia/Tokyo",
            "locale": "en-US",
            "lang": "en-US",
            "worker": {"tz": "Asia/Shanghai", "locale": "en-US", "lang": "en-US"},
            "ice_candidate_ips": [],
            "local_port_scan_blocked": true,
            "ua": "Mozilla/5.0",
            "text": "loc=JP"
        }"#;
        let out = evaluate_smoke_payload(raw, "Asia/Tokyo").expect("eval");
        assert!(!out.ok);
        assert!(out.error.is_some());
    }
}
