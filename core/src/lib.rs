pub mod aegis;
#[cfg(unix)] pub mod aegis_install;
#[cfg(windows)] pub use platform::windows::aegis_win as aegis_install;
#[cfg(unix)] pub mod app_vault;
pub mod autopilot;
pub mod config;
#[cfg(unix)] pub mod desktop_locale;
#[cfg(windows)] pub use platform::windows::guard_win as desktop_locale;
pub mod detect;
pub mod dns_leak;
pub mod exit_lease;
pub mod ffi;
pub mod ffi_gate;
pub mod ffi_usage;
pub mod fs_atomic;
pub mod gate_audit;
pub mod gate_ipc;
pub mod gate_lifecycle;
pub mod gate_net_watch;
pub mod gate_supervisor;
pub(crate) mod gate_watch;
pub mod gate_policy;
pub mod guard;
pub mod http_single;
pub mod latency;
#[cfg(target_os = "macos")]
pub mod macos_spawn;
pub mod patrol;
pub mod platform;
#[cfg(unix)]
pub mod pf_guard;
#[cfg(windows)]
pub use platform::windows::wfp_client as pf_guard;
#[cfg(unix)]
pub mod pf_rules;
pub mod pf_sign_verify;
pub mod mihomo_ctl;
pub mod mobile;
pub mod node_reputation;
pub mod node_switch;
pub mod node_switch_exec;
pub mod phone_check;
pub mod phone_check_verdict;
pub mod probe;
pub mod probe_pool;
pub mod proc_ancestry;
pub mod proc_audit;
pub mod profiles;
pub mod proxy_gate;
pub mod purify_history;
pub mod purity;
pub mod purity_fields;
pub mod purity_intel;
pub mod purity_score;
pub mod risk_level;
pub mod setup;
pub mod setup_scripts;
pub mod shield_events;
pub mod space_exit;
pub mod space_purify;
pub mod space_purify_exec;
pub mod space_purify_scan;
pub mod space_switch;
pub mod uninstall;
pub mod usage_guard;
pub mod worker;

use chrono::Local;
use config::{tz_short_and_full, ShieldConfig};
use guard::LocalDefenseAudit;
use probe::{ApiLatencyMetrics, ChannelProbe, NetworkProbeResult};
use purity_score::is_region_supported;
use serde::Serialize;

#[derive(Clone, Serialize)]
pub struct TelemetryJson {
    pub expected_ip: String,
    pub proxy_port: u16,
    pub target_tz: String,
    pub region_short: String,
    pub region_full: String,
    pub proxy: ChannelProbe,
    pub tun: ChannelProbe,
    pub claude_edge: ChannelProbe,
    pub api_latency: ApiLatencyMetrics,
    pub defenses: LocalDefenseAudit,
    pub checked_at: String,
}

#[derive(Clone, Serialize)]
pub struct GateJson {
    pub ok: bool,
    pub error: Option<String>,
    pub expected_ip: String,
    pub proxy_ip: String,
    pub tun_ip: String,
    pub claude_edge_ip: String,
    pub claude_loc: Option<String>,
    pub claude_colo: Option<String>,
    pub elapsed_ms: u64,
}

pub fn build_telemetry_payload(
    cfg: &ShieldConfig,
    net: NetworkProbeResult,
    defenses: LocalDefenseAudit,
) -> TelemetryJson {
    let (region_short, region_full) = tz_short_and_full(&cfg.target_tz);
    let checked_at = Local::now().format("%H:%M:%S").to_string();

    TelemetryJson {
        expected_ip: cfg.expected_ip.clone(),
        proxy_port: cfg.proxy_port,
        target_tz: cfg.target_tz.clone(),
        region_short,
        region_full,
        proxy: net.proxy,
        tun: net.tun,
        claude_edge: net.claude_edge,
        api_latency: net.api_latency,
        defenses,
        checked_at,
    }
}

