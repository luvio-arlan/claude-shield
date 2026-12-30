use super::*;
use crate::pf_rules::parse_pf_enable_token;

#[test]
fn pf_proof_requires_the_complete_ordered_kernel_blocks() {
    let rules = "block drop out quick inet6 all
block drop out quick inet proto udp from any to any port = 443
block drop out quick inet proto udp from any to any port = 784
block drop out quick inet proto udp from any to any port = 8443
block drop out quick inet proto udp from any to any port = 8853
block drop out quick inet proto udp from any to any port = 3478
block drop out quick inet proto udp from any to any port = 3479
block drop out quick inet proto udp from any to any port = 5349
block drop out quick inet proto udp from any to any port = 5350
block drop out quick inet proto udp from any to any port 19302:19309
block drop out quick inet proto tcp from any to any port = 3478
block drop out quick inet proto tcp from any to any port = 3479
block drop out quick inet proto tcp from any to any port = 5349
block drop out quick inet proto tcp from any to any port = 5350
pass quick on utun inet all flags S/SA keep state
block drop out quick inet proto tcp from any to any port = 53
block drop out quick inet proto tcp from any to any port = 853
block drop out quick inet proto tcp from any to <shield_doh_v4> port = 443
block drop out quick inet proto tcp from any to 160.79.104.0/23 port = 80
block drop out quick inet proto tcp from any to 160.79.104.0/23 port = 443
block drop out quick inet proto tcp from any to 160.79.104.0/23 port = 8443
block drop out quick inet proto udp from any to any port = 53
block drop out quick inet proto udp from any to any port = 853";
    assert!(kernel_rules_complete(rules, 23));
    assert!(!kernel_rules_complete(
        &rules.replace("<shield_doh_v4>", "<__automatic_6>"),
        23
    ));
    assert!(!kernel_rules_complete(
        &rules.replace("port = 443", "port = 443 user = 0"),
        23
    ));
    assert!(!kernel_rules_complete(
        &format!("pass out quick inet all flags S/SA keep state\n{rules}"),
        24
    ));
    assert!(!kernel_rules_complete(rules, 24));
    for rule in rules.lines() {
        assert!(!kernel_rules_complete(&rules.replace(rule, "pass all"), 23));
    }
    assert!(!kernel_rules_complete(
        &format!("pass out quick all\n{}", rules),
        24
    ));
}

#[test]
fn incomplete_anchor_is_never_current_even_if_dns_strings_remain() {
    let rules = generate_anchor_rules(&ShieldConfig::from_home(std::env::temp_dir()));
    assert!(anchor_is_current(&rules));
    assert!(!anchor_is_current(&format!(
        "pass out quick all\n{}",
        rules
    )));
    for marker in [
        "block drop out quick inet6",
        "proto udp from any to any port { 443",
        "block drop out quick inet proto { udp, tcp }",
        "block drop out quick inet proto tcp from any to <",
        "table <shield_doh_v4>",
        "pass out quick inet proto tcp from any to <shield_doh_v4>",
        "160.79.104.0/23",
    ] {
        let damaged = rules
            .lines()
            .filter(|l| !l.contains(marker))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!anchor_is_current(&damaged), "missing {marker}");
    }
}

