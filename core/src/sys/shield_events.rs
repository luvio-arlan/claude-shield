//! Protection timeline ("防护记录"): a local-only, privacy-preserving log of what Claude Shield did.
//!
//! - Hot path stays hot: `record()` only pushes into an in-process ring buffer; disk writes happen in
//!   batches (`flush`) from the gate daemon's 5s worker or right after slow, user-driven actions.
//! - Leak / telemetry blocks are never logged per request: the worker samples the gate's cumulative
//!   `AtomicU64` counters once a minute and writes a single aggregated event with the delta.
//! - PRIVACY: events carry only a category, a coarse detail token and a count. They never contain the
//!   domains, addresses or request contents the user accessed, and never leave this Mac.
//! - Multi-process safe: the daemon, the app (FFI) and the CLI serialise writes with an exclusive
//!   file lock, and rotation keeps the newest `MAX_EVENTS` lines (tmp + rename).

use crate::config::ShieldConfig;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const EVENTS_FILE: &str = "shield-events.jsonl";
/// 用法守则 noticed a risky usage pattern (`detail` = `orchestrated` | `burst`).
pub const KIND_USAGE_ALERT: &str = "usage_alert";
/// 用法守则 strict mode ended AI-driven headless processes (`count` = processes).
pub const KIND_USAGE_BLOCKED: &str = "usage_blocked";
const GUARD_SINCE_FILE: &str = "guard_since";
const LOCK_FILE: &str = "shield-events.lock";
const MIN_VALID_GUARD_TS: i64 = 1_577_836_800; // 2020-01-01T00:00:00Z
pub const MAX_EVENTS: usize = 2000;
const RING_CAPACITY: usize = 512;
const FLUSH_INTERVAL: Duration = Duration::from_secs(5);
const COUNTER_SAMPLE_EVERY_TICKS: u32 = 12; // 12 × 5s = 1 minute aggregation window
const PURITY_CHANGE_MIN_DELTA: i32 = 10;

pub mod kind {
    pub const GATE_TRIP: &str = "gate_trip";
    pub const GATE_RESTORE: &str = "gate_restore";
    pub const LEAK_BLOCKED: &str = "leak_blocked";
    pub const TELEMETRY_BLOCKED: &str = "telemetry_blocked";
    pub const PURITY_CHANGE: &str = "purity_change";
    pub const NODE_SWITCH: &str = "node_switch";
    pub const PROFILE_SWITCH: &str = "profile_switch";
    pub const SPACE_PURIFY: &str = "space_purify";
    pub const PATROL_RESULT: &str = "patrol_result";
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShieldEvent {
    pub ts: i64,
    pub kind: String,
    #[serde(default)]
    pub profile_id: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default = "one")]
    pub count: u64,
}

fn one() -> u64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ShieldEventsWeeklySummary {
    pub week_start_ts: i64,
    pub gate_trips: u64,
    pub leaks_blocked: u64,
    pub telemetry_blocked: u64,
    pub purity_changes: u64,
    /// Risk events Shield acted on this week (gate trips + blocked leak attempts).
    pub protections: u64,
    pub last_week_protections: u64,
    /// Most recent same-region node switch in the last two weeks (radar line).
    #[serde(default)]
    pub last_node_switch_ts: Option<i64>,
    #[serde(default)]
    pub last_node_switch_to: Option<String>,
    /// Persistent Unix timestamp when Claude Shield first began guarding this machine.
    #[serde(default)]
    pub guard_since_ts: Option<i64>,
    /// Inclusive local calendar days guarded since `guard_since_ts` (0 when not yet deployed).
    #[serde(default)]
    pub guarded_days: u64,
}

pub fn now_ts() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn ring() -> &'static Mutex<VecDeque<ShieldEvent>> {
    static RING: OnceLock<Mutex<VecDeque<ShieldEvent>>> = OnceLock::new();
    RING.get_or_init(|| Mutex::new(VecDeque::with_capacity(RING_CAPACITY)))
}

/// Cheap, I/O-free enqueue (safe to call right after the gate's CAS switch).
/// An empty `profile_id` is filled with the active identity at flush time.
pub fn record(kind: &str, detail: &str, count: u64) {
    push_event(ShieldEvent { ts: now_ts(), kind: kind.to_string(), profile_id: String::new(), detail: detail.to_string(), count });
}

fn push_event(ev: ShieldEvent) {
    if let Ok(mut q) = ring().lock() {
        push_bounded(&mut q, ev, RING_CAPACITY);
    }
}

fn push_bounded(q: &mut VecDeque<ShieldEvent>, ev: ShieldEvent, cap: usize) {
    if q.len() >= cap {
        q.pop_front();
    }
    q.push_back(ev);
}

