#[path = "runtime/aegis.rs"]
pub mod aegis;
#[cfg(unix)]
#[path = "runtime/aegis_install.rs"]
pub mod aegis_install;
#[cfg(windows)]
pub use platform::windows::aegis_win as aegis_install;
#[cfg(unix)]
#[path = "runtime/app_vault.rs"]
pub mod app_vault;
#[path = "runtime/autopilot.rs"]
pub mod autopilot;
#[path = "sys/config.rs"]
pub mod config;
#[cfg(unix)]
#[path = "runtime/desktop_locale.rs"]
pub mod desktop_locale;
#[cfg(windows)]
pub use platform::windows::guard_win as desktop_locale;
#[path = "sys/detect.rs"]
pub mod detect;
#[path = "purity/dns_leak.rs"]
pub mod dns_leak;
#[path = "purity/geo_vote.rs"]
pub mod geo_vote;
#[path = "gate/exit_lease.rs"]
pub mod exit_lease;
#[path = "sys/ffi.rs"]
pub mod ffi;
#[path = "sys/ffi_gate.rs"]
pub mod ffi_gate;
#[path = "sys/ffi_usage.rs"]
pub mod ffi_usage;
#[path = "sys/fs_atomic.rs"]
pub mod fs_atomic;
#[path = "sys/json_object.rs"]
mod json_object;
#[path = "sys/jsonl.rs"]
mod jsonl;
#[path = "gate/gate_audit.rs"]
pub mod gate_audit;
#[path = "gate/gate_ipc.rs"]
pub mod gate_ipc;
#[path = "gate/gate_lifecycle.rs"]
pub mod gate_lifecycle;
#[path = "gate/gate_net_watch.rs"]
pub mod gate_net_watch;
#[path = "gate/vpn.rs"]
mod vpn;
#[cfg(target_os = "macos")]
#[path = "gate/selection_watch.rs"]
mod selection_watch;
#[path = "gate/gate_supervisor.rs"]
pub mod gate_supervisor;
#[path = "gate/gate_watch.rs"]
pub(crate) mod gate_watch;
#[path = "gate/gate_policy.rs"]
pub mod gate_policy;
#[path = "gate/gate_sentinel.rs"]
pub mod gate_sentinel;
#[path = "gate/pcb_watch.rs"]
pub mod pcb_watch;
#[path = "runtime/guard.rs"]
pub mod guard;
#[path = "purity/http_single.rs"]
pub mod http_single;
#[path = "purity/latency.rs"]
pub mod latency;
#[cfg(target_os = "macos")]
#[path = "runtime/macos_spawn.rs"]
pub mod macos_spawn;
#[path = "runtime/patrol.rs"]
pub mod patrol;
pub mod platform;
#[cfg(unix)]
#[path = "gate/pf_guard.rs"]
pub mod pf_guard;
#[cfg(windows)]
pub use platform::windows::wfp_client as pf_guard;
#[cfg(unix)]
#[path = "gate/pf_rules.rs"]
pub mod pf_rules;
#[path = "gate/pf_sign_verify.rs"]
pub mod pf_sign_verify;
#[path = "spaces/mihomo_ctl.rs"]
pub mod mihomo_ctl;
pub mod mobile;
#[path = "spaces/node_reputation.rs"]
pub mod node_reputation;
#[path = "spaces/node_switch.rs"]
pub mod node_switch;
#[path = "spaces/node_switch_exec.rs"]
pub mod node_switch_exec;
#[path = "purity/phone_check.rs"]
pub mod phone_check;
#[path = "purity/phone_check_verdict.rs"]
pub mod phone_check_verdict;
#[path = "purity/probe.rs"]
pub mod probe;
#[path = "purity/probe_pool.rs"]
pub mod probe_pool;
#[path = "purity/service_route.rs"]
pub(crate) mod service_route;
#[path = "runtime/proc_ancestry.rs"]
pub mod proc_ancestry;
#[path = "runtime/proc_audit.rs"]
pub mod proc_audit;
#[path = "spaces/profiles.rs"]
pub mod profiles;
#[path = "gate/proxy_gate.rs"]
pub mod proxy_gate;
#[path = "spaces/purify_history.rs"]
pub mod purify_history;
#[path = "purity/purity.rs"]
pub mod purity;
#[path = "purity/purity_fields.rs"]
pub mod purity_fields;
#[path = "purity/purity_intel.rs"]
pub mod purity_intel;
#[path = "purity/purity_score.rs"]
pub mod purity_score;
#[path = "purity/risk_level.rs"]
pub mod risk_level;
#[path = "sys/setup.rs"]
pub mod setup;
#[path = "sys/setup_scripts.rs"]
pub mod setup_scripts;
#[path = "sys/shield_events.rs"]
pub mod shield_events;
#[path = "sys/local_time.rs"]
pub mod local_time;
#[path = "spaces/space_exit.rs"]
pub mod space_exit;
#[path = "spaces/space_purify.rs"]
pub mod space_purify;
#[path = "spaces/space_purify_exec.rs"]
pub mod space_purify_exec;
#[path = "spaces/space_purify_scan.rs"]
pub mod space_purify_scan;
#[path = "spaces/space_switch.rs"]
pub mod space_switch;
#[path = "sys/uninstall.rs"]
pub mod uninstall;
#[path = "runtime/usage_guard.rs"]
pub mod usage_guard;
#[path = "sys/worker.rs"]
pub mod worker;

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
    pub api_edge: Option<ChannelProbe>,
    pub proxy_canary: Option<ChannelProbe>,
    pub system_canary: Option<ChannelProbe>,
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
    pub api_edge: Option<ChannelProbe>,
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
    let checked_at = crate::local_time::local_clock();

    TelemetryJson {
        expected_ip: cfg.expected_ip.clone(),
        proxy_port: cfg.proxy_port,
        target_tz: cfg.target_tz.clone(),
        region_short,
        region_full,
        proxy: net.proxy,
        tun: net.tun,
        claude_edge: net.claude_edge,
        api_edge: net.api_edge,
        proxy_canary: net.proxy_canary,
        system_canary: net.system_canary,
        api_latency: net.api_latency,
        defenses,
        checked_at,
    }
}

