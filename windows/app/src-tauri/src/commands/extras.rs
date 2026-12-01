use super::{blocking, config, err, Reply};
use claude_shield_core::{mihomo_ctl, node_switch, node_switch_exec, phone_check, shield_events};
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
    blocking(move || mihomo_ctl::request(&config(), &method, &path, body.as_deref())).await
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
    group: String,
    current_node: String,
    current_country: String,
    purity_score: Option<u8>,
    candidates: Vec<node_switch::NodeCandidate>,
}
#[tauri::command]
pub async fn plan_node_switch(input: PlanInput) -> Reply<node_switch::NodeSwitchPlan> {
    blocking(move || {
        let cfg = config();
        let report = std::fs::read(cfg.config_dir.join("last_purity.json"))
            .ok()
            .and_then(|data| {
                serde_json::from_slice::<claude_shield_core::purity::PurityReport>(&data).ok()
            });
        let purity_complete = report.is_some_and(|r| {
            Some(r.purity_score) == input.purity_score
                && r.exit_ip == cfg.expected_ip
                && r.combined_fraud_score.is_some()
                && r.tun_ip == cfg.expected_ip
        });
        let signals = node_switch::SwitchSignals {
            purity_score: input.purity_score,
            purity_complete,
            exit_verified: claude_shield_core::exit_lease::check_verified_exit_lease(&cfg)
                .is_some(),
            ..Default::default()
        };
        node_switch::plan(
            &cfg,
            &node_switch::PlanInput {
                group: input.group,
                current: input.current_node,
                exit_country: Some(input.current_country),
                candidates: input.candidates,
                signals,
                auto_enabled: false,
                stage: "decide".into(),
            },
        )
    })
    .await
}
#[tauri::command]
pub async fn begin_node_switch(
    group: String,
    from: String,
    to: String,
    country: String,
) -> Reply<node_switch_exec::NodeSwitchOutcome> {
    blocking(move || node_switch_exec::begin(&config(), &group, &from, &to, &country)).await
}
#[tauri::command]
pub async fn complete_node_switch() -> Reply<node_switch_exec::NodeSwitchOutcome> {
    blocking(|| node_switch_exec::complete(&config())).await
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
