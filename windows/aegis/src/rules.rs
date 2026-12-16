//! 0ms Pure-Rust Content Blocker & Navigation Policy — 100% verbatim parity with
//! macOS `AegisContentRules v7` (`browser/Sources/AegisEngine.swift`) and
//! `AegisTabDelegates.swift` (HTTPS-First, OAuth callback policy, private/loopback guard).

use std::net::{Ipv4Addr, Ipv6Addr};

pub const RULES_VERSION: &str = "com.local.claude.shield.aegis.rules.v9";
pub const MAX_URL_LEN: usize = 8192;

/// Exact 2 always-blocked telemetry domains (blocked on first-party and third-party).
pub const ALWAYS_BLOCKED_TELEMETRY: &[&str] = &[
    "statsig.anthropic.com",
    "telemetry.anthropic.com",
];

/// Exact 25 third-party tracker & session-replay domains from macOS `AegisEngine.swift`.
/// Blocked ONLY when the request is third-party relative to the top-level document origin.
/// Keeps feature-flag delivery (`growthbook.io`) unblocked so dictation interim-typing works.
pub const THIRD_PARTY_TRACKER_DOMAINS: &[&str] = &[
    "sentry.io",
    "datadoghq.com",
    "segment.io",
    "segment.com",
    "amplitude.com",
    "mixpanel.com",
    "hotjar.com",
    "fullstory.com",
    "logrocket.io",
    "logrocket.com",
    "googletagmanager.com",
    "google-analytics.com",
    "doubleclick.net",
    "connect.facebook.net",
    "clarity.ms",
    "statsigapi.net",
    "posthog.com",
    "heapanalytics.com",
    "bugsnag.com",
    "nr-data.net",
    "mouseflow.com",
    "smartlook.com",
    "analytics.tiktok.com",
    "bat.bing.com",
    "px.ads.linkedin.com",
];

/// Lightweight parsed URL components (zero external crate dependency).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
    pub query: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockReason {
    LocalPortScan,
    AlwaysBlockedTelemetry,
    ThirdPartyTracker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestDecision {
    Allow,
    Block(BlockReason),
}

/// Only plain `http(s)` links with no control characters or whitespace may ever enter the browser.
pub fn validate_launch_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() || url.len() > MAX_URL_LEN {
        return Err("链接为空或过长，已拒绝打开".to_string());
    }
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("https://") && !lower.starts_with("http://") {
        return Err(format!("仅允许打开 http(s) 安全链接，已拒绝: {}", url));
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("链接包含非法字符，已拒绝打开".to_string());
    }
    let parsed = parse_url(url).ok_or_else(|| "链接格式无效，已拒绝打开".to_string())?;
    if parsed.host.is_empty() {
        return Err("链接缺少有效主机名，已拒绝打开".to_string());
    }
    Ok(url.to_string())
}

/// Parse scheme, host (lowercased, brackets preserved for IPv6 or stripped via helper),
/// optional port, path, and query. Handles userinfo (`user:pass@host`) safely so attackers
/// cannot smuggle `https://evil.com@127.0.0.1/`.
pub fn parse_url(raw: &str) -> Option<ParsedUrl> {
    let trimmed = raw.trim();
    let scheme_end = trimmed.find("://")?;
    let scheme = trimmed[..scheme_end].to_ascii_lowercase();
    if scheme.is_empty()
        || !scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        return None;
    }

    let after_scheme = &trimmed[scheme_end + 3..];
    // Split authority on both '/' and '\\' (WHATWG URL Standard treats '\\' as authority delimiter
    // for special schemes in Chromium/WebView2, closing `http://127.0.0.1\@evil.com` smuggling).
    let auth_end = after_scheme
        .find(['/', '\\', '?', '#'])
        .unwrap_or(after_scheme.len());
    let authority = &after_scheme[..auth_end];
    let rest = &after_scheme[auth_end..];

    // Strip fragment first, then split query from path.
    let no_frag = rest.split('#').next().unwrap_or("");
    let (path_part, query_part) = match no_frag.find('?') {
        Some(q) => (&no_frag[..q], &no_frag[q + 1..]),
        None => (no_frag, ""),
    };

    // Strip userinfo (`user:pass@host`) — use rfind('@') per RFC 3986.
    let host_port = match authority.rfind('@') {
        Some(at) => &authority[at + 1..],
        None => authority,
    };

    let (host, port) = parse_host_port(host_port)?;

    Some(ParsedUrl {
        scheme,
        host,
        port,
        path: if path_part.is_empty() {
            "/".to_string()
        } else {
            path_part.to_string()
        },
        query: query_part.to_string(),
    })
}

