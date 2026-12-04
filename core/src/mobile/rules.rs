//! Deterministic 5-client anti-leak proxy rule generator for mobile proxy apps:
//! Shadowrocket, Clash Meta (Mihomo), Surge, Loon, and Sing-box.
//!
//! Blocks QUIC (UDP/443), IPv6 bypass, and Anthropic/third-party telemetry while pinning
//! Anthropic/Claude domains strictly to the user's chosen proxy group with zero direct fallback.

use serde::{Deserialize, Serialize};

pub const ANTHROPIC_DOMAINS: &[&str] = &[
    "claude.ai",
    "anthropic.com",
    "claudeusercontent.com",
    "api.anthropic.com",
    "console.anthropic.com",
    "claude.com",
];

pub const TELEMETRY_DOMAINS: &[&str] = &[
    "statsig.anthropic.com",
    "telemetry.anthropic.com",
    "statsig.com",
    "statsigapi.net",
    "growthbook.io",
    "sentry.io",
    "o1158394.ingest.sentry.io",
    "browser-intake-datadoghq.com",
    "datadoghq.com",
    "segment.io",
    "posthog.com",
    "fullstory.com",
    "hotjar.com",
    "clarity.ms",
];

pub const SUPPORTED_CLIENTS: &[&str] = &["shadowrocket", "clash", "surge", "loon", "singbox"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MobileRuleBundle {
    pub client_id: String,
    pub display_name: String,
    pub filename: String,
    pub mime_type: String,
    pub content: String,
    pub install_hint: String,
    pub rules_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MobileRuleClientInfo {
    pub client_id: String,
    pub display_name: String,
    pub filename: String,
    pub platforms: Vec<String>,
}

/// Sanitize `proxy_group` against newline, comma, quote, YAML/JSON delimiter injection.
/// Falls back to `"Claude"` if empty after sanitization.
pub fn sanitize_proxy_group(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\t' | ',' | '"' | '\'' | '\\' | '[' | ']' | '{' | '}' | '#'))
        .filter(|c| !c.is_control())
        .take(48)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Claude".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn list_rule_clients() -> Vec<MobileRuleClientInfo> {
    vec![
        MobileRuleClientInfo {
            client_id: "shadowrocket".into(),
            display_name: "Shadowrocket (小火箭)".into(),
            filename: "claude-shield.sgmodule".into(),
            platforms: vec!["iOS".into()],
        },
        MobileRuleClientInfo {
            client_id: "clash".into(),
            display_name: "Clash Meta / Mihomo".into(),
            filename: "claude-shield-clash.yaml".into(),
            platforms: vec!["Android".into(), "iOS".into()],
        },
        MobileRuleClientInfo {
            client_id: "surge".into(),
            display_name: "Surge".into(),
            filename: "claude-shield-surge.sgmodule".into(),
            platforms: vec!["iOS".into()],
        },
        MobileRuleClientInfo {
            client_id: "loon".into(),
            display_name: "Loon".into(),
            filename: "claude-shield.plugin".into(),
            platforms: vec!["iOS".into()],
        },
        MobileRuleClientInfo {
            client_id: "singbox".into(),
            display_name: "Sing-box".into(),
            filename: "claude-shield-singbox.json".into(),
            platforms: vec!["Android".into(), "iOS".into()],
        },
    ]
}

pub fn generate_mobile_rules(
    client_id: &str,
    proxy_group: &str,
    block_telemetry: bool,
    block_ipv6: bool,
    block_quic: bool,
) -> Result<MobileRuleBundle, String> {
    let group = sanitize_proxy_group(proxy_group);
    match client_id.trim().to_ascii_lowercase().as_str() {
        "shadowrocket" => Ok(gen_shadowrocket(&group, block_telemetry, block_ipv6, block_quic)),
        "clash" => Ok(gen_clash(&group, block_telemetry, block_ipv6, block_quic)),
        "surge" => Ok(gen_surge(&group, block_telemetry, block_ipv6, block_quic)),
        "loon" => Ok(gen_loon(&group, block_telemetry, block_ipv6, block_quic)),
        "singbox" => Ok(gen_singbox(&group, block_telemetry, block_ipv6, block_quic)),
        other => Err(format!("不支持的代理客户端类型: {}", other)),
    }
}

fn gen_shadowrocket(group: &str, block_telemetry: bool, block_ipv6: bool, block_quic: bool) -> MobileRuleBundle {
    let mut rules = Vec::new();
    if block_quic {
        rules.push("AND,((PROTOCOL,UDP),(DEST-PORT,443)),REJECT-NO-DROP".to_string());
    }
    if block_ipv6 {
        rules.push("IP-CIDR6,::/0,REJECT,no-resolve".to_string());
    }
    if block_telemetry {
        for d in TELEMETRY_DOMAINS {
            rules.push(format!("DOMAIN-SUFFIX,{},REJECT", d));
        }
    }
    for d in ANTHROPIC_DOMAINS {
        rules.push(format!("DOMAIN-SUFFIX,{},{}", d, group));
    }
    let mut lines = vec![
        "#!name=Claude Shield 防关联防泄露规则".to_string(),
        "#!desc=阻断 QUIC/IPv6 绕过与遥测，将 Claude/Anthropic 锁定至独立出口组".to_string(),
        String::new(),
        "[General]".to_string(),
        format!("ipv6 = {}", if block_ipv6 { "false" } else { "true" }),
        "dns-fallback-system = false".to_string(),
        String::new(),
        "[Rule]".to_string(),
    ];
    lines.extend(rules.iter().cloned());
    MobileRuleBundle {
        client_id: "shadowrocket".into(),
        display_name: "Shadowrocket (小火箭)".into(),
        filename: "claude-shield.sgmodule".into(),
        mime_type: "text/plain; charset=utf-8".into(),
        content: format!("{}\n", lines.join("\n")),
        install_hint: "支持一键跳转导入至 Shadowrocket 模块，或导出 .sgmodule 后在「配置 → 模块」启用".into(),
        rules_count: rules.len(),
    }
}

fn gen_clash(group: &str, block_telemetry: bool, block_ipv6: bool, block_quic: bool) -> MobileRuleBundle {
    let mut rules = Vec::new();
    if block_quic {
        rules.push("AND,((NETWORK,UDP),(DST-PORT,443)),REJECT".to_string());
    }
    if block_ipv6 {
        rules.push("IP-CIDR6,::/0,REJECT,no-resolve".to_string());
    }
    if block_telemetry {
        for d in TELEMETRY_DOMAINS {
            rules.push(format!("DOMAIN-SUFFIX,{},REJECT", d));
        }
    }
    for d in ANTHROPIC_DOMAINS {
        rules.push(format!("DOMAIN-SUFFIX,{},{}", d, group));
    }
    let mut lines = vec![
        "# Claude Shield — Clash Meta / Mihomo 防泄露覆写片段".to_string(),
        format!("ipv6: {}", if block_ipv6 { "false" } else { "true" }),
        "dns:".to_string(),
        "  enable: true".to_string(),
        format!("  ipv6: {}", if block_ipv6 { "false" } else { "true" }),
        "  respect-rules: true".to_string(),
        "rules:".to_string(),
    ];
    for r in &rules {
        lines.push(format!("  - {}", r));
    }
    MobileRuleBundle {
        client_id: "clash".into(),
        display_name: "Clash Meta / Mihomo".into(),
        filename: "claude-shield-clash.yaml".into(),
        mime_type: "application/yaml; charset=utf-8".into(),
        content: format!("{}\n", lines.join("\n")),
        install_hint: "支持一键导入至 FlClash / Clash Meta，或在「覆写 (Override)」中粘贴此 YAML 片段".into(),
        rules_count: rules.len(),
    }
}

fn gen_surge(group: &str, block_telemetry: bool, block_ipv6: bool, block_quic: bool) -> MobileRuleBundle {
    let mut rules = Vec::new();
    if block_quic {
        rules.push("AND,((PROTOCOL,UDP),(DEST-PORT,443)),REJECT-NO-DROP".to_string());
    }
    if block_ipv6 {
        rules.push("IP-CIDR6,::/0,REJECT,no-resolve".to_string());
    }
    if block_telemetry {
        for d in TELEMETRY_DOMAINS {
            rules.push(format!("DOMAIN-SUFFIX,{},REJECT", d));
        }
    }
    for d in ANTHROPIC_DOMAINS {
        rules.push(format!("DOMAIN-SUFFIX,{},{}", d, group));
    }
    let mut lines = vec![
        "#!name=Claude Shield Anti-Leak".to_string(),
        "#!desc=Surge 防泄露模块：锁定 Claude 出口组并拦截 QUIC/IPv6/遥测".to_string(),
        String::new(),
        "[General]".to_string(),
        format!("ipv6 = {}", if block_ipv6 { "false" } else { "true" }),
        format!("block-quic = {}", if block_quic { "all-proxy" } else { "off" }),
        String::new(),
        "[Rule]".to_string(),
    ];
    lines.extend(rules.iter().cloned());
    MobileRuleBundle {
        client_id: "surge".into(),
        display_name: "Surge".into(),
        filename: "claude-shield-surge.sgmodule".into(),
        mime_type: "text/plain; charset=utf-8".into(),
        content: format!("{}\n", lines.join("\n")),
        install_hint: "支持一键跳转导入至 Surge 模块，或导出 .sgmodule 后在「模块」中启用".into(),
        rules_count: rules.len(),
    }
}

fn gen_loon(group: &str, block_telemetry: bool, block_ipv6: bool, block_quic: bool) -> MobileRuleBundle {
    let mut rules = Vec::new();
    if block_quic {
        rules.push("AND,((PROTOCOL,UDP),(DEST-PORT,443)),REJECT".to_string());
    }
    if block_ipv6 {
        rules.push("IP-CIDR6,::/0,REJECT,no-resolve".to_string());
    }
    if block_telemetry {
        for d in TELEMETRY_DOMAINS {
            rules.push(format!("DOMAIN-SUFFIX,{},REJECT", d));
        }
    }
    for d in ANTHROPIC_DOMAINS {
        rules.push(format!("DOMAIN-SUFFIX,{},{}", d, group));
    }
    let mut lines = vec![
        "#!name = Claude Shield 防泄露插件".to_string(),
        "#!desc = Loon 插件：阻断 QUIC/IPv6 与遥测，固定 Claude 节点组".to_string(),
        String::new(),
        "[Rule]".to_string(),
    ];
    lines.extend(rules.iter().cloned());
    MobileRuleBundle {
        client_id: "loon".into(),
        display_name: "Loon".into(),
        filename: "claude-shield.plugin".into(),
        mime_type: "text/plain; charset=utf-8".into(),
        content: format!("{}\n", lines.join("\n")),
        install_hint: "支持一键跳转导入至 Loon 插件，或导出 .plugin 后在「插件」中导入并对齐策略组".into(),
        rules_count: rules.len(),
    }
}

fn gen_singbox(group: &str, block_telemetry: bool, block_ipv6: bool, block_quic: bool) -> MobileRuleBundle {
    let mut route_rules: Vec<serde_json::Value> = Vec::new();
    if block_quic {
        route_rules.push(serde_json::json!({
            "protocol": "quic",
            "action": "reject"
        }));
        route_rules.push(serde_json::json!({
            "network": "udp",
            "port": [443],
            "action": "reject"
        }));
    }
    if block_ipv6 {
        route_rules.push(serde_json::json!({
            "ip_cidr": ["::/0"],
            "action": "reject"
        }));
    }
    if block_telemetry {
        route_rules.push(serde_json::json!({
            "domain_suffix": TELEMETRY_DOMAINS,
            "action": "reject"
        }));
    }
    route_rules.push(serde_json::json!({
        "domain_suffix": ANTHROPIC_DOMAINS,
        "outbound": group
    }));
    let rules_count = route_rules.len();
    let doc = serde_json::json!({
        "dns": {
            "strategy": if block_ipv6 { "ipv4_only" } else { "prefer_ipv4" }
        },
        "route": {
            "final": group,
            "rules": route_rules
        }
    });
    let content = serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".to_string());
    MobileRuleBundle {
        client_id: "singbox".into(),
        display_name: "Sing-box".into(),
        filename: "claude-shield-singbox.json".into(),
        mime_type: "application/json; charset=utf-8".into(),
        content: format!("{}\n", content),
        install_hint: "支持一键跳转导入至 sing-box，或合并到配置的 dns 与 route.rules 顶部（无 direct 回退）".into(),
        rules_count,
    }
}

/// Display name of the complete one-tap profile (shown inside FlClash / Clash Meta / Stash).
pub const MANAGED_PROFILE_NAME: &str = "Claude Shield 防护版";
const MANAGED_PROVIDER: &str = "我的机场";
const MANAGED_SELECT_GROUP: &str = "节点选择";
/// Claude never accepts these exits; the managed `Claude` group drops them (plus airport info rows).
const MANAGED_EXCLUDE_FILTER: &str = "(?i)香港|港|HK|Hong|中国|回国|CN|China|澳门|Macau|俄|RU|Russia|伊朗|朝鲜|古巴|叙利亚|剩余|流量|到期|过期|官网|套餐|重置|Traffic|Expire";

/// Validate a user-supplied airport subscription URL before it is embedded in YAML.
/// Accepts only `http(s)://` with no whitespace, quotes, backslashes or control characters.
pub fn validate_subscription_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err("请先粘贴机场订阅链接".into());
    }
    if url.len() > 2048 {
        return Err("订阅链接过长，请确认复制完整且正确".into());
    }
    let lower = url.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return Err("订阅链接需以 http:// 或 https:// 开头".into());
    };
    if url.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '\\' | '`')) {
        return Err("订阅链接包含空格或非法字符，请重新复制".into());
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.starts_with('@') || host.starts_with(':') {
        return Err("订阅链接缺少有效域名".into());
    }
    Ok(url.to_string())
}