#[test]
fn generate_anchor_rules_blocks_ipv6_dns_quic_webrtc_before_utun_and_preserves_root_proxy(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pf-test"));
    cfg.expected_ip = "203.0.113.10".to_string();
    let rules = generate_anchor_rules(&cfg);
    assert!(rules.contains("pass quick on lo0 all"));
    assert!(rules.contains("port 7897"));
    assert!(rules.contains("port 17897"));
    assert!(rules.contains("pass quick on utun inet all"));
    assert!(rules.contains("pass quick on utun1024 inet all"));
    assert!(rules.contains("pass out quick inet6 from any to fe80::/10"));
    assert!(rules.contains("pass out quick inet6 from any to ff02::/16"));
    assert!(rules.contains("block drop out quick inet6 from any to any"));
    assert!(rules.contains("port { 53, 853 } user root"));
    assert!(rules.contains("port 443 user root"));
    assert!(rules.contains("203.0.113.10 port 443 user root"));
    assert!(rules.contains("443, 784, 8443, 8853, 3478, 3479, 5349, 5350, 19302:19309"));
    assert!(rules.contains("proto tcp from any to any port { 3478, 3479, 5349, 5350 }"));
    assert!(rules.contains(
        "block drop out quick inet proto tcp from any to 160.79.104.0/23 port { 80, 443, 8443 }"
    ));
    // Critical ordering: IPv6 and QUIC/WebRTC blocks must precede `pass quick on utun`;
    // root DoH permit precedes `utun`, while physical-NIC DoH block follows `utun` (and never blocks 1.1.1.1).
    let v6_idx = rules.find("block drop out quick inet6").ok_or("v6")?;
    let quic_idx = rules
        .find("block drop out quick inet proto udp")
        .ok_or("quic")?;
    let utun_idx = rules.find("pass quick on utun inet all").ok_or("utun")?;
    let root_doh_idx = rules
        .find("to <shield_doh_v4> port 443 user root")
        .ok_or("root doh")?;
    let block_doh_idx = rules
        .find("block drop out quick inet proto tcp from any to <shield_doh_v4>")
        .ok_or("block doh")?;
    assert!(
        v6_idx < utun_idx
            && quic_idx < utun_idx
            && root_doh_idx < utun_idx
            && utun_idx < block_doh_idx
    );
    assert!(!rules[block_doh_idx..].contains("1.1.1.1"));
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn generated_anchor_rules_pass_real_macos_pfctl_syntax_check() {
    let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pf-syntax"));
    cfg.expected_ip = "203.0.113.10".to_string();
    let rules = generate_anchor_rules(&cfg);
    assert!(syntax_check_anchor_rules(&rules, false).is_ok());
}

#[test]
fn pf_conf_anchor_insert_and_remove_are_idempotent() {
    let base = "scrub-anchor \"com.apple/*\"\nnat-anchor \"com.apple/*\"\n";
    let once = insert_pf_conf_anchor_block(base);
    assert_eq!(once, insert_pf_conf_anchor_block(&once));
    assert!(once.contains(PF_ANCHOR_NAME) && once.contains(PF_ANCHOR_PATH));
    let restored = remove_pf_conf_anchor_block(&once);
    assert!(!restored.contains(PF_ANCHOR_NAME) && restored.contains("scrub-anchor"));
}

#[test]
fn anchor_hash_and_plist_and_token_parser() {
    assert_eq!(anchor_content_hash("pass quick on lo0 all\n").len(), 16);
    assert_ne!(
        anchor_content_hash("pass quick on lo0 all\n"),
        anchor_content_hash("pass quick on lo0 all \n")
    );
    let plist = build_launch_daemon_plist(PF_HELPER_PATH, 7897);
    assert!(
        plist.contains(PF_DAEMON_LABEL)
            && plist.contains(PF_HELPER_PATH)
            && plist.contains("<string>boot-reload</string>")
            && plist.contains("<string>7897</string>")
    );
    assert_eq!(
        parse_pf_enable_token("pf enabled\nToken : 15810184776007202521\n").as_deref(),
        Some("15810184776007202521")
    );
}

// Use the built-in optimizer, not just the syntax checker. No /dev/pf writes or privileges.
#[cfg(target_os = "macos")]
#[test]
fn macos_optimized_anchor_passes_kernel_proof() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pf-test"));
    cfg.expected_ip = "203.0.113.10".into();
    let rules = generate_anchor_rules_with_v6(&cfg, &["2606:4700:4700::1111".parse()?]);
    let mut child = Command::new("/sbin/pfctl")
        .args(["-nvf", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("missing pfctl stdin")?
        .write_all(rules.as_bytes())?;
    let output = child.wait_with_output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let compiled = String::from_utf8(output.stdout)?;
    let entries = compiled
        .lines()
        .find_map(|line| {
            line.strip_prefix("table <shield_doh_v4> const { ")?
                .strip_suffix(" }")
        })
        .ok_or("pfctl must retain the dedicated DoH table")?;
    assert!(doh_table_complete(entries));
    let loaded = compiled
        .lines()
        .filter(|l| l.starts_with("pass ") || l.starts_with("block "))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        kernel_rules_complete(&loaded, loaded.lines().count()),
        "{compiled}"
    );
    Ok(())
}

#[test]
fn doh_proof_requires_the_exact_set_in_any_order() {
    let entries = DOH_IPV4_LIST.rsplit(", ").collect::<Vec<_>>().join("\n  ");
    assert!(doh_table_complete(
        &entries.replace("223.5.5.5", "223.5.5.5/32")
    ));
    assert!(!doh_table_complete(&entries.replace("223.5.5.5", "")));
    assert!(!doh_table_complete(&format!("{entries} 160.79.104.0/23")));
    assert!(!doh_table_complete(""));
}

#[test]
fn privileged_upgrade_keeps_existing_ipv6_without_copying_legacy_rules() {
    let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-pf-test"));
    cfg.home_dir = PathBuf::from("/var/root");
    let old = "pass out quick inet6 proto tcp from any to 2606:4700:4700::1111 port { 443, 8443 } user root\npass out quick all\n";
    let rules = activation_rules(&cfg, Some(old));
    assert!(anchor_is_current(&rules));
    assert_eq!(
        extract_anchor_ipv6_upstreams(&rules),
        extract_anchor_ipv6_upstreams(old)
    );
    assert!(!rules.contains("pass out quick all"));
}
