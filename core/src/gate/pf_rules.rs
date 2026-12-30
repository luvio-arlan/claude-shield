//! macOS `pf` anti-leak rule generation, `pf.conf` anchor markers, syntax verification,
//! and atomic root file helpers (extracted from `pf_guard.rs` to keep modules concise).

use crate::config::ShieldConfig;
use crate::pf_guard::{PF_ANCHOR_NAME, PF_ANCHOR_PATH, PF_TOKEN_PATH};
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

pub(crate) const BEGIN_MARKER: &str = "# BEGIN claude-shield anchor";
pub(crate) const END_MARKER: &str = "# END claude-shield anchor";
static ROOT_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Deterministic 64-bit FNV-1a hash of the anchor file content so any external tampering
/// or drift immediately invalidates the kernel verification receipt.
pub(crate) fn anchor_content_hash(content: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in content.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

// A named const table keeps pfctl from folding the separate TCP/443 CIDR block
// into an anonymous DoH table. Both rules must remain independently verifiable.
pub(crate) const DOH_TABLE: &str = "shield_doh_v4";
pub(crate) const DOH_IPV4_LIST: &str = "223.5.5.5, 223.6.6.6, 119.29.29.29, 119.28.28.28, 1.12.12.12, 1.12.12.21, 120.53.53.53, 180.184.1.1, 180.184.2.2, 114.114.114.114, 114.114.115.115, 180.76.76.76, 8.8.8.8, 8.8.4.4, 9.9.9.9, 9.9.9.10, 9.9.9.11, 149.112.112.112, 149.112.112.10, 149.112.112.11, 104.16.248.249, 104.16.249.249, 208.67.222.222, 208.67.220.220, 94.140.14.14, 94.140.15.15, 185.222.222.222, 45.11.45.11, 194.242.2.2, 194.242.2.3, 45.90.28.0/24, 45.90.30.0/24, 76.76.2.0/24, 76.76.10.0/24";
/// Dedicated Anthropic ASN (AS399358) IPv4 prefix blocked on physical NICs (non-utun) to prevent direct ISP exposure.
pub(crate) const ANTHROPIC_DIRECT_IPV4_CIDR: &str = "160.79.104.0/23";

fn is_allowed_pf_exit_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, _, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_multicast()
        || a >= 224
        || (a == 100 && (64..128).contains(&b))
        || (a == 198 && (18..=19).contains(&b)))
}

fn discover_utun_interfaces() -> Vec<String> {
    let mut indices: BTreeSet<u32> = (0..=31).collect();
    indices.insert(1024);

    #[cfg(target_os = "macos")]
    for (iface, _) in crate::gate_net_watch::active_ipv4_interfaces() {
        if let Some(num_str) = iface.strip_prefix("utun") {
            if let Ok(n) = num_str.parse::<u32>() {
                indices.insert(n);
            }
        }
    }

    indices.into_iter().map(|n| format!("utun{}", n)).collect()
}

/// Load explicitly allowlisted upstream proxy IPv6 addresses (`pf_ipv6_upstreams`).
/// Strictly accepts valid global unicast IPv6 literals via symlink-safe bounded read (never ULA/mapped).
pub(crate) fn load_ipv6_upstreams(config_dir: &Path) -> Vec<Ipv6Addr> {
    let Some(raw) = crate::fs_atomic::read_bounded_string(&config_dir.join("pf_ipv6_upstreams"), 64 * 1024) else {
        return Vec::new();
    };
    let mut set = BTreeSet::new();
    for line in raw.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if let Ok(ip) = trimmed.parse::<Ipv6Addr>() {
            if crate::fs_atomic::is_public_global_ip(std::net::IpAddr::V6(ip)) {
                set.insert(ip);
            }
        }
    }
    set.into_iter().collect()
}

/// Extract global IPv6 upstream allowlist literals already persisted in a root-owned PF anchor file.
pub(crate) fn extract_anchor_ipv6_upstreams(anchor: &str) -> Vec<Ipv6Addr> {
    let mut set = BTreeSet::new();
    for line in anchor.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("pass out quick inet6 proto tcp from any to ") {
            if let Some(ip_str) = rest.split_whitespace().next() {
                if let Ok(ip) = ip_str.parse::<Ipv6Addr>() {
                    if crate::fs_atomic::is_public_global_ip(std::net::IpAddr::V6(ip)) {
                        set.insert(ip);
                    }
                }
            }
        }
    }
    set.into_iter().collect()
}

