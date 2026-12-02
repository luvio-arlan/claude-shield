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
    "sentry.io",
    "browser-intake-datadoghq.com",
    "o1158394.ingest.sentry.io",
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
        install_hint: "shadowrocket://install?module=<本地导出或托管的 claude-shield.sgmodule 链接>".into(),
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
        install_hint: "在 Clash Meta / FlClash / Mihomo 覆写（Override）中粘贴或导入此 YAML 规则片段".into(),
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
        install_hint: "在 Surge → 模块（Module）中导入 claude-shield-surge.sgmodule 并启用".into(),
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
        install_hint: "在 Loon → 插件（Plugin）中导入 claude-shield.plugin 并确保策略组名称一致".into(),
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
        install_hint: "合并到 Sing-box 配置的 dns 与 route.rules 顶部（无 direct 回退）".into(),
        rules_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
