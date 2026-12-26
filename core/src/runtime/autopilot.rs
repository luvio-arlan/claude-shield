//! Autopilot — every protective step that must happen *without* a user-facing switch.
//!
//! Product rule: users never start, pause or tune the gate, pick engines or refresh
//! fingerprints. The app calls [`ensure_protection`] on launch / wake / before launches and
//! this module converges the machine to the protected state idempotently.

use crate::aegis_install::{find_aegis_app, find_embedded_aegis, sync_aegis_bundle};
use crate::config::ShieldConfig;
use crate::desktop_locale::{ensure_desktop_locale_pin, DESKTOP_LOCALE_PINNED_ACTION};
use crate::gate_ipc::{
    ensure_gate_daemon_started, install_gate_launch_agent, is_gate_launch_agent_installed,
    query_gate_status_brief, send_gate_control, ProxyGateStatus,
};
#[cfg(not(windows))]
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
    let mut effective_gate_port = cfg.client_proxy_port();

    let mut core_updated = false;
    if configured {
        match sync_core_binary(cfg, app_bundle) {
            Ok(true) => {
                core_updated = true;
                actions.push("已同步本地安全核心引擎".to_string());
            }
            Ok(false) => {}
            Err(e) => warnings.push(e),
        }
    }

    if configured && cfg.gate_enabled {
        let flag = cfg.config_dir.join("gate_enabled");
        if !flag.exists() && crate::fs_atomic::write_atomic(&flag, b"1\n", 0o600).is_ok() {
            actions.push("已默认开启 0ms 断线保护".to_string());
        }
        if cfg.gate_keep_alive && !is_gate_launch_agent_installed(cfg) && install_gate_launch_agent(cfg, true) {
            actions.push("已部署断线保护常驻守护".to_string());
        }
        let before = query_gate_status_brief(cfg);
        if is_stale_gate_daemon(&before, core_updated) {
            if restart_stale_gate_daemon(cfg, before.daemon_pid) {
                actions.push("已重启本地 0ms 断线保护以应用新版本内核".to_string());
            } else {
                warnings.push("旧版 0ms 保护守护未能及时退出，将在下次唤醒时重试重启".to_string());
            }
        }
        match ensure_gate_daemon_started(cfg) {
            Ok(st) => {
                gate_running = st.running;
                if st.gate_port > 0 {
                    if st.gate_port != cfg.gate_port {
                        actions.push(format!(
                            "检测到本地保护端口 :{} 已被占用，已自动切换至 :{}",
                            cfg.gate_port, st.gate_port
                        ));
                    }
                    effective_gate_port = st.gate_port;
                }
            }
            Err(e) => warnings.push(e),
        }
        if gate_running && recover_orphaned_switch_pause(cfg) {
            actions.push("上次切换被中断，核验出口后会自动恢复访问".to_string());
        }
    }

    match crate::space_purify_exec::recover_interrupted(cfg, gate_running) {
        Ok(true) => actions.push("已核对上次中断的净尘记录，未重新清理文件".into()),
        Ok(false) => {}
        Err(e) => warnings.push(e),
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
        gate_port: effective_gate_port,
        aegis_installed: aegis.is_some(),
        aegis_path: aegis.map(|p| p.display().to_string()),
        actions,
        warnings,
    }
}

/// Pure rule: running gate daemon from an older build (missing or mismatched `core_version`)
/// or after `~/.local/bin/claude-shield-core` changed must restart so new IPC commands work.
pub(crate) fn is_stale_gate_daemon(st: &ProxyGateStatus, core_updated: bool) -> bool {
    st.running && (core_updated || st.core_version.as_deref() != Some(env!("CARGO_PKG_VERSION")))
}

fn restart_stale_gate_daemon(cfg: &ShieldConfig, old_pid: Option<u32>) -> bool {
    let _ = send_gate_control(cfg, "shutdown", Some("upgrade_restart"));
    for _ in 0..40 {
        std::thread::sleep(std::time::Duration::from_millis(25));
        let cur = query_gate_status_brief(cfg);
        if !cur.running
            || (cur.daemon_pid != old_pid
                && cur.core_version.as_deref() == Some(env!("CARGO_PKG_VERSION")))
        {
            return true;
        }
    }
    false
}