fn parse_host_port(host_port: &str) -> Option<(String, Option<u16>)> {
    if host_port.is_empty() {
        return None;
    }
    if let Some(rest) = host_port.strip_prefix('[') {
        let close = rest.find(']')?;
        let ipv6_inner = &rest[..close];
        if ipv6_inner.is_empty() {
            return None;
        }
        let after_bracket = &rest[close + 1..];
        let port = if after_bracket.is_empty() {
            None
        } else {
            let p_str = after_bracket.strip_prefix(':')?;
            if p_str.is_empty() {
                None
            } else {
                Some(p_str.parse::<u16>().ok()?)
            }
        };
        return Some((format!("[{}]", ipv6_inner.to_ascii_lowercase()), port));
    }

    match host_port.rfind(':') {
        Some(colon) => {
            let h = &host_port[..colon];
            let p_str = &host_port[colon + 1..];
            if h.is_empty() {
                return None;
            }
            let port = if p_str.is_empty() {
                None
            } else {
                Some(p_str.parse::<u16>().ok()?)
            };
            Some((h.to_ascii_lowercase(), port))
        }
        None => Some((host_port.to_ascii_lowercase(), None)),
    }
}

/// Normalize host by stripping outer `[...]` brackets and trailing `.` (FQDN dot).
pub fn normalize_host(host: &str) -> String {
    let h = host.trim().to_ascii_lowercase();
    let unbracketed = h
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(&h);
    unbracketed.trim_end_matches('.').to_string()
}

/// Strict host-boundary domain match: `host == domain || host.ends_with(".<domain>")`.
pub fn host_matches_domain(host: &str, domain: &str) -> bool {
    let h = normalize_host(host);
    let d = domain.trim_end_matches('.').to_ascii_lowercase();
    if h == d {
        return true;
    }
    if let Some(prefix) = h.strip_suffix(&d) {
        return prefix.ends_with('.');
    }
    false
}

/// Returns `true` if `host` is a loopback, link-local, CGNAT, RFC1918, unspecified,
/// IPv6 ULA (`fc00::/7`), IPv6 link-local (`fe80::/10`), IPv4-mapped IPv6 (`::ffff:*`),
/// `localhost`, `*.localhost`, or `*.local` host.
///
/// Mirrors `AegisTab.isPrivateOrLoopbackHost` and `AegisContentRules.localPrefixes` 1:1.
pub fn is_private_or_loopback_host(host: &str) -> bool {
    let clean = normalize_host(host);
    if clean.is_empty() {
        return false;
    }
    if clean == "localhost"
        || clean.ends_with(".localhost")
        || clean.ends_with(".local")
        || clean == "::1"
        || clean == "::"
        || clean == "0.0.0.0"
    {
        return true;
    }

    // Standard dotted-quad IPv4 OR non-canonical integer/octal/hex IPv4 forms (e.g. 0x7f000001, 2130706433).
    if let Some(v4) = parse_ipv4_lenient(&clean) {
        return is_private_ipv4(v4);
    }

    // Standard IPv6 (also strip zone index like `fe80::1%eth0`).
    let v6_str = clean.split('%').next().unwrap_or(&clean);
    if let Ok(v6) = v6_str.parse::<Ipv6Addr>() {
        return is_private_ipv6(v6);
    }

    // Catch partial/unusual bracketed forms like `::ffff:` prefix if malformed.
    clean.starts_with("::ffff:") || clean.starts_with("fe80:")
}

fn is_private_ipv4(ip: Ipv4Addr) -> bool {
    let [o1, o2, _, _] = ip.octets();
    // 0.0.0.0/8, 10.0.0.0/8, 127.0.0.0/8
    if o1 == 0 || o1 == 10 || o1 == 127 {
        return true;
    }
    // 100.64.0.0/10 (CGNAT)
    if o1 == 100 && (64..=127).contains(&o2) {
        return true;
    }
    // 169.254.0.0/16 (link-local)
    if o1 == 169 && o2 == 254 {
        return true;
    }
    // 172.16.0.0/12
    if o1 == 172 && (16..=31).contains(&o2) {
        return true;
    }
    // 192.168.0.0/16
    if o1 == 192 && o2 == 168 {
        return true;
    }
    false
}

