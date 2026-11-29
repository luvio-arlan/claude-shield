//! Verified Exit Lease — sub-millisecond, fail-closed fast-path handshake between
//! Claude Shield's continuously-running radar and Aegis browser startup.
//!
//! Instead of relying on `last_telemetry.json` (which is throttled to 300s to save SSD writes),
//! every passing multi-channel probe writes a compact (~160B, 0600, atomic) lease bound to:
//!   - `expected_ip` + `proxy_port`
//!   - live `kern.bootsessionuuid` (reboots never reuse old leases)
//!   - supported Claude region + 45s TTL (covers 15s/25s radar polling cadence)
//!
//! Any probe failure, drift, sleep freeze, gate trip, or profile switch deletes the lease immediately.
//! Identical re-verifications within `LEASE_REWRITE_MIN_INTERVAL` skip the disk write (3s UI ticks
//! would otherwise rename a file 1200x/hour) while staying far inside the 45s TTL.

use crate::config::ShieldConfig;
use crate::purity_score::is_region_supported;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const FAST_VERIFY_LEASE_TTL: Duration = Duration::from_secs(45);
const VERIFIED_LEASE_FILE: &str = "verified_exit_lease.json";
const LEASE_REWRITE_MIN_INTERVAL_MS: u64 = 8_000;

/// Last lease written by this process: `(path|ip|port|loc|colo|boot, unix_ms)`.
static LAST_WRITE: Mutex<Option<(String, u64)>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VerifiedExitLease {
    verified_at_unix_ms: u64,
    expected_ip: String,
    proxy_port: u16,
    loc: Option<String>,
    colo: Option<String>,
    boot_session_uuid: String,
}

