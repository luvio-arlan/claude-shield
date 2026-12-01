//! Autopilot — every protective step that must happen *without* a user-facing switch.
//!
//! Product rule: users never start, pause or tune the gate, pick engines or refresh
//! fingerprints. The app calls [`ensure_protection`] on launch / wake / before launches and
//! this module converges the machine to the protected state idempotently.

use crate::aegis_install::{find_aegis_app, find_embedded_aegis, sync_aegis_bundle};
use crate::config::ShieldConfig;
use crate::desktop_locale::{ensure_desktop_locale_pin, DESKTOP_LOCALE_PINNED_ACTION};
use crate::gate_ipc::{ensure_gate_daemon_started, gate_plist_path, install_gate_launch_agent, query_gate_status_brief, send_gate_control};
use crate::setup::{write_executable, OAUTH_INTERCEPTOR_SCRIPT};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtectionReport {
    pub configured: bool,
    pub gate_running: bool,
    pub gate_port: u16,
    pub aegis_installed: bool,
    pub aegis_path: Option<String>,
    pub actions: Vec<String>,
    pub warnings: Vec<String>,
}

/// Converge to the protected state:
/// 1. persist `gate_enabled=1` (the gate is on by default since v4.0; shell wrappers read the file),
/// 2. keep the 0ms fail-closed gate daemon + keep-alive LaunchAgent running,
/// 3. sync `/Applications/Aegis.app` from the copy embedded in Claude Shield.app,
/// 4. pin Claude Desktop's own language/region to `en-US` (per-app defaults, see `desktop_locale`).
pub fn ensure_protection(cfg: &ShieldConfig, app_bundle: Option<&Path>) -> ProtectionReport {
    let mut actions = Vec::new();
    let mut warnings = Vec::new();
    let configured = cfg.is_ip_configured();
    let mut gate_running = false;

    if configured && cfg.gate_enabled {
        let flag = cfg.config_dir.join("gate_enabled");
        if !flag.exists() && fs::write(&flag, "1\n").is_ok() {
            actions.push("已默认开启 0ms 断线保护".to_string());
        }
        if cfg.gate_keep_alive && !gate_plist_path(&cfg.home_dir).exists() && install_gate_launch_agent(cfg, true) {
            actions.push("已部署断线保护常驻守护".to_string());
        }
        match ensure_gate_daemon_started(cfg) {
            Ok(st) => gate_running = st.running,
            Err(e) => warnings.push(e),
        }
        if gate_running && recover_orphaned_switch_pause(cfg) {
            actions.push("上次切换被中断，核验出口后会自动恢复访问".to_string());
        }
    }

    if configured && refresh_legacy_oauth_interceptor(cfg) {
        actions.push("已升级 Claude 登录接管（授权页在 Aegis 中打开）".to_string());
    }

    if configured {
        match ensure_desktop_locale_pin(cfg) {
            Ok(true) => actions.push(DESKTOP_LOCALE_PINNED_ACTION.to_string()),
            Ok(false) => {}
            Err(e) => warnings.push(e),
        }
    }

    // Aegis is deployed by setup; afterwards it is kept in lockstep with the shipped copy.
    if configured {
        if let Some(src) = find_embedded_aegis(app_bundle) {
            match sync_aegis_bundle(cfg, &src) {
                Ok(Some(dst)) => actions.push(format!("已更新 Aegis 浏览器（{}）", dst.display())),
                Ok(None) => {}
                Err(e) => warnings.push(e),
            }
        }
    }
    let aegis = find_aegis_app(cfg);

    ProtectionReport {
        configured,
        gate_running,
        gate_port: cfg.client_proxy_port(),
        aegis_installed: aegis.is_some(),
        aegis_path: aegis.map(|p| p.display().to_string()),
        actions,
        warnings,
    }
}

/// Pauses owned by a node switch, space switch, exit probe, or space purify. Unlike trips,
/// nothing reopens a pause automatically — the flow that set it must finish it.
const SWITCH_PAUSE_REASONS: &[&str] = &[
    crate::node_switch_exec::PAUSE_REASON,
    crate::space_switch::PAUSE_REASON,
    crate::space_exit::PROBE_REASON,
    crate::space_purify_exec::PAUSE_REASON,
];

