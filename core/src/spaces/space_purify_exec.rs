//! Crash-safe two-phase execution engine for Space Purify ("空间净尘").
//!
//! 6 deterministic stages:
//! 1. Gate pause + crash-recovery marker (`purify-inflight.json`)
//! 2. Process quiescence barrier (SIGTERM -> poll -> SIGKILL for active space apps)
//! 3. Claude Desktop container cleanup + immediate `ensure_desktop_locale_pin`
//! 4. Claude Code CLI identity strip (with lossless staging/restore for user skills/commands/CLAUDE.md)
//!    + targeted macOS Keychain cleanup (`is_real_home`-guarded)
//! 5. Aegis WebKit container rotate-then-reclaim (fresh CSPRNG UUIDv4 + headless `--purge-store`)
//! 6. Independent post-wipe forensic re-scan (`verified_clean` derived strictly from zero residual proof)

use crate::aegis::invalidate_verified_exit_lease;
use crate::aegis_install::{find_aegis_app, is_aegis_running, is_real_home};
use crate::config::ShieldConfig;
use crate::desktop_locale::ensure_desktop_locale_pin_fresh;
use crate::fs_atomic::{ensure_dir_private, write_atomic};
use crate::gate_ipc::send_gate_control;
use crate::profiles::{load_profiles, rotate_profile_store_uuid};
use crate::shield_events::{self, now_ts};
use crate::space_purify::{
    allowed_roots_for_profile, claude_json_backup_paths, enqueue_pending_webkit_purge,
    primary_cli_aux_paths, remove_pending_webkit_purge, scoped_cli_cache_entries,
    PurifyExecutionReport, PurifyInflightMarker, PurifyOptions, PurifyPhase, PurifyResidual, PurifyStepResult,
    SafePurifyTarget, PRESERVABLE_CLI_DIRS, PRESERVABLE_CLI_FILES, PURIFY_INFLIGHT_FILE,
};
use crate::space_purify_scan::{
    cli_dir_for_profile, desktop_dir_for_profile,
    primary_desktop_aux_paths, try_resolve_target_profile,
    scan_space_traces, short_uuid,
};
use std::fs;
#[cfg(unix)] use crate::space_purify_scan::{keychain_service_exists,keychain_services_for_profile};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const PAUSE_REASON: &str = "space_purify";

#[path = "space_purify_recovery.rs"]
mod recovery;
pub use recovery::load_inflight;
pub(crate) use recovery::{recover_interrupted, stage_cli_assets};
use recovery::{clear_inflight, save_marker, AssetStats};

fn preflight_failure(id: &str, name: &str, stage: &str, message: String, mut steps: Vec<PurifyStepResult>) -> PurifyExecutionReport {
    steps.push(PurifyStepResult { id: stage.into(), title: "净尘已取消".into(), detail: message.clone(), ..Default::default() });
    PurifyExecutionReport {
        profile_id: id.into(), profile_name: name.into(), steps,
        residuals: vec![PurifyResidual { category: stage.into(), label: name.into(), reason: message.clone(), hint: "排除问题后重试".into() }],
        summary: message, ..Default::default()
    }
}

