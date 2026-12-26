//! Burned exit IP / `/24` subnet ledger and 72-hour new-account warmup clock for Space Purify.
//!
//! Real-world ban post-mortems show two primary re-ban causes on fresh accounts:
//! 1. Re-opening on the exact burned IP (or same commercial `/24` subnet) shortly after a ban
//!    triggers automated Ban Evasion (1–2 hour re-ban).
//! 2. Running heavy Day-0 workloads right after sign-up trips new-account trust thresholds.
//!
//! Expand-only storage: persists to `~/.config/claude-guard/burned-ips.json` (`0o600`, atomic)
//! while continuing to read legacy `purified-ips.json` entries without migration breakage.

use crate::config::ShieldConfig;
use crate::fs_atomic::{ensure_dir_private, write_atomic};
use crate::shield_events::now_ts;
use crate::space_purify::PURIFIED_IPS_FILE;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::Ipv4Addr;

pub const BURNED_IPS_FILE: &str = "burned-ips.json";
pub const MAX_BURNED_RECORDS: usize = 64;
/// Exact burned IP stays flagged for 30 days; same IPv4 `/24` subnet for 14 days.
pub const EXACT_COOLDOWN_SECS: i64 = 30 * 24 * 3600;
pub const SUBNET24_COOLDOWN_SECS: i64 = 14 * 24 * 3600;
/// Newly purified accounts receive tightened burst warnings for 72 hours.
pub const WARMUP_WINDOW_SECS: i64 = 72 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BurnedExitRecord {
    pub ip: String,
    pub profile_id: String,
    #[serde(default)]
    pub profile_name: String,
    pub burned_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BurnedExitStore {
    #[serde(default)]
    pub burned: Vec<BurnedExitRecord>,
    #[serde(default)]
    pub profile_purified_at: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BurnedExitMatch {
    /// `"exact"` | `"subnet24"`
    pub kind: &'static str,
    pub matched_ip: String,
    pub detail: String,
}

pub fn ipv4_subnet24(ip: &str) -> Option<String> {
    let addr: Ipv4Addr = ip.trim().parse().ok()?;
    if addr.is_loopback() || addr.is_unspecified() {
        return None;
    }
    let [a, b, c, _] = addr.octets();
    Some(format!("{}.{}.{}", a, b, c))
}

fn is_trackable_ip(ip: &str) -> bool {
    let clean = ip.trim();
    if clean.is_empty() || clean == "未配置" || clean == "检测中..." {
        return false;
    }
    clean
        .parse::<std::net::IpAddr>()
        .map(|a| !a.is_loopback() && !a.is_unspecified())
        .unwrap_or(false)
}

pub fn load_store(cfg: &ShieldConfig) -> BurnedExitStore {
    let burned_path = cfg.config_dir.join(BURNED_IPS_FILE);
    if let Some(raw) = crate::fs_atomic::read_bounded_string(&burned_path, 512 * 1024) {
        if let Ok(store) = serde_json::from_str::<BurnedExitStore>(&raw) {
            return store;
        }
    }
    // One-time backward compatibility: import legacy `purified-ips.json` only before `burned-ips.json` exists.
    let mut store = BurnedExitStore::default();
    if let Some(raw) = crate::fs_atomic::read_bounded_string(&cfg.config_dir.join(PURIFIED_IPS_FILE), 256 * 1024) {
        if let Ok(legacy) = serde_json::from_str::<BTreeMap<String, String>>(&raw) {
            for (profile_id, ip) in legacy {
                let clean = ip.trim().to_string();
                if is_trackable_ip(&clean) && !store.burned.iter().any(|r| r.ip == clean) {
                    store.burned.push(BurnedExitRecord {
                        ip: clean,
                        profile_id,
                        profile_name: String::new(),
                        burned_at: 0,
                    });
                }
            }
        }
    }
    store
}

pub fn record_purify_event(cfg: &ShieldConfig, profile_id: &str, profile_name: &str, ip: &str) {
    let _ = ensure_dir_private(&cfg.config_dir);
    let _lock = crate::platform::open_private_lock(&cfg.config_dir.join("burned-ips.lock"))
        .ok()
        .and_then(|f| f.lock().ok().map(|()| f));
    let now = now_ts();
    let mut store = load_store(cfg);
    store.profile_purified_at.insert(profile_id.to_string(), now);

    let clean = ip.trim();
    if is_trackable_ip(clean) {
        store.burned.retain(|r| r.ip != clean);
        store.burned.push(BurnedExitRecord {
            ip: clean.to_string(),
            profile_id: profile_id.to_string(),
            profile_name: profile_name.to_string(),
            burned_at: now,
        });
        store.burned.sort_by_key(|r| std::cmp::Reverse(r.burned_at));
        store.burned.truncate(MAX_BURNED_RECORDS);
    }

    if let Ok(json) = serde_json::to_string_pretty(&store) {
        let _ = write_atomic(
            &cfg.config_dir.join(BURNED_IPS_FILE),
            format!("{}\n", json).as_bytes(),
            0o600,
        );
    }
    crate::space_purify::record_last_purified_ip(cfg, profile_id, clean);
}

pub fn check_burned_exit(cfg: &ShieldConfig, ip: &str) -> Option<BurnedExitMatch> {
    check_burned_exit_at(&load_store(cfg), ip, now_ts())
}

pub fn check_burned_exit_at(store: &BurnedExitStore, ip: &str, now: i64) -> Option<BurnedExitMatch> {
    let clean = ip.trim();
    if !is_trackable_ip(clean) {
        return None;
    }

    // 1. Exact IP match (highest priority: automated Ban Evasion / 1-hour re-ban).
    if let Some(rec) = store.burned.iter().find(|r| {
        r.ip == clean
            && (r.burned_at == 0
                || (now >= r.burned_at && now - r.burned_at <= EXACT_COOLDOWN_SECS))
    }) {
        let detail = if rec.burned_at > 0 {
            format!(
                "出口 {} {}曾用于工作区环境重置。为保持工作区出口独立，请避免短期内复用同一出口并更换其他干净节点",
                clean,
                format_ago(now.saturating_sub(rec.burned_at))
            )
        } else {
            format!(
                "出口 {} 曾用于净尘换新（历史记录）。请避免在旧号使用过的同一 IP 上重开新号，改用全新出口节点",
                clean
            )
        };
        return Some(BurnedExitMatch {
            kind: "exact",
            matched_ip: rec.ip.clone(),
            detail,
        });
    }

    // 2. Same IPv4 `/24` subnet match (commercial proxy pools are tracked by subnet).
    let target_subnet = ipv4_subnet24(clean)?;
    let rec = store.burned.iter().find(|r| {
        ipv4_subnet24(&r.ip).as_deref() == Some(target_subnet.as_str())
            && (r.burned_at == 0
                || (now >= r.burned_at && now - r.burned_at <= SUBNET24_COOLDOWN_SECS))
    })?;
    let when = if rec.burned_at > 0 {
        format_ago(now.saturating_sub(rec.burned_at))
    } else {
        "此前".to_string()
    };
    Some(BurnedExitMatch {
        kind: "subnet24",
        matched_ip: rec.ip.clone(),
        detail: format!(
            "出口 {} 与{}净尘的旧出口 {} 同属 {}.0/24 网段。商业代理同网段存在连带追踪风险，建议改用不同机房或 ISP 的干净节点",
            clean, when, rec.ip, target_subnet
        ),
    })
}

/// Returns elapsed whole hours since the profile was last purified if within the 72h warmup window.
pub fn warmup_elapsed_hours(cfg: &ShieldConfig, profile_id: &str) -> Option<u32> {
    warmup_elapsed_hours_at(&load_store(cfg), profile_id, now_ts())
}

pub fn warmup_elapsed_hours_at(store: &BurnedExitStore, profile_id: &str, now: i64) -> Option<u32> {
    let ts = *store.profile_purified_at.get(profile_id)?;
    let elapsed = now.checked_sub(ts)?;
    if (0..WARMUP_WINDOW_SECS).contains(&elapsed) {
        Some((elapsed / 3600) as u32)
    } else {
        None
    }
}

fn format_ago(secs: i64) -> String {
    if secs < 60 {
        "刚刚".to_string()
    } else if secs < 3600 {
        format!("在 {} 分钟前", secs / 60)
    } else if secs < 48 * 3600 {
        format!("在 {} 小时前", secs / 3600)
    } else {
        format!("在 {} 天前", secs / (24 * 3600))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_cfg(tag: &str) -> ShieldConfig {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let home = std::env::temp_dir().join(format!("cs-purify-hist-{}-{}", tag, nanos));
        fs::create_dir_all(home.join(".config/claude-guard")).unwrap();
        ShieldConfig::from_home(home)
    }

    #[test]
    fn exact_and_subnet24_burned_checks_and_cooldowns() {
        let now = 1_800_000_000i64;
        let store = BurnedExitStore {
            burned: vec![BurnedExitRecord {
                ip: "194.102.120.92".into(),
                profile_id: "primary".into(),
                profile_name: "主力".into(),
                burned_at: now - 82 * 60,
            }],
            profile_purified_at: BTreeMap::from([("primary".into(), now - 5 * 3600)]),
        };

        let exact = check_burned_exit_at(&store, "194.102.120.92", now).expect("exact match");
        assert_eq!(exact.kind, "exact");
        assert!(exact.detail.contains("环境重置"));
        assert!(!exact.detail.contains('!') && !exact.detail.contains('！'));

        let sub = check_burned_exit_at(&store, "194.102.120.15", now).expect("subnet match");
        assert_eq!(sub.kind, "subnet24");
        assert!(sub.detail.contains("194.102.120.0/24"));

        // Different /24 subnet is clean.
        assert!(check_burned_exit_at(&store, "194.102.121.15", now).is_none());
        // Subnet expires after 14d; exact expires after 30d.
        assert!(check_burned_exit_at(&store, "194.102.120.15", now + SUBNET24_COOLDOWN_SECS + 5000).is_none());
        assert!(check_burned_exit_at(&store, "194.102.120.92", now + SUBNET24_COOLDOWN_SECS + 5000).is_some());
        assert!(check_burned_exit_at(&store, "194.102.120.92", now + EXACT_COOLDOWN_SECS + 5000).is_none());

        // 72h warmup window active at 5h, inactive at 73h.
        assert_eq!(warmup_elapsed_hours_at(&store, "primary", now), Some(5));
        assert_eq!(warmup_elapsed_hours_at(&store, "primary", now + WARMUP_WINDOW_SECS), None);
    }

    #[test]
    fn legacy_purified_ips_json_merges_and_record_round_trips() {
        let cfg = temp_cfg("legacy");
        fs::write(
            cfg.config_dir.join(PURIFIED_IPS_FILE),
            r#"{"id-old":"192.220.27.106"}"#,
        )
        .unwrap();
        let m = check_burned_exit(&cfg, "192.220.27.106").expect("legacy exact match");
        assert_eq!(m.kind, "exact");
        let sub = check_burned_exit(&cfg, "192.220.27.200").expect("legacy subnet match");
        assert_eq!(sub.kind, "subnet24");

        record_purify_event(&cfg, "primary", "主力", "38.150.34.251");
        assert_eq!(check_burned_exit(&cfg, "38.150.34.251").map(|x| x.kind), Some("exact"));
        assert_eq!(warmup_elapsed_hours(&cfg, "primary"), Some(0));
        let _ = fs::remove_dir_all(&cfg.home_dir);
    }
}
