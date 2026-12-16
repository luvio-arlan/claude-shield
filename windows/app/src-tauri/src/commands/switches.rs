use super::{blocking, config, err, Reply};
use claude_shield_core::{
    config::ShieldConfig,
    gate_ipc, node_switch_exec, platform, profiles,
    space_switch::{self, SpaceSwitchOutcome},
};
use std::{fs::File, sync::Mutex};

// Core's route lock protects one phase. Keep this second lock across all phases,
// even if the invoking WebView closes or a second process starts.
pub(super) fn claim(cfg: &ShieldConfig) -> Reply<File> {
    let lock =
        platform::open_private_lock(&cfg.config_dir.join("windows-switch.lock")).map_err(err)?;
    lock.try_lock()
        .map_err(|_| "另一项切换正在进行中，请稍后再试".to_owned())?;
    Ok(lock)
}

pub struct StartupRecovery(pub Mutex<Option<String>>);

pub fn recover_startup(cfg: &ShieldConfig) -> Option<String> {
    recover_with(cfg, |cfg| space_switch::rollback(cfg).message)
}

fn recover_with(
    cfg: &ShieldConfig,
    rollback: impl FnOnce(&ShieldConfig) -> String,
) -> Option<String> {
    if space_switch::load_inflight(cfg).is_none() && node_switch_exec::load_inflight(cfg).is_none()
    {
        return None;
    }
    let _owner = match claim(cfg) {
        Ok(owner) => owner,
        Err(e) => return Some(e),
    };
    let space = space_switch::load_inflight(cfg);
    let node = node_switch_exec::load_inflight(cfg);
    let reason = match (&space, &node) {
        (Some(marker), None) => {
            let active = profiles::active_profile(cfg).id;
            if marker.from_id.is_empty()
                || marker.to_id.is_empty()
                || marker.from_id == marker.to_id
                || (marker.from_id != active && marker.to_id != active)
            {
                return Some("上次空间切换记录与当前空间不符，未自动恢复".into());
            }
            space_switch::PAUSE_REASON
        }
        (None, Some(_)) => node_switch_exec::PAUSE_REASON,
        (None, None) => return None,
        _ => return Some("上次切换记录冲突，无法自动恢复".into()),
    };
    if cfg.gate_enabled {
        crate::watchers::run_autopilot_sync();
        let gate = gate_ipc::query_gate_status_brief(cfg);
        if gate.mode != "paused" {
            let pause = if space.is_some() {
                gate_ipc::send_gate_control(cfg, "pause_switch", Some(space_switch::PAUSE_REASON))
            } else {
                gate_ipc::send_gate_control(
                    cfg,
                    "pause_switch",
                    Some(node_switch_exec::PAUSE_REASON),
                )
            };
            if let Err(e) = pause {
                return Some(format!("未能暂停访问，已保留切换记录：{e}"));
            }
        } else if gate.reason.as_deref() != Some(reason) {
            return Some("断线保护已暂停，保留上次切换记录，请解除暂停后重启应用".into());
        }
    }
    if space.is_some() {
        Some(rollback(cfg))
    } else {
        Some(node_switch_exec::restore(cfg).message)
    }
}

#[tauri::command]
pub fn take_switch_recovery(state: tauri::State<'_, StartupRecovery>) -> Option<String> {
    state.0.lock().ok()?.take()
}

#[tauri::command]
pub async fn switch_space(id: String, from_id: String) -> Reply<SpaceSwitchOutcome> {
    let out = blocking(move || {
        let cfg = config();
        let _owner = claim(&cfg)?;
        if profiles::active_profile(&cfg).id != from_id || id.trim() != id {
            return Err("当前空间已变化，请刷新后再试".into());
        }
        let begin = space_switch::begin(&cfg, &id);
        if !begin.ok || begin.stage != "begun" {
            return Ok::<_, String>(begin);
        }
        let marker = space_switch::load_inflight(&cfg)
            .filter(|m| m.to_id == id && m.from_id == from_id && m.from_id != m.to_id)
            .ok_or("无法确认本次空间切换记录，请重新启动应用检查")?;
        let mut verified = space_switch::verify(&ShieldConfig::load());
        if !verified.ok && space_switch::load_inflight(&cfg).as_ref() == Some(&marker) {
            let rollback = space_switch::rollback(&ShieldConfig::load());
            verified.message = format!("{}。{}", verified.message, rollback.message);
            verified.store = rollback.store;
        }
        Ok(verified)
    })
    .await??;
    crate::watchers::kick(false);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn frontend_marker_matches_core_serialization() {
        let sample = space_switch::SpaceSwitchInflight {
            from_id: "old".into(),
            to_id: "new".into(),
            prev_group: None,
            prev_node: None,
            prev_global: None,
            started_at: 1,
        };
        let fixture = include_str!("../../../src/test/space-switch-inflight.json");
        assert_eq!(
            serde_json::to_value(sample).unwrap(),
            serde_json::from_str::<serde_json::Value>(fixture).unwrap()
        );
    }

    #[test]
    fn recovery_only_claims_orphaned_valid_markers_and_reports_failures() {
        let home = std::env::temp_dir().join(format!("shield-recovery-{}", std::process::id()));
        let mut cfg = ShieldConfig::from_home(home.clone());
        cfg.gate_enabled = false;
        let marker = cfg.config_dir.join("space-switch-inflight.json");
        let owner = claim(&cfg).unwrap();
        assert!(recover_startup(&cfg).is_none());
        fs::write(
            &marker,
            r#"{"from_id":"primary","to_id":"work","started_at":1}"#,
        )
        .unwrap();
        assert!(recover_with(&cfg, |_| panic!()).unwrap().contains("进行中"));
        drop(owner);
        assert_eq!(
            recover_with(&cfg, |_| "恢复失败".into()).as_deref(),
            Some("恢复失败")
        );
        assert!(marker.exists());
        assert_eq!(
            recover_with(&cfg, |cfg| {
                assert!(claim(cfg).is_err());
                fs::remove_file(&marker).unwrap();
                "已恢复".into()
            })
            .as_deref(),
            Some("已恢复")
        );
        assert!(recover_startup(&cfg).is_none());
        fs::write(
            &marker,
            r#"{"from_id":"other","to_id":"work","started_at":1}"#,
        )
        .unwrap();
        assert!(recover_with(&cfg, |_| panic!()).unwrap().contains("不符"));
        fs::remove_dir_all(home).unwrap();
    }
}