/// Map a gate trip reason onto the coarse public detail token. `None` = not a protective trip
/// (manual pause, shutdown, uninstall, identity switch — the last one is logged as `profile_switch`).
pub fn trip_detail(reason: Option<&str>) -> Option<&'static str> {
    match reason.unwrap_or("") {
        "wake" | "system_sleep" => Some("wake"),
        "drift" | "ip_drift" | "api_drift" | "region_banned" | "transit_hop"
        | "tun_region_leak" | "aegis_exit_check" => Some("drift"),
        "direct_mode" => Some("direct_mode"),
        "upstream_wave_drop" => Some("upstream_wave_drop"),
        "route_changed" => Some("route_changed"),
        "backend_restart" => Some("backend_restart"),
        "utun_changed" | "network_changed" => Some("utun_changed"),
        "offline" | "upstream_down" | "tun_lost" => Some("offline"),
        // `exit_verifying`: trip-first hold while a just-changed route is re-verified (~1 RTT). Not an
        // incident by itself; if the probe confirms drift, the escalation below logs the real trip.
        "paused" | "profile_switch" | "node_switch" | "space_switch" | "space_probe" | "space_purify" | "shutdown" | "uninstall" | "manual_pause"
        | "exit_verifying" => None,
        _ => Some("unknown_exit"),
    }
}

fn transition_state() -> &'static Mutex<(bool, u8)> {
    static STATE: OnceLock<Mutex<(bool, u8)>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new((false, 0)))
}

fn encode_cause(c: &str) -> u8 {
    match c {
        "wake" => 1,
        "drift" => 2,
        "offline" => 3,
        "unknown_exit" => 4,
        "paused" => 5,
        "direct_mode" => 6,
        "backend_restart" => 7,
        "utun_changed" => 8,
        "upstream_wave_drop" => 9,
        "route_changed" => 10,
        _ => 0,
    }
}

fn decode_cause(v: u8) -> &'static str {
    match v {
        1 => "wake",
        2 => "drift",
        3 => "offline",
        4 => "unknown_exit",
        5 => "paused",
        6 => "direct_mode",
        7 => "backend_restart",
        8 => "utun_changed",
        9 => "upstream_wave_drop",
        10 => "route_changed",
        _ => "",
    }
}

pub fn record_gate_transition(was_open: bool, now_open: bool, reason: Option<&str>) {
    let event = {
        let mut guard = transition_state().lock().unwrap_or_else(|e| e.into_inner());
        if !now_open {
            guard.1 = encode_cause(leak_cause(reason));
        }
        let (event, next_pending) = gate_transition_event(was_open, now_open, guard.0, reason);
        guard.0 = next_pending;
        event
    };
    match event {
        Some(GateTransitionEvent::Trip(detail)) => record(kind::GATE_TRIP, detail, 1),
        Some(GateTransitionEvent::Restore) => record(kind::GATE_RESTORE, "", 1),
        None => {}
    }
}

#[derive(Debug, PartialEq, Eq)]
enum GateTransitionEvent {
    Trip(&'static str),
    Restore,
}

/// Pure timeline decision: `(event to log, trip-pending afterwards)`.
fn gate_transition_event(
    was_open: bool,
    now_open: bool,
    pending: bool,
    reason: Option<&str>,
) -> (Option<GateTransitionEvent>, bool) {
    match (was_open, now_open) {
        (true, false) => match trip_detail(reason) {
            Some(detail) => (Some(GateTransitionEvent::Trip(detail)), true),
            None => (None, false),
        },
        (false, true) => (pending.then_some(GateTransitionEvent::Restore), false),
        // Already closed without a logged incident (verifying hold, manual pause) and now a protective
        // trip lands on top: that is the incident, so the timeline must still show it.
        (false, false) if !pending => match trip_detail(reason) {
            Some(detail) => (Some(GateTransitionEvent::Trip(detail)), true),
            None => (None, false),
        },
        _ => (None, pending),
    }
}

/// Coarse cause token for blocked connections: the trip token, `paused` for manual / space pauses.
pub fn leak_cause(reason: Option<&str>) -> &'static str {
    trip_detail(reason).unwrap_or("paused")
}

/// Sampling grace: the last once-a-minute counter sample of a pause lands up to ~65s after restore.
const PAUSE_SAMPLE_GRACE_SECS: i64 = 65;

