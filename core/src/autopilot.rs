//! Autopilot — every protective step that must happen *without* a user-facing switch.
//!
//! Product rule: users never start, pause or tune the gate, pick engines or refresh
//! fingerprints. The app calls [`ensure_protection`] on launch / wake / before launches and
//! this module converges the machine to the protected state idempotently.

use crate::aegis_install::{find_aegis_app, find_embedded_aegis, sync_aegis_bundle};
use crate::config::ShieldConfig;
use crate::desktop_locale::{ensure_desktop_locale_pin, DESKTOP_LOCALE_PINNED_ACTION};
use crate::gate_ipc::{ensure_gate_daemon_started, gate_plist_path, install_gate_launch_agent};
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