fn is_private_ipv6(ip: Ipv6Addr) -> bool {
    let segs = ip.segments();
    let octets = ip.octets();
    // :: (unspecified) and ::1 (loopback)
    if ip.is_unspecified() || ip.is_loopback() {
        return true;
    }
    // fc00::/7 (includes fd00::/8 ULA)
    if (octets[0] & 0xfe) == 0xfc {
        return true;
    }
    // fe80::/10 (link-local)
    if octets[0] == 0xfe && (octets[1] & 0xc0) == 0x80 {
        return true;
    }
    // ::ffff:0:0/96 (IPv4-mapped IPv6 — always blocked per macOS localPrefixes `[::ffff:`)
    if segs[0..5] == [0, 0, 0, 0, 0] && segs[5] == 0xffff {
        return true;
    }
    false
}

/// Lenient IPv4 parser matching `inet_aton` semantics so `2130706433` or `0x7f.0.0.1`
/// or `127.1` cannot bypass the local-port scan blocker.
fn parse_ipv4_lenient(s: &str) -> Option<Ipv4Addr> {
    if let Ok(ip) = s.parse::<Ipv4Addr>() {
        return Some(ip);
    }
    // Pure integer / hex / octal or 1-4 dot-separated numeric parts (inet_aton rules).
    let parts: Vec<&str> = s.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut vals = Vec::with_capacity(parts.len());
    for part in &parts {
        if part.is_empty() {
            return None;
        }
        let v = if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
            u32::from_str_radix(hex, 16).ok()?
        } else if part.len() > 1 && part.starts_with('0') {
            u32::from_str_radix(part, 8).ok()?
        } else {
            part.parse::<u32>().ok()?
        };
        vals.push(v);
    }
    let addr: u32 = match vals.as_slice() {
        [a] => *a,
        [a, b] if *a <= 0xff && *b <= 0x00ff_ffff => (*a << 24) | *b,
        [a, b, c] if *a <= 0xff && *b <= 0xff && *c <= 0xffff => (*a << 24) | (*b << 16) | *c,
        [a, b, c, d] if *a <= 0xff && *b <= 0xff && *c <= 0xff && *d <= 0xff => {
            (*a << 24) | (*b << 16) | (*c << 8) | *d
        }
        _ => return None,
    };
    Some(Ipv4Addr::from(addr))
}

/// Strict host-boundary whitelist matching macOS `AegisContentRules.localTopWhitelist`:
/// ONLY `http(s)://localhost`, `http(s)://127.0.0.1`, `http(s)://[::1]` (with optional port/path).
/// `localhost.evil.com`, `127.0.0.1.nip.io`, `evil-localhost` NEVER match!
pub fn is_whitelisted_local_top_origin(top_url: &str) -> bool {
    let Some(parsed) = parse_url(top_url) else {
        return false;
    };
    if parsed.scheme != "http" && parsed.scheme != "https" {
        return false;
    }
    matches!(parsed.host.as_str(), "localhost" | "127.0.0.1" | "[::1]")
}

/// Extract registrable eTLD+1 approximation for first-party vs third-party classification.
/// Handles common two-label public suffixes (`.co.uk`, `.com.cn`, `.org.uk`, `.co.jp`, etc.).
pub fn registrable_domain(host: &str) -> String {
    let clean = normalize_host(host);
    if clean.is_empty()
        || clean.contains(':')
        || clean.parse::<Ipv4Addr>().is_ok()
        || !clean.contains('.')
    {
        return clean;
    }
    let labels: Vec<&str> = clean.split('.').collect();
    if labels.len() <= 2 {
        return clean;
    }
    let last_two = format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]);
    let multi_part_tld = matches!(
        last_two.as_str(),
        "co.uk"
            | "org.uk"
            | "ac.uk"
            | "gov.uk"
            | "com.cn"
            | "net.cn"
            | "org.cn"
            | "gov.cn"
            | "co.jp"
            | "ne.jp"
            | "or.jp"
            | "com.au"
            | "net.au"
            | "org.au"
            | "com.hk"
            | "com.tw"
            | "com.sg"
            | "com.br"
            | "co.kr"
            | "co.in"
    );
    if multi_part_tld && labels.len() >= 3 {
        format!(
            "{}.{}.{}",
            labels[labels.len() - 3],
            labels[labels.len() - 2],
            labels[labels.len() - 1]
        )
    } else {
        last_two
    }
}