/// Classify sleep for history written before samples were tagged: an untagged `leak_blocked` inside
/// a sleep pause (or within the sampling grace after its restore) is a sleep-time reconnect.
/// Mirrored by `ShieldEventModel.tagSleepEpisodes` in the app.
pub fn tag_sleep_episodes(events: &mut [ShieldEvent]) {
    let mut sleep_until: Option<i64> = None;
    for e in events.iter_mut() {
        match e.kind.as_str() {
            kind::GATE_TRIP => sleep_until = (e.detail == "wake").then_some(i64::MAX),
            kind::GATE_RESTORE if sleep_until == Some(i64::MAX) => sleep_until = Some(e.ts.saturating_add(PAUSE_SAMPLE_GRACE_SECS)),
            kind::LEAK_BLOCKED if e.detail.is_empty() && sleep_until.is_some_and(|t| e.ts <= t) => e.detail = "wake".into(),
            _ => {}
        }
    }
}

/// The Mac went to sleep (or a reconnect was refused while it slept): shown, never counted as an
/// incident or a protection.
pub fn is_sleep_related(e: &ShieldEvent) -> bool {
    e.detail == "wake" && (e.kind == kind::GATE_TRIP || e.kind == kind::LEAK_BLOCKED)
}

fn has_pending_events() -> bool {
    ring().lock().map(|q| !q.is_empty()).unwrap_or(false)
}

/// Drain the ring buffer to disk (one locked batch write). Returns true if persisted cleanly
/// (or nothing was pending); on transient lock/write failure, requeues events within `RING_CAPACITY`.
pub fn flush(cfg: &ShieldConfig) -> bool {
    let mut batch: Vec<ShieldEvent> = match ring().lock() {
        Ok(mut q) => q.drain(..).collect(),
        Err(_) => return false,
    };
    if batch.is_empty() {
        return true;
    }
    if batch.iter().any(|e| e.profile_id.is_empty()) {
        let active = crate::profiles::active_profile(cfg).id;
        for ev in batch.iter_mut().filter(|e| e.profile_id.is_empty()) {
            ev.profile_id.clone_from(&active);
        }
    }
    if append_batch(cfg, &batch, MAX_EVENTS) {
        true
    } else {
        if let Ok(mut q) = ring().lock() {
            for ev in batch.into_iter().rev() {
                if q.len() >= RING_CAPACITY {
                    break;
                }
                q.push_front(ev);
            }
        }
        false
    }
}

/// Enqueue + flush immediately (for slow, user-driven paths: purity, patrol, profile switch).
pub fn record_now(cfg: &ShieldConfig, kind: &str, detail: &str) -> bool {
    record(kind, detail, 1);
    flush(cfg)
}

fn append_batch(cfg: &ShieldConfig, batch: &[ShieldEvent], max_lines: usize) -> bool {
    crate::jsonl::append(&cfg.config_dir, LOCK_FILE, EVENTS_FILE, batch, max_lines).is_ok()
}

pub fn load_events(cfg: &ShieldConfig, since_ts: i64) -> Vec<ShieldEvent> {
    let bytes = crate::fs_atomic::read_bounded_regular_file(&cfg.config_dir.join(EVENTS_FILE), crate::jsonl::MAX_JSONL_BYTES)
        .unwrap_or_default();
    crate::jsonl::rows::<ShieldEvent>(&bytes)
        .filter(|e| e.ts >= since_ts)
        .collect()
}

/// Local Monday 00:00 of the week containing `ts`.
pub fn week_start(ts: i64) -> i64 {
    crate::local_time::monday_start(&TimeZone::system(), ts).unwrap_or(ts)
}

pub fn summarize(events: &[ShieldEvent], now: i64) -> ShieldEventsWeeklySummary {
    summarize_in_place(&mut events.to_vec(), now)
}

fn summarize_in_place(events: &mut Vec<ShieldEvent>, now: i64) -> ShieldEventsWeeklySummary {
    events.retain(|e| e.ts <= now);
    let start = week_start(now);
    let prev_start = week_start(start.saturating_sub(1));
    let mut s = ShieldEventsWeeklySummary { week_start_ts: start, ..Default::default() };
    if let Some(last) = events.iter().filter(|e| e.kind == kind::NODE_SWITCH).max_by_key(|e| e.ts) {
        s.last_node_switch_ts = Some(last.ts);
        s.last_node_switch_to = Some(last.detail.clone());
    }
    events.sort_by_key(|e| e.ts);
    tag_sleep_episodes(events);
    for e in events.iter() {
        if is_sleep_related(e) {
            continue;
        }
        let risky = matches!(e.kind.as_str(), kind::GATE_TRIP | kind::LEAK_BLOCKED);
        if e.ts >= prev_start && e.ts < start && risky {
            s.last_week_protections = s.last_week_protections.saturating_add(e.count);
        }
        if e.ts < start {
            continue;
        }
        match e.kind.as_str() {
            kind::GATE_TRIP => s.gate_trips = s.gate_trips.saturating_add(e.count),
            kind::LEAK_BLOCKED => s.leaks_blocked = s.leaks_blocked.saturating_add(e.count),
            kind::TELEMETRY_BLOCKED => s.telemetry_blocked = s.telemetry_blocked.saturating_add(e.count),
            kind::PURITY_CHANGE => s.purity_changes = s.purity_changes.saturating_add(e.count),
            _ => {}
        }
    }
    s.protections = s.gate_trips.saturating_add(s.leaks_blocked);
    s.guard_since_ts = events.iter().filter(|e| e.ts >= MIN_VALID_GUARD_TS).map(|e| e.ts).min();
    s.guarded_days = s.guard_since_ts.map(|ts| guarded_days_since(ts, now)).unwrap_or(0);
    s
}