#[cfg(unix)]
fn find_embedded_core(cfg: &ShieldConfig, app_bundle: Option<&Path>) -> Option<std::path::PathBuf> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Some(bundle) = app_bundle {
        candidates.push(bundle.join("Contents/MacOS/claude-shield-core"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("claude-shield-core");
            if sibling != exe || dir.ends_with("Contents/MacOS") {
                candidates.push(sibling);
            }
        }
    }
    if crate::aegis_install::is_real_home(cfg) {
        candidates.push(std::path::PathBuf::from(
            "/Applications/Claude Shield.app/Contents/MacOS/claude-shield-core",
        ));
    }
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(unix)]
pub(crate) fn sync_core_binary(cfg: &ShieldConfig, app_bundle: Option<&Path>) -> Result<bool, String> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let Some(src) = find_embedded_core(cfg, app_bundle) else {
        return Ok(false);
    };
    let local_bin = cfg.home_dir.join(".local/bin");
    let dst = local_bin.join("claude-shield-core");
    if let (Ok(cs), Ok(cd)) = (fs::canonicalize(&src), fs::canonicalize(&dst)) {
        if cs == cd {
            return Ok(false);
        }
    }
    if dst.is_file() && crate::fs_atomic::files_identical_streaming(&src, &dst) {
        return Ok(false);
    }
    fs::create_dir_all(&local_bin)
        .map_err(|e| format!("无法创建 {}: {}", local_bin.display(), e))?;
    let (tmp, mut out) = loop {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = local_bin.join(format!(".claude-shield-core.{}.{}.tmp", std::process::id(), seq));
        match fs::OpenOptions::new().write(true).create_new(true).mode(0o755).open(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("无法创建临时安全核心文件: {}", e)),
        }
    };
    let res = (|| -> std::io::Result<()> {
        let mut inp = fs::File::open(&src)?;
        std::io::copy(&mut inp, &mut out)?;
        out.set_permissions(fs::Permissions::from_mode(0o755))?;
        out.sync_all()?;
        drop(out);
        fs::rename(&tmp, &dst)?;
        if let Ok(dir) = fs::File::open(&local_bin) {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("同步 ~/.local/bin/claude-shield-core 失败: {}", e));
    }
    Ok(true)
}

#[cfg(not(unix))]
pub(crate) fn sync_core_binary(cfg: &ShieldConfig, app_bundle: Option<&Path>) -> Result<bool, String> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Some(dir) = app_bundle {
        candidates.push(dir.join("claude-shield-core.exe"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("claude-shield-core.exe"));
        }
    }
    if crate::aegis_install::is_real_home(cfg) {
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            candidates.push(std::path::PathBuf::from(pf).join("Claude Shield/claude-shield-core.exe"));
        }
    }
    let Some(src) = candidates.into_iter().find(|p| p.is_file()) else {
        return Ok(false);
    };
    let local_bin = cfg.home_dir.join(".local/bin");
    let dst = local_bin.join("claude-shield-core.exe");
    if let (Ok(cs), Ok(cd)) = (fs::canonicalize(&src), fs::canonicalize(&dst)) {
        if cs == cd {
            return Ok(false);
        }
    }
    if dst.is_file() && crate::fs_atomic::files_identical_streaming(&src, &dst) {
        return Ok(false);
    }
    // Windows cannot overwrite a running `.exe`: stop a running gate daemon cleanly first.
    let running = query_gate_status_brief(cfg);
    if running.running {
        let _ = send_gate_control(cfg, "shutdown", Some("upgrade_restart"));
        let _ = crate::gate_ipc::wait_until_gate_stopped(cfg, std::time::Duration::from_millis(1200));
    }
    fs::create_dir_all(&local_bin)
        .map_err(|e| format!("无法创建 {}: {}", local_bin.display(), e))?;
    let bytes = fs::read(&src).map_err(|e| format!("读取安全核心引擎失败: {}", e))?;
    crate::fs_atomic::write_atomic(&dst, &bytes, 0o755)
        .map_err(|e| format!("同步 ~/.local/bin/claude-shield-core.exe 失败: {}", e))?;
    Ok(true)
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
    // Purge recovery owns its lock through asset reconciliation and the gate transition.
    if st.reason.as_deref() == Some(crate::space_purify_exec::PAUSE_REASON) { return false; }
    let alive = crate::node_switch_exec::load_inflight(cfg).is_some()
        || crate::space_switch::load_inflight(cfg).is_some()
        || crate::space_exit::probe_in_progress(cfg);
    is_orphaned_switch_pause(&st.mode, st.reason.as_deref(), alive)
        && send_gate_control(cfg, "trip_switch", st.reason.as_deref()).is_ok()
}