/// Order matters: block public IPv6 and user-space UDP leaks before allowing utun.
pub fn generate_anchor_rules(cfg: &ShieldConfig) -> String {
    let upstreams = load_ipv6_upstreams(&cfg.config_dir);
    generate_anchor_rules_with_v6(cfg, &upstreams)
}

pub(crate) fn generate_anchor_rules_with_v6(cfg: &ShieldConfig, ipv6_upstreams: &[Ipv6Addr]) -> String {
    let utuns = discover_utun_interfaces();
    let mut rules = format!(
        "# Claude Shield Kernel-Level Anti-Leak PF Anchor ({anchor})\n\
         # Managed by `claude-shield-core pf-guard`. Safe to inspect or remove.\n\
         table <{DOH_TABLE}> const {{ {DOH_IPV4_LIST} }}\n\
         pass quick on lo0 all\n\
         pass out quick inet proto tcp from 127.0.0.1 to 127.0.0.1 port {port}\n",
        anchor = PF_ANCHOR_NAME,
        port = if cfg.proxy_port == 0 { cfg.gate_port } else { cfg.proxy_port }
    );
    if cfg.proxy_port != 0 && cfg.gate_port != cfg.proxy_port {
        rules.push_str(&format!(
            "pass out quick inet proto tcp from 127.0.0.1 to 127.0.0.1 port {}\n",
            cfg.gate_port
        ));
    }
    rules.push_str(
        "# Preserve link-local IPv6 (fe80::/10) and Bonjour/mDNS multicast (ff02::/16)\n\
         pass out quick inet6 from any to fe80::/10\n\
         pass out quick inet6 from any to ff02::/16\n",
    );
    for ip in ipv6_upstreams {
        rules.push_str(&format!(
            "pass out quick inet6 proto tcp from any to {} port {{ 443, 8443 }} user root\n",
            ip
        ));
    }
    rules.push_str(&format!(
        "# Block all remaining global IPv6 leaks (incl. utun)\n\
         block drop out quick inet6 from any to any\n\
         # Preserve root-owned Clash/Mihomo TUN Service upstream Hysteria2/TUIC (UDP/443,8443) & proxy-bootstrap DNS/DoH\n\
         pass out quick inet proto udp from any to any port {{ 443, 8443 }} user root\n\
         pass out quick inet proto {{ udp, tcp }} from any to any port {{ 53, 853 }} user root\n\
         pass out quick inet proto tcp from any to <{DOH_TABLE}> port 443 user root\n",
    ));
    if let Ok(ip) = cfg.expected_ip.trim().parse::<Ipv4Addr>() {
        if is_allowed_pf_exit_ipv4(ip) {
            rules.push_str(&format!(
                "pass out quick inet proto udp from any to {} port 443 user root\n",
                ip
            ));
        }
    }
    rules.push_str(
        "# Block user-space QUIC (UDP/443,8443), DoQ (UDP/784,8853) & WebRTC STUN/TURN leaks even on utun\n\
         block drop out quick inet proto udp from any to any port { 443, 784, 8443, 8853, 3478, 3479, 5349, 5350, 19302:19309 }\n\
         block drop out quick inet proto tcp from any to any port { 3478, 3479, 5349, 5350 }\n\
         # Permit remaining IPv4 traffic inside TUN interfaces (Clash/Mihomo)\n\
         pass quick on utun inet all\n",
    );
    for iface in utuns {
        rules.push_str(&format!("pass quick on {} inet all\n", iface));
    }
    rules.push_str(&format!(
        "# Allow local/LAN/Fake-IP DNS resolvers; block direct public IPv4 DNS (53), DoT (853), physical-NIC DoH (443) & direct Anthropic AS399358 egress\n\
         pass out quick inet proto {{ udp, tcp }} from any to {{ 127.0.0.0/8, 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 198.18.0.0/15 }} port {{ 53, 853 }}\n\
         block drop out quick inet proto {{ udp, tcp }} from any to any port {{ 53, 853 }}\n\
         block drop out quick inet proto tcp from any to <{DOH_TABLE}> port 443\n\
         block drop out quick inet proto tcp from any to {anthropic} port {{ 80, 443, 8443 }}\n",
        anthropic = ANTHROPIC_DIRECT_IPV4_CIDR,
    ));
    rules
}

