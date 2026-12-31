//! Login and patrol jobs shared by initial setup and individual preference changes.
use crate::{
    config::ShieldConfig, guard::current_uid, setup_scripts::render_patrol_plist,
    uninstall::remove_launch_agent,
};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};

pub(super) fn install_launch_agent(cfg: &ShieldConfig, plist_path: &Path, content: &str) -> bool {
    if crate::fs_atomic::write_atomic(plist_path, content.as_bytes(), 0o644).is_err() {
        return false;
    }
    if !crate::aegis_install::is_real_home(cfg) {
        return true;
    }
    let gui = format!("gui/{}", current_uid());
    let _ = Command::new("/bin/launchctl")
        .arg("bootout")
        .arg(&gui)
        .arg(plist_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    Command::new("/bin/launchctl")
        .arg("bootstrap")
        .arg(&gui)
        .arg(plist_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub(super) fn set_daily_patrol(cfg: &ShieldConfig, enabled: bool) -> Result<String, String> {
    let dir = cfg.home_dir.join("Library/LaunchAgents");
    let plist = dir.join("com.local.claude.shield.patrol.plist");
    let previous = match crate::fs_atomic::read_bounded_regular_file_io(&plist, 1024 * 1024) {
        Ok(data) => Some(String::from_utf8(data).map_err(|_| "无法读取原有定时巡检配置。")?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("无法读取定时巡检配置：{e}")),
    };
    if !enabled {
        if previous.is_some() && !remove_launch_agent(cfg, &plist) {
            return Err("无法移除定时巡检，请检查登录项设置。".into());
        }
        return Ok("已关闭每日自动巡检".into());
    }
    let core = cfg.home_dir.join(".local/bin/claude-shield-core");
    if !core.is_file() {
        return Err("找不到本地巡检程序，请重新运行设置向导。".into());
    }
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建登录项目录：{e}"))?;
    let log = cfg.config_dir.join("patrol.log");
    let xml = render_patrol_plist(&core.to_string_lossy(), &log.to_string_lossy());
    if !install_launch_agent(cfg, &plist, &xml) {
        if let Some(contents) = previous {
            if !install_launch_agent(cfg, &plist, &contents) {
                return Err(
                    "定时巡检未能注册，原有任务也未能恢复。请检查登录项权限并重试。".into(),
                );
            }
        } else if crate::fs_atomic::read_bounded_string(&plist, 1024 * 1024).as_ref() == Some(&xml)
        {
            remove_launch_agent(cfg, &plist);
        }
        return Err("未能注册定时巡检，请检查登录项权限并重试。".into());
    }
    Ok("已开启每日 09:30 自动巡检".into())
}
