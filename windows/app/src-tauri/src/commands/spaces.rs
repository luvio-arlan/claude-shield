use super::{blocking, config, err, Reply};
use claude_shield_core::{
    profiles::*, space_exit, space_purify::*, space_purify_exec, space_purify_scan,
};

#[tauri::command]
pub async fn get_profiles() -> Reply<ProfileStoreSnapshot> {
    blocking(|| load_profiles(&config())).await
}
#[tauri::command(rename_all = "snake_case")]
#[allow(clippy::too_many_arguments)] // Top-level bridge keys are part of the IPC contract.
pub async fn upsert_profile(
    id: Option<String>,
    name: String,
    color: String,
    expected_ip: String,
    proxy_port: u16,
    target_tz: String,
    mihomo_group: Option<String>,
    mihomo_node: Option<String>,
) -> Reply<ProfileActionOutcome> {
    let out = blocking(move || {
        let cfg = config();
        if let Err(message) = space_exit::guard_upsert(&cfg, id.as_deref(), &expected_ip) {
            return ProfileActionOutcome {
                ok: false,
                message,
                store: load_profiles(&cfg),
            };
        }
        claude_shield_core::profiles::upsert_profile(
            &cfg,
            ProfileUpsertInput {
                id,
                name,
                color,
                expected_ip,
                proxy_port,
                target_tz,
                mihomo_group,
                mihomo_node,
            },
        )
    })
    .await?;
    if out.ok {
        crate::watchers::kick(false);
    }
    Ok(out)
}
#[tauri::command]
pub async fn switch_profile(id: String) -> Reply<ProfileActionOutcome> {
    let out = blocking(move || switch_active_profile(&config(), &id)).await?;
    if out.ok {
        crate::watchers::kick(true);
    }
    Ok(out)
}
#[tauri::command]
pub async fn delete_profile(id: String) -> Reply<ProfileActionOutcome> {
    let out = blocking(move || claude_shield_core::profiles::delete_profile(&config(), &id)).await?;
    if out.ok {
        crate::watchers::kick(true);
    }
    Ok(out)
}
#[tauri::command]
pub async fn space_action(
    action: String,
    a: Option<String>,
    b: Option<String>,
    c: Option<String>,
    d: Option<String>,
) -> Reply<serde_json::Value> {
    let should_kick = matches!(action.as_str(), "begin" | "verify" | "rollback");
    let json = blocking(move || {
        space_exit::dispatch(
            &config(),
            &action,
            [a.as_deref(), b.as_deref(), c.as_deref(), d.as_deref()],
        )
    })
    .await?
    .ok_or("无效的空间操作")?;
    if should_kick {
        crate::watchers::kick(true);
    }
    serde_json::from_str(&json).map_err(err)
}
#[tauri::command(rename_all = "snake_case")]
pub async fn purify_scan(profile_id: Option<String>) -> Reply<PurifyScanReport> {
    blocking(move || space_purify_scan::scan_space_traces(&config(), profile_id.as_deref())).await
}
#[tauri::command(rename_all = "snake_case")]
pub async fn purify_execute(
    profile_id: Option<String>,
    preserve_cli_assets: bool,
    preserve_aegis_bookmarks: bool,
) -> Reply<PurifyExecutionReport> {
    let report = blocking(move || {
        space_purify_exec::execute_space_purify(
            &config(),
            &PurifyOptions {
                profile_id: profile_id.unwrap_or_default(),
                preserve_cli_assets,
                preserve_aegis_bookmarks,
            },
        )
    })
    .await?;
    crate::watchers::kick(false);
    Ok(report)
}
