use super::*;
use crate::space_purify::{is_valid_uuid, PurifyPhase};
use std::io::{self, Read};

pub(super) fn try_lock(cfg: &ShieldConfig) -> io::Result<Option<crate::platform::OperationLock>> {
    let lock = crate::platform::open_private_lock(&cfg.config_dir.join("purify.lock"))?;
    match crate::platform::OperationLock::try_acquire(lock) {
        Ok(guard) => Ok(Some(guard)),
        Err(fs::TryLockError::WouldBlock) => Ok(None),
        Err(fs::TryLockError::Error(e)) => Err(e),
    }
}

fn read_marker(cfg: &ShieldConfig) -> io::Result<Option<PurifyInflightMarker>> {
    let path = cfg.config_dir.join(PURIFY_INFLIGHT_FILE);
    match crate::fs_atomic::read_bounded_regular_file_io(&path, 256 * 1024) {
        Ok(raw) => Ok(Some(serde_json::from_slice(&raw)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn load_inflight(cfg: &ShieldConfig) -> Option<PurifyInflightMarker> {
    read_marker(cfg).ok().flatten()
}

pub(super) fn save_marker(
    cfg: &ShieldConfig,
    marker: &mut PurifyInflightMarker,
    phase: PurifyPhase,
) -> io::Result<()> {
    marker.phase = phase;
    write_atomic(
        &cfg.config_dir.join(PURIFY_INFLIGHT_FILE),
        &serde_json::to_vec(marker)?,
        0o600,
    )
}

fn remove_private(cfg: &ShieldConfig, path: PathBuf) -> io::Result<()> {
    SafePurifyTarget::resolve(std::slice::from_ref(&cfg.config_dir), path)
        .and_then(|target| target.remove_safely())
        .map(|_| ())
        .map_err(io::Error::other)
}

pub(super) fn clear_inflight(cfg: &ShieldConfig) -> io::Result<()> {
    remove_private(cfg, cfg.config_dir.join(PURIFY_INFLIGHT_FILE))
}

fn staging_dir(cfg: &ShieldConfig, marker: &PurifyInflightMarker) -> io::Result<PathBuf> {
    let valid = marker
        .staging_name
        .strip_prefix("purify-staging-")
        .is_some_and(|tail| {
            !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit() || b == b'-')
        });
    if !valid {
        return Err(io::Error::other("净尘备份位置无效"));
    }
    Ok(cfg.config_dir.join(&marker.staging_name))
}

fn check_dir(dir: &Path) -> io::Result<()> {
    #[cfg(windows)]
    if dir
        .ancestors()
        .any(crate::platform::windows::fs_win::is_reparse_point)
    {
        return Err(io::Error::other("目录包含重解析点"));
    }
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() => Ok(()),
        Ok(_) => Err(io::Error::other(format!("目录已被替换：{}", dir.display()))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[derive(Default)]
pub(crate) struct AssetStats {
    pub bytes: u64,
    pub entries: u32,
}

fn identical(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut left, mut right) = (fs::File::open(a)?, fs::File::open(b)?);
    if left.metadata()?.len() != right.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = ([0u8; 16384], [0u8; 16384]);
    loop {
        let n = left.read(&mut x)?;
        if n == 0 {
            return Ok(right.read(&mut y)? == 0);
        }
        right.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}

fn is_cross_device_link_err(e: &io::Error) -> bool {
    if matches!(e.kind(), io::ErrorKind::CrossesDevices | io::ErrorKind::Unsupported) {
        return true;
    }
    #[cfg(windows)]
    if e.raw_os_error() == Some(17) {
        return true;
    }
    #[cfg(unix)]
    if e.raw_os_error() == Some(libc::EXDEV) {
        return true;
    }
    false
}

fn copy_asset(src: &Path, dst: &Path, restore: bool, stats: &mut AssetStats) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    #[cfg(windows)]
    if [src, dst]
        .into_iter()
        .any(crate::platform::windows::fs_win::is_reparse_point)
    {
        return Err(io::Error::other("工程资产包含重解析点"));
    }
    if meta.is_dir() {
        check_dir(dst)?;
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_asset(&entry.path(), &dst.join(entry.file_name()), restore, stats)?;
        }
    } else if meta.is_file() {
        if restore {
            // Publish a complete file without replacing a user's newer edit after a crash.
            // Fall back to atomic cross-device copy when staging & target reside on different volumes.
            let link_res = match fs::hard_link(src, dst) {
                Err(e) if is_cross_device_link_err(&e) => crate::fs_atomic::copy_file_exclusive(src, dst),
                other => other,
            };
            match link_res {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    if !fs::symlink_metadata(dst)?.is_file() || !identical(src, dst)? {
                        return Err(io::Error::other(format!("已有不同内容：{}", dst.display())));
                    }
                }
                Err(e) => return Err(e),
            }
        } else {
            // Copy through explicit FDs so read-only source files (0444) can be synced before restoring permissions.
            let mut src_f = fs::File::open(src)?;
            let mut dst_f = fs::OpenOptions::new().write(true).create_new(true).open(dst)?;
            io::copy(&mut src_f, &mut dst_f)?;
            dst_f.sync_all()?;
            let _ = dst_f.set_permissions(meta.permissions());
        }
        stats.bytes = stats.bytes.saturating_add(meta.len());
    } else if restore {
        return Err(io::Error::other("备份中有不支持的文件类型"));
    } else {
        return Ok(());
    }
    stats.entries = stats.entries.saturating_add(1);
    Ok(())
}

pub(crate) fn stage_cli_assets(
    cli_dir: &Path,
    staging: &Path,
    assets: &mut Vec<String>,
) -> io::Result<AssetStats> {
    check_dir(cli_dir)?;
    let mut stats = AssetStats::default();
    for (name, directory) in PRESERVABLE_CLI_FILES
        .iter()
        .map(|n| (*n, false))
        .chain(PRESERVABLE_CLI_DIRS.iter().map(|n| (*n, true)))
    {
        let src = cli_dir.join(name);
        let meta = match fs::symlink_metadata(&src) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if !(directory && meta.is_dir() || !directory && meta.is_file()) {
            continue;
        }
        if assets.is_empty() {
            fs::create_dir(staging)?;
            ensure_dir_private(staging)?;
        }
        copy_asset(&src, &staging.join(name), false, &mut stats)?;
        assets.push(if directory {
            format!("{name}/")
        } else {
            name.to_string()
        });
    }
    Ok(stats)
}

pub(crate) fn restore_cli_assets(
    cli_dir: &Path,
    staging: &Path,
    assets: &[String],
) -> io::Result<AssetStats> {
    check_dir(staging)?;
    check_dir(cli_dir)?;
    fs::create_dir_all(cli_dir)?;
    let mut stats = AssetStats::default();
    for asset in assets {
        let name = asset.strip_suffix('/').unwrap_or(asset);
        let directory = name != asset;
        if !(directory && PRESERVABLE_CLI_DIRS.contains(&name)
            || !directory && PRESERVABLE_CLI_FILES.contains(&name))
        {
            return Err(io::Error::other("备份项目名称无效"));
        }
        let src = staging.join(name);
        if fs::symlink_metadata(&src)?.is_dir() != directory {
            return Err(io::Error::other("备份项目类型不符"));
        }
        copy_asset(&src, &cli_dir.join(name), true, &mut stats)?;
    }
    Ok(stats)
}

pub(super) fn restore_staged(
    cfg: &ShieldConfig,
    cli: &Path,
    marker: &mut PurifyInflightMarker,
) -> io::Result<AssetStats> {
    let staging = staging_dir(cfg, marker)?;
    if marker.assets.is_empty() {
        return Err(io::Error::other("缺少备份清单"));
    }
    save_marker(cfg, marker, PurifyPhase::Restoring)?;
    let stats = restore_cli_assets(cli, &staging, &marker.assets)?;
    save_marker(cfg, marker, PurifyPhase::Restored)?;
    remove_private(cfg, staging)?;
    Ok(stats)
}

fn reconcile(cfg: &ShieldConfig, marker: &mut PurifyInflightMarker) -> io::Result<()> {
    match marker.phase {
        PurifyPhase::Legacy => {
            for entry in fs::read_dir(&cfg.config_dir)? {
                let entry = entry?;
                if entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("purify-staging-")
                {
                    return Err(io::Error::other(format!(
                        "旧版备份归属不明，请手动核对 {}",
                        entry.path().display()
                    )));
                }
            }
        }
        PurifyPhase::Staged | PurifyPhase::Restoring => {
            if marker.profile_id.trim().is_empty() {
                return Err(io::Error::other("缺少空间编号"));
            }
            let profile = try_resolve_target_profile(cfg, Some(&marker.profile_id))
                .map_err(io::Error::other)?;
            let cli = cli_dir_for_profile(cfg, &profile);
            SafePurifyTarget::resolve(&allowed_roots_for_profile(cfg, &profile), cli.clone())
                .map_err(io::Error::other)?;
            restore_staged(cfg, &cli, marker)?;
        }
        PurifyPhase::Restored => remove_private(cfg, staging_dir(cfg, marker)?)?,
        PurifyPhase::Preparing | PurifyPhase::Staging => {
            if !marker.staging_name.is_empty() {
                if let Ok(dir) = staging_dir(cfg, marker) {
                    let _ = remove_private(cfg, dir);
                }
            }
        }
        PurifyPhase::Rotating => {
            let store = crate::profiles::load_profiles_strict(cfg).map_err(io::Error::other)?;
            let id = &marker.old_store_uuid;
            let current = store
                .profiles
                .iter()
                .find(|p| p.id == marker.profile_id)
                .ok_or_else(|| io::Error::other("原空间不存在，无法核对旧容器"))?;
            if !is_valid_uuid(&current.store_uuid) {
                return Err(io::Error::other("当前容器编号无效"));
            }
            if !store
                .profiles
                .iter()
                .any(|p| p.store_uuid.eq_ignore_ascii_case(id))
            {
                enqueue_pending_webkit_purge(cfg, id)?;
            }
        }
    }
    clear_inflight(cfg)
}

// The caller holds the purge lock across reconciliation and the conditional gate transition.
pub(super) fn recover_locked(cfg: &ShieldConfig) -> Result<bool, String> {
    let Some(mut marker) = read_marker(cfg).map_err(|e| format!("无法读取净尘记录：{e}"))?
    else {
        return Ok(false);
    };
    reconcile(cfg, &mut marker).map_err(|e| {
        format!(
            "净尘恢复未完成：{e}。请检查 {}",
            cfg.config_dir.join(&marker.staging_name).display()
        )
    })?;
    invalidate_verified_exit_lease(cfg);
    Ok(true)
}

pub(crate) fn recover_interrupted(cfg: &ShieldConfig, gate_running: bool) -> Result<bool, String> {
    if !cfg
        .config_dir
        .join(PURIFY_INFLIGHT_FILE)
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        if !gate_running {
            return Ok(false);
        }
        let st = crate::gate_ipc::query_gate_status_brief(cfg);
        if st.mode != "paused" || st.reason.as_deref() != Some(PAUSE_REASON) {
            return Ok(false);
        }
    }
    let _route = crate::space_switch::acquire_route_op_lock(cfg)?;
    let Some(_lock) = try_lock(cfg).map_err(|e| format!("无法锁定净尘记录：{e}"))? else {
        return Ok(false);
    };
    let recovered = recover_locked(cfg)?;
    if gate_running {
        let st = crate::gate_ipc::query_gate_status_brief(cfg);
        if st.mode == "paused" && st.reason.as_deref() == Some(PAUSE_REASON) {
            send_gate_control(cfg, "trip_switch", Some(PAUSE_REASON))?;
            return Ok(true);
        }
    }
    Ok(recovered)
}