fn verified_lease_path(cfg: &ShieldConfig) -> PathBuf {
    cfg.config_dir.join(VERIFIED_LEASE_FILE)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Atomically persist a compact (~160B) verified exit lease after a live multi-channel probe passes.
pub fn record_verified_exit_lease(cfg: &ShieldConfig, loc: Option<&str>, colo: Option<&str>) {
    if !cfg.is_ip_configured() {
        return;
    }
    let lease = VerifiedExitLease {
        verified_at_unix_ms: now_unix_ms(),
        expected_ip: cfg.expected_ip.clone(),
        proxy_port: cfg.proxy_port,
        loc: loc.map(String::from),
        colo: colo.map(String::from),
        boot_session_uuid: crate::pf_guard::current_boot_session_uuid(),
    };
    let dest = verified_lease_path(cfg);
    let key = format!(
        "{}|{}|{}|{:?}|{:?}|{}",
        dest.display(),
        lease.expected_ip,
        lease.proxy_port,
        lease.loc,
        lease.colo,
        lease.boot_session_uuid
    );
    if let Ok(last) = LAST_WRITE.lock() {
        if let Some((ref k, at)) = *last {
            let fresh = lease.verified_at_unix_ms.saturating_sub(at) < LEASE_REWRITE_MIN_INTERVAL_MS;
            if *k == key && fresh && dest.exists() {
                return;
            }
        }
    }
    let Ok(bytes) = serde_json::to_vec(&lease) else {
        return;
    };
    let _ = fs::create_dir_all(&cfg.config_dir);
    let tmp = cfg.config_dir.join(format!(
        ".{}.{}.tmp",
        VERIFIED_LEASE_FILE,
        std::process::id()
    ));
    if let Ok(mut f) = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
    {
        if f.write_all(&bytes).is_ok() && fs::rename(&tmp, &dest).is_ok() {
            if let Ok(mut last) = LAST_WRITE.lock() {
                *last = Some((key, lease.verified_at_unix_ms));
            }
            return;
        }
    }
    let _ = fs::remove_file(&tmp);
}

/// Immediately invalidate any cached verified exit lease (drift, sleep, trip, or profile switch).
pub fn invalidate_verified_exit_lease(cfg: &ShieldConfig) {
    if let Ok(mut last) = LAST_WRITE.lock() {
        *last = None;
    }
    let _ = fs::remove_file(verified_lease_path(cfg));
}

pub fn sync_verified_exit_lease_from_telemetry(cfg: &ShieldConfig, t: &crate::TelemetryJson) {
    let all_match = cfg.is_ip_configured()
        && t.expected_ip == cfg.expected_ip
        && t.proxy.reachable
        && t.proxy.ip == cfg.expected_ip
        && t.tun.reachable
        && t.tun.ip == cfg.expected_ip
        && t.claude_edge.reachable
        && t.claude_edge.ip == cfg.expected_ip
        && t.claude_edge
            .loc
            .as_deref()
            .map(is_region_supported)
            .unwrap_or(true)
        && t.tun
            .loc
            .as_deref()
            .map(is_region_supported)
            .unwrap_or(true);
    let gate_ok = !cfg.gate_enabled || (t.defenses.gate_running && t.defenses.gate_mode == "open");
    if all_match && gate_ok {
        record_verified_exit_lease(
            cfg,
            t.claude_edge.loc.as_deref(),
            t.claude_edge.colo.as_deref(),
        );
    } else {
        invalidate_verified_exit_lease(cfg);
    }
}

pub fn sync_verified_exit_lease_from_gate(cfg: &ShieldConfig, g: &crate::GateJson) {
    let region_ok = g
        .claude_loc
        .as_deref()
        .map(is_region_supported)
        .unwrap_or(true);
    if g.ok && cfg.is_ip_configured() && g.expected_ip == cfg.expected_ip && region_ok {
        record_verified_exit_lease(cfg, g.claude_loc.as_deref(), g.claude_colo.as_deref());
    } else {
        invalidate_verified_exit_lease(cfg);
    }
}

pub fn check_verified_exit_lease(cfg: &ShieldConfig) -> Option<(Option<String>, Option<String>)> {
    let raw = fs::read_to_string(verified_lease_path(cfg)).ok()?;
    let lease: VerifiedExitLease = serde_json::from_str(&raw).ok()?;
    if lease.expected_ip != cfg.expected_ip || lease.proxy_port != cfg.proxy_port {
        return None;
    }
    let boot = crate::pf_guard::current_boot_session_uuid();
    if !boot.is_empty() && lease.boot_session_uuid != boot {
        return None;
    }
    if let Some(ref loc) = lease.loc {
        if !is_region_supported(loc) {
            return None;
        }
    }
    let age_ms = now_unix_ms().saturating_sub(lease.verified_at_unix_ms);
    if age_ms > FAST_VERIFY_LEASE_TTL.as_millis() as u64 {
        return None;
    }
    Some((lease.loc, lease.colo))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_home(tag: &str) -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "claude-shield-lease-{}-{}-{}",
            tag,
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn verified_exit_lease_roundtrip_and_fail_closed_invalidation() {
        let home = temp_home("roundtrip");
        let mut cfg = ShieldConfig::from_home(home.clone());
        cfg.expected_ip = "192.220.27.106".to_string();
        cfg.proxy_port = 7897;

        assert!(check_verified_exit_lease(&cfg).is_none());

        record_verified_exit_lease(&cfg, Some("US"), Some("LAX"));
        let res = check_verified_exit_lease(&cfg);
        assert_eq!(res, Some((Some("US".to_string()), Some("LAX".to_string()))));

        let mut other_ip = cfg.clone();
        other_ip.expected_ip = "45.77.12.34".to_string();
        assert!(check_verified_exit_lease(&other_ip).is_none());

        let mut other_port = cfg.clone();
        other_port.proxy_port = 7890;
        assert!(check_verified_exit_lease(&other_port).is_none());

        record_verified_exit_lease(&cfg, Some("HK"), Some("HKG"));
        assert!(check_verified_exit_lease(&cfg).is_none());

        record_verified_exit_lease(&cfg, Some("US"), Some("LAX"));
        assert!(check_verified_exit_lease(&cfg).is_some());
        invalidate_verified_exit_lease(&cfg);
        assert!(check_verified_exit_lease(&cfg).is_none());
        let _ = fs::remove_dir_all(&home);
    }
}