/// Inclusive local calendar days between `since_ts` and `now_ts` (day 1 on the start date; 0 if invalid).
pub fn guarded_days_since(since_ts: i64, now_ts: i64) -> u64 {
    if since_ts < MIN_VALID_GUARD_TS {
        return 0;
    }
    crate::local_time::inclusive_days(&TimeZone::system(), since_ts, now_ts)
        .unwrap_or_else(|| now_ts.saturating_sub(since_ts).max(0) as u64 / 86_400 + 1)
}

fn valid_guard_ts(ts: i64, now: i64) -> Option<i64> {
    (ts >= MIN_VALID_GUARD_TS && ts <= now.saturating_add(60)).then_some(ts)
}

fn file_earliest_ts(path: &std::path::Path, now: i64) -> Option<i64> {
    let meta = fs::metadata(path).ok()?;
    let to_ts = |st: SystemTime| st.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs() as i64);
    let created = meta.created().ok().and_then(to_ts).and_then(|t| valid_guard_ts(t, now));
    let modified = meta.modified().ok().and_then(to_ts).and_then(|t| valid_guard_ts(t, now));
    match (created, modified) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

fn earliest_event_line_ts(path: &std::path::Path, now: i64) -> Option<i64> {
    let bytes = crate::fs_atomic::read_bounded_regular_file(path, crate::jsonl::MAX_JSONL_BYTES)?;
    crate::jsonl::rows::<ShieldEvent>(&bytes)
        .filter_map(|e| valid_guard_ts(e.ts, now))
        .min()
}

fn earliest_patrol_line_ts(path: &std::path::Path, now: i64) -> Option<i64> {
    let text = crate::fs_atomic::read_bounded_string(path, 4 * 1024 * 1024)?;
    let first = text.lines().find(|l| !l.trim().is_empty())?;
    let v: serde_json::Value = serde_json::from_str(first).ok()?;
    if let Some(ts) = v.get("unix_ts").and_then(|n| n.as_i64()).and_then(|t| valid_guard_ts(t, now)) {
        return Some(ts);
    }
    let wall = v.get("timestamp").and_then(|s| s.as_str())?;
    let ts = crate::local_time::parse_legacy_timestamp(&TimeZone::system(), wall)?;
    valid_guard_ts(ts, now)
}

/// Read the persisted monotonic `guard_since` anchor, or backfill it once from existing local
/// protection artifacts (`setup_complete`, `expected_ip`, `backup`, `patrol-history.jsonl`,
/// `shield-events.jsonl`). Returns `None` and writes nothing when Shield has not been deployed.
pub fn resolve_guard_since(cfg: &ShieldConfig, now: i64) -> Option<i64> {
    let anchor = cfg.config_dir.join(GUARD_SINCE_FILE);
    if let Ok(raw) = fs::read_to_string(&anchor) {
        if let Some(ts) = raw.trim().parse::<i64>().ok().and_then(|t| valid_guard_ts(t, now)) {
            return Some(ts);
        }
    }
    let dir = &cfg.config_dir;
    let candidates = [
        file_earliest_ts(&dir.join("setup_complete"), now),
        file_earliest_ts(&dir.join("expected_ip"), now),
        file_earliest_ts(&dir.join("backup").join("meta.json"), now),
        file_earliest_ts(&dir.join("backup"), now),
        file_earliest_ts(&dir.join("patrol-history.jsonl"), now),
        earliest_patrol_line_ts(&dir.join("patrol-history.jsonl"), now),
        file_earliest_ts(&dir.join(EVENTS_FILE), now),
        earliest_event_line_ts(&dir.join(EVENTS_FILE), now),
    ];
    let earliest = candidates.into_iter().flatten().min()?;
    let _ = crate::fs_atomic::ensure_dir_private(dir);
    let _ = crate::fs_atomic::write_atomic(&anchor, format!("{}\n", earliest).as_bytes(), 0o600);
    Some(earliest)
}

