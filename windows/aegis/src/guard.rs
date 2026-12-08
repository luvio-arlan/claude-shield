//! Fail-Closed Guard State Machine — 1:1 parity with macOS `browser/Sources/AegisGuard.swift`.
//!
//! State transitions:
//!   Preparing ──(runtime ok + fresh 45s exit lease)──▶ Ready (+ silent SWR verify)
//!       │     ──(runtime ok, cold/stale)─────────────▶ Verifying ──(exit ok + gate open)──▶ Ready
//!       ▼                                                 │  ▲                                 │
//!   NotConfigured                                      Paused ◀────────────────────────────────┘
//!                                                  (sleep / drift / gate trip / self-test fail)
//!
//! Terminal state:
//!   ProfileChanged — refuses to load new IP/profile under old cookies/WebView2 UserDataFolder.

use crate::core_client::{
    AegisExitCheckModel, AegisGateStateModel, AegisProfileStoreModel, AegisRuntimeModel,
};
use crate::self_test::{AegisIntegrity, SelfTestReport};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuardPhase {
    Preparing,
    Verifying,
    Ready,
    Reconnecting(String),
    Paused(String),
    ProfileChanged(String),
    NotConfigured(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardAction {
    None,
    NeedsExitVerify,
    FreezeActiveTabs(String),
    AllowNavigation,
    RequireRelaunch(String),
}

#[derive(Debug, Clone)]
pub struct AegisGuardState {
    pub phase: GuardPhase,
    pub runtime: Option<AegisRuntimeModel>,
    pub exit: Option<AegisExitCheckModel>,
    pub integrity: AegisIntegrity,
    pub known_gate_port: u16,
    pub engine_configured: bool,
    pub active_profile_id: Option<String>,
    pub active_timezone: Option<String>,
    pub active_proxy_port: u16,
    pub active_store_uuid: Option<String>,
    pub last_verified_at: Option<Instant>,
    pub phase_epoch: u64,
    pub recovery_ticks: u32,
}

impl Default for AegisGuardState {
    fn default() -> Self {
        Self::new()
    }
}

impl AegisGuardState {
    pub fn new() -> Self {
        Self {
            phase: GuardPhase::Preparing,
            runtime: None,
            exit: None,
            integrity: AegisIntegrity::new(),
            known_gate_port: 17897,
            engine_configured: false,
            active_profile_id: None,
            active_timezone: None,
            active_proxy_port: 0,
            active_store_uuid: None,
            last_verified_at: None,
            phase_epoch: 0,
            recovery_ticks: 0,
        }
    }

    pub fn is_ready(&self) -> bool {
        self.phase == GuardPhase::Ready
    }

    pub fn is_profile_changed(&self) -> bool {
        matches!(self.phase, GuardPhase::ProfileChanged(_))
    }

    /// Fail-closed check before allowing ANY remote navigation.
    pub fn can_load_remote(&self) -> bool {
        self.phase == GuardPhase::Ready
            && self.engine_configured
            && self.active_proxy_port > 0
            && self.integrity.proxy_pinned
            && self.integrity.timezone_pinned
            && self
                .runtime
                .as_ref()
                .map(|r| r.configured && !r.expected_ip.trim().is_empty())
                .unwrap_or(false)
    }

    pub fn status_title(&self) -> &'static str {
        match &self.phase {
            GuardPhase::Preparing => "正在建立安全通道",
            GuardPhase::Verifying => "正在检测出口",
            GuardPhase::Ready => "已受保护",
            GuardPhase::Reconnecting(_) => "网络切换中",
            GuardPhase::Paused(_) => "已暂停访问",
            GuardPhase::ProfileChanged(_) => "身份空间已切换",
            GuardPhase::NotConfigured(_) => "尚未配置",
        }
    }

    pub fn status_detail(&self) -> String {
        match &self.phase {
            GuardPhase::Preparing => "正在准备独立隔离环境与网络检测…".to_string(),
            GuardPhase::Verifying => "核对出口节点与时区，通过后自动打开页面".to_string(),
            GuardPhase::Ready => {
                if let Some(ref e) = self.exit {
                    let loc_parts: Vec<&str> = [
                        e.claude_loc.as_deref(),
                        e.claude_colo.as_deref(),
                    ]
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.is_empty())
                    .collect();
                    if loc_parts.is_empty() {
                        e.proxy_ip.clone()
                    } else {
                        format!("{} · {}", e.proxy_ip, loc_parts.join(" · "))
                    }
                } else {
                    "出口已确认".to_string()
                }
            }
            GuardPhase::Reconnecting(why)
            | GuardPhase::Paused(why)
            | GuardPhase::ProfileChanged(why)
            | GuardPhase::NotConfigured(why) => why.clone(),
        }
    }

    pub fn describe_cut(gate: &AegisGateStateModel) -> String {
        match gate.mode.as_str() {
            "frozen_sleep" => "系统休眠期间已自动断网".to_string(),
            "tripped_drift" | "TrippedDrift" => {
                "检测到出口 IP 或网络变化，已自动断网保护".to_string()
            }
            "locked" | "Locked" => "安全闸门已锁定，已阻止联网以防泄露".to_string(),
            "paused" => "断线保护已暂停联网".to_string(),
            _ => "保护通道暂不可用".to_string(),
        }
    }

    /// Apply a freshly fetched `AegisRuntimeModel` from `claude-shield-core.exe`.
    pub fn apply_runtime(
        &mut self,
        rt: Option<AegisRuntimeModel>,
        engine_timezone_pinned: bool,
        engine_proxy_pinned: bool,
        content_blocker_active: bool,
    ) -> GuardAction {
        if self.is_profile_changed() {
            return GuardAction::None;
        }
        let Some(rt) = rt else {
            return self.pause("无法连接 Claude Shield 安全内核");
        };

        // Refuse silent profile/store/timezone swap on an already-configured engine.
        if self.engine_configured {
            let pid_changed = self.active_profile_id.as_deref() != Some(rt.identity.profile_id.as_str());
            let tz_changed = self.active_timezone.as_deref() != Some(rt.identity.timezone.as_str());
            let uuid_changed = self.active_store_uuid.as_deref() != Some(rt.identity.store_uuid.as_str());
            if pid_changed || tz_changed || uuid_changed {
                return self.lock_profile_change("控制台已切换身份空间，请重启 Aegis 以进入独立环境");
            }
        }

        if !rt.configured || rt.expected_ip.trim().is_empty() {
            self.runtime = Some(rt.clone());
            self.phase_epoch = self.phase_epoch.wrapping_add(1);
            let msg = if rt.message.is_empty() {
                "尚未完成一键部署，请先在 Claude Shield 中完成设置".to_string()
            } else {
                rt.message
            };
            self.phase = GuardPhase::NotConfigured(msg.clone());
            return GuardAction::FreezeActiveTabs(msg);
        }

        if rt.proxy_port == 0 || !engine_proxy_pinned || !engine_timezone_pinned {
            self.runtime = Some(rt);
            self.engine_configured = false;
            self.integrity.proxy_pinned = false;
            self.integrity.timezone_pinned = engine_timezone_pinned;
            return self.pause("无法锁定隔离通道或时区环境，已阻止联网以防泄露");
        }

        if !content_blocker_active {
            self.runtime = Some(rt);
            self.integrity.local_port_scan_filter_active = false;
            self.integrity.tracker_blocker_active = false;
            return self.pause("本地防探测规则加载失败，已暂停联网");
        }

        self.engine_configured = true;
        self.active_profile_id = Some(rt.identity.profile_id.clone());
        self.active_timezone = Some(rt.identity.timezone.clone());
        self.active_proxy_port = rt.proxy_port;
        self.active_store_uuid = Some(rt.identity.store_uuid.clone());
        self.integrity.proxy_pinned = true;
        self.integrity.timezone_pinned = true;
        self.integrity.webrtc_policy_configured = true;
        self.integrity.local_port_scan_filter_active = true;
        self.integrity.tracker_blocker_active = true;
        self.integrity.https_first_enabled = true;

        if !rt.ok {
            let msg = rt.message.clone();
            self.runtime = Some(rt);
            return self.pause(&msg);
        }

        let fast_verified = rt.fast_verified;
        let expected_ip = rt.expected_ip.clone();
        let fast_loc = rt.fast_loc.clone();
        let fast_colo = rt.fast_colo.clone();
        self.runtime = Some(rt);

        // 0-spinner fast-path when core holds a valid boot-bound 45s verified exit lease.
        if fast_verified {
            self.exit = Some(AegisExitCheckModel {
                ok: true,
                error: None,
                expected_ip: expected_ip.clone(),
                proxy_ip: expected_ip.clone(),
                tun_ip: Some(expected_ip),
                claude_loc: fast_loc,
                claude_colo: fast_colo,
                elapsed_ms: 0,
            });
            self.last_verified_at = Some(Instant::now());
            self.phase = GuardPhase::Ready;
            return GuardAction::AllowNavigation;
        }

        self.phase = GuardPhase::Verifying;
        GuardAction::NeedsExitVerify
    }

    fn profile_matches_active(&self, profiles: &AegisProfileStoreModel) -> Result<(), &'static str> {
        let Some(expected_pid) = self.active_profile_id.as_deref() else {
            return Err("缺少当前身份空间配置");
        };
        if profiles.active_profile_id != expected_pid {
            return Err("控制台已切换身份空间，请重启 Aegis 以进入独立环境");
        }
        if let Some(active) = profiles.profiles.iter().find(|p| p.id == expected_pid) {
            if self.active_timezone.as_deref() != Some(active.target_tz.as_str()) {
                return Err("当前空间的时区设置已变更，请重启 Aegis 以重新锁定");
            }
        }
        Ok(())
    }

    fn self_test_failed(&self) -> bool {
        self.integrity
            .self_test
            .as_ref()
            .zip(self.active_timezone.as_deref())
            .is_some_and(|(report, tz)| !tz.is_empty() && !report.is_coherent(tz))
    }

    /// True only when an automatic gate cut (`tripped_drift` / `frozen_sleep`) existed BEFORE a
    /// clean exit probe and the active space/timezone & self-test are still coherent.
    pub fn can_auto_reopen_gate(
        &self,
        exit: Option<&AegisExitCheckModel>,
        gate: Option<&AegisGateStateModel>,
        profiles: Option<&AegisProfileStoreModel>,
        cut_before_probe: bool,
    ) -> bool {
        !self.is_profile_changed()
            && cut_before_probe
            && !self.self_test_failed()
            && exit.is_some_and(|e| e.ok)
            && gate.is_some_and(|g| g.gate_port == self.active_proxy_port && g.is_auto_cut())
            && profiles.is_some_and(|p| self.profile_matches_active(p).is_ok())
    }

    /// Background recovery cadence while `Paused` / `Reconnecting` (called every 4s).
    /// Immediately recovers if the gate is already open, retries automatic cuts with backoff,
    /// and never probes while explicitly `paused` or after a local self-test failure.
    pub fn tick_recovery(&mut self, gate: Option<&AegisGateStateModel>) -> bool {
        if !self.engine_configured
            || self.is_profile_changed()
            || !matches!(self.phase, GuardPhase::Paused(_) | GuardPhase::Reconnecting(_))
            || self.self_test_failed()
        {
            return false;
        }
        if let Some(g) = gate {
            self.known_gate_port = g.gate_port;
            if g.gate_port == self.active_proxy_port {
                if g.is_open() {
                    self.recovery_ticks = 0;
                    return true;
                }
                if g.running && !g.is_auto_cut() {
                    return false;
                }
            }
        }
        self.recovery_ticks = self.recovery_ticks.saturating_add(1);
        self.recovery_ticks == 1 || self.recovery_ticks.is_multiple_of(3)
    }

    /// Apply result of an active `gate --json` probe + current gate status.
    pub fn apply_exit_check(
        &mut self,
        result: Option<AegisExitCheckModel>,
        gate: Option<AegisGateStateModel>,
        profiles: Option<AegisProfileStoreModel>,
        start_epoch: u64,
    ) -> GuardAction {
        if self.is_profile_changed() || start_epoch != self.phase_epoch {
            return GuardAction::None;
        }
        if let Some(ref prof_store) = profiles {
            if let Err(msg) = self.profile_matches_active(prof_store) {
                return self.lock_profile_change(msg);
            }
        }
        let Some(res) = result else {
            return self.pause("出口验证暂不可用，正在自动重试");
        };
        self.exit = Some(res.clone());
        if !res.ok {
            let reason = res
                .error
                .unwrap_or_else(|| "当前出口 IP 与已绑定节点不一致".to_string());
            return self.pause(&reason);
        }

        if let Some(ref g) = gate {
            self.known_gate_port = g.gate_port;
            if g.gate_port == self.active_proxy_port {
                if !g.running {
                    return self.pause("断线保护服务正在重启");
                }
                if !g.is_open() {
                    return self.pause(&Self::describe_cut(g));
                }
            }
        } else {
            return self.pause("无法连接断线保护服务");
        }

        if self.self_test_failed() {
            return self.pause("环境一致性自检未通过，已暂停联网以保护隐私");
        }

        self.recovery_ticks = 0;
        self.last_verified_at = Some(Instant::now());
        self.phase = GuardPhase::Ready;
        GuardAction::AllowNavigation
    }

    /// Apply completed in-engine self-test report; immediately fails closed if incoherent.
    pub fn apply_self_test(&mut self, report: SelfTestReport) -> GuardAction {
        if self.is_profile_changed() {
            return GuardAction::None;
        }
        let expected_tz = self.active_timezone.clone().unwrap_or_default();
        let coherent = report.is_coherent(&expected_tz);
        let detail = if !coherent && !expected_tz.is_empty() {
            let issues = report.failure_summary(&expected_tz).join("；");
            Some(format!("环境一致性自检未通过（{}），已暂停联网以保护隐私", issues))
        } else {
            None
        };
        self.integrity.self_test = Some(report);
        if let Some(msg) = detail {
            return self.pause(&msg);
        }
        GuardAction::None
    }

    /// Background 4-second heartbeat handler: immediately freezes active tabs if the 0ms gate
    /// trips (`TrippedDrift` / `Locked` / `paused` / stopped) or if the user switched profiles.
    pub fn apply_heartbeat(
        &mut self,
        gate: Option<AegisGateStateModel>,
        profiles: Option<AegisProfileStoreModel>,
    ) -> GuardAction {
        if self.is_profile_changed() {
            return GuardAction::None;
        }

        if let Some(ref prof_store) = profiles {
            if let Err(msg) = self.profile_matches_active(prof_store) {
                return self.lock_profile_change(msg);
            }
        }

        let Some(gate) = gate else {
            return self.pause("无法连接断线保护服务");
        };
        self.known_gate_port = gate.gate_port;
        if gate.gate_port != self.active_proxy_port {
            return GuardAction::None;
        }
        if !gate.running {
            return self.pause("断线保护服务正在重启");
        }
        if !gate.is_open() {
            return self.pause(&Self::describe_cut(&gate));
        }
        GuardAction::None
    }

    pub fn pause(&mut self, reason: &str) -> GuardAction {
        if self.is_profile_changed() {
            return GuardAction::None;
        }
        self.phase_epoch = self.phase_epoch.wrapping_add(1);
        self.phase = GuardPhase::Paused(reason.to_string());
        GuardAction::FreezeActiveTabs(reason.to_string())
    }

    fn lock_profile_change(&mut self, message: &str) -> GuardAction {
        self.phase_epoch = self.phase_epoch.wrapping_add(1);
        self.phase = GuardPhase::ProfileChanged(message.to_string());
        GuardAction::RequireRelaunch(message.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core_client::{AegisIdentityModel, DEFAULT_PRIMARY_STORE_UUID};

    fn sample_runtime(configured: bool, fast_verified: bool, proxy_port: u16) -> AegisRuntimeModel {
        AegisRuntimeModel {
            ok: configured,
            configured,
            proxy_port,
            expected_ip: if configured {
                "203.0.113.10".to_string()
            } else {
                String::new()
            },
            identity: AegisIdentityModel {
                profile_id: "primary".to_string(),
                profile_name: "主力空间".to_string(),
                profile_color: "amber".to_string(),
                store_uuid: DEFAULT_PRIMARY_STORE_UUID.to_string(),
                timezone: "America/Los_Angeles".to_string(),
                language: "en-US".to_string(),
                accept_language: "en-US,en;q=0.9".to_string(),
                platform: "Windows 11".to_string(),
                webrtc: "disable_non_proxied_udp".to_string(),
            },
            fast_verified,
            fast_loc: Some("US".to_string()),
            fast_colo: Some("SJC".to_string()),
            proxy_mode: Some("global".to_string()),
            message: "保护通道已就绪".to_string(),
        }
    }

    #[test]
    fn fails_closed_when_unconfigured_or_proxy_port_zero_or_tz_pin_failed() {
        let mut g = AegisGuardState::new();
        let act = g.apply_runtime(Some(sample_runtime(false, false, 17897)), true, true, true);
        assert!(matches!(act, GuardAction::FreezeActiveTabs(_)));
        assert!(matches!(g.phase, GuardPhase::NotConfigured(_)));
        assert!(!g.can_load_remote());

        let mut g2 = AegisGuardState::new();
        let act2 = g2.apply_runtime(Some(sample_runtime(true, true, 0)), true, true, true);
        assert!(matches!(act2, GuardAction::FreezeActiveTabs(_)));
        assert!(matches!(g2.phase, GuardPhase::Paused(_)));
        assert!(!g2.can_load_remote());

        let mut g3 = AegisGuardState::new();
        let act3 = g3.apply_runtime(Some(sample_runtime(true, true, 17897)), false, true, true);
        assert!(matches!(act3, GuardAction::FreezeActiveTabs(_)));
        assert!(!g3.can_load_remote());
    }

    #[test]
    fn fast_verified_lease_enters_ready_with_zero_spinner() {
        let mut g = AegisGuardState::new();
        let act = g.apply_runtime(Some(sample_runtime(true, true, 17897)), true, true, true);
        assert_eq!(act, GuardAction::AllowNavigation);
        assert!(g.is_ready());
        assert!(g.can_load_remote());
    }

    #[test]
    fn missing_gate_refuses_verified_exit() {
        let mut guard = AegisGuardState::new();
        guard.apply_runtime(Some(sample_runtime(true, true, 17897)), true, true, true);
        let action = guard.apply_exit_check(guard.exit.clone(), None, None, guard.phase_epoch);
        assert!(matches!(action, GuardAction::FreezeActiveTabs(_)));
        assert!(!guard.can_load_remote());
    }

    #[test]
    fn auto_reopen_and_recovery_lift_purify_trip_but_never_manual_pause() {
        let mut g = AegisGuardState::new();
        g.apply_runtime(Some(sample_runtime(true, false, 17897)), true, true, true);
        let clean_exit = AegisExitCheckModel {
            ok: true,
            error: None,
            expected_ip: "203.0.113.10".into(),
            proxy_ip: "203.0.113.10".into(),
            tun_ip: Some("203.0.113.10".into()),
            claude_loc: Some("US".into()),
            claude_colo: Some("LAX".into()),
            elapsed_ms: 120,
        };
        let same_profiles = AegisProfileStoreModel {
            active_profile_id: "primary".into(),
            profiles: vec![],
        };
        let purify_trip = AegisGateStateModel {
            running: true,
            mode: "tripped_drift".into(),
            reason: Some("space_purify_done".into()),
            gate_port: 17897,
        };
        assert!(g.can_auto_reopen_gate(Some(&clean_exit), Some(&purify_trip), Some(&same_profiles), true));
        assert!(!g.can_auto_reopen_gate(Some(&clean_exit), Some(&purify_trip), Some(&same_profiles), false));
        let manual_pause = AegisGateStateModel {
            running: true,
            mode: "paused".into(),
            reason: Some("space_purify".into()),
            gate_port: 17897,
        };
        assert!(!g.can_auto_reopen_gate(Some(&clean_exit), Some(&manual_pause), Some(&same_profiles), true));
        let open_gate = AegisGateStateModel {
            running: true,
            mode: "open".into(),
            reason: None,
            gate_port: 17897,
        };
        g.pause("检测到出口 IP 或网络变化，已自动断网保护");
        assert!(!g.tick_recovery(Some(&manual_pause)));
        assert!(g.tick_recovery(Some(&purify_trip)));
        assert!(!g.tick_recovery(Some(&purify_trip)));
        assert!(g.tick_recovery(Some(&open_gate)));
        let act = g.apply_exit_check(Some(clean_exit), Some(open_gate), Some(same_profiles), g.phase_epoch);
        assert_eq!(act, GuardAction::AllowNavigation);
        assert!(g.can_load_remote());
    }

    #[test]
    fn heartbeat_freezes_active_tabs_when_gate_trips_or_locks() {
        let mut g = AegisGuardState::new();
        g.apply_runtime(Some(sample_runtime(true, true, 17897)), true, true, true);
        assert!(g.can_load_remote());

        let tripped = AegisGateStateModel {
            running: true,
            mode: "tripped_drift".to_string(),
            reason: Some("ip_drift".to_string()),
            gate_port: 17897,
        };
        let act = g.apply_heartbeat(Some(tripped), None);
        assert!(matches!(act, GuardAction::FreezeActiveTabs(_)));
        assert!(!g.can_load_remote());
        assert!(matches!(g.phase, GuardPhase::Paused(_)));
    }

    #[test]
    fn heartbeat_locks_terminally_on_profile_switch() {
        let mut g = AegisGuardState::new();
        g.apply_runtime(Some(sample_runtime(true, true, 17897)), true, true, true);

        let profiles = AegisProfileStoreModel {
            active_profile_id: "id-deadbeef".to_string(),
            profiles: vec![],
        };
        let open_gate = AegisGateStateModel {
            running: true,
            mode: "open".to_string(),
            reason: None,
            gate_port: 17897,
        };
        let act = g.apply_heartbeat(Some(open_gate), Some(profiles));
        assert!(matches!(act, GuardAction::RequireRelaunch(_)));
        assert!(g.is_profile_changed());
        assert!(!g.can_load_remote());
    }

    #[test]
    fn incoherent_self_test_immediately_pauses_browser() {
        let mut g = AegisGuardState::new();
        g.apply_runtime(Some(sample_runtime(true, true, 17897)), true, true, true);

        let bad_report = SelfTestReport {
            timezone: "America/Los_Angeles".to_string(),
            worker_timezone: "Asia/Shanghai".to_string(),
            language: "en-US".to_string(),
            intl_locale: "en-US".to_string(),
            ice_candidate_ips: vec![],
            webrtc_local_ip_leaked: false,
            local_port_scan_blocked: true,
        };
        let act = g.apply_self_test(bad_report);
        assert!(matches!(act, GuardAction::FreezeActiveTabs(_)));
        assert!(!g.can_load_remote());
    }
}
