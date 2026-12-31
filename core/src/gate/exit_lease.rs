//! Verified Exit Lease — sub-millisecond, fail-closed fast-path handshake between
//! Claude Shield's continuously-running radar and Aegis browser startup.
//!
//! Instead of relying on `last_telemetry.json` (which is throttled to 300s to save SSD writes),
//! every passing multi-channel probe writes a compact (~160B, 0600, atomic) lease bound to:
//!   - `expected_ip` + `proxy_port`
//!   - live `kern.bootsessionuuid` (reboots never reuse old leases)
//!   - supported Claude region + 12s TTL (tightened to shrink heartbeat window)
//!
//! Any probe failure, drift, sleep freeze, gate trip, or profile switch deletes the lease immediately.
//! Identical re-verifications within `LEASE_REWRITE_MIN_INTERVAL` skip the disk write while staying
//! well inside the 12s TTL.

use crate::config::ShieldConfig;
use crate::fs_atomic::{ensure_dir_private, write_atomic};
use crate::purity_score::is_region_supported;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const FAST_VERIFY_LEASE_TTL: Duration = Duration::from_secs(12);
const VERIFIED_LEASE_FILE: &str = "verified_exit_lease.json";
const LEASE_REVOKED_FILE: &str = "verified_exit_lease.revoked";
const LEASE_REWRITE_MIN_INTERVAL_MS: u64 = 3_000;

#[derive(Default)]
struct LeaseState {
    revoked_epoch: u64,
    last_write: Option<(String, u64)>,
}

// Probes take a cheap process-wide ticket. Only a cut of their own config invalidates it.
static LEASE_STATES: Mutex<std::collections::BTreeMap<PathBuf, LeaseState>> =
    Mutex::new(std::collections::BTreeMap::new());
