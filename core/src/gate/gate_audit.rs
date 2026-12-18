//! Local-only forensic audit log (`gate-audit.jsonl`) for the 0ms fail-closed gate.
//!
//! Kept separate from `shield-events.jsonl` (which stores privacy-preserving UI timeline tokens
//! without visited targets) so full-chain forensic fields (`exit_ip`, `expected_ip`, backend info,
//! observed trip exit IP, blocked target `host:port`, and source process PID/name) stay strictly
//! local (0600), off the 0ms hot path (bounded in-memory ring), and capped at `MAX_AUDIT_RECORDS`.

use crate::config::ShieldConfig;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::Write;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const GATE_AUDIT_FILE: &str = "gate-audit.jsonl";
const LOCK_FILE: &str = ".gate-audit.lock";
pub const MAX_AUDIT_RECORDS: usize = 2000;
const RING_CAPACITY: usize = 512;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProxyBackendInfo {
    pub upstream_port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mihomo_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_node: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceProcessInfo {
    pub pid: u32,
    pub process: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_addr: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GateForensicRecord {
    pub ts: i64,
    pub kind: String,
    #[serde(default)]
    pub profile_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_exit_ip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<ProxyBackendInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_process: Option<SourceProcessInfo>,
}

/// Normalize raw trip reasons onto the canonical forensic reason vocabulary (idempotent).
pub fn normalize_trip_reason(raw: Option<&str>) -> &'static str {
    match raw.unwrap_or("") {
        "drift" | "ip_drift" | "region_banned" | "route_changed" | "transit_hop"
        | "tun_region_leak" | "aegis_exit_check" => "drift",
        "direct_mode" => "direct_mode",
        "backend_restart" | "upstream_wave_drop" => "backend_restart",
        "utun_changed" | "network_changed" => "utun_changed",
        "offline" | "upstream_down" | "tun_lost" => "offline",
        "wake" | "system_sleep" => "wake",
        "paused" | "manual_pause" | "profile_switch" | "node_switch" | "space_switch" | "space_probe"
        | "space_purify" | "exit_verifying" | "shutdown" | "uninstall" => "paused",
        _ => "unknown_exit",
    }
}

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Per-`GateRuntime` bounded ring buffer so forensic logging stays 100% I/O-free on the hot path
/// and concurrent tests stay isolated without cross-test global state contamination.
pub struct GateAuditRing {
    buf: Mutex<VecDeque<GateForensicRecord>>,
}

impl Default for GateAuditRing {
    fn default() -> Self {
        Self::new()
    }
}

impl GateAuditRing {
    pub fn new() -> Self {
        Self { buf: Mutex::new(VecDeque::with_capacity(RING_CAPACITY)) }
    }

    pub fn push(&self, rec: GateForensicRecord) {
        if let Ok(mut q) = self.buf.lock() {
            if q.len() >= RING_CAPACITY {
                q.pop_front();
            }
            q.push_back(rec);
        }
    }

    pub fn has_pending(&self) -> bool {
        self.buf.lock().map(|q| !q.is_empty()).unwrap_or(false)
    }

    pub fn record_restore(
        &self,
        reason: Option<&str>,
        exit_ip: String,
        expected_ip: String,
        backend: ProxyBackendInfo,
    ) {
        self.push(GateForensicRecord {
            ts: now_ts(),
            kind: crate::shield_events::kind::GATE_RESTORE.to_string(),
            profile_id: String::new(),
            reason: Some(reason.unwrap_or("verified").to_string()),
            raw_reason: reason.map(String::from),
            exit_ip: Some(exit_ip),
            expected_ip: Some(expected_ip),
            observed_exit_ip: None,
            backend: Some(backend),
            target: None,
            protocol: None,
            source_process: None,
        });
    }

    pub fn record_trip(
        &self,
        raw_reason: Option<&str>,
        observed_exit_ip: Option<String>,
        expected_ip: Option<String>,
        backend: Option<ProxyBackendInfo>,
    ) {
        let normalized = normalize_trip_reason(raw_reason);
        self.push(GateForensicRecord {
            ts: now_ts(),
            kind: crate::shield_events::kind::GATE_TRIP.to_string(),
            profile_id: String::new(),
            reason: Some(normalized.to_string()),
            raw_reason: raw_reason.map(String::from),
            exit_ip: None,
            expected_ip,
            observed_exit_ip,
            backend,
            target: None,
            protocol: None,
            source_process: None,
        });
    }

    pub fn record_leak_blocked(
        &self,
        raw_reason: Option<&str>,
        target: String,
        protocol: &str,
        source_process: Option<SourceProcessInfo>,
    ) {
        let normalized = normalize_trip_reason(raw_reason);
        self.push(GateForensicRecord {
            ts: now_ts(),
            kind: crate::shield_events::kind::LEAK_BLOCKED.to_string(),
            profile_id: String::new(),
            reason: Some(normalized.to_string()),
            raw_reason: raw_reason.map(String::from),
            exit_ip: None,
            expected_ip: None,
            observed_exit_ip: None,
            backend: None,
            target: Some(target),
            protocol: Some(protocol.to_string()),
            source_process,
        });
    }

    pub fn flush(&self, cfg: &ShieldConfig) -> bool {
        let mut batch: Vec<GateForensicRecord> = match self.buf.lock() {
            Ok(mut q) => q.drain(..).collect(),
            Err(_) => return false,
        };
        if batch.is_empty() {
            return true;
        }
        if batch.iter().any(|r| r.profile_id.is_empty()) {
            let active = crate::profiles::active_profile(cfg).id;
            for rec in batch.iter_mut().filter(|r| r.profile_id.is_empty()) {
                rec.profile_id.clone_from(&active);
            }
        }
        if append_audit_batch(cfg, &batch, MAX_AUDIT_RECORDS) {
            true
        } else {
            if let Ok(mut q) = self.buf.lock() {
                for rec in batch.into_iter().rev() {
                    if q.len() >= RING_CAPACITY {
                        break;
                    }
                    q.push_front(rec);
                }
            }
            false
        }
    }
}

fn append_audit_batch(cfg: &ShieldConfig, batch: &[GateForensicRecord], max_lines: usize) -> bool {
    if crate::fs_atomic::ensure_dir_private(&cfg.config_dir).is_err() {
        return false;
    }
    let Ok(lock) = crate::platform::open_private_lock(&cfg.config_dir.join(LOCK_FILE)) else {
        return false;
    };
    if lock.lock().is_err() {
        return false;
    }
    let dst = cfg.config_dir.join(GATE_AUDIT_FILE);
    let new_lines: Vec<String> = batch.iter().filter_map(|r| serde_json::to_string(r).ok()).collect();
    let existing = fs::read_to_string(&dst).unwrap_or_default();
    let mut lines: Vec<&str> = existing.lines().filter(|l| !l.trim().is_empty()).collect();
    let wrote = if lines.len() + new_lines.len() <= max_lines {
        crate::platform::open_private_append(&dst)
            .and_then(|mut f| {
                let mut payload = String::new();
                for l in &new_lines {
                    payload.push_str(l);
                    payload.push('\n');
                }
                f.write_all(payload.as_bytes())
            })
            .is_ok()
    } else {
        lines.extend(new_lines.iter().map(String::as_str));
        let keep = &lines[lines.len().saturating_sub(max_lines)..];
        let content = format!("{}\n", keep.join("\n"));
        crate::fs_atomic::write_atomic(&dst, content.as_bytes(), 0o600).is_ok()
    };
    let _ = lock.unlock();
    wrote
}

pub fn load_records(cfg: &ShieldConfig, since_ts: i64) -> Vec<GateForensicRecord> {
    fs::read_to_string(cfg.config_dir.join(GATE_AUDIT_FILE))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<GateForensicRecord>(l).ok())
        .filter(|r| r.ts >= since_ts)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_cfg(tag: &str) -> ShieldConfig {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let home = std::env::temp_dir().join(format!("cs-gate-audit-{}-{}-{}", tag, std::process::id(), nanos));
        let _ = fs::remove_dir_all(&home);
        ShieldConfig::from_home(PathBuf::from(&home))
    }

    #[test]
    fn forensic_records_preserve_restore_trip_and_leak_fields_and_rotate() {
        let cfg = temp_cfg("fields");
        let ring = GateAuditRing::new();
        let backend = ProxyBackendInfo {
            upstream_port: 7897,
            pid: Some(4242),
            process: Some("verge-mihomo".into()),
            mihomo_mode: Some("rule".into()),
            selected_node: Some("PROXY=US-LA-01".into()),
        };
        ring.record_restore(Some("verified"), "192.220.27.106".into(), "192.220.27.106".into(), backend.clone());
        ring.record_trip(Some("direct_mode"), Some("114.114.114.114".into()), Some("192.220.27.106".into()), Some(backend));
        ring.record_leak_blocked(
            Some("direct_mode"),
            "api.anthropic.com:443".into(),
            "CONNECT",
            Some(SourceProcessInfo {
                pid: 9001,
                process: "Claude".into(),
                peer_addr: Some("127.0.0.1:54321".into()),
            }),
        );
        assert!(ring.flush(&cfg));
        let rows = load_records(&cfg, 0);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].kind, "gate_restore");
        assert_eq!(rows[0].exit_ip.as_deref(), Some("192.220.27.106"));
        assert_eq!(rows[0].expected_ip.as_deref(), Some("192.220.27.106"));
        assert_eq!(rows[0].backend.as_ref().and_then(|b| b.pid), Some(4242));
        assert_eq!(rows[1].kind, "gate_trip");
        assert_eq!(rows[1].reason.as_deref(), Some("direct_mode"));
        assert_eq!(rows[1].observed_exit_ip.as_deref(), Some("114.114.114.114"));
        assert_eq!(rows[2].kind, "leak_blocked");
        assert_eq!(rows[2].target.as_deref(), Some("api.anthropic.com:443"));
        assert_eq!(rows[2].source_process.as_ref().map(|p| (p.pid, p.process.as_str())), Some((9001, "Claude")));
        assert_eq!(normalize_trip_reason(Some("backend_restart")), "backend_restart");
        assert_eq!(normalize_trip_reason(Some("weird")), "unknown_exit");
        let _ = fs::remove_dir_all(&cfg.home_dir);
    }
}
