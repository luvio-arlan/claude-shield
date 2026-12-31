//! Save the original CLI before an installation can replace it. A managed
//! wrapper is identified by its generated header, never by a loose substring.
use super::{write_executable, BackupMeta};
use crate::{
    config::ShieldConfig, desktop_locale, detect::find_real_claude_cli,
    setup_scripts::render_cli_wrapper,
};
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub(crate) fn owns_wrapper(path: &Path) -> bool {
    crate::fs_atomic::read_bounded_string(path, 8192).is_some_and(|text| {
        text.starts_with("#!/usr/bin/env bash\n# Claude Shield Managed Wrapper\n")
            && text.contains("claude-shield-core\" exec-cli ")
    })
}

fn stamp(path: &Path) -> io::Result<Option<(u64, u64)>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() || m.is_symlink() => Ok(Some((m.dev(), m.ino()))),
        Ok(_) => Err(io::Error::other("命令行入口不是普通文件或符号链接")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(super) struct Prepared {
    path: PathBuf,
    stamp: Option<(u64, u64)>,
    target: Option<PathBuf>,
}

impl Prepared {
    pub(super) fn install(self, cfg: &ShieldConfig) -> Result<(), String> {
        let real = self
            .target
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|| find_real_claude_cli(&cfg.home_dir))
            .unwrap_or_else(|| "/usr/local/bin/claude".into());
        if stamp(&self.path).map_err(|e| e.to_string())? != self.stamp {
            return Err("安装期间原有 CLI 已发生变化，已保留新文件。".into());
        }
        write_executable(&self.path, &render_cli_wrapper(&real))
    }
}

pub(super) fn prepare(cfg: &ShieldConfig) -> Result<(Prepared, BackupMeta), String> {
    let meta_path = desktop_locale::backup_meta_path(cfg);
    let mut meta = desktop_locale::load_meta_strict(&meta_path)?;
    let bin = cfg.home_dir.join(".local/bin");
    let path = bin.join("claude");
    let backup = bin.join("shield-original-claude");
    let current = stamp(&path).map_err(|e| e.to_string())?;
    let saved = stamp(&backup).map_err(|e| e.to_string())?;
    let mut target = meta.orig_claude_symlink.as_ref().map(|raw| bin.join(raw));
    let collision = "已有 CLI 与备份不一致，已保留两份文件。请检查 ~/.local/bin。";
    if let Some(identity) = current {
        if !owns_wrapper(&path) {
            let details = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if details.is_symlink() {
                let raw = fs::read_link(&path).map_err(|e| e.to_string())?;
                let name = raw
                    .to_str()
                    .ok_or("原有 CLI 链接无法无损备份，已保留原文件。")?;
                if saved.is_some()
                    || meta
                        .orig_claude_symlink
                        .as_ref()
                        .is_some_and(|prev| prev != name)
                {
                    return Err(collision.into());
                }
                meta.orig_claude_symlink = Some(name.to_owned());
                desktop_locale::save_meta(&meta_path, &meta)?;
                target = Some(bin.join(raw));
            } else {
                if target.is_some() || saved.is_some_and(|prior| prior != identity) {
                    return Err(collision.into());
                }
                // A hard link publishes the backup without first removing the user's executable.
                // A retry after interruption can recognize the same inode.
                if saved.is_none() {
                    fs::hard_link(&path, &backup)
                        .map_err(|e| format!("无法安全备份原有 CLI：{e}"))?;
                }
                target = Some(backup);
            }
        }
    }
    Ok((
        Prepared {
            path,
            stamp: current,
            target,
        },
        meta,
    ))
}