/// Anchor `guard_since` on setup without ever moving an existing earlier deploy date forward.
pub fn ensure_guard_since(cfg: &ShieldConfig) -> i64 {
    let now = now_ts();
    if let Some(existing) = resolve_guard_since(cfg, now) {
        return existing;
    }
    let _ = crate::fs_atomic::ensure_dir_private(&cfg.config_dir);
    let _ = crate::fs_atomic::write_atomic(
        &cfg.config_dir.join(GUARD_SINCE_FILE),
        format!("{}\n", now).as_bytes(),
        0o600,
    );
    now
}

pub fn weekly_summary(cfg: &ShieldConfig) -> ShieldEventsWeeklySummary {
    weekly_summary_at(cfg, now_ts())
}

fn weekly_summary_at(cfg: &ShieldConfig, now: i64) -> ShieldEventsWeeklySummary {
    let mut s = summarize_in_place(&mut load_events(cfg, week_start(week_start(now).saturating_sub(1))), now);
    if let Some(since) = resolve_guard_since(cfg, now) {
        s.guard_since_ts = Some(since);
        s.guarded_days = guarded_days_since(since, now);
    } else {
        s.guard_since_ts = None;
        s.guarded_days = 0;
    }
    s
}

/// Record a purity change only for COMPLETE reports (fraud engines answered) and only when the
/// score moved by >= 10 points or the grade changed on the SAME identity/exit — never from
/// fallback/offline reports or cross-space switches.
pub fn record_purity(cfg: &ShieldConfig, score: u8, grade: &str, engines_answered: bool) {
    if !engines_answered {
        return;
    }
    let active_id = crate::profiles::active_profile(cfg).id;
    let key = format!("{}|{}", active_id, cfg.expected_ip.trim());
    let state = cfg.config_dir.join("shield-events-purity.last");
    let prev = fs::read_to_string(&state).ok().and_then(|s| {
        let trimmed = s.trim();
        let score_part = if let Some((saved_key, rest)) = trimmed.rsplit_once('|') {
            if saved_key != key {
                return None;
            }
            rest
        } else {
            trimmed
        };
        let (sc, gr) = score_part.split_once(':')?;
        Some((sc.parse::<i32>().ok()?, gr.to_string()))
    });
    let payload = format!("{}|{}:{}\n", key, score, grade);
    let _ = crate::fs_atomic::write_atomic(&state, payload.as_bytes(), 0o600);
    if let Some(detail) = purity_change_detail(prev.as_ref().map(|(s, g)| (*s, g.as_str())), score, grade) {
        record_now(cfg, kind::PURITY_CHANGE, &detail);
    }
}

pub fn purity_change_detail(prev: Option<(i32, &str)>, score: u8, grade: &str) -> Option<String> {
    let (ps, pg) = prev?;
    ((score as i32 - ps).abs() >= PURITY_CHANGE_MIN_DELTA || pg != grade).then(|| format!("{}:{}", ps, score))
}

/// Gate-daemon worker: sleeps with 0 wakeups while idle; on events or counter increments, batches
/// disk flushes every 5s and aggregates leak/telemetry deltas every 60s (or on cause change).
pub fn spawn_gate_flusher(cfg: ShieldConfig, rt: Arc<crate::proxy_gate::GateRuntime>) -> tokio::task::JoinHandle<()> {
    let st = rt.status_brief();
    tokio::spawn(async move {
        let notify = rt.event_notify();
        let mut shutdown_rx = rt.subscribe_shutdown();
        if st.mode != crate::gate_policy::GateMode::Open.as_str() {
            let mut g = transition_state().lock().unwrap_or_else(|e| e.into_inner());
            g.0 = trip_detail(st.reason.as_deref()).is_some();
            g.1 = encode_cause(leak_cause(st.reason.as_deref()));
        }
        let (mut last_leak, mut last_tel) = (st.blocked_fail_closed, st.blocked_telemetry);
        let mut last_cause = decode_cause(transition_state().lock().unwrap_or_else(|e| e.into_inner()).1);
        let mut last_sample_at = std::time::Instant::now();
        let sample_window = FLUSH_INTERVAL * COUNTER_SAMPLE_EVERY_TICKS;
        loop {
            let st = rt.status_brief();
            let dirty_counters = st.blocked_fail_closed > last_leak || st.blocked_telemetry > last_tel;
            let audit_pending = rt.audit_ring().has_pending();
            let shutting_down = tokio::select! {
                biased;
                _ = shutdown_rx.wait_for(|stop| *stop) => true,
                _ = async {
                    if !dirty_counters && !has_pending_events() && !audit_pending {
                        notify.notified().await;
                        last_sample_at = std::time::Instant::now();
                    }
                    tokio::time::sleep(FLUSH_INTERVAL).await;
                } => false,
            };
            let st = rt.status_brief();
            let cur_cause = if st.mode != crate::gate_policy::GateMode::Open.as_str() {
                leak_cause(st.reason.as_deref())
            } else {
                decode_cause(transition_state().lock().unwrap_or_else(|e| e.into_inner()).1)
            };
            let cause_changed = !last_cause.is_empty() && !cur_cause.is_empty() && cur_cause != last_cause;
            let (leak, tel) = (st.blocked_fail_closed, st.blocked_telemetry);
            if shutting_down
                || cause_changed
                || last_sample_at.elapsed() >= sample_window
                || (st.mode == crate::gate_policy::GateMode::Open.as_str() && leak > last_leak)
            {
                if leak > last_leak {
                    let tag = if cause_changed { last_cause } else if !cur_cause.is_empty() { cur_cause } else { last_cause };
                    record(kind::LEAK_BLOCKED, tag, leak - last_leak);
                }
                if tel > last_tel {
                    record(kind::TELEMETRY_BLOCKED, "", tel - last_tel);
                }
                (last_leak, last_tel) = (leak, tel);
                last_sample_at = std::time::Instant::now();
                if st.mode == crate::gate_policy::GateMode::Open.as_str() {
                    transition_state().lock().unwrap_or_else(|e| e.into_inner()).1 = 0;
                    last_cause = "";
                } else {
                    last_cause = cur_cause;
                }
            } else if !cur_cause.is_empty() {
                last_cause = cur_cause;
            }
            if has_pending_events() || rt.audit_ring().has_pending() {
                flush_pending_events(&cfg, rt.audit_ring()).await;
            }
            if shutting_down {
                break;
            }
        }
    })
}