pub fn evaluate_gate_with_probes(
    cfg: &ShieldConfig,
    proxy: ChannelProbe,
    tun: ChannelProbe,
    edge: ChannelProbe,
    elapsed_ms: u64,
) -> GateJson {
    let mut error = None;
    if !cfg.is_ip_configured() {
        error = Some("未配置白名单出口 IP (~/.config/claude-guard/expected_ip)。".to_string());
    } else if !proxy.reachable {
        error = Some(format!("本地代理 127.0.0.1:{} 无法连通 claude.ai。", cfg.proxy_port));
    } else if proxy.ip != cfg.expected_ip {
        error = Some(format!(
            "代理/Claude 边缘出口 IP 异常（当前: {}，期望: {}）。",
            proxy.ip, cfg.expected_ip
        ));
    } else if !tun.reachable {
        error = Some("默认路由（TUN）无法连通外网。".to_string());
    } else if tun.ip != cfg.expected_ip {
        error = Some(format!(
            "默认路由（TUN）出口 IP 异常（当前: {}，期望: {}）。",
            tun.ip, cfg.expected_ip
        ));
    } else if !edge.reachable || edge.ip != cfg.expected_ip {
        error = Some(format!(
            "Claude 边缘出口 IP 异常（当前: {}，期望: {}）。",
            edge.ip, cfg.expected_ip
        ));
    } else if let Some(ref loc) = edge.loc {
        if !is_region_supported(loc) {
            error = Some(format!("Claude Cloudflare 边缘识别到封禁地区 ({})，已强制熔断！", loc));
        }
    }
    if error.is_none() {
        if let Some(ref loc) = tun.loc {
            if !is_region_supported(loc) {
                error = Some(format!("TUN 默认路由识别到封禁地区 ({})，已强制熔断！", loc));
            }
        }
    }
    if error.is_none() && edge.loc.is_none() && tun.loc.is_none() {
        error = Some("无法确认出口归属地区（Cloudflare 边缘未返回地区码），已按安全优先暂停放行。".to_string());
    }

    GateJson {
        ok: error.is_none(),
        error,
        expected_ip: cfg.expected_ip.clone(),
        proxy_ip: proxy.ip,
        tun_ip: tun.ip,
        claude_edge_ip: edge.ip,
        claude_loc: edge.loc,
        claude_colo: edge.colo,
        elapsed_ms,
    }
}

#[cfg(test)]
pub(crate) struct TestTempPath(pub std::path::PathBuf);

#[cfg(test)]
impl std::ops::Deref for TestTempPath {
    type Target = std::path::Path;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[cfg(test)]
impl AsRef<std::path::Path> for TestTempPath {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TestTempPath {
    fn drop(&mut self) {
        if self.0.is_dir() {
            let _ = std::fs::remove_dir_all(&self.0);
        } else {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn make_probe(ip: &str, loc: Option<&str>, reachable: bool) -> ChannelProbe {
        ChannelProbe {
            ip: ip.to_string(),
            latency_ms: Some(120),
            colo: Some("LAX".to_string()),
            loc: loc.map(String::from),
            tls: Some("TLSv1.3".to_string()),
            http: Some("http/2".to_string()),
            warp: Some("off".to_string()),
            reachable,
        }
    }

    #[test]
    fn evaluate_gate_blocks_banned_edge_and_tun_regions() {
        let mut cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-gate-test"));
        cfg.expected_ip = "45.77.12.34".to_string();

        let ok = evaluate_gate_with_probes(
            &cfg,
            make_probe("45.77.12.34", Some("US"), true),
            make_probe("45.77.12.34", Some("US"), true),
            make_probe("45.77.12.34", Some("US"), true),
            88,
        );
        assert!(ok.ok);

        let hk_edge = evaluate_gate_with_probes(
            &cfg,
            make_probe("45.77.12.34", Some("HK"), true),
            make_probe("45.77.12.34", Some("US"), true),
            make_probe("45.77.12.34", Some("HK"), true),
            90,
        );
        assert!(!hk_edge.ok);
        assert!(hk_edge.error.as_deref().unwrap_or("").contains("HK"));

        let cn_tun = evaluate_gate_with_probes(
            &cfg,
            make_probe("45.77.12.34", Some("US"), true),
            make_probe("45.77.12.34", Some("CN"), true),
            make_probe("45.77.12.34", Some("US"), true),
            92,
        );
        assert!(!cn_tun.ok);
        assert!(cn_tun.error.as_deref().unwrap_or("").contains("CN"));
    }
}