pub fn execute_space_purify(cfg: &ShieldConfig, opts: &PurifyOptions) -> PurifyExecutionReport {
    let abort = |message| preflight_failure(&opts.profile_id, "空间净尘", "recovery", message, Vec::new());
    let _route = match crate::space_switch::acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(e) => return abort(e),
    };
    if crate::space_switch::load_inflight(cfg).is_some() || crate::node_switch_exec::load_inflight(cfg).is_some() || crate::space_exit::probe_in_progress_locked(cfg) {
        return abort("空间切换或检测正在进行，请稍后重试".into());
    }
    let _lock = match recovery::try_lock(cfg) {
        Ok(Some(lock)) => lock,
        Ok(None) => return abort("已有净尘任务正在运行".into()),
        Err(e) => return abort(format!("无法锁定净尘记录：{e}")),
    };
    match recovery::recover_locked(cfg) {
        Ok(false) => {}
        Ok(true) => return abort("已处理上次中断的净尘记录，请确认后重新开始".into()),
        Err(e) => return abort(e),
    }
    let profile = match try_resolve_target_profile(cfg, Some(&opts.profile_id)) {
        Ok(profile) => profile,
        Err(e) => return preflight_failure(opts.profile_id.trim(), "未知空间", "profile", e, Vec::new()),
    };
    let is_active_space = profile.id == load_profiles(cfg).active_profile_id;
    let allowed_roots = allowed_roots_for_profile(cfg, &profile);
    let before = scan_space_traces(cfg, Some(&profile.id));

    if before.risk_grade == "unknown" {
        return preflight_failure(&profile.id, &profile.name, "profile", before.headline, Vec::new());
    }
    let mut steps = Vec::new();
    let mut residuals = Vec::new();
    let mut total_freed = 0u64;
    let mut total_removed = 0u32;

    // Stage 1: Fail-closed gate pause + crash-safe inflight marker
    let t0 = Instant::now();
    let mut marker = PurifyInflightMarker {
        profile_id: profile.id.clone(),
        started_at: now_ts(),
        previous_expected_ip: profile.expected_ip.clone(),
        old_store_uuid: profile.store_uuid.clone(),
        phase: PurifyPhase::Preparing,
        staging_name: String::new(),
        assets: Vec::new(),
    };
    let written = ensure_dir_private(&cfg.config_dir).and_then(|()|
        save_marker(cfg, &mut marker, PurifyPhase::Preparing));
    if let Err(e) = written {
        return preflight_failure(&profile.id, &profile.name, "gate", format!("无法记录净尘状态：{e}"), steps);
    }
    let needs_quiescence = is_real_home(cfg) && (is_active_space || profile.is_primary);
    let gate_paused = if needs_quiescence {
        let running = crate::gate_ipc::query_gate_status_brief(cfg).running;
        match send_gate_control(cfg, "pause_switch", Some(PAUSE_REASON)) {
            Ok(_) => true,
            Err(e) if running => {
                let _ = clear_inflight(cfg);
                return preflight_failure(&profile.id, &profile.name, "gate", format!("无法暂停闸门：{e}"), steps);
            }
            Err(_) => false,
        }
    } else { false };
    steps.push(PurifyStepResult {
        id: "gate".to_string(),
        title: "拉下断流闸门".to_string(),
        detail: if !is_active_space && !profile.is_primary {
            "目标为非活跃独立空间，无需中断当前正在使用的通道".to_string()
        } else if gate_paused {
            "已暂时隔离 Claude 通道，净尘期间零后台上报".to_string()
        } else {
            "闸门当前未运行，已直接进入离线净尘".to_string()
        },
        ok: true,
        freed_bytes: 0,
        removed_count: 0,
        duration_ms: t0.elapsed().as_millis() as u64,
    });

    // Stage 2: Process quiescence barrier
    let t1 = Instant::now();
    let stopped_count = if needs_quiescence {
        let stopped = quiesce_claude_processes(cfg);
        if is_aegis_running(cfg) || !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty()
            || !crate::proc_audit::inspect_claude_processes(cfg.client_proxy_port()).active_cli_pids.is_empty() {
            if gate_paused { let _ = send_gate_control(cfg, "trip_switch", Some(PAUSE_REASON)); }
            let _ = clear_inflight(cfg);
            return preflight_failure(&profile.id, &profile.name, "processes", "仍有运行中的旧会话进程".into(), steps);
        }
        stopped
    } else {
        0
    };
    #[cfg(target_os = "macos")]
    if is_real_home(cfg) {
        let target_desk = crate::space_purify_scan::desktop_dir_for_profile(cfg, &profile);
        let embedded_busy = crate::proc_audit::has_embedded_cli_in(&target_desk);
        let non_primary_busy = !needs_quiescence && {
            let live = crate::proc_audit::inspect_claude_processes(cfg.client_proxy_port());
            let desk_busy = live.desktop_pids.iter().filter_map(|p| p.parse::<i32>().ok())
                .any(|pid| crate::proc_audit::desktop_pid_matches_space(pid, Some(&target_desk), &profile.target_tz));
            let cli_busy = profile.cli_config_dir.as_deref().is_some_and(|dir| {
                live.active_cli_pids.iter().filter_map(|p| p.parse::<i32>().ok())
                    .any(|pid| crate::proc_ancestry::env_lookup_first(pid, &["CLAUDE_CONFIG_DIR"]).flatten().is_some_and(|(_, v)| v == dir))
            });
            desk_busy || cli_busy
        };
        if embedded_busy || non_primary_busy {
            if gate_paused { let _ = send_gate_control(cfg, "trip_switch", Some(PAUSE_REASON)); }
            let _ = clear_inflight(cfg);
            return preflight_failure(&profile.id, &profile.name, "processes", "目标空间仍有运行中的 Claude 会话，请先退出后重试。".into(), steps);
        }
    }
    steps.push(PurifyStepResult {
        id: "processes".to_string(),
        title: "请出旧会话进程".to_string(),
        detail: if !is_active_space && !profile.is_primary {
            "非当前活跃空间，不影响你正在进行的会话".to_string()
        } else if stopped_count > 0 {
            format!("已安稳关闭 {} 处运行中的 Claude / Aegis 进程", stopped_count)
        } else {
            "未检测到运行中的旧会话进程".to_string()
        },
        ok: true,
        freed_bytes: 0,
        removed_count: stopped_count,
        duration_ms: t1.elapsed().as_millis() as u64,
    });

    // Stage 3: Claude Desktop data + caches cleanup & re-pin English locale
    let t2 = Instant::now();
    let (desk_freed, desk_removed, desk_ok) =
        purify_desktop(cfg, &profile, &allowed_roots, &mut residuals);
    total_freed = total_freed.saturating_add(desk_freed);
    total_removed = total_removed.saturating_add(desk_removed);
    if is_real_home(cfg) {
        #[cfg(unix)]
        if profile.is_primary && desk_removed > 0 {
            crate::desktop_locale::clear_desktop_prefs_domain(cfg);
        }
        let _ = ensure_desktop_locale_pin_fresh(cfg);
    }
    steps.push(PurifyStepResult {
        id: "desktop".to_string(),
        title: "清净桌面端缓存".to_string(),
        detail: if desk_removed > 0 {
            format!("已清除 {} 项桌面端会话与缓存，并重钉英文环境", desk_removed)
        } else {
            "桌面端无残留需清理，英文环境已核对".to_string()
        },
        ok: desk_ok,
        freed_bytes: desk_freed,
        removed_count: desk_removed,
        duration_ms: t2.elapsed().as_millis() as u64,
    });

    // Stage 4: Claude Code CLI identity strip (with lossless asset vault) + Keychain
    let t3 = Instant::now();
    let (processed, removed, retained, cli_ok) = purify_cli_and_keychain(
        cfg,
        &profile,
        &allowed_roots,
        opts.preserve_cli_assets,
        &mut marker,
        &mut residuals,
    );
    let cli_freed = processed.saturating_sub(retained.bytes);
    let cli_removed = removed.saturating_sub(retained.entries);
    let preserved_assets = marker.assets.clone();
    total_freed = total_freed.saturating_add(cli_freed);
    total_removed = total_removed.saturating_add(cli_removed);
    let cli_detail = if !cli_ok {
        "终端清理未完成，请查看下方提示".to_string()
    } else if !preserved_assets.is_empty() {
        format!("处理 {processed} 字节，还原 {} 字节，保留 {}", retained.bytes, preserved_assets.join("、"))
    } else if cli_removed > 0 {
        format!("已清除 {} 项终端身份指纹与凭据", cli_removed)
    } else {
        "终端与钥匙串无残留凭据".to_string()
    };
    steps.push(PurifyStepResult {
        id: "cli".to_string(),
        title: "剥离终端身份指纹".to_string(),
        detail: cli_detail,
        ok: cli_ok,
        freed_bytes: cli_freed,
        removed_count: cli_removed,
        duration_ms: t3.elapsed().as_millis() as u64,
    });

    // Stage 5: Rotate Aegis store_uuid -> brand-new WebKit container, enqueue & reclaim old
    let t4 = Instant::now();
    let (aegis_freed, aegis_removed, new_store_uuid, reclaim) = if !cli_ok {
        (0, 0, profile.store_uuid.clone(), Reclaim::Skipped)
    } else if let Err(e) = save_marker(cfg, &mut marker, PurifyPhase::Rotating) {
        residuals.push(PurifyResidual { category: "aegis".into(), label: "旧容器记录".into(),
            reason: e.to_string(), hint: "请检查配置目录的写入权限".into() });
        (0, 0, profile.store_uuid.clone(), Reclaim::Skipped)
    } else {
        purify_aegis_container(cfg, &profile, &allowed_roots, opts.preserve_aegis_bookmarks, &mut residuals)
    };
    total_freed = total_freed.saturating_add(aegis_freed);
    total_removed = total_removed.saturating_add(aegis_removed);
    let uuid = short_uuid(&new_store_uuid);
    let webkit_purged_immediately = matches!(reclaim, Reclaim::Confirmed | Reclaim::AckFailed);
    let aegis_ok = matches!(reclaim, Reclaim::Queued | Reclaim::Confirmed);
    let aegis_detail = match reclaim {
        Reclaim::Skipped => "未换发新容器，旧容器已保留".into(),
        Reclaim::Queued => format!("新容器 {uuid} 已就绪，旧容器已入队，待回收"),
        Reclaim::Confirmed => format!("新容器 {uuid} 已就绪，旧容器已确认回收"),
        Reclaim::AckFailed => format!("新容器 {uuid} 已就绪，旧容器已回收，回执保存失败"),
        Reclaim::QueueFailed => format!("新容器 {uuid} 已就绪，旧容器入队失败，已保留回收记录"),
    };
    steps.push(PurifyStepResult {
        id: "aegis".to_string(),
        title: "换发全新 Aegis 容器".to_string(),
        detail: aegis_detail,
        ok: aegis_ok,
        freed_bytes: aegis_freed,
        removed_count: aegis_removed,
        duration_ms: t4.elapsed().as_millis() as u64,
    });

    // Stage 6: Independent post-wipe forensic verification (zero-fake proof)
    let t5 = Instant::now();
    if is_active_space {
        let _ = SafePurifyTarget::resolve(std::slice::from_ref(&cfg.config_dir), cfg.config_dir.join("last_launch_ip"))
            .and_then(|t| t.remove_safely());
    }
    if desk_removed > 0 || cli_removed > 0 || aegis_removed > 0 || matches!(reclaim, Reclaim::Queued | Reclaim::Confirmed | Reclaim::AckFailed) {
        crate::purify_history::record_purify_event(cfg, &profile.id, &profile.name, &profile.expected_ip);
    }
    invalidate_verified_exit_lease(cfg);
    if gate_paused {
        if let Err(e) = send_gate_control(cfg, "trip_switch", Some(PAUSE_REASON)) {
            residuals.push(PurifyResidual { category: "gate".into(), label: "净尘暂停".into(),
                reason: e, hint: "请检查断线保护状态".into() });
        }
    }
    let can_clear_inflight = (cli_ok && reclaim != Reclaim::QueueFailed)
        || (!cli_ok && marker.assets.is_empty());
    if can_clear_inflight {
        if let Err(e) = clear_inflight(cfg) {
            residuals.push(PurifyResidual { category: "recovery".into(), label: "净尘记录".into(),
                reason: e.to_string(), hint: "请检查配置目录的写入权限".into() });
        }
    }

    let post_scan = scan_space_traces(cfg, Some(&profile.id));
    if post_scan.risk_grade == "unknown" {
        residuals.push(PurifyResidual { category: "verify".into(), label: profile.name.clone(),
            reason: post_scan.headline.clone(), hint: "请检查身份空间配置".into() });
    }
    for cat in post_scan.categories {
        for item in cat.items {
            if !residuals.iter().any(|r| r.label == item.label) {
                residuals.push(PurifyResidual {
                    category: cat.id.to_owned(),
                    label: item.label,
                    reason: "二次复检时仍检测到该残留项".to_string(),
                    hint: residual_hint(&cat.id),
                });
            }
        }
    }

    // Zero-fake invariant: verified_clean is derived strictly from post-wipe scan + empty residuals.
    let verified_clean =
        post_scan.tier1_items == 0 && post_scan.tier2_items == 0 && residuals.is_empty();
    steps.push(PurifyStepResult {
        id: "verify".to_string(),
        title: "二次复检取证".to_string(),
        detail: if verified_clean {
            "重新核验目录、容器与钥匙串：受控空间 0 项残留".to_string()
        } else {
            format!("复检发现 {} 项未能自动清除，请按提示处理", residuals.len())
        },
        ok: verified_clean,
        freed_bytes: 0,
        removed_count: 0,
        duration_ms: t5.elapsed().as_millis() as u64,
    });

    shield_events::record_now(
        cfg,
        shield_events::kind::SPACE_PURIFY,
        if verified_clean { "clean" } else { "partial" },
    );

    let summary = if verified_clean && post_scan.env_warnings.is_empty() {
        format!("「{}」本机空间已澄明（0 残留），下一步请切换全新出口 IP", profile.name)
    } else if verified_clean {
        format!(
            "「{}」受控空间已净零，另有 {} 处 Shell 环境变量需手动移除",
            profile.name,
            post_scan.env_warnings.len()
        )
    } else {
        format!("「{}」已完成部分清理，仍有 {} 项待处理", profile.name, residuals.len())
    };

    PurifyExecutionReport {
        ok: verified_clean,
        verified_clean,
        profile_id: profile.id,
        profile_name: profile.name,
        before_score: before.risk_score,
        after_score: post_scan.risk_score,
        freed_bytes: total_freed,
        removed_items: total_removed,
        preserved_assets,
        previous_expected_ip: profile.expected_ip,
        old_store_uuid: profile.store_uuid,
        new_store_uuid,
        webkit_purged_immediately,
        steps,
        residuals,
        env_warnings: post_scan.env_warnings,
        summary,
    }
}