static LEASE_EPOCH: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VerifiedExitLease {
    // Legacy leases were issued without checking domain-specific system routes.
    service_routes_verified: bool,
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

pub fn current_lease_epoch() -> u64 {
    LEASE_EPOCH.load(Ordering::Acquire)
}

pub fn current_unix_ms() -> u64 {
    now_unix_ms()
}

fn revoked_path(cfg: &ShieldConfig) -> PathBuf {
    cfg.config_dir.join(LEASE_REVOKED_FILE)
}

pub fn revoked_at_unix_ms(cfg: &ShieldConfig) -> Option<u64> {
    match crate::fs_atomic::read_bounded_regular_file_io(&revoked_path(cfg), 64) {
        Ok(bytes) => Some(std::str::from_utf8(&bytes).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(u64::MAX)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some(u64::MAX),
    }
}

pub fn is_timestamp_revoked(cfg: &ShieldConfig, unix_ms: u64) -> bool {
    revoked_at_unix_ms(cfg).is_some_and(|revoked_ms| unix_ms <= revoked_ms)
}

/// Atomically persist a compact (~160B) verified exit lease after a live multi-channel probe passes.
pub fn record_verified_exit_lease(cfg: &ShieldConfig, loc: Option<&str>, colo: Option<&str>) {
    record_verified_exit_lease_checked(cfg, loc, colo, now_unix_ms(), None);
}

pub fn record_verified_exit_lease_checked(
    cfg: &ShieldConfig,
    loc: Option<&str>,
    colo: Option<&str>,
    observed_at_unix_ms: u64,
    expected_epoch: Option<u64>,
) {
    let _ = persist_verified_exit_lease(cfg, loc, colo, observed_at_unix_ms, expected_epoch);
}

/// Return the timestamp actually persisted. A coalesced write keeps the earlier expiry.
pub(crate) fn persist_verified_exit_lease(
    cfg: &ShieldConfig,
    loc: Option<&str>,
    colo: Option<&str>,
    observed_at_unix_ms: u64,
    expected_epoch: Option<u64>,
) -> Option<u64> {
    if !cfg.is_ip_configured() {
        return None;
    }
    let lease = VerifiedExitLease {
        service_routes_verified: true,
        verified_at_unix_ms: observed_at_unix_ms,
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
    let mut states = LEASE_STATES.lock().unwrap_or_else(|p| p.into_inner());
    let state = states.entry(cfg.config_dir.clone()).or_default();
    if expected_epoch.is_some_and(|ep| ep < state.revoked_epoch)
        || is_timestamp_revoked(cfg, observed_at_unix_ms)
    {
        return None;
    }
    if let Some((ref k, at)) = state.last_write {
        if lease.verified_at_unix_ms < at && at <= now_unix_ms() { return None; }
        let fresh = lease.verified_at_unix_ms.checked_sub(at).is_some_and(|age| age < LEASE_REWRITE_MIN_INTERVAL_MS);
        if *k == key && fresh && dest.exists() {
            return Some(at);
        }
    }
    let bytes = serde_json::to_vec(&lease).ok()?;
    let _ = ensure_dir_private(&cfg.config_dir);
    write_atomic(&dest, &bytes, 0o600).ok()?;
    state.last_write = Some((key, lease.verified_at_unix_ms));
    Some(lease.verified_at_unix_ms)
}

/// Immediately invalidate any cached verified exit lease in `config_dir` (drift, sleep, trip, or switch).
pub fn invalidate_verified_exit_lease_in_dir(config_dir: &Path) -> std::io::Result<()> {
    let mut states = LEASE_STATES.lock().unwrap_or_else(|p| p.into_inner());
    let state = states.entry(config_dir.to_owned()).or_default();
    state.revoked_epoch = LEASE_EPOCH.fetch_add(1, Ordering::AcqRel) + 1;
    state.last_write = None;
    let remove_res = match fs::remove_file(config_dir.join(VERIFIED_LEASE_FILE)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        res => res,
    };
    let _ = fs::remove_file(config_dir.join("last_telemetry.json"));
    if config_dir.is_dir() {
        let _ = write_atomic(
            &config_dir.join(LEASE_REVOKED_FILE),
            format!("{}\n", now_unix_ms()).as_bytes(),
            0o600,
        );
    }
    remove_res
}

/// Immediately invalidate any cached verified exit lease (drift, sleep, trip, or profile switch).
pub fn invalidate_verified_exit_lease(cfg: &ShieldConfig) {
    let _ = invalidate_verified_exit_lease_in_dir(&cfg.config_dir);
}

pub fn sync_verified_exit_lease_from_telemetry(cfg: &ShieldConfig, t: &crate::TelemetryJson) {
    sync_verified_exit_lease_from_telemetry_at(cfg, t, now_unix_ms(), None);
}

pub fn sync_verified_exit_lease_from_telemetry_at(
    cfg: &ShieldConfig,
    t: &crate::TelemetryJson,
    observed_at_unix_ms: u64,
    expected_epoch: Option<u64>,
) {
    let all_match = cfg.is_ip_configured()
        && t.expected_ip == cfg.expected_ip && t.proxy_port == cfg.proxy_port
        && t.proxy.verified_for(&cfg.expected_ip)
        && t.tun.verified_for(&cfg.expected_ip)
        && t.claude_edge.verified_for(&cfg.expected_ip)
        && t.api_edge.as_ref().is_some_and(|api| api.verified_for(&cfg.expected_ip));
    let gate_ok = !cfg.gate_enabled || (t.defenses.gate_running && t.defenses.gate_mode == "open");
    if all_match && gate_ok {
        record_verified_exit_lease_checked(
            cfg,
            t.claude_edge.loc.as_deref().or(t.tun.loc.as_deref()),
            t.claude_edge.colo.as_deref(),
            observed_at_unix_ms,
            expected_epoch,
        );
    } else {
        invalidate_verified_exit_lease(cfg);
    }
}

pub fn sync_verified_exit_lease_from_gate(cfg: &ShieldConfig, g: &crate::GateJson) {
    sync_verified_exit_lease_from_gate_at(cfg, g, now_unix_ms(), None);
}

pub fn sync_verified_exit_lease_from_gate_at(
    cfg: &ShieldConfig,
    g: &crate::GateJson,
    observed_at_unix_ms: u64,
    expected_epoch: Option<u64>,
) {
    let region_ok = g
        .claude_loc
        .as_deref()
        .map(is_region_supported)
        .unwrap_or(false);
    if g.ok && cfg.is_ip_configured() && g.expected_ip == cfg.expected_ip && region_ok
        && g.api_edge.as_ref().is_some_and(|api| api.verified_for(&cfg.expected_ip))
    {
        record_verified_exit_lease_checked(
            cfg,
            g.claude_loc.as_deref(),
            g.claude_colo.as_deref(),
            observed_at_unix_ms,
            expected_epoch,
        );
    } else {
        invalidate_verified_exit_lease(cfg);
    }
}

pub fn check_verified_exit_lease(cfg: &ShieldConfig) -> Option<(Option<String>, Option<String>)> {
    let raw = crate::fs_atomic::read_bounded_regular_file(&verified_lease_path(cfg), 4096)?;
    let lease: VerifiedExitLease = serde_json::from_slice(&raw).ok()?;
    if !lease.service_routes_verified || lease.expected_ip != cfg.expected_ip || lease.proxy_port != cfg.proxy_port {
        return None;
    }
    let boot = crate::pf_guard::current_boot_session_uuid();
    if boot.is_empty() || lease.boot_session_uuid != boot {
        return None;
    }
    let loc = lease.loc.as_deref()?;
    if !is_region_supported(loc) {
        return None;
    }
    if is_timestamp_revoked(cfg, lease.verified_at_unix_ms) {
        return None;
    }
    let now = now_unix_ms();
    let age_ms = now.checked_sub(lease.verified_at_unix_ms)?;
    if age_ms > FAST_VERIFY_LEASE_TTL.as_millis() as u64 {
        return None;
    }
    Some((lease.loc, lease.colo))
}

/// A verified route for optional third-party requests through the local gate.
/// A new daemon or a cut followed by a reopen is a different route.
#[derive(PartialEq, Eq)]
pub(crate) struct VerifiedGateRoute {
    pub profile: crate::profiles::IdentityProfile,
    pub country: Option<String>,
    pub port: u16,
    daemon_pid: u32,
    cut_revision: u64,
}

impl VerifiedGateRoute {
    pub(crate) fn is_current(&self, cfg: &ShieldConfig) -> bool {
        verified_gate_route(cfg).as_ref() == Some(self)
    }
}

pub(crate) fn verified_gate_route(cfg: &ShieldConfig) -> Option<VerifiedGateRoute> {
    let current = ShieldConfig::from_home(cfg.home_dir.clone());
    if !current.gate_enabled || !cfg.gate_enabled || current.expected_ip != cfg.expected_ip
        || current.proxy_port != cfg.proxy_port || current.gate_port != cfg.gate_port
        || !current.expected_ip.parse().is_ok_and(crate::fs_atomic::is_public_global_ip) { return None; }
    let profile = crate::profiles::strict_active_profile(&current).ok()?;
    let gate = crate::gate_ipc::query_gate_status_brief(&current);
    let port = gate.desktop_launch_port(&current).ok()?;
    if gate.upstream_failing || current.gate_port != port { return None; }
    let (country, _) = check_verified_exit_lease(&current)?;
    Some(VerifiedGateRoute {
        profile, country, port,
        daemon_pid: gate.daemon_pid.filter(|p| *p > 0)?,
        cut_revision: gate.cut_revision?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_home(tag: &str) -> crate::TestTempPath {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "claude-shield-lease-{}-{}-{}",
            tag,
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        crate::TestTempPath(dir)
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn optional_queries_reject_a_reopened_or_restarted_gate_even_on_the_same_ip() {
        use crate::gate_ipc::{GateControlResponse, ProxyGateStatus};
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixListener;
        use std::time::{Duration, Instant};

        let home = crate::TestTempPath(std::env::temp_dir().join(format!("cs-g{}", std::process::id())));
        let dir = home.join(".config/claude-guard");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("expected_ip"), "1.1.1.1").unwrap();
        let cfg = ShieldConfig::from_home(home.to_path_buf());
        record_verified_exit_lease(&cfg, Some("US"), None);
        let mut status = ProxyGateStatus::stopped(&cfg);
        status.running = true;
        status.mode = "open".into();
        status.core_version = Some(env!("CARGO_PKG_VERSION").into());
        let socket = UnixListener::bind(cfg.gate_socket_path()).unwrap();
        socket.set_nonblocking(true).unwrap();
        let server = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            for (pid, cut) in [(42, 1), (42, 1), (42, 2), (43, 1)] {
                let (mut stream, _) = loop {
                    if let Ok(pair) = socket.accept() { break pair; }
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(2));
                };
                stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                assert!(line.contains("status_brief"));
                status.daemon_pid = Some(pid);
                status.cut_revision = Some(cut);
                let reply = GateControlResponse { ok: true, error: None, status: status.clone() };
                writeln!(stream, "{}", serde_json::to_string(&reply).unwrap()).unwrap();
            }
        });
        let route = verified_gate_route(&cfg).unwrap();
        assert!(route.is_current(&cfg));
        assert!(!route.is_current(&cfg));
        assert!(!route.is_current(&cfg));
        server.join().unwrap();
    }

    #[test]
    fn old_web_only_leases_and_preliminary_gate_checks_cannot_authorize_launch() {
        let home = temp_home("web-only");
        let mut cfg = ShieldConfig::from_home(home.to_path_buf());
        cfg.expected_ip = "192.0.2.61".into();
        record_verified_exit_lease(&cfg, Some("US"), None);
        let path = verified_lease_path(&cfg);
        let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        old.as_object_mut().unwrap().remove("service_routes_verified");
        fs::write(&path, old.to_string()).unwrap();
        assert!(check_verified_exit_lease(&cfg).is_none());
        let web = crate::probe::ChannelProbe { ip: cfg.expected_ip.clone(), reachable: true, loc: Some("US".into()), ..crate::probe::ChannelProbe::unreachable() };
        let mut gate = crate::evaluate_gate_with_probes(&cfg, web.clone(), web.clone(), web.clone(), 1);
        assert!(gate.ok && gate.api_edge.is_none());
        sync_verified_exit_lease_from_gate(&cfg, &gate);
        assert!(!path.exists());
        gate.api_edge = Some(crate::probe::ChannelProbe { ip: "192.0.2.62".into(), ..web });
        sync_verified_exit_lease_from_gate(&cfg, &gate);
        assert!(!path.exists());
    }

    #[test]
    fn coalesced_lease_does_not_move_the_next_heartbeat_past_expiry() {
        let home = temp_home("coalesced");
        let mut cfg = ShieldConfig::from_home(home.to_path_buf());
        cfg.expected_ip = "192.0.2.12".into();
        let first = now_unix_ms() - 4000;
        let write = |at| persist_verified_exit_lease(&cfg, Some("US"), None, at, None);
        assert_eq!(write(first), Some(first));
        assert_eq!(write(first + 2900), Some(first));
        assert_eq!(write(first + 3000), Some(first + 3000));
        invalidate_verified_exit_lease(&cfg);
        assert_eq!(write(first + 3000), None, "revoked samples cannot refresh the schedule");
    }

    #[test]
    fn independent_config_cut_does_not_discard_a_valid_probe() {
        let home = temp_home("isolated");
        let mut cfg = ShieldConfig::from_home(home.to_path_buf());
        cfg.expected_ip = "192.0.2.10".into();
        let other_home = temp_home("other");
        let other = ShieldConfig::from_home(other_home.to_path_buf());
        let epoch = current_lease_epoch();
        let start = now_unix_ms();
        invalidate_verified_exit_lease(&other);
        record_verified_exit_lease_checked(&cfg, Some("US"), None, start, Some(epoch));
        assert!(check_verified_exit_lease(&cfg).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn malformed_revocation_or_non_regular_lease_cannot_authorize_fast_path() {
        let home = temp_home("bad-lease");
        let mut cfg = ShieldConfig::from_home(home.to_path_buf());
        cfg.expected_ip = "192.0.2.10".into();
        record_verified_exit_lease(&cfg, Some("US"), None);
        assert!(check_verified_exit_lease(&cfg).is_some());
        fs::write(revoked_path(&cfg), "corrupt").unwrap();
        assert!(check_verified_exit_lease(&cfg).is_none());
        fs::remove_file(revoked_path(&cfg)).unwrap();
        let saved = home.join("prior-lease");
        fs::rename(verified_lease_path(&cfg), &saved).unwrap();
        std::os::unix::fs::symlink(saved, verified_lease_path(&cfg)).unwrap();
        assert!(check_verified_exit_lease(&cfg).is_none());
    }

    #[test]
    fn verified_exit_lease_roundtrip_and_fail_closed_invalidation() {
        let home = temp_home("roundtrip");
        let mut cfg = ShieldConfig::from_home(home.to_path_buf());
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

        // Stale epoch/timestamp after invalidation must never resurrect a revoked lease.
        let stale_epoch = current_lease_epoch();
        let stale_ts = now_unix_ms().saturating_sub(500);
        invalidate_verified_exit_lease(&cfg);
        record_verified_exit_lease_checked(&cfg, Some("US"), Some("LAX"), now_unix_ms(), Some(stale_epoch));
        assert!(check_verified_exit_lease(&cfg).is_none());
        record_verified_exit_lease_checked(&cfg, Some("US"), Some("LAX"), stale_ts, None);
        assert!(check_verified_exit_lease(&cfg).is_none());

        // Tightened 12s TTL must reject leases older than FAST_VERIFY_LEASE_TTL.
        let expired_ts = now_unix_ms().saturating_sub(FAST_VERIFY_LEASE_TTL.as_millis() as u64 + 1_000);
        let expired_home = temp_home("expired");
        let mut expired_cfg = ShieldConfig::from_home(expired_home.to_path_buf());
        expired_cfg.expected_ip = "192.220.27.106".to_string();
        expired_cfg.proxy_port = 7897;
        record_verified_exit_lease_checked(&expired_cfg, Some("US"), Some("LAX"), expired_ts, None);
        assert!(check_verified_exit_lease(&expired_cfg).is_none());
    }
}