fn shield_rule_lines(group: &str, block_telemetry: bool, block_ipv6: bool, block_quic: bool) -> Vec<String> {
    let mut rules = Vec::new();
    if block_quic {
        rules.push("AND,((NETWORK,UDP),(DST-PORT,443)),REJECT".to_string());
    }
    if block_ipv6 {
        rules.push("IP-CIDR6,::/0,REJECT,no-resolve".to_string());
    }
    if block_telemetry {
        for d in TELEMETRY_DOMAINS {
            rules.push(format!("DOMAIN-SUFFIX,{},REJECT", d));
        }
    }
    for d in ANTHROPIC_DOMAINS {
        rules.push(format!("DOMAIN-SUFFIX,{},{}", d, group));
    }
    rules
}

/// Complete, self-contained Clash Meta / Mihomo profile for one-tap import (FlClash, Clash Meta,
/// Stash, Karing). The user's own subscription is pulled in as a proxy-provider, so every node is
/// preserved and keeps auto-updating, while Claude traffic is pinned to a dedicated `Claude` group
/// that drops unsupported regions. Fail-closed: no DIRECT fallback for Anthropic domains, and if
/// the filter leaves the group empty mihomo refuses to dial instead of leaking.
pub fn generate_clash_managed_profile(
    subscription_url: &str,
    block_telemetry: bool,
    block_ipv6: bool,
    block_quic: bool,
) -> Result<MobileRuleBundle, String> {
    let url = validate_subscription_url(subscription_url)?;
    let group = "Claude";
    let shield_rules = shield_rule_lines(group, block_telemetry, block_ipv6, block_quic);
    let v6 = if block_ipv6 { "false" } else { "true" };
    let mut lines: Vec<String> = vec![
        format!("# {} · 由 Claude Shield 一键生成", MANAGED_PROFILE_NAME),
        "# 节点来自你的机场订阅并自动更新；Claude 固定走「Claude」组，泄露通道全部拦截".to_string(),
        "mixed-port: 7890".to_string(),
        "allow-lan: false".to_string(),
        "mode: rule".to_string(),
        "log-level: warning".to_string(),
        format!("ipv6: {}", v6),
        "unified-delay: true".to_string(),
        "tcp-concurrent: true".to_string(),
        "profile:".to_string(),
        "  store-selected: true".to_string(),
        "dns:".to_string(),
        "  enable: true".to_string(),
        format!("  ipv6: {}", v6),
        "  enhanced-mode: fake-ip".to_string(),
        "  fake-ip-range: 198.18.0.1/16".to_string(),
        "  fake-ip-filter: ['*.lan', '+.local', '+.msftconnecttest.com', '+.msftncsi.com']".to_string(),
        "  respect-rules: true".to_string(),
        "  default-nameserver: [223.5.5.5, 119.29.29.29]".to_string(),
        "  proxy-server-nameserver: ['https://223.5.5.5/dns-query', 'https://1.12.12.12/dns-query']".to_string(),
        "  nameserver: ['https://1.1.1.1/dns-query', 'https://8.8.8.8/dns-query']".to_string(),
        "proxy-providers:".to_string(),
        format!("  {}:", MANAGED_PROVIDER),
        "    type: http".to_string(),
        format!("    url: \"{}\"", url),
        "    path: ./providers/claude-shield-airport.yaml".to_string(),
        "    interval: 43200".to_string(),
        "    health-check:".to_string(),
        "      enable: true".to_string(),
        "      url: https://www.gstatic.com/generate_204".to_string(),
        "      interval: 600".to_string(),
        "proxy-groups:".to_string(),
        format!("  - name: {}", group),
        "    type: select".to_string(),
        format!("    use: [{}]", MANAGED_PROVIDER),
        format!("    exclude-filter: \"{}\"", MANAGED_EXCLUDE_FILTER),
        format!("  - name: {}", MANAGED_SELECT_GROUP),
        "    type: select".to_string(),
        format!("    use: [{}]", MANAGED_PROVIDER),
        "    proxies: [DIRECT]".to_string(),
        "rules:".to_string(),
    ];
    for r in &shield_rules {
        lines.push(format!("  - {}", r));
    }
    lines.push("  - GEOIP,LAN,DIRECT,no-resolve".to_string());
    lines.push("  - GEOIP,CN,DIRECT".to_string());
    lines.push(format!("  - MATCH,{}", MANAGED_SELECT_GROUP));
    Ok(MobileRuleBundle {
        client_id: "clash".into(),
        display_name: MANAGED_PROFILE_NAME.into(),
        filename: "Claude-Shield.yaml".into(),
        mime_type: "application/yaml; charset=utf-8".into(),
        content: format!("{}\n", lines.join("\n")),
        install_hint: "完整配置：保留你的机场节点并自动更新，Claude 固定走独立出口组".into(),
        rules_count: shield_rules.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_profile_is_complete_and_rejects_injection() {
        let b = generate_clash_managed_profile(" https://sub.example.com/api?token=abc&flag=clash ", true, true, true)
            .expect("valid subscription");
        // Every rule target must be a group the profile itself defines (the v5.0.2 FlClash
        // "proxy [Claude] not found" bug came from importing a rules-only fragment).
        for target in ["Claude", "节点选择"] {
            assert!(b.content.contains(&format!("  - name: {}", target)), "{target}");
        }
        assert!(b.content.contains("url: \"https://sub.example.com/api?token=abc&flag=clash\""));
        assert!(b.content.contains("DOMAIN-SUFFIX,claude.ai,Claude"));
        assert!(b.content.contains("MATCH,节点选择"));
        assert!(b.content.contains("respect-rules: true"));
        assert!(!b.content.contains("claude.ai,DIRECT"));
        assert_eq!(b.rules_count, 2 + TELEMETRY_DOMAINS.len() + ANTHROPIC_DOMAINS.len());
        for bad in [
            "",
            "ftp://x.com/s",
            "https://",
            "https://a.com/x\"\nrules:",
            "https://a b.com",
            "javascript:alert(1)",
            "https://@evil",
        ] {
            assert!(generate_clash_managed_profile(bad, true, true, true).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn generates_valid_rules_for_all_five_clients_and_sanitizes_group() {
        assert_eq!(list_rule_clients().len(), 5);
        assert_eq!(sanitize_proxy_group("  \r\n,\"#  "), "Claude");
        assert_eq!(sanitize_proxy_group("US-Node\r\nDOMAIN-SUFFIX,evil.com,DIRECT"), "US-NodeDOMAIN-SUFFIXevil.comDIRECT");

        for client in SUPPORTED_CLIENTS {
            let bundle = generate_mobile_rules(client, "US-Clean", true, true, true)
                .expect("supported client");
            assert_eq!(bundle.client_id, *client);
            assert!(bundle.rules_count > 0);
            assert!(bundle.content.contains("claude.ai"));
            assert!(bundle.content.contains("anthropic.com"));
            assert!(bundle.content.contains("statsig.anthropic.com"));
            assert!(bundle.content.contains("443"));
            assert!(bundle.content.contains("::/0"));
            assert!(bundle.content.contains("US-Clean"));
            if *client == "singbox" {
                let v: serde_json::Value = serde_json::from_str(&bundle.content).expect("valid singbox json");
                assert_eq!(v.pointer("/dns/strategy").and_then(|s| s.as_str()), Some("ipv4_only"));
                assert_eq!(v.pointer("/route/final").and_then(|s| s.as_str()), Some("US-Clean"));
            }
        }
        assert!(generate_mobile_rules("unknown-client", "Claude", true, true, true).is_err());
    }
}
