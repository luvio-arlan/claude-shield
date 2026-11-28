//! Connection-level telemetry domain firewall & HTTP target parsing helpers
//! for Claude Shield's 0ms local Fail-Closed Proxy Gate.

/// Deterministic connection-level telemetry firewall.
/// Strictly preserves core Anthropic, Claude, Cloudflare Turnstile, and OAuth hosts.
pub fn is_blocked_telemetry_host(raw_host: &str) -> bool {
    let host = raw_host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }

    const CORE_ALLOW: &[&str] = &[
        "localhost",
        "127.0.0.1",
        "::1",
        "claude.ai",
        "api.anthropic.com",
        "console.anthropic.com",
        "claude.com",
        "accounts.google.com",
        "challenges.cloudflare.com",
    ];
    if CORE_ALLOW.contains(&host.as_str()) {
        return false;
    }

    const EXACT_BLOCK: &[&str] = &[
        "statsig.anthropic.com",
        "telemetry.anthropic.com",
        "statsigapi.net",
        "events.statsigapi.net",
        "featureassets.org",
        "sentry.io",
        "api.segment.io",
        "cdn.segment.com",
        "browser-intake-datadoghq.com",
        "events.launchdarkly.com",
        "api.amplitude.com",
        "api2.amplitude.com",
        "api.mixpanel.com",
        "update.electronjs.org",
    ];
    if EXACT_BLOCK.contains(&host.as_str()) {
        return true;
    }

    const SUFFIX_BLOCK: &[&str] = &[
        ".statsig.com",
        ".statsigapi.net",
        ".sentry.io",
        ".segment.io",
        ".datadoghq.com",
        ".crashlytics.com",
    ];
    SUFFIX_BLOCK.iter().any(|s| host.ends_with(s))
}

pub fn parse_host_port(authority: &str, default_port: u16) -> (String, u16) {
    let trimmed = authority.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((v6, after)) = rest.split_once(']') {
            let port = after
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap_or(default_port);
            return (v6.to_string(), port);
        }
    }
    if let Some((h, p_str)) = trimmed.rsplit_once(':') {
        if let Ok(port) = p_str.parse::<u16>() {
            return (h.to_string(), port);
        }
    }
    (trimmed.to_string(), default_port)
}

pub fn extract_http_target_host_port(method: &str, target: &str, headers: &str) -> (String, u16) {
    if method.eq_ignore_ascii_case("CONNECT") {
        return parse_host_port(target, 443);
    }
    if let Some((_, rest)) = target.split_once("://") {
        let authority = rest.split('/').next().unwrap_or(rest);
        let default_port = if target.to_ascii_lowercase().starts_with("https://") {
            443
        } else {
            80
        };
        return parse_host_port(authority, default_port);
    }
    for line in headers.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("host") {
                return parse_host_port(v.trim(), 80);
            }
        }
    }
    ("unknown".to_string(), 80)
}

pub fn format_connect_authority(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{}]:{}", host, port)
    } else {
        format!("{}:{}", host, port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_firewall_blocks_trackers_and_allows_core_claude_domains() {
        assert!(is_blocked_telemetry_host("statsig.anthropic.com"));
        assert!(is_blocked_telemetry_host("o12345.ingest.sentry.io"));
        assert!(is_blocked_telemetry_host("api.segment.io"));
        assert!(is_blocked_telemetry_host("update.electronjs.org"));

        assert!(!is_blocked_telemetry_host("api.anthropic.com"));
        assert!(!is_blocked_telemetry_host("claude.ai"));
        assert!(!is_blocked_telemetry_host("console.anthropic.com"));
        assert!(!is_blocked_telemetry_host("accounts.google.com"));
        assert!(!is_blocked_telemetry_host("challenges.cloudflare.com"));
        assert!(!is_blocked_telemetry_host("127.0.0.1"));
    }

    #[test]
    fn http_target_parser_handles_connect_ipv6_and_plain_http() {
        assert_eq!(
            extract_http_target_host_port("CONNECT", "api.anthropic.com:443", ""),
            ("api.anthropic.com".to_string(), 443)
        );
        assert_eq!(
            extract_http_target_host_port("CONNECT", "[2606:4700::1]:443", ""),
            ("2606:4700::1".to_string(), 443)
        );
        assert_eq!(
            extract_http_target_host_port("GET", "http://claude.ai/cdn-cgi/trace", ""),
            ("claude.ai".to_string(), 80)
        );
    }
}
