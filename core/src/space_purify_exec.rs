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
use crate::desktop_locale::ensure_desktop_locale_pin;
use crate::fs_atomic::{ensure_dir_private, write_atomic};
use crate::gate_ipc::send_gate_control;
use crate::profiles::{load_profiles, rotate_profile_store_uuid};
use crate::shield_events::{self, now_ts};
use crate::space_purify::{
    allowed_roots_for_profile, claude_json_backup_paths, enqueue_pending_webkit_purge,
    primary_cli_aux_paths, remove_pending_webkit_purge, scoped_cli_cache_entries,
    PurifyExecutionReport, PurifyInflightMarker, PurifyOptions, PurifyResidual, PurifyStepResult,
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

pub fn load_inflight(cfg: &ShieldConfig) -> Option<PurifyInflightMarker> {
    let raw = fs::read_to_string(cfg.config_dir.join(PURIFY_INFLIGHT_FILE)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn clear_inflight(cfg: &ShieldConfig) {
    let path = cfg.config_dir.join(PURIFY_INFLIGHT_FILE);
    if let Ok(target) = SafePurifyTarget::resolve(std::slice::from_ref(&cfg.config_dir), path) {
        let _ = target.remove_safely();
    }
}

fn preflight_failure(id: &str, name: &str, stage: &str, message: String, mut steps: Vec<PurifyStepResult>) -> PurifyExecutionReport {
    steps.push(PurifyStepResult { id: stage.into(), title: "净尘已取消".into(), detail: message.clone(), ..Default::default() });
    PurifyExecutionReport {
        profile_id: id.into(), profile_name: name.into(), steps,
        residuals: vec![PurifyResidual { category: stage.into(), label: name.into(), reason: message.clone(), hint: "排除问题后重试".into() }],
        summary: message, ..Default::default()
    }
}

pub fn execute_space_purify(cfg: &ShieldConfig, opts: &PurifyOptions) -> PurifyExecutionReport {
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
    let marker = PurifyInflightMarker {
        profile_id: profile.id.clone(),
        started_at: now_ts(),
        previous_expected_ip: profile.expected_ip.clone(),
        old_store_uuid: profile.store_uuid.clone(),
    };
    let written = ensure_dir_private(&cfg.config_dir).and_then(|()| {
        write_atomic(&cfg.config_dir.join(PURIFY_INFLIGHT_FILE), &serde_json::to_vec(&marker)?, 0o600)
    });
    if let Err(e) = written {
        return preflight_failure(&profile.id, &profile.name, "gate", format!("无法记录净尘状态：{e}"), steps);
    }
    let needs_quiescence = is_real_home(cfg) && (is_active_space || profile.is_primary);
    let gate_paused = if needs_quiescence {
        let running = crate::gate_ipc::query_gate_status_brief(cfg).running;
        match send_gate_control(cfg, "pause", Some(PAUSE_REASON)) {
            Ok(_) => true,
            Err(e) if running => {
                clear_inflight(cfg);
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
            if gate_paused { let _ = send_gate_control(cfg, "trip", Some(PAUSE_REASON)); }
            clear_inflight(cfg);
            return preflight_failure(&profile.id, &profile.name, "processes", "仍有运行中的旧会话进程".into(), steps);
        }
        stopped
    } else {
        0
    };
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
        let _ = ensure_desktop_locale_pin(cfg);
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
    let (cli_freed, cli_removed, preserved_assets, cli_ok) = purify_cli_and_keychain(
        cfg,
        &profile,
        &allowed_roots,
        opts.preserve_cli_assets,
        &mut residuals,
    );
    total_freed = total_freed.saturating_add(cli_freed);
    total_removed = total_removed.saturating_add(cli_removed);
    let cli_detail = if !preserved_assets.is_empty() {
        format!(
            "已清除 {} 项终端身份与凭据，完好保留 {}",
            cli_removed,
            preserved_assets.join("、")
        )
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
    let (aegis_freed, aegis_removed, new_store_uuid, webkit_purged_immediately, aegis_ok) =
        purify_aegis_container(
            cfg,
            &profile,
            &allowed_roots,
            opts.preserve_aegis_bookmarks,
            &mut residuals,
        );
    total_freed = total_freed.saturating_add(aegis_freed);
    total_removed = total_removed.saturating_add(aegis_removed);
    let aegis_detail = if !aegis_ok {
        "未能换发新容器，旧容器已保留".into()
    } else if webkit_purged_immediately {
        format!(
            "已签发新容器 {}，旧容器 {} 已即刻销毁",
            short_uuid(&new_store_uuid),
            short_uuid(&profile.store_uuid)
        )
    } else {
        format!(
            "已签发全新容器 {}（物理隔离即刻生效，旧容器已入队回收）",
            short_uuid(&new_store_uuid)
        )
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
    crate::purify_history::record_purify_event(cfg, &profile.id, &profile.name, &profile.expected_ip);
    invalidate_verified_exit_lease(cfg);
    // Convert paused:space_purify -> tripped_drift BEFORE clearing inflight so the gate stays
    // fail-closed until a verified exit passes, yet can never remain permanently wedged on CLI/wizard/close.
    if gate_paused {
        let _ = send_gate_control(cfg, "trip", Some("space_purify_done"));
    }
    clear_inflight(cfg);

    let post_scan = scan_space_traces(cfg, Some(&profile.id));
    if post_scan.risk_grade == "unknown" {
        residuals.push(PurifyResidual { category: "verify".into(), label: profile.name.clone(),
            reason: post_scan.headline.clone(), hint: "请检查身份空间配置".into() });
    }
    for cat in &post_scan.categories {
        for item in &cat.items {
            if !residuals.iter().any(|r| r.label == item.label) {
                residuals.push(PurifyResidual {
                    category: cat.id.clone(),
                    label: item.label.clone(),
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
        format!("「{}」已完成部分清理，仍有 {} 项受权限限制未清除", profile.name, residuals.len())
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
    let desktop_pids = crate::proc_audit::find_all_claude_desktop_bundle_pids();
    let cli_pids = crate::proc_audit::inspect_claude_processes(cfg.client_proxy_port()).active_cli_pids;
    let aegis_was_running = is_aegis_running(cfg);

    if aegis_was_running {
        let _ = Command::new("/usr/bin/killall").args(["-TERM", "Aegis"]).output();
        signaled += 1;
    }
    for pid in &desktop_pids {
        let _ = Command::new("/bin/kill").args(["-TERM", pid]).output();
        signaled += 1;
    }
    for pid in &cli_pids {
        let _ = Command::new("/bin/kill").args(["-TERM", pid]).output();
        signaled += 1;
    }

    if signaled > 0 {
        extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        let deadline = Instant::now() + Duration::from_millis(2500);
        while Instant::now() < deadline {
            let desktop_alive = !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty();
            let cli_alive = cli_pids
                .iter()
                .filter_map(|p| p.parse::<i32>().ok())
                .any(|p| unsafe { kill(p, 0) } == 0);
            if !desktop_alive && !cli_alive && !is_aegis_running(cfg) {
                break;
            }
            thread::sleep(Duration::from_millis(120));
        }
        if !crate::proc_audit::find_all_claude_desktop_bundle_pids().is_empty() {
            crate::guard::kill_claude_desktop();
        }
        if !cli_pids.is_empty() {
            let still_cli: Vec<String> = cli_pids
                .into_iter()
                .filter(|p| p.parse::<i32>().map(|pid| unsafe { kill(pid, 0) } == 0).unwrap_or(false))
                .collect();
            if !still_cli.is_empty() {
                let _ = crate::proc_audit::kill_live_claude_pids(&still_cli);
            }
        }
        if is_aegis_running(cfg) {
            let _ = Command::new("/usr/bin/killall").args(["-KILL", "Aegis"]).output();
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

    let mut targets = vec![desktop_dir_for_profile(cfg, profile)];
    if profile.is_primary {
        targets.extend(primary_desktop_aux_paths(&cfg.home_dir));
    }
    for path in targets {
        if fs::symlink_metadata(&path).is_err() {
            continue;
        }
        match SafePurifyTarget::resolve(allowed_roots, path.clone())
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

pub(crate) fn stage_cli_assets(cli_dir: &Path, staging_dir: &Path, preserved: &mut Vec<String>) -> std::io::Result<()> {
    for (name, directory) in PRESERVABLE_CLI_FILES.iter().map(|n| (*n, false))
        .chain(PRESERVABLE_CLI_DIRS.iter().map(|n| (*n, true))) {
        let src = cli_dir.join(name);
        let meta = match fs::symlink_metadata(&src) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if !(directory && meta.is_dir() || !directory && meta.is_file()) { continue; }
        if preserved.is_empty() {
            fs::create_dir(staging_dir)?;
            ensure_dir_private(staging_dir)?;
        }
        if directory {
            copy_dir_non_symlink(&src, &staging_dir.join(name))?;
            preserved.push(format!("{name}/"));
        } else {
            fs::copy(src, staging_dir.join(name))?;
            preserved.push(name.to_string());
        }
    }
    Ok(())
}

pub(crate) fn restore_cli_assets(cli_dir: &Path, staging_dir: &Path, preserved: &[String]) -> std::io::Result<()> {
    fs::create_dir_all(cli_dir)?;
    for asset in preserved {
        let name = asset.trim_end_matches('/');
        let src = staging_dir.join(name);
        if asset.ends_with('/') { copy_dir_non_symlink(&src, &cli_dir.join(name))?; }
        else { fs::copy(src, cli_dir.join(name))?; }
    }
    Ok(())
}

fn purify_cli_and_keychain(
    cfg: &ShieldConfig,
    profile: &crate::profiles::IdentityProfile,
    allowed_roots: &[PathBuf],
    preserve_assets: bool,
    residuals: &mut Vec<PurifyResidual>,
) -> (u64, u32, Vec<String>, bool) {
    let mut freed = 0u64;
    let mut removed = 0u32;
    let mut preserved = Vec::new();
    let mut ok = true;
    let cli_dir = cli_dir_for_profile(cfg, profile);

    // 1. Stage preservable engineering assets (strictly non-identity files/dirs)
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let staging_dir = cfg.config_dir.join(format!("purify-staging-{}-{}-{nanos}", now_ts(), std::process::id()));
    #[cfg(windows)] if cli_dir.ancestors().chain(staging_dir.ancestors()).any(crate::platform::windows::fs_win::is_reparse_point){
        residuals.push(PurifyResidual{category:"cli".into(),label:"命令行资产目录".into(),reason:"目标路径包含重解析点".into(),hint:"请检查目录指向后重试".into()});return (0,0,preserved,false);
    }
    if preserve_assets {
        if let Err(e) = stage_cli_assets(&cli_dir, &staging_dir, &mut preserved) {
            residuals.push(PurifyResidual { category: "cli".into(), label: "工程资产备份".into(),
                reason: format!("无法备份，已保留原目录：{e}"), hint: cli_dir.display().to_string() });
            return (0, 0, preserved, false);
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
        match SafePurifyTarget::resolve(allowed_roots, path.clone())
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

    // 3. Restore clean engineering assets & drop staging folder
    if !preserved.is_empty() {
        if ok {
            ok = restore_cli_assets(&cli_dir, &staging_dir, &preserved).is_ok();
        }
        if !ok {
            residuals.push(PurifyResidual { category: "cli".into(), label: "工程资产还原".into(),
                reason: "未能完整还原，备份仍保留".into(), hint: staging_dir.display().to_string() });
            return (freed, removed, preserved, false);
        }
        if let Ok(t) = SafePurifyTarget::resolve(std::slice::from_ref(&cfg.config_dir), staging_dir) {
            let _ = t.remove_safely();
        }
    }

    // 3b. Re-apply Claude Shield's clean Seatbelt sandbox & proxy hardening (zero old identity/tokens)
    // so defenses never regress to yellow after purification.
    if cfg.is_ip_configured() {
        let _ = fs::create_dir_all(&cli_dir);
        if let Err(reason) = crate::profiles::ensure_profile_cli_settings(&cli_dir, cfg, profile) {
            ok = false;
            residuals.push(PurifyResidual { category: "cli".into(), label: "终端配置".into(), reason, hint: cli_dir.display().to_string() });
        }
    }

    // 4. Delete scoped macOS Keychain credentials (hermetic guard: real home only)
    #[cfg(windows)] match crate::platform::windows::purify_win::remove_credentials(cfg,profile){Ok(n)=>removed=removed.saturating_add(n),Err(e)=>{ok=false;residuals.push(PurifyResidual{category:"keychain".into(),label:"Windows 凭据".into(),reason:e.to_string(),hint:"检查凭据管理器访问权限".into()});}}
    #[cfg(unix)]
    if is_real_home(cfg) {
        for (service, label) in keychain_services_for_profile(cfg, profile) {
            if !keychain_service_exists(&service) {
                continue;
            }
            // Loop bounded at 8 in case multiple matching keychain accounts share one service name.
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

    (freed, removed, preserved, ok)
}

fn purify_aegis_container(
    cfg: &ShieldConfig,
    profile: &crate::profiles::IdentityProfile,
    allowed_roots: &[PathBuf],
    preserve_bookmarks: bool,
    residuals: &mut Vec<PurifyResidual>,
) -> (u64, u32, String, bool, bool) {
    let mut freed = 0u64;
    let mut removed = 0u32;
    let mut ok = true;

    // 1. Rotate store_uuid immediately so the next Aegis launch opens a 100% virgin WKWebsiteDataStore
    let new_uuid = match rotate_profile_store_uuid(cfg, &profile.id) {
        Ok(u) => u,
        Err(e) => {
            ok = false;
            residuals.push(PurifyResidual {
                category: "aegis".to_string(),
                label: "Aegis 身份容器轮换".to_string(),
                reason: e,
                hint: "检查 ~/.config/claude-guard/profiles.json 读写权限".to_string(),
            });
            profile.store_uuid.clone()
        }
    };

    // 2. Enqueue old store_uuid for WebKit reclamation and try immediate headless Aegis purge
    if !ok { return (freed, removed, new_uuid, false, false); }
    enqueue_pending_webkit_purge(cfg, &profile.store_uuid);
    let webkit_purged_immediately = if is_real_home(cfg) {
        run_aegis_headless_purge(cfg, &profile.store_uuid)
    } else {
        false
    };
    if webkit_purged_immediately {
        remove_pending_webkit_purge(cfg, &profile.store_uuid);
        removed = removed.saturating_add(1);
    }

    // 3. Remove Aegis session tabs & scrub history (optionally preserving bookmarks)
    #[cfg(windows)] let prof_dir=cfg.config_dir.join("aegis/profiles").join(&profile.id);
    #[cfg(unix)] let prof_dir = cfg
        .home_dir
        .join("Library/Application Support/Aegis/profiles")
        .join(&profile.id);
    let mut session_files = vec![prof_dir.join("session.json"), prof_dir.join("downloads.json")];
    if profile.is_primary {
        session_files.push(cfg.home_dir.join("Library/Application Support/Aegis/session.json"));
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
    if store_path.is_file() {
        if preserve_bookmarks {
            if let Ok(raw) = fs::read_to_string(&store_path) {
                if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(obj) = val.as_object_mut() {
                        let had_hist = obj
                            .get("history")
                            .and_then(|v| v.as_array())
                            .map(|a| !a.is_empty())
                            .unwrap_or(false);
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
        } else if let Ok((b, c)) =
            SafePurifyTarget::resolve(allowed_roots, store_path).and_then(|t| t.remove_safely())
        {
            freed = freed.saturating_add(b);
            removed = removed.saturating_add(c);
        }
    }

    (freed, removed, new_uuid, webkit_purged_immediately, ok)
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

fn copy_dir_non_symlink(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(windows)] if src.ancestors().chain(dst.ancestors()).any(crate::platform::windows::fs_win::is_reparse_point){return Err(std::io::Error::other("资产目录包含重解析点"));}
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let p = entry.path();
        let meta = fs::symlink_metadata(&p)?;
        #[cfg(windows)] if crate::platform::windows::fs_win::is_reparse_point(&p){return Err(std::io::Error::other("工程资产包含重解析点"));}
        if meta.file_type().is_symlink() {
            continue;
        }
        let target = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_non_symlink(&p, &target)?;
        } else if meta.is_file() {
            fs::copy(&p, &target)?;
        }
    }
    Ok(())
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
                remove_pending_webkit_purge(cfg, done);
            }
            serde_json::to_string(&crate::space_purify::load_pending_webkit_purges(cfg)).ok()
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