#[cfg(windows)]
fn quiesce_claude_processes(cfg: &ShieldConfig) -> u32 {
    let live = is_aegis_running(cfg);
    crate::aegis_install::stop_running_aegis(cfg);
    let killed = crate::guard::kill_claude_sessions(cfg, true);
    let total = (killed.killed_cli + killed.killed_desktop) as u32 + u32::from(live);
    if total > 0 {
        let deadline = Instant::now() + Duration::from_millis(2500);
        while Instant::now() < deadline {
            if !is_aegis_running(cfg)
                && crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty()
                && crate::proc_audit::inspect_claude_processes(cfg.client_proxy_port())
                    .active_cli_pids
                    .is_empty()
            {
                break;
            }
            thread::sleep(Duration::from_millis(120));
        }
    }
    total
}
#[cfg(unix)] fn quiesce_claude_processes(cfg: &ShieldConfig) -> u32 {
    let mut signaled = 0u32;
    let self_pid = std::process::id() as i32;
    let desktop_pids = crate::proc_audit::find_all_claude_desktop_bundle_pids();
    let cli_pids = crate::proc_audit::inspect_claude_processes(cfg.client_proxy_port()).active_cli_pids;
    let aegis_was_running = is_aegis_running(cfg);

    if aegis_was_running {
        crate::aegis_install::stop_running_aegis(cfg);
        signaled += 1;
    }
    for pid in desktop_pids
        .iter()
        .chain(cli_pids.iter())
        .filter_map(|p| p.parse::<i32>().ok())
        .filter(|&p| p > 1 && p != self_pid)
    {
        // SAFETY: validated PID > 1 and != self; SIGTERM only.
        let _ = unsafe { libc::kill(pid, libc::SIGTERM) };
        signaled += 1;
    }

    if signaled > 0 {
        let deadline = Instant::now() + Duration::from_millis(2500);
        while Instant::now() < deadline {
            let desktop_alive = !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty();
            let cli_alive = cli_pids
                .iter()
                .filter_map(|p| p.parse::<i32>().ok())
                .filter(|&p| p > 1 && p != self_pid)
                .any(|p| unsafe { libc::kill(p, 0) } == 0);
            if !desktop_alive && !cli_alive && !is_aegis_running(cfg) {
                break;
            }
            thread::sleep(Duration::from_millis(120));
        }
        let mut hard_killed = false;
        if !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty() {
            crate::guard::kill_claude_desktop();
            hard_killed = true;
        }
        if !cli_pids.is_empty() {
            let still_cli: Vec<String> = cli_pids
                .iter()
                .filter(|p| p.parse::<i32>().is_ok_and(|pid| pid > 1 && pid != self_pid && unsafe { libc::kill(pid, 0) } == 0))
                .cloned()
                .collect();
            if !still_cli.is_empty() {
                let _ = crate::proc_audit::kill_live_claude_pids(&still_cli);
                hard_killed = true;
            }
        }
        if is_aegis_running(cfg) {
            crate::aegis_install::stop_running_aegis(cfg);
            hard_killed = true;
        }
        if hard_killed {
            let reap_deadline = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < reap_deadline {
                let desktop_alive = !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty();
                let cli_alive = cli_pids
                    .iter()
                    .filter_map(|p| p.parse::<i32>().ok())
                    .filter(|&p| p > 1 && p != self_pid)
                    .any(|p| unsafe { libc::kill(p, 0) } == 0);
                if !desktop_alive && !cli_alive && !is_aegis_running(cfg) {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
    signaled
}

fn purify_desktop(
    cfg: &ShieldConfig,
    profile: &crate::profiles::IdentityProfile,
    allowed_roots: &[PathBuf],
    residuals: &mut Vec<PurifyResidual>,
) -> (u64, u32, bool) {
    let mut freed = 0u64;
    let mut removed = 0u32;
    let mut ok = true;

    let data_dir = desktop_dir_for_profile(cfg, profile);
    #[cfg(windows)]
    let mut targets = if crate::space_purify_scan::is_shield_win_locale_pin_dir(&data_dir) {
        Vec::new()
    } else {
        vec![data_dir]
    };
    #[cfg(not(windows))]
    let mut targets = vec![data_dir];
    if profile.is_primary {
        targets.extend(primary_desktop_aux_paths(&cfg.home_dir));
    }
    for path in targets {
        if fs::symlink_metadata(&path).is_err() {
            continue;
        }
        match SafePurifyTarget::resolve(allowed_roots, path.to_path_buf())
            .and_then(|t| t.remove_safely())
        {
            Ok((b, c)) => {
                freed = freed.saturating_add(b);
                removed = removed.saturating_add(c);
            }
            Err(e) => {
                ok = false;
                residuals.push(PurifyResidual {
                    category: "desktop".to_string(),
                    label: path.file_name().and_then(|n| n.to_str()).unwrap_or("Claude Desktop").to_string(),
                    reason: e,
                    hint: "请先彻底退出 Claude 桌面版后重试净尘".to_string(),
                });
            }
        }
    }
    (freed, removed, ok)
}

fn purify_cli_and_keychain(
    cfg: &ShieldConfig,
    profile: &crate::profiles::IdentityProfile,
    allowed_roots: &[PathBuf],
    preserve_assets: bool,
    marker: &mut PurifyInflightMarker,
    residuals: &mut Vec<PurifyResidual>,
) -> (u64, u32, AssetStats, bool) {
    let mut freed = 0u64;
    let mut removed = 0u32;
    let mut retained = AssetStats::default();
    let mut ok = true;
    let cli_dir = cli_dir_for_profile(cfg, profile);

    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    marker.staging_name = format!("purify-staging-{}-{}-{nanos}", now_ts(), std::process::id());
    let staging_dir = cfg.config_dir.join(&marker.staging_name);
    if preserve_assets {
        let stage = save_marker(cfg, marker, PurifyPhase::Staging)
            .and_then(|()| stage_cli_assets(&cli_dir, &staging_dir, &mut marker.assets))
            .and_then(|stats| {
                if !marker.assets.is_empty() { save_marker(cfg, marker, PurifyPhase::Staged)?; }
                Ok(stats)
            });
        match stage {
            Ok(stats) => retained = stats,
            Err(e) => {
                residuals.push(PurifyResidual { category: "cli".into(), label: "工程资产备份".into(),
                    reason: format!("无法备份，已保留原目录：{e}"), hint: staging_dir.display().to_string() });
                return (0, 0, retained, false);
            }
        }
    }
    let mut cli_targets = Vec::new();
    if profile.is_primary {
        cli_targets.push(cfg.home_dir.join(".claude.json"));
        cli_targets.extend(claude_json_backup_paths(&cfg.home_dir));
        cli_targets.extend(primary_cli_aux_paths(&cfg.home_dir).into_iter().map(|(p, _)| p));
    } else {
        cli_targets.extend(scoped_cli_cache_entries(&cfg.home_dir, &profile.id));
    }
    cli_targets.extend(claude_json_backup_paths(&cli_dir));
    cli_targets.push(cli_dir.clone());
    for path in cli_targets {
        if fs::symlink_metadata(&path).is_err() {
            continue;
        }
        match SafePurifyTarget::resolve(allowed_roots, path.to_path_buf())
            .and_then(|t| t.remove_safely())
        {
            Ok((b, c)) => {
                freed = freed.saturating_add(b);
                removed = removed.saturating_add(c);
            }
            Err(e) => {
                ok = false;
                residuals.push(PurifyResidual {
                    category: "cli".to_string(),
                    label: path.file_name().and_then(|n| n.to_str()).unwrap_or(".claude").to_string(),
                    reason: e,
                    hint: "请关闭所有终端里的 claude 会话后重试".to_string(),
                });
            }
        }
    }

    if !marker.assets.is_empty() {
        match recovery::restore_staged(cfg, &cli_dir, marker) {
            Ok(stats) => retained = stats,
            Err(e) => {
                residuals.push(PurifyResidual { category: "cli".into(), label: "工程资产还原".into(),
                    reason: format!("未能完成还原，已保留备份记录：{e}"), hint: staging_dir.display().to_string() });
                return (freed, removed, retained, false);
            }
        }
    }

    if cfg.is_ip_configured() {
        let _ = fs::create_dir_all(&cli_dir);
        let mut prof_cfg = cfg.clone();
        prof_cfg.proxy_port = profile.proxy_port;
        if let Err(reason) = crate::profiles::ensure_profile_cli_settings(&cli_dir, &prof_cfg, profile) {
            ok = false;
            residuals.push(PurifyResidual { category: "cli".into(), label: "终端配置".into(), reason, hint: cli_dir.display().to_string() });
        }
    }

    #[cfg(windows)] match crate::platform::windows::purify_win::remove_credentials(cfg,profile){Ok(n)=>removed=removed.saturating_add(n),Err(e)=>{ok=false;residuals.push(PurifyResidual{category:"keychain".into(),label:"Windows 凭据".into(),reason:e.to_string(),hint:"检查凭据管理器访问权限".into()});}}
    #[cfg(unix)]
    if is_real_home(cfg) {
        for (service, label) in keychain_services_for_profile(cfg, profile) {
            if !keychain_service_exists(&service) {
                continue;
            }
            let mut deleted_any = false;
            for _ in 0..8 {
                let status = Command::new("/usr/bin/security")
                    .args(["delete-generic-password", "-s", &service])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                if status.map(|s| s.success()).unwrap_or(false) {
                    deleted_any = true;
                } else {
                    break;
                }
            }
            if deleted_any {
                removed = removed.saturating_add(1);
            }
            if keychain_service_exists(&service) {
                ok = false;
                residuals.push(PurifyResidual {
                    category: "keychain".to_string(),
                    label,
                    reason: format!("钥匙串条目「{}」未能自动删除（可能钥匙串已锁定）", service),
                    hint: "打开系统「钥匙串访问」，搜索该名称并手动删除".to_string(),
                });
            }
        }
    }

    (freed, removed, retained, ok)
}

#[derive(PartialEq)]
enum Reclaim { Skipped, QueueFailed, Queued, Confirmed, AckFailed }

fn purify_aegis_container(
    cfg: &ShieldConfig,
    profile: &crate::profiles::IdentityProfile,
    allowed_roots: &[PathBuf],
    preserve_bookmarks: bool,
    residuals: &mut Vec<PurifyResidual>,
) -> (u64, u32, String, Reclaim) {
    let mut freed = 0u64;
    let mut removed = 0u32;
    let new_uuid = match rotate_profile_store_uuid(cfg, &profile.id) {
        Ok(u) => u,
        Err(e) => {
            residuals.push(PurifyResidual {
                category: "aegis".into(), label: "Aegis 身份容器轮换".into(),
                reason: e, hint: "请检查空间配置的读写权限".into(),
            });
            return (0, 0, profile.store_uuid.clone(), Reclaim::Skipped);
        }
    };

    let old = &profile.store_uuid;
    let queued = enqueue_pending_webkit_purge(cfg, old);
    let reclaim = if is_real_home(cfg) && run_aegis_headless_purge(cfg, old) {
        removed = removed.saturating_add(1);
        if let Err(e) = remove_pending_webkit_purge(cfg, old) {
            residuals.push(PurifyResidual { category: "aegis".into(), label: "旧容器回执".into(),
                reason: e.to_string(), hint: "请检查回收队列的写入权限".into() });
            Reclaim::AckFailed
        } else { Reclaim::Confirmed }
    } else if let Err(e) = queued {
        residuals.push(PurifyResidual { category: "aegis".into(), label: format!("旧容器 {old}"),
            reason: format!("回收入队失败：{e}"), hint: "请检查回收队列的读写权限，重启后将重试入队".into() });
        Reclaim::QueueFailed
    } else { Reclaim::Queued };

    #[cfg(windows)] let prof_dir=cfg.config_dir.join("aegis/profiles").join(&profile.id);
    #[cfg(unix)] let prof_dir = cfg.home_dir.join("Library/Application Support/Aegis/profiles").join(&profile.id);
    let mut session_files = vec![prof_dir.join("session.json"), prof_dir.join("downloads.json")];
    if profile.is_primary {
        #[cfg(target_os = "macos")]
        if is_real_home(cfg) {
            let _ = std::process::Command::new("/usr/bin/defaults").args(["delete", crate::aegis_install::AEGIS_BUNDLE_ID])
                .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        }
        session_files.push(cfg.home_dir.join("Library/Application Support/Aegis/session.json"));
        #[cfg(unix)]
        session_files.extend(crate::space_purify_scan::aegis_aux_paths(&cfg.home_dir));
    }
    for sp in session_files {
        if fs::symlink_metadata(&sp).is_ok() {
            if let Ok((b, c)) = SafePurifyTarget::resolve(allowed_roots, sp).and_then(|t| t.remove_safely()) {
                freed = freed.saturating_add(b);
                removed = removed.saturating_add(c);
            }
        }
    }

    let store_path = prof_dir.join("store.json");
    if let Ok(sm) = fs::symlink_metadata(&store_path) {
        if preserve_bookmarks && sm.is_file() {
            if let Some(raw) = crate::fs_atomic::read_bounded_string(&store_path, 4 * 1024 * 1024) {
                if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(obj) = val.as_object_mut() {
                        let had_hist = obj.get("history").and_then(|v| v.as_array()).is_some_and(|a| !a.is_empty());
                        obj.insert("history".to_string(), serde_json::Value::Array(Vec::new()));
                        if had_hist {
                            if let Ok(out) = serde_json::to_string_pretty(&val) {
                                let _ = write_atomic(&store_path, out.as_bytes(), 0o600);
                                removed = removed.saturating_add(1);
                            }
                        }
                    }
                }
            }
        } else if let Ok((b, c)) = SafePurifyTarget::resolve(allowed_roots, store_path).and_then(|t| t.remove_safely()) {
            freed = freed.saturating_add(b);
            removed = removed.saturating_add(c);
        }
    }

    (freed, removed, new_uuid, reclaim)
}

fn run_aegis_headless_purge(cfg: &ShieldConfig, old_uuid: &str) -> bool {
    let Some(app_path) = find_aegis_app(cfg) else {
        return false;
    };
    #[cfg(unix)] let bin = app_path.join("Contents/MacOS/Aegis");
    #[cfg(windows)] let bin=app_path;
    if !bin.is_file() {
        return false;
    }
    let Ok(mut child) = Command::new(&bin)
        .args(["--purge-store", old_uuid])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            return status.success();
        }
        thread::sleep(Duration::from_millis(80));
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// Unified FFI action dispatcher mirrored by `claude_shield_purify_json`.
pub fn dispatch_ffi(cfg: &ShieldConfig, action: &str, args: [Option<&str>; 3]) -> Option<String> {
    match action {
        "scan" => serde_json::to_string(&scan_space_traces(cfg, args[0])).ok(),
        "exec" => {
            let parse_flag = |s: Option<&str>| !matches!(s, Some("0") | Some("false"));
            let opts = PurifyOptions {
                profile_id: args[0].unwrap_or("").to_string(),
                preserve_cli_assets: parse_flag(args[1]),
                preserve_aegis_bookmarks: parse_flag(args[2]),
            };
            serde_json::to_string(&execute_space_purify(cfg, &opts)).ok()
        }
        "webkit_queue" => {
            if let Some(done) = args[0] {
                remove_pending_webkit_purge(cfg, done).ok()?;
            }
            serde_json::to_string(&crate::space_purify::read_webkit_queue(cfg).ok()?).ok()
        }
        _ => None,
    }
}

fn residual_hint(category: &str) -> String {
    match category {
        "keychain" => "请打开系统「钥匙串访问」手动删除对应 Claude 条目".to_string(),
        "desktop" => "请确认 Claude 桌面版已完全退出后再次尝试".to_string(),
        "cli" => "请关闭终端中的 claude 进程并检查 ~/.claude 目录权限".to_string(),
        _ => "重启 Aegis 后会自动回收旧容器".to_string(),
    }
}

#[cfg(test)]
pub(crate) use recovery::restore_cli_assets;