/// Pure rule: a switch-owned pause with no live switch/probe behind it was orphaned by a crash or quit.
pub(crate) fn is_orphaned_switch_pause(mode: &str, reason: Option<&str>, switch_alive: bool) -> bool {
    mode == "paused" && reason.is_some_and(|r| SWITCH_PAUSE_REASONS.contains(&r)) && !switch_alive
}

/// An interrupted switch/probe/purify would otherwise leave the gate paused FOREVER (the radar and Aegis
/// only reopen trips). Turn it into a trip: still closed, and reopened only after a verified exit.
fn recover_orphaned_switch_pause(cfg: &ShieldConfig) -> bool {
    let st = query_gate_status_brief(cfg);
    let alive = crate::node_switch_exec::load_inflight(cfg).is_some()
        || crate::space_switch::load_inflight(cfg).is_some()
        || crate::space_exit::probe_in_progress(cfg)
        || crate::space_purify_exec::load_inflight(cfg).is_some();
    is_orphaned_switch_pause(&st.mode, st.reason.as_deref(), alive)
        && send_gate_control(cfg, "trip", Some("switch_interrupted")).is_ok()
}

/// Re-deploy a Shield-managed OAuth interceptor written by an older release (idempotent;
/// never touches a file that is not ours).
pub(crate) fn refresh_legacy_oauth_interceptor(cfg: &ShieldConfig) -> bool {
    let path = cfg.home_dir.join(".local/lib/claude-guard-bin/open");
    let Ok(current) = fs::read_to_string(&path) else {
        return false;
    };
    if !current.contains("Claude Shield Managed Wrapper") || current == OAUTH_INTERCEPTOR_SCRIPT {
        return false;
    }
    write_executable(&path, OAUTH_INTERCEPTOR_SCRIPT).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn only_switch_owned_pauses_without_a_live_switch_are_orphans() {
        assert!(is_orphaned_switch_pause("paused", Some("space_probe"), false));
        assert!(is_orphaned_switch_pause("paused", Some("node_switch"), false));
        assert!(is_orphaned_switch_pause("paused", Some("space_switch"), false));
        assert!(is_orphaned_switch_pause("paused", Some("space_purify"), false));
        assert!(!is_orphaned_switch_pause("paused", Some("space_purify"), true));
        assert!(!is_orphaned_switch_pause("paused", Some("space_switch"), true));
        assert!(!is_orphaned_switch_pause("paused", Some("manual_pause"), false));
        assert!(!is_orphaned_switch_pause("paused", Some("uninstall"), false));
        assert!(!is_orphaned_switch_pause("tripped_drift", Some("space_probe"), false));
        assert!(!is_orphaned_switch_pause("paused", None, false));
    }

    #[test]
    fn unconfigured_machine_is_left_untouched() {
        let home = PathBuf::from("/tmp/nonexistent-autopilot-home");
        let cfg = ShieldConfig::from_home(home.clone());
        let report = ensure_protection(&cfg, Some(&home.join("Missing.app")));
        assert!(!report.configured);
        assert!(!report.gate_running);
        assert!(report.actions.is_empty());
        assert!(!home.exists());
    }

    #[test]
    fn legacy_interceptor_is_upgraded_once_and_foreign_files_are_untouched() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let home = std::env::temp_dir().join(format!("cs-autopilot-{}-{}", std::process::id(), nanos));
        let cfg = ShieldConfig::from_home(home.clone());
        let path = home.join(".local/lib/claude-guard-bin/open");
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");

        fs::write(&path, "#!/bin/sh\n# someone else's script\n").expect("foreign");
        assert!(!refresh_legacy_oauth_interceptor(&cfg));

        fs::write(&path, "#!/usr/bin/env bash\n# Claude Shield Managed Wrapper\nbrowser open-oauth\n").expect("legacy");
        assert!(refresh_legacy_oauth_interceptor(&cfg));
        assert!(fs::read_to_string(&path).expect("read").contains("aegis open-oauth"));
        assert!(!refresh_legacy_oauth_interceptor(&cfg));
        let _ = fs::remove_dir_all(&home);
    }
}