/// Re-deploy a Shield-managed OAuth interceptor written by an older release (idempotent;
/// never touches a file that is not ours).
pub(crate) fn refresh_legacy_oauth_interceptor(cfg: &ShieldConfig) -> bool {
    #[cfg(windows)]
    {
        crate::platform::windows::aegis_win::migrate_legacy_oauth_cmd(cfg)
    }
    #[cfg(not(windows))]
    {
        let path = cfg.home_dir.join(".local/lib/claude-guard-bin/open");
        let Ok(current) = fs::read_to_string(&path) else {
            return false;
        };
        if !current.contains("Claude Shield Managed Wrapper") || current == OAUTH_INTERCEPTOR_SCRIPT {
            return false;
        }
        write_executable(&path, OAUTH_INTERCEPTOR_SCRIPT).is_ok()
    }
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
    #[cfg(not(windows))]
    fn legacy_interceptor_is_upgraded_once_and_foreign_files_are_untouched() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let home = crate::TestTempPath(
            std::env::temp_dir().join(format!("cs-autopilot-{}-{}", std::process::id(), nanos)),
        );
        let cfg = ShieldConfig::from_home(home.0.clone());
        let path = home.join(".local/lib/claude-guard-bin/open");
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");

        fs::write(&path, "#!/bin/sh\n# someone else's script\n").expect("foreign");
        assert!(!refresh_legacy_oauth_interceptor(&cfg));

        fs::write(&path, "#!/usr/bin/env bash\n# Claude Shield Managed Wrapper\nbrowser open-oauth\n").expect("legacy");
        assert!(refresh_legacy_oauth_interceptor(&cfg));
        assert!(fs::read_to_string(&path).expect("read").contains("aegis open-oauth"));
        assert!(!refresh_legacy_oauth_interceptor(&cfg));
    }

    #[test]
    #[cfg(windows)]
    fn legacy_oauth_cmd_is_migrated_to_native_marker_and_removed() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let home = crate::TestTempPath(
            std::env::temp_dir().join(format!("cs-autopilot-win-{}-{}", std::process::id(), nanos)),
        );
        let cfg = ShieldConfig::from_home(home.0.clone());
        let legacy = crate::platform::windows::aegis_win::legacy_oauth_cmd_path(&cfg);
        fs::create_dir_all(legacy.parent().expect("parent")).expect("mkdir");
        fs::write(
            &legacy,
            "@echo off\r\nREM Claude Shield Managed Wrapper\r\n\"x\" aegis open-oauth --url \"%~1\"\r\n",
        )
        .expect("write legacy cmd");
        assert!(refresh_legacy_oauth_interceptor(&cfg));
        assert!(!legacy.exists(), "legacy .cmd shim must be deleted after migration");
        assert!(crate::platform::windows::aegis_win::oauth_registered(&cfg));
        assert!(!refresh_legacy_oauth_interceptor(&cfg));
    }

    #[test]
    fn stale_gate_daemon_detects_missing_or_mismatched_version_and_core_update() {
        let cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-stale-gate-test"));
        let stopped = ProxyGateStatus::stopped(&cfg);
        assert!(!is_stale_gate_daemon(&stopped, false));
        assert!(!is_stale_gate_daemon(&stopped, true));

        let mut running = stopped;
        running.running = true;
        assert!(is_stale_gate_daemon(&running, false));
        running.core_version = Some("5.1.4".to_string());
        assert!(is_stale_gate_daemon(&running, false));
        running.core_version = Some(env!("CARGO_PKG_VERSION").to_string());
        assert!(!is_stale_gate_daemon(&running, false));
        assert!(is_stale_gate_daemon(&running, true));
    }

    #[test]
    #[cfg(unix)]
    fn sync_core_binary_updates_stale_copy_and_skips_identical() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = crate::TestTempPath(
            std::env::temp_dir().join(format!("cs-sync-core-{}-{}", std::process::id(), nanos)),
        );
        let home = root.join("home");
        let bundle = root.join("Claude Shield.app");
        let embedded = bundle.join("Contents/MacOS/claude-shield-core");
        fs::create_dir_all(embedded.parent().unwrap()).unwrap();
        fs::write(&embedded, b"core-v5.1.6-payload").unwrap();

        let cfg = ShieldConfig::from_home(home.clone());
        let dst = home.join(".local/bin/claude-shield-core");
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::write(&dst, b"core-v5.1.4-old").unwrap();

        assert!(sync_core_binary(&cfg, Some(&bundle)).unwrap());
        assert_eq!(fs::read(&dst).unwrap(), b"core-v5.1.6-payload");
        assert!(!sync_core_binary(&cfg, Some(&bundle)).unwrap());
    }
}