/// Only this final verdict can authorize a launch. Candidate measurements (e.g.
/// while editing a space) cannot contact the API through an unbound exit.
pub async fn verify_gate(cfg: &ShieldConfig) -> GateJson {
    let start = std::time::Instant::now();
    let check = service_route::ServiceCheck::new(cfg.proxy_port);
    let (proxy, tun, web) = probe::quick_gate_probe_for(cfg, &check).await;
    let mut gate = evaluate_gate_with_probes(cfg, proxy, tun, web, 0);
    if gate.ok && cfg.is_ip_configured() {
        let api = check.probe_api_exit(&cfg.expected_ip).await;
        gate.error = service_route::check_api(&api, &cfg.expected_ip).err().map(|e| e.message);
        gate.api_edge = Some(api);
    }
    gate.ok = gate.error.is_none() && gate.api_edge.is_some();
    gate.elapsed_ms = start.elapsed().as_millis() as u64;
    gate
}

/// Phase 1 only. This result is not evidence for the API route.
pub(crate) fn evaluate_gate_with_probes(
    cfg: &ShieldConfig,
    proxy: ChannelProbe,
    tun: ChannelProbe,
    edge: ChannelProbe,
    elapsed_ms: u64,
) -> GateJson {
    evaluate_gate_borrowed(cfg, &cfg.expected_ip, &proxy, &tun, &edge, elapsed_ms)
}

pub(crate) fn evaluate_gate_borrowed(
    cfg: &ShieldConfig,
    expected_ip_override: &str,
    proxy: &ChannelProbe,
    tun: &ChannelProbe,
    edge: &ChannelProbe,
    elapsed_ms: u64,
) -> GateJson {
    let exp = expected_ip_override.trim();
    let has_ip = !exp.is_empty() && exp != "未配置";
    let mut error = None;
    if !has_ip {
        error = Some("未配置白名单出口 IP (~/.config/claude-guard/expected_ip)。".to_string());
    } else if !proxy.reachable && cfg.proxy_port == 0 {
        error = Some(vpn::UNAVAILABLE.into());
    } else if !proxy.reachable {
        error = Some(format!("本地代理 127.0.0.1:{} 无法连通 claude.ai。", cfg.proxy_port));
    } else if proxy.ip != exp {
        error = Some(format!(
            "代理/Claude 边缘出口 IP 异常（当前: {}，期望: {}）。",
            proxy.ip, exp
        ));
    } else if !tun.reachable {
        error = Some("无法核验系统出口，已暂停放行。".to_string());
    } else if tun.ip != exp {
        error = Some(format!(
            "系统出口 {} 与身份绑定地址 {} 不一致，已拦截。",
            tun.ip, exp
        ));
    } else if !edge.reachable || edge.ip != exp {
        error = Some(format!(
            "Claude 边缘出口 IP 异常（当前: {}，期望: {}）。",
            edge.ip, exp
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
    if error.is_none() && (edge.loc.is_none() || tun.loc.is_none()) {
        error = Some("网页或系统通道缺少出口地区信息，暂不放行。".to_string());
    }

    GateJson {
        ok: error.is_none(),
        error,
        expected_ip: exp.to_string(),
        proxy_ip: proxy.ip.clone(),
        tun_ip: tun.ip.clone(),
        claude_edge_ip: edge.ip.clone(),
        api_edge: None,
        claude_loc: edge.loc.clone(),
        claude_colo: edge.colo.clone(),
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

    #[cfg(target_os = "macos")]
    #[tokio::test]
    #[ignore = "manual launch check against a configured, connected local proxy and tunnel"]
    async fn live_gate_checks_the_binding_before_the_api() {
        let mut cfg = ShieldConfig::load();
        assert!(cfg.proxy_port != 0 && cfg.is_ip_configured());
        assert!(!crate::gate_net_watch::snapshot_utun_ipv4().is_empty());
        let good = verify_gate(&cfg).await;
        assert!(good.ok && good.api_edge.is_some());
        eprintln!("verified all service paths in {} ms", good.elapsed_ms);

        // Never write the artificial mismatch to disk or change the running proxy.
        cfg.expected_ip = "192.0.2.1".into();
        let mismatch = verify_gate(&cfg).await;
        assert!(mismatch.proxy_ip == good.proxy_ip && mismatch.tun_ip == good.tun_ip);
        assert!(!mismatch.ok && mismatch.error.is_some() && mismatch.api_edge.is_none());
        eprintln!("rejected a different binding before API verification in {} ms", mismatch.elapsed_ms);
    }
}