/// Returns `true` if `req_host` is third-party relative to `top_host`.
pub fn is_third_party(req_host: &str, top_host: &str) -> bool {
    let r = registrable_domain(req_host);
    let t = registrable_domain(top_host);
    if r.is_empty() || t.is_empty() {
        return true;
    }
    r != t
}

/// O(1) WebView2 `WebResourceRequested` classifier matching macOS `AegisContentRules v7` 1:1.
///
/// - `request_url`: the requested subresource / iframe / fetch / WebSocket / document URL.
/// - `top_document_url`: the current top-level page URL of the tab (empty string if unknown/start page).
/// - `is_top_level_document`: `true` ONLY for top-level main-frame navigation requests.
pub fn evaluate_resource_request(
    request_url: &str,
    top_document_url: &str,
    is_top_level_document: bool,
) -> RequestDecision {
    let Some(req) = parse_url(request_url) else {
        return RequestDecision::Allow;
    };

    // 1. Local-port scan blocker: blocks remote pages from probing localhost / RFC1918 /
    //    CGNAT / IPv6 ULA / link-local via any subresource, fetch, XHR, WebSocket, or child iframe.
    if !is_top_level_document
        && is_private_or_loopback_host(&req.host)
        && !is_whitelisted_local_top_origin(top_document_url)
    {
        return RequestDecision::Block(BlockReason::LocalPortScan);
    }

    // 2. Always-blocked Anthropic telemetry domains (first-party AND third-party).
    for &domain in ALWAYS_BLOCKED_TELEMETRY {
        if host_matches_domain(&req.host, domain) {
            return RequestDecision::Block(BlockReason::AlwaysBlockedTelemetry);
        }
    }

    // 3. Third-party tracker & session-replay beacons (exact 25 domains).
    //    Blocked ONLY on third-party requests (visiting `https://sentry.io` directly still works).
    let top_host = parse_url(top_document_url)
        .map(|u| u.host)
        .unwrap_or_default();
    if !is_top_level_document && is_third_party(&req.host, &top_host) {
        for &domain in THIRD_PARTY_TRACKER_DOMAINS {
            if host_matches_domain(&req.host, domain) {
                return RequestDecision::Block(BlockReason::ThirdPartyTracker);
            }
        }
    }

    RequestDecision::Allow
}

/// HTTPS-First upgrade matching macOS `AegisTabDelegates.swift`:
/// Upgrades `http://` -> `https://` for non-local public hosts unless the host was
/// explicitly bypassed on a one-shot TLS fallback. Preserves `http://localhost:<port>/callback`
/// and all local/RFC1918 URLs untouched.
pub fn upgrade_https_first(raw_url: &str, bypassed_host: Option<&str>) -> Option<String> {
    let parsed = parse_url(raw_url)?;
    if parsed.scheme != "http" {
        return None;
    }
    let clean_host = normalize_host(&parsed.host);
    if is_private_or_loopback_host(&clean_host) {
        return None;
    }
    if let Some(bypass) = bypassed_host {
        if normalize_host(bypass) == clean_host {
            return None;
        }
    }
    let rest = raw_url.trim().get(7..)?; // strip "http://" (case-insensitive verified above)
    // Strip explicit default HTTP port `:80` so HTTPS upgrade connects on 443 instead of failing TLS on 80.
    if parsed.port == Some(80) {
        let auth_end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
        if let Some(stripped_auth) = rest[..auth_end].strip_suffix(":80") {
            return Some(format!("https://{}{}", stripped_auth, &rest[auth_end..]));
        }
    }
    Some(format!("https://{}", rest))
}

/// Trusted Claude/Anthropic host check for OAuth callback verification.
pub fn is_trusted_claude_host(host: &str) -> bool {
    host_matches_domain(host, "claude.ai")
        || host_matches_domain(host, "claude.com")
        || host_matches_domain(host, "anthropic.com")
}

/// Known OAuth IdP hosts permitted as intermediate hops during Claude login.
pub fn is_known_oauth_idp_host(host: &str) -> bool {
    let h = normalize_host(host);
    matches!(
        h.as_str(),
        "accounts.google.com"
            | "accounts.youtube.com"
            | "appleid.apple.com"
            | "login.microsoftonline.com"
            | "login.live.com"
    ) || host_matches_domain(&h, "auth0.com")
        || host_matches_domain(&h, "okta.com")
        || host_matches_domain(&h, "workos.com")
}