pub(crate) fn insert_pf_conf_anchor_block(existing: &str) -> String {
    let cleaned = remove_pf_conf_anchor_block(existing);
    let mut out = cleaned.trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(&format!(
        "{begin}\nanchor \"{anchor}\"\nload anchor \"{anchor}\" from \"{path}\"\n{end}\n",
        begin = BEGIN_MARKER,
        anchor = PF_ANCHOR_NAME,
        path = PF_ANCHOR_PATH,
        end = END_MARKER
    ));
    out
}

pub(crate) fn has_pf_conf_anchor_block(existing: &str) -> bool {
    if !existing.contains(BEGIN_MARKER) {
        return false;
    }
    let anchor = format!("anchor \"{PF_ANCHOR_NAME}\"");
    let load = format!("load anchor \"{PF_ANCHOR_NAME}\" from \"{PF_ANCHOR_PATH}\"");
    let lines: Vec<&str> = existing.lines().map(str::trim).collect();
    lines.windows(4).any(|w| w == [BEGIN_MARKER, anchor.as_str(), load.as_str(), END_MARKER])
}

pub(crate) fn remove_pf_conf_anchor_block(existing: &str) -> String {
    if !existing.contains(BEGIN_MARKER) {
        return existing.to_string();
    }
    let anchor = format!("anchor \"{PF_ANCHOR_NAME}\"");
    let load = format!("load anchor \"{PF_ANCHOR_NAME}\" from \"{PF_ANCHOR_PATH}\"");
    let lines: Vec<&str> = existing.split_inclusive('\n').collect();
    let mut out = String::with_capacity(existing.len());
    let mut idx = 0;
    while idx < lines.len() {
        if idx + 3 < lines.len()
            && lines[idx].trim() == BEGIN_MARKER
            && lines[idx + 1].trim() == anchor
            && lines[idx + 2].trim() == load
            && lines[idx + 3].trim() == END_MARKER
        {
            idx += 4;
            continue;
        }
        out.push_str(lines[idx]);
        idx += 1;
    }
    out
}

pub(crate) fn write_atomic_root_file(path: &str, content: &[u8], mode: u32) -> Result<(), String> {
    let seq = ROOT_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = format!("{}.tmp.{}.{}.{}", path, std::process::id(), seq, nanos);
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)
        .map_err(|e| format!("无法安全创建临时文件 {}: {}", tmp, e))?;
    if let Err(e) = f
        .set_permissions(fs::Permissions::from_mode(mode))
        .and_then(|_| f.write_all(content))
        .and_then(|_| f.sync_all())
    {
        let _ = fs::remove_file(&tmp);
        return Err(format!("无法写入 {}: {}", path, e));
    }
    drop(f);
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("无法原子落盘 {}: {}", path, e)
    })
}

pub(crate) fn parse_pf_enable_token(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some((_, rhs)) = line.split_once("Token") {
            if let Some((_, tok)) = rhs.split_once(':') {
                let clean = tok.trim();
                if !clean.is_empty() && clean.chars().all(|c| c.is_ascii_digit()) {
                    return Some(clean.to_string());
                }
            }
        }
    }
    None
}

pub(crate) fn pf_token_release_should_delete(success: bool, stderr: &str) -> bool {
    if success {
        return true;
    }
    let low = stderr.to_ascii_lowercase();
    low.contains("token not found")
        || low.contains("no such")
        || low.contains("not enabled")
        || low.contains("invalid")
}

/// Returns `true` only when a brand-new `-E` token was acquired during this call.
pub(crate) fn acquire_pf_enable_token(pf_currently_enabled: bool) -> Result<bool, String> {
    // Only reuse an existing token if pf is actually enabled and the kernel still holds it.
    if pf_currently_enabled {
        if let Ok(existing) = fs::read_to_string(PF_TOKEN_PATH) {
            let tok = existing.trim();
            if !tok.is_empty()
                && Command::new("/sbin/pfctl")
                    .args(["-s", "References"])
                    .output()
                    .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout)
                        .split(|c: char| !c.is_ascii_digit()).any(|part| part == tok))
            {
                return Ok(false);
            }
        }
    }
    if let Ok(out) = Command::new("/sbin/pfctl").arg("-E").output() {
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if let Some(tok) = parse_pf_enable_token(&combined) {
            if out.status.success() && write_atomic_root_file(PF_TOKEN_PATH, format!("{}\n", tok).as_bytes(), 0o600).is_ok() {
                return Ok(true);
            }
            let _ = Command::new("/sbin/pfctl").args(["-X", &tok]).output();
        }
    }
    Err("未能取得或保存系统防火墙启用凭据".into())
}

