use super::{blocking, config, err, Reply};
use claude_shield_core::{
    mihomo_ctl, node_switch, node_switch_exec, phone_check, shield_events, space_switch,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[tauri::command(rename_all = "snake_case")]
pub async fn get_events(since_ts: i64) -> Reply<Vec<shield_events::ShieldEvent>> {
    blocking(move || {
        let cfg = config();
        shield_events::flush(&cfg);
        shield_events::load_events(&cfg, since_ts)
    })
    .await
}
#[tauri::command]
pub async fn get_events_weekly_summary() -> Reply<shield_events::ShieldEventsWeeklySummary> {
    blocking(|| {
        let cfg = config();
        shield_events::flush(&cfg);
        shield_events::weekly_summary(&cfg)
    })
    .await
}
#[tauri::command]
pub async fn start_phone_check() -> Reply<phone_check::PhoneCheckSession> {
    blocking(|| phone_check::start(&config())).await
}
#[tauri::command]
pub fn get_phone_check_status() -> phone_check::PhoneCheckSession {
    phone_check::snapshot()
}
#[tauri::command]
pub fn stop_phone_check() {
    phone_check::stop()
}
#[tauri::command]
pub async fn mihomo_request(
    method: String,
    path: String,
    body: Option<String>,
) -> Reply<mihomo_ctl::MihomoResponse> {
    blocking(move || {
        let cfg = config();
        let _owner = if method == "GET" {
            None
        } else {
            Some(super::switches::claim(&cfg)?)
        };
        Ok::<_, String>(mihomo_ctl::request(&cfg, &method, &path, body.as_deref()))
    })
    .await?
}
#[tauri::command]
pub async fn get_mihomo_selections() -> Reply<BTreeMap<String, String>> {
    #[derive(Deserialize)]
    struct Proxy {
        now: Option<String>,
    }
    #[derive(Deserialize)]
    struct Snapshot {
        proxies: BTreeMap<String, Proxy>,
    }
    let response = mihomo_request("GET".into(), "/proxies".into(), None).await?;
    if !response.ok {
        return Err(response.error.unwrap_or_else(|| "无法读取代理节点".into()));
    }
    let snapshot: Snapshot = serde_json::from_str(&response.body).map_err(err)?;
    Ok(snapshot
        .proxies
        .into_iter()
        .filter_map(|(group, p)| Some((group, p.now?)))
        .collect())
}
#[tauri::command]
pub async fn is_mihomo_available() -> Reply<bool> {
    blocking(|| mihomo_ctl::discover(&config()).is_some()).await
}
#[derive(Deserialize)]
pub struct PlanInput {
    #[serde(default)]
    auto_enabled: bool,
    profile_id: String,
    group: String,
    current_node: String,
    current_country: String,
    purity_score: Option<u8>,
    candidates: Vec<node_switch::NodeCandidate>,
}
impl PlanInput {
    fn into_plan(self, signals: node_switch::SwitchSignals) -> node_switch::PlanInput {
        node_switch::PlanInput {
            group: self.group,
            current: self.current_node,
            exit_country: Some(self.current_country),
            candidates: self.candidates,
            signals,
            auto_enabled: self.auto_enabled,
            stage: "decide".into(),
        }
    }
}

#[tauri::command]
pub async fn evaluate_node_switch(input: PlanInput) -> Reply<node_switch::NodeSwitchPlan> {
    blocking(move || {
        let cfg = config();
        let _owner = super::switches::claim(&cfg)?;
        if claude_shield_core::profiles::active_profile(&cfg).id != input.profile_id {
            return Err("当前空间已变化，请刷新后再试".into());
        }
        let report = std::fs::read(cfg.config_dir.join("last_purity.json"))
            .ok()
            .and_then(|data| {
                serde_json::from_slice::<claude_shield_core::purity::PurityReport>(&data).ok()
            });
        let purity_complete = report.is_some_and(|r| {
            Some(r.purity_score) == input.purity_score
                && r.country_code == input.current_country
                && r.exit_ip == cfg.expected_ip
                && r.combined_fraud_score.is_some()
                && r.tun_ip == cfg.expected_ip
                && r.claude_edge_ip == cfg.expected_ip
        });
        if !purity_complete {
            return Err("出口检测结果不完整或已变化，本次未自动切换".into());
        }
        let signals = node_switch::SwitchSignals {
            purity_score: input.purity_score,
            purity_complete,
            exit_verified: claude_shield_core::exit_lease::check_verified_exit_lease(&cfg)
                .is_some(),
            ..Default::default()
        };
        let input = input.into_plan(signals);
        let mut plan = node_switch::plan(&cfg, &input);
        if !input.auto_enabled || plan.action != "switch" {
            return Ok(plan);
        }
        let group = &input.group;
        let target = plan.target.as_deref().ok_or("未找到可用节点")?;
        if space_switch::selected_node(&cfg, group).as_ref() != Some(&input.current) {
            return Err("当前节点已变化或无法读取，本次未自动切换".into());
        }
        let begin = node_switch_exec::begin(
            &cfg,
            group,
            &input.current,
            target,
            input.exit_country.as_deref().unwrap_or(""),
        );
        if !begin.ok {
            return Err(begin.message);
        }
        let marker = node_switch_exec::load_inflight(&cfg)
            .filter(|m| m.group == *group && m.from == input.current && m.to == target)
            .ok_or("无法确认本次节点切换记录，请重新启动应用检查")?;
        let selected = space_switch::select_node(&cfg, group, target)
            && (marker.prev_global.is_none()
                || group == "GLOBAL"
                || space_switch::select_node(&cfg, "GLOBAL", target)
                || space_switch::select_node(&cfg, "GLOBAL", group));
        let result = selected.then(|| node_switch_exec::complete(&cfg));
        let success = result.as_ref().is_some_and(|out| out.ok);
        plan.message = result.map_or_else(|| "无法选择候选节点".into(), |out| out.message);
        if !success {
            plan.action = "notify".into();
            if node_switch_exec::load_inflight(&cfg).as_ref() == Some(&marker) {
                let restore = node_switch_exec::restore(&claude_shield_core::config::ShieldConfig::load());
                plan.message = format!("{}。{}", plan.message, restore.message);
            }
        }
        crate::watchers::kick(false);
        Ok(plan)
    })
    .await?
}

#[derive(Serialize)]
pub struct WslBridgeStatus {
    wsl_detected: bool,
    distros: Vec<String>,
    bridge_configured: bool,
    proxy_port: u16,
}
impl WslBridgeStatus {
    fn new(
        installed: bool,
        mirrored: bool,
        helper_matches: bool,
        distros: Vec<String>,
        proxy_port: u16,
    ) -> Self {
        Self {
            wsl_detected: installed,
            distros,
            bridge_configured: installed && mirrored && helper_matches,
            proxy_port,
        }
    }
}
#[tauri::command]
pub async fn get_wsl_bridge_status() -> Reply<WslBridgeStatus> {
    blocking(|| {
        let cfg = config();
        #[cfg(windows)]
        {
            use winreg::{enums::HKEY_CURRENT_USER, RegKey};
            let info = claude_shield_core::platform::windows::detect_win::detect_wsl2_status(
                &cfg.home_dir,
            );
            let mut distros = Vec::new();
            if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Lxss")
            {
                for child in key.enum_keys().flatten() {
                    if let Ok(name) = key
                        .open_subkey(child)
                        .and_then(|sub| sub.get_value::<String, _>("DistributionName"))
                    {
                        distros.push(name)
                    }
                }
            }
            distros.sort();
            let helper =
                std::fs::read_to_string(cfg.config_dir.join("wsl2-proxy.sh")).unwrap_or_default();
            let matches = helper
                .split_whitespace()
                .any(|var| var == format!("HTTPS_PROXY={}", cfg.client_proxy_http_url()));
            WslBridgeStatus::new(
                info.installed,
                info.mirrored,
                matches,
                distros,
                cfg.client_proxy_port(),
            )
        }
        #[cfg(not(windows))]
        {
            WslBridgeStatus::new(false, false, false, Vec::new(), cfg.client_proxy_port())
        }
    })
    .await
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wsl_requires_mirrored_network_and_matching_helper() {
        for installed in [true, false] {
            for mirrored in [true, false] {
                for helper in [true, false] {
                    let dto = WslBridgeStatus::new(
                        installed,
                        mirrored,
                        helper,
                        vec!["Ubuntu".into()],
                        7898,
                    );
                    assert_eq!(
                        serde_json::json!(dto),
                        serde_json::json!({"wsl_detected":installed,"distros":["Ubuntu"],"bridge_configured":installed && mirrored && helper,"proxy_port":7898})
                    );
                }
            }
        }
    }
}