/// Allow Claude Code CLI's local OAuth callback (`http://localhost:<ephemeralPort>/callback?code=...`)
/// strictly when initiated by a trusted Claude/Anthropic host and never targeting proxy/gate ports.
pub fn is_trusted_claude_oauth_callback(
    target_url: &str,
    source_host: &str,
    saw_trusted_claude: bool,
    active_proxy_port: u16,
    known_gate_port: u16,
) -> bool {
    let trusted_origin = is_trusted_claude_host(source_host)
        || (saw_trusted_claude && (source_host.is_empty() || is_known_oauth_idp_host(source_host)));
    if !trusted_origin {
        return false;
    }
    let Some(target) = parse_url(target_url) else {
        return false;
    };
    if target.scheme != "http" {
        return false;
    }
    let h = normalize_host(&target.host);
    if !matches!(h.as_str(), "localhost" | "127.0.0.1" | "::1") {
        return false;
    }
    let Some(port) = target.port else {
        return false;
    };
    if port < 1024 || port == active_proxy_port || port == known_gate_port {
        return false;
    }
    let path = target.path.to_ascii_lowercase();
    let path_ok = path == "/callback" || path.starts_with("/callback/") || path == "/oauth/callback";
    if !path_ok {
        return false;
    }
    target.query.contains("code=")
        || target.query.contains("state=")
        || target.query.contains("error=")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_blocks_exact_anthropic_telemetry_even_first_party() {
        for url in [
            "https://statsig.anthropic.com/v1/initialize",
            "https://sub.statsig.anthropic.com/ping",
            "https://telemetry.anthropic.com/events",
            "https://a.b.telemetry.anthropic.com/v2",
        ] {
            assert_eq!(
                evaluate_resource_request(url, "https://claude.ai/", false),
                RequestDecision::Block(BlockReason::AlwaysBlockedTelemetry),
                "expected telemetry block for {}",
                url
            );
            assert_eq!(
                evaluate_resource_request(url, "https://anthropic.com/", false),
                RequestDecision::Block(BlockReason::AlwaysBlockedTelemetry)
            );
        }
        // Main Anthropic / Claude domains must NOT be blocked
        assert_eq!(
            evaluate_resource_request("https://claude.ai/api/organizations", "https://claude.ai/", false),
            RequestDecision::Allow
        );
        assert_eq!(
            evaluate_resource_request("https://api.anthropic.com/v1/messages", "https://claude.ai/", false),
            RequestDecision::Allow
        );
    }

    #[test]
    fn blocks_all_25_third_party_trackers_but_allows_first_party() {
        assert_eq!(THIRD_PARTY_TRACKER_DOMAINS.len(), 25);
        assert_eq!(
            evaluate_resource_request("https://cdn.growthbook.io/sdk.js", "https://claude.ai/chat", false),
            RequestDecision::Allow
        );
        for &tracker in THIRD_PARTY_TRACKER_DOMAINS {
            let third_party_req = format!("https://cdn.{}/beacon.js", tracker);
            assert_eq!(
                evaluate_resource_request(&third_party_req, "https://claude.ai/chat", false),
                RequestDecision::Block(BlockReason::ThirdPartyTracker),
                "third-party tracker {} must be blocked on claude.ai",
                tracker
            );
            // Direct first-party visit to the tracker's own site is allowed
            let first_party_top = format!("https://{}/dashboard", tracker);
            assert_eq!(
                evaluate_resource_request(&third_party_req, &first_party_top, false),
                RequestDecision::Allow,
                "first-party asset on {} should be allowed",
                tracker
            );
        }
    }

    #[test]
    fn blocks_remote_local_port_scans_across_all_private_ranges() {
        let remote_top = "https://claude.ai/login";
        let probes = [
            "http://localhost:7890/configs",
            "http://localhost./proxies",
            "http://api.localhost:8080/ping",
            "http://printer.local/status",
            "http://127.0.0.1:17897/",
            "http://127.255.0.1:9090/",
            "http://0.0.0.0:3000/",
            "http://10.0.0.1/admin",
            "http://100.64.0.1/tailscale",
            "http://100.127.255.254/cgnat",
            "http://172.16.0.1/",
            "http://172.31.255.1/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]:7890/",
            "http://[::]:8080/",
            "http://[::ffff:127.0.0.1]:7890/",
            "http://[fe80::1]/",
            "http://[fc00::1]/",
            "http://[fd12:3456::1]/",
            "ws://127.0.0.1:9090/traffic",
            "http://user:pass@127.0.0.1:7890/",
            "http://2130706433:7890/",
            "http://0x7f000001:7890/",
        ];
        for probe in probes {
            assert_eq!(
                evaluate_resource_request(probe, remote_top, false),
                RequestDecision::Block(BlockReason::LocalPortScan),
                "expected local-port scan block for {}",
                probe
            );
        }
        // Public boundary IPs must NOT be blocked
        for public_url in [
            "https://100.63.255.1/",
            "https://100.128.0.1/",
            "https://172.15.0.1/",
            "https://172.32.0.1/",
            "https://1.1.1.1/cdn-cgi/trace",
            "https://[2606:4700:4700::1111]/",
        ] {
            assert_eq!(
                evaluate_resource_request(public_url, remote_top, false),
                RequestDecision::Allow,
                "public IP {} must not be treated as local",
                public_url
            );
        }
    }

    #[test]
    fn local_top_whitelist_strictly_rejects_lookalike_evil_domains() {
        // Legitimate whitelisted local origins
        assert!(is_whitelisted_local_top_origin("http://localhost:3000/app"));
        assert!(is_whitelisted_local_top_origin("https://localhost"));
        assert!(is_whitelisted_local_top_origin("http://127.0.0.1:54321/callback"));
        assert!(is_whitelisted_local_top_origin("http://[::1]:8080/"));

        // Evil lookalikes MUST NOT match the whitelist
        for evil in [
            "https://localhost.evil.com/",
            "http://localhost.evil.com:8080/",
            "https://127.0.0.1.nip.io/",
            "http://127.0.0.1.evil.org/",
            "https://notlocalhost/",
            "https://sub.localhost/",
            "file:///localhost",
            "http://127.0.0.2/",
        ] {
            assert!(
                !is_whitelisted_local_top_origin(evil),
                "evil origin {} must NOT be whitelisted",
                evil
            );
            assert_eq!(
                evaluate_resource_request("http://127.0.0.1:7890/configs", evil, false),
                RequestDecision::Block(BlockReason::LocalPortScan),
                "evil origin {} must be blocked from scanning 127.0.0.1",
                evil
            );
        }

        // Local dev page on http://localhost:3000 can talk to localhost API
        assert_eq!(
            evaluate_resource_request(
                "http://127.0.0.1:3001/api",
                "http://localhost:3000/",
                false
            ),
            RequestDecision::Allow
        );
    }

    #[test]
    fn https_first_upgrades_public_http_and_preserves_local_oauth() {
        assert_eq!(
            upgrade_https_first("http://example.com/path?a=1", None),
            Some("https://example.com/path?a=1".to_string())
        );
        // Bypassed host does not loop back to https
        assert_eq!(
            upgrade_https_first("http://legacy.example.com/", Some("legacy.example.com")),
            None
        );
        // Already https -> None
        assert_eq!(upgrade_https_first("https://claude.ai/", None), None);
        // Local OAuth callback MUST stay http://
        assert_eq!(
            upgrade_https_first("http://localhost:54321/callback?code=abc&state=xyz", None),
            None
        );
        assert_eq!(
            upgrade_https_first("http://127.0.0.1:8080/callback?code=1", None),
            None
        );
        assert_eq!(upgrade_https_first("http://192.168.1.1/", None), None);
        assert_eq!(
            upgrade_https_first("http://example.com:80/login?a=1", None).as_deref(),
            Some("https://example.com/login?a=1")
        );
        // Backslash authority smuggling must resolve host to 127.0.0.1, never evil.com.
        let smuggled = parse_url(r"http://127.0.0.1:9090\@evil.com/configs").expect("parsed");
        assert_eq!(smuggled.host, "127.0.0.1");
        assert!(is_private_or_loopback_host(&smuggled.host));
    }

    #[test]
    fn oauth_callback_validation_blocks_proxy_ports_and_untrusted_origins() {
        assert!(is_trusted_claude_oauth_callback(
            "http://localhost:54321/callback?code=abc&state=123",
            "claude.ai",
            true,
            7890,
            17897
        ));
        // Never allow targeting active proxy or gate port
        assert!(!is_trusted_claude_oauth_callback(
            "http://localhost:17897/callback?code=abc",
            "claude.ai",
            true,
            7890,
            17897
        ));
        assert!(!is_trusted_claude_oauth_callback(
            "http://localhost:7890/callback?code=abc",
            "claude.ai",
            true,
            7890,
            17897
        ));
        // Untrusted origin rejected
        assert!(!is_trusted_claude_oauth_callback(
            "http://localhost:54321/callback?code=abc",
            "evil.com",
            false,
            7890,
            17897
        ));
    }
}