pub(crate) fn release_pf_enable_token() {
    if let Ok(tok) = fs::read_to_string(PF_TOKEN_PATH) {
        let clean = tok.trim();
        if !clean.is_empty() && clean.chars().all(|c| c.is_ascii_digit()) {
            let should_delete = match Command::new("/sbin/pfctl").args(["-X", clean]).output() {
                Ok(out) => pf_token_release_should_delete(
                    out.status.success(),
                    &String::from_utf8_lossy(&out.stderr),
                ),
                Err(_) => false,
            };
            if !should_delete {
                return;
            }
        }
        let _ = fs::remove_file(PF_TOKEN_PATH);
    }
}

pub(crate) fn syntax_check_anchor_rules(rules: &str, is_root: bool) -> Result<(), String> {
    let dir = if is_root && Path::new("/var/run").is_dir() {
        PathBuf::from("/var/run")
    } else {
        std::env::temp_dir()
    };
    let seq = ROOT_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_anchor = dir.join(format!(
        "claude-shield-pf-check-{}-{}-{}.conf",
        std::process::id(),
        seq,
        nanos
    ));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp_anchor)
        .map_err(|e| format!("无法安全创建规则校验临时文件: {}", e))?;
    if let Err(e) = f.write_all(rules.as_bytes()) {
        let _ = fs::remove_file(&tmp_anchor);
        return Err(format!("无法写入规则校验临时文件: {}", e));
    }
    drop(f);
    let syntax_check = Command::new("/sbin/pfctl")
        .arg("-nf")
        .arg(&tmp_anchor)
        .output();
    let _ = fs::remove_file(&tmp_anchor);
    let out = syntax_check.map_err(|e| format!("无法执行 pfctl 进行语法预检: {}", e))?;
    if !out.status.success() {
        return Err(format!(
            "防火墙规则语法预检未通过，已中止写入: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::pf_token_release_should_delete;

    #[test]
    fn incomplete_anchor_marker_preserves_unrelated_system_rules() {
        let partial = format!("set skip on lo0\n{}\nblock out all\n", super::BEGIN_MARKER);
        assert_eq!(super::remove_pf_conf_anchor_block(&partial), partial);
        let altered = format!("{}\nblock in all\n{}\n", super::BEGIN_MARKER, super::END_MARKER);
        assert!(super::remove_pf_conf_anchor_block(&altered).contains("block in all"));
    }

    #[test]
    fn pf_token_release_deletes_on_success_or_stale_missing_token_only() {
        assert!(pf_token_release_should_delete(true, ""));
        assert!(pf_token_release_should_delete(false, "pfctl: Token not found\n"));
        assert!(pf_token_release_should_delete(false, "pfctl: pf not enabled\n"));
        assert!(!pf_token_release_should_delete(false, "pfctl: Operation not permitted\n"));
    }

    #[test]
    fn ipv6_upstream_allowlist_permits_only_valid_global_ipv6_for_root_proxy_ports() {
        let dir = std::env::temp_dir().join(format!("claude-shield-v6-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("pf_ipv6_upstreams"),
            "# proxy node\n2606:4700:4700::1111 # global v6\n2001:db8::10\nfd00::1\n::ffff:127.0.0.1\n::1\nfe80::1\nff02::1\nnot-an-ip\n2606:4700:4700::1111\n",
        )
        .unwrap();
        let mut cfg = super::ShieldConfig::from_home(dir.clone());
        cfg.config_dir = dir.clone();
        let rules = super::generate_anchor_rules(&cfg);
        let _ = std::fs::remove_dir_all(&dir);
        let expected = "pass out quick inet6 proto tcp from any to 2606:4700:4700::1111 port { 443, 8443 } user root";
        assert_eq!(rules.matches(expected).count(), 1);
        let allow_idx = rules.find(expected).unwrap();
        let block_idx = rules.find("block drop out quick inet6 from any to any").unwrap();
        assert!(allow_idx < block_idx);
        for banned in ["2001:db8::10", "fd00::1", "::ffff:127.0.0.1", "to ::1 ", "to fe80::1 ", "not-an-ip"] {
            assert!(!rules.contains(banned), "must reject non-global {banned}");
        }
    }
}