async fn flush_pending_events(cfg: &ShieldConfig, audit_ring: &Arc<crate::gate_audit::GateAuditRing>) {
    let c = cfg.clone();
    let ring = Arc::clone(audit_ring);
    let _ = tokio::task::spawn_blocking(move || {
        let _ = flush(&c);
        let _ = ring.flush(&c);
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_cfg(tag: &str) -> ShieldConfig {
        let home = std::env::temp_dir().join(format!("cs-events-{}-{}-{}", tag, std::process::id(), now_ts()));
        let _ = fs::remove_dir_all(&home);
        ShieldConfig::from_home(PathBuf::from(&home))
    }

    fn ev(ts: i64, k: &str, count: u64) -> ShieldEvent {
        ShieldEvent { ts, kind: k.to_string(), profile_id: "p".into(), detail: String::new(), count }
    }

    #[test]
    fn route_guard_preserves_cause_in_audit_timeline_and_block_counter() {
        for reason in ["upstream_wave_drop", "route_changed", "backend_restart", "direct_mode"] {
            assert_eq!(crate::gate_audit::normalize_trip_reason(Some(reason)), reason);
            assert_eq!(trip_detail(Some(reason)), Some(reason));
            assert_eq!(decode_cause(encode_cause(reason)), reason);
        }
        for raw in ["api_drift", "ip_drift", "drift"] {
            assert_eq!(crate::gate_audit::normalize_trip_reason(Some(raw)), "drift");
            assert_eq!(trip_detail(Some(raw)), Some("drift"));
            assert_eq!(leak_cause(Some(raw)), "drift");
        }
        assert_eq!(crate::gate_audit::normalize_trip_reason(Some("paused")), "paused");
        assert_eq!(trip_detail(Some("paused")), None);
    }

    #[test]
    fn ring_buffer_overflow_keeps_newest() {
        let mut q = VecDeque::new();
        for i in 0..(RING_CAPACITY + 10) {
            push_bounded(&mut q, ev(i as i64, kind::GATE_RESTORE, 1), RING_CAPACITY);
        }
        assert_eq!(q.len(), RING_CAPACITY);
        assert_eq!(q.front().map(|e| e.ts), Some(10));
    }

    #[test]
    fn real_gate_trip_and_restore_reach_disk_via_flush() {
        use crate::gate_policy::GateMode;
        let cfg = test_cfg("e2e");
        let rt = crate::proxy_gate::GateRuntime::new(cfg.gate_port, 7897, true);
        rt.set_mode(GateMode::FrozenSleep, Some("system_sleep".to_string()));
        rt.set_mode(GateMode::FrozenSleep, Some("system_sleep".to_string()));
        rt.set_mode(GateMode::Open, None);
        flush(&cfg);
        let all = load_events(&cfg, 0);
        assert!(all.iter().any(|e| e.kind == kind::GATE_TRIP && e.detail == "wake" && !e.profile_id.is_empty()));
        assert!(all.iter().any(|e| e.kind == kind::GATE_RESTORE));
        assert!(fs::read_to_string(cfg.config_dir.join(EVENTS_FILE)).map(|t| !t.contains("system_sleep")).unwrap_or(false));
        let _ = fs::remove_dir_all(&cfg.home_dir);
    }

    #[test]
    fn interrupted_tail_does_not_hide_adjacent_events() {
        let cfg = test_cfg("tail");
        let path = cfg.config_dir.join(EVENTS_FILE);
        let batch: Vec<_> = (0..4).map(|i| ev(MIN_VALID_GUARD_TS + i, kind::GATE_TRIP, 1)).collect();
        fs::create_dir_all(&cfg.config_dir).unwrap();
        fs::write(&path, serde_json::to_vec(&batch[0]).unwrap()).unwrap();
        assert!(append_batch(&cfg, &batch[1..2], MAX_EVENTS));
        assert_eq!(load_events(&cfg, 0), batch[..2]);
        let mut bytes = fs::read(&path).unwrap();
        bytes.extend_from_slice(b"{\"detail\":\"\xe4");
        fs::write(&path, bytes).unwrap();
        assert!(append_batch(&cfg, &batch[2..], MAX_EVENTS));
        assert_eq!(load_events(&cfg, 0), batch);
        assert_eq!(earliest_event_line_ts(&path, now_ts()), Some(MIN_VALID_GUARD_TS));
        let _ = fs::remove_dir_all(&cfg.home_dir);
    }

    #[test]
    fn weekly_counts_saturate_instead_of_wrapping() {
        let now = now_ts();
        let events = [ev(now, kind::GATE_TRIP, u64::MAX), ev(now, kind::GATE_TRIP, 1), ev(now, kind::LEAK_BLOCKED, 1)];
        let summary = summarize(&events, now);
        assert_eq!(summary.gate_trips, u64::MAX);
        assert_eq!(summary.protections, u64::MAX);
    }

    #[test]
    fn oversized_batch_replaces_existing_history_with_newest_rows() {
        let cfg = test_cfg("oversize");
        let batch: Vec<_> = (0..10).map(|i| ev(i, kind::GATE_TRIP, 1)).collect();
        assert!(append_batch(&cfg, &batch[..2], 3));
        assert!(append_batch(&cfg, &batch[2..], 3));
        assert_eq!(load_events(&cfg, 0), batch[7..]);
        let _ = fs::remove_dir_all(&cfg.home_dir);
    }

    #[test]
    fn capped_rotation_keeps_newest_lines() {
        let cfg = test_cfg("rotate");
        let batch: Vec<_> = (0..25).map(|i| ev(i, kind::GATE_TRIP, 1)).collect();
        append_batch(&cfg, &batch[..15], 20);
        append_batch(&cfg, &batch[15..], 20);
        let all = load_events(&cfg, 0);
        assert_eq!(all.len(), 20);
        assert_eq!(all.first().map(|e| e.ts), Some(5));
        assert_eq!(all.last().map(|e| e.ts), Some(24));
        let _ = fs::remove_dir_all(&cfg.home_dir);
    }

    #[test]
    fn weekly_summary_aggregates_counts_by_week() {
        let start = week_start(now_ts());
        let now = start + 100;
        let events = vec![
            ev(start + 10, kind::GATE_TRIP, 1),
            ev(start + 20, kind::LEAK_BLOCKED, 7),
            ev(start + 30, kind::TELEMETRY_BLOCKED, 40),
            ev(start + 40, kind::PURITY_CHANGE, 1),
            ev(start - 3600, kind::GATE_TRIP, 2),
            ev(start - 3600, kind::TELEMETRY_BLOCKED, 99),
            ev(now + 1, kind::GATE_TRIP, 99),
            ev(now + 1, kind::NODE_SWITCH, 1),
        ];
        let s = summarize(&events, now);
        assert_eq!((s.gate_trips, s.leaks_blocked, s.telemetry_blocked, s.purity_changes), (1, 7, 40, 1));
        assert_eq!(s.protections, 8);
        assert_eq!(s.last_week_protections, 2);
        assert!(s.last_node_switch_ts.is_none());
    }

    #[test]
    fn sleep_pauses_and_sleep_reconnects_are_not_counted_as_protections() {
        let start = week_start(now_ts());
        let tagged = |ts, k: &str, d: &str, count| ShieldEvent { ts, kind: k.into(), profile_id: "p".into(), detail: d.into(), count };
        let events = vec![
            tagged(start + 100, kind::GATE_TRIP, "wake", 1),
            ev(start + 160, kind::LEAK_BLOCKED, 30),
            tagged(start + 4000, kind::GATE_RESTORE, "", 1),
            ev(start + 4050, kind::LEAK_BLOCKED, 5),
            tagged(start + 5000, kind::GATE_TRIP, "drift", 1),
            ev(start + 5060, kind::LEAK_BLOCKED, 7),
            tagged(start + 5100, kind::GATE_RESTORE, "", 1),
            tagged(start + 9000, kind::LEAK_BLOCKED, "wake", 9),
        ];
        let s = summarize(&events, start + 10_000);
        assert_eq!((s.gate_trips, s.leaks_blocked, s.protections), (1, 7, 8));
        let mut v = events.clone();
        tag_sleep_episodes(&mut v);
        assert_eq!(v.iter().filter(|e| is_sleep_related(e)).count(), 4);
        assert_eq!(leak_cause(Some("system_sleep")), "wake");
        assert_eq!(leak_cause(Some("manual_pause")), "paused");
    }

    #[test]
    fn verifying_hold_is_silent_but_confirmed_drift_on_top_is_logged_once() {
        use GateTransitionEvent::*;
        // Trip-first hold, then the probe verifies: nothing on the timeline.
        assert_eq!(gate_transition_event(true, false, false, Some("exit_verifying")), (None, false));
        assert_eq!(gate_transition_event(false, true, false, None), (None, false));
        // Hold, then drift confirmed: one trip, then one restore.
        assert_eq!(gate_transition_event(false, false, false, Some("ip_drift")), (Some(Trip("drift")), true));
        assert_eq!(gate_transition_event(false, false, true, Some("upstream_down")), (None, true));
        assert_eq!(gate_transition_event(false, true, true, None), (Some(Restore), false));
        // Plain trip from open is unchanged.
        assert_eq!(gate_transition_event(true, false, false, Some("tun_lost")), (Some(Trip("offline")), true));
    }

    #[test]
    fn trip_mapping_and_purity_threshold() {
        assert_eq!(trip_detail(Some("system_sleep")), Some("wake"));
        assert_eq!(trip_detail(Some("region_banned")), Some("drift"));
        assert_eq!(trip_detail(Some("direct_mode")), Some("direct_mode"));
        assert_eq!(trip_detail(Some("backend_restart")), Some("backend_restart"));
        assert_eq!(trip_detail(Some("utun_changed")), Some("utun_changed"));
        assert_eq!(trip_detail(Some("tun_lost")), Some("offline"));
        assert_eq!(trip_detail(Some("profile_switch")), None);
        assert_eq!(trip_detail(Some("space_switch")), None);
        assert_eq!(trip_detail(Some("space_probe")), None);
        assert_eq!(trip_detail(Some("exit_verifying")), None);
        assert_eq!(trip_detail(Some("weird")), Some("unknown_exit"));
        assert_eq!(purity_change_detail(None, 80, "A"), None);
        assert_eq!(purity_change_detail(Some((85, "A")), 80, "A"), None);
        assert_eq!(purity_change_detail(Some((85, "A")), 70, "B"), Some("85:70".to_string()));
    }

    #[test]
    fn serialized_events_never_carry_host_or_url_fields() {
        let json = serde_json::to_string(&ev(1, kind::LEAK_BLOCKED, 3)).expect("serialize");
        for banned in ["host", "url", "path", "domain"] {
            assert!(!json.contains(banned), "event JSON leaked `{}`: {}", banned, json);
        }
    }

    #[test]
    fn guard_since_is_zero_fake_monotonic_and_counts_inclusive_days() {
        // Midday keeps the dates deterministic when the CI host changes DST.
        let now = crate::local_time::parse_legacy_timestamp(&TimeZone::system(), "2025-06-18 12:00:00").unwrap();
        assert_eq!(guarded_days_since(0, now), 0);
        assert_eq!(guarded_days_since(now, now), 1);
        assert_eq!(guarded_days_since(now + 3600, now), 1);
        assert_eq!(guarded_days_since(now - 6 * 86_400, now), 7);

        // Fresh unconfigured dir must stay zero-fake (0 days, no anchor file created).
        let empty_cfg = test_cfg("guard-empty");
        let empty_summary = weekly_summary(&empty_cfg);
        assert_eq!(empty_summary.guard_since_ts, None);
        assert_eq!(empty_summary.guarded_days, 0);
        assert!(!empty_cfg.config_dir.join(GUARD_SINCE_FILE).exists());
        let _ = fs::remove_dir_all(&empty_cfg.home_dir);

        // Existing protection history backfills once and never moves forward on re-setup.
        let cfg = test_cfg("guard-backfill");
        let ten_days_ago = now - 9 * 86_400;
        append_batch(&cfg, &[ev(ten_days_ago, kind::GATE_TRIP, 1)], MAX_EVENTS);
        let s = weekly_summary_at(&cfg, now);
        assert_eq!(s.guard_since_ts, Some(ten_days_ago));
        assert_eq!(s.guarded_days, 10);
        assert!(cfg.config_dir.join(GUARD_SINCE_FILE).exists());
        assert_eq!(ensure_guard_since(&cfg), ten_days_ago);
        let _ = fs::remove_dir_all(&cfg.home_dir);
    }
}
