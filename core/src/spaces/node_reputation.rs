//! Per-node purity memory for same-region node failover: `{node_name, exit_ip, country, score, ts}`,
//! newest entry per node, capped at `MAX_NODES`. Written after every COMPLETE purity audit (the radar
//! knows which mihomo node carried it), read when ranking same-region candidates. Local only.

use crate::config::ShieldConfig;
use serde::{Deserialize, Serialize};
use std::fs;

pub const REPUTATION_FILE: &str = "node-reputation.json";
pub const MAX_NODES: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeReputation {
    pub node_name: String,
    pub exit_ip: String,
    pub country: String,
    pub score: u8,
    pub ts: i64,
}

pub fn load(cfg: &ShieldConfig) -> Vec<NodeReputation> {
    fs::read_to_string(cfg.config_dir.join(REPUTATION_FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn lookup<'a>(list: &'a [NodeReputation], node_name: &str) -> Option<&'a NodeReputation> {
    list.iter().find(|r| r.node_name == node_name)
}

/// Upsert (one row per node, newest wins) and keep the `MAX_NODES` most recent.
pub fn upsert(mut list: Vec<NodeReputation>, entry: NodeReputation) -> Vec<NodeReputation> {
    list.retain(|r| r.node_name != entry.node_name);
    list.push(entry);
    list.sort_by_key(|r| std::cmp::Reverse(r.ts));
    list.truncate(MAX_NODES);
    list
}

pub fn record(cfg: &ShieldConfig, entry: NodeReputation) -> bool {
    if entry.node_name.trim().is_empty() || entry.node_name.chars().count() > 128 || entry.country.len() != 2 {
        return false;
    }
    let _ = crate::fs_atomic::ensure_dir_private(&cfg.config_dir);
    let _lock = crate::platform::open_private_lock(&cfg.config_dir.join("node-reputation.lock"))
        .ok()
        .and_then(|f| f.lock().ok().map(|()| f));
    let list = upsert(load(cfg), entry);
    let Ok(json) = serde_json::to_string(&list) else { return false };
    crate::fs_atomic::write_atomic(&cfg.config_dir.join(REPUTATION_FILE), json.as_bytes(), 0o600).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rep(name: &str, ts: i64) -> NodeReputation {
        NodeReputation { node_name: name.into(), exit_ip: "203.0.113.1".into(), country: "US".into(), score: 90, ts }
    }

    #[test]
    fn upsert_keeps_one_row_per_node_and_caps_at_200() {
        let mut list = Vec::new();
        for i in 0..250 {
            list = upsert(list, rep(&format!("n{}", i), i));
        }
        assert_eq!(list.len(), MAX_NODES);
        assert_eq!(list.first().map(|r| r.ts), Some(249));
        list = upsert(list, rep("n249", 999));
        assert_eq!(list.iter().filter(|r| r.node_name == "n249").count(), 1);
        assert_eq!(lookup(&list, "n249").map(|r| r.ts), Some(999));
    }

    #[test]
    fn record_round_trips_and_rejects_bad_rows() {
        let home = std::env::temp_dir().join(format!("cs-rep-{}-{}", std::process::id(), crate::shield_events::now_ts()));
        let cfg = ShieldConfig::from_home(home.clone());
        assert!(record(&cfg, rep("🇺🇸 US-01", 5)));
        assert!(!record(&cfg, NodeReputation { country: "USA".into(), ..rep("x", 1) }));
        assert_eq!(load(&cfg).len(), 1);
        let _ = fs::remove_dir_all(home);
    }
}
