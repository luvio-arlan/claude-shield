use crate::config::ShieldConfig;
use crate::probe::{build_proxy_client, build_system_v4_client, probe_primary_claude_trace, probe_trace_channel};
use serde::{Deserialize, Serialize};
use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectResult {
    pub proxy_port: u16,
    /// A loopback TCP listener is not evidence of a working HTTPS tunnel.
    #[serde(default)]
    pub proxy_port_open: bool,
    pub proxy_reachable: bool,
    pub exit_ip: String,
    pub tun_ip: String,
    pub tun_matches: bool,
    pub system_canary: Option<crate::probe::ChannelProbe>,
    pub api_edge: Option<crate::probe::ChannelProbe>,
    pub detected_tz: String,
    pub country_code: String,
    pub city: String,
    pub isp: String,
    pub claude_app_installed: bool,
    pub claude_app_hidden: bool,
    pub claude_cli_path: Option<String>,
    pub already_configured: bool,
}

pub(crate) async fn is_port_open_async(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    matches!(
        tokio::time::timeout(Duration::from_millis(160), tokio::net::TcpStream::connect(addr)).await,
        Ok(Ok(_))
    )
}

#[cfg(windows)]
pub use crate::platform::windows::detect_win::find_real_claude_cli;
#[cfg(unix)]
pub fn find_real_claude_cli(home: &Path) -> Option<String> {
    let self_wrapper = home.join(".local/bin/claude");
    let guard_bin_dir = home.join(".local/lib/claude-guard-bin");
    let original = home.join(".local/bin/shield-original-claude");
    if fs::symlink_metadata(&original).is_ok_and(|m| m.is_file()) && is_exec_and_not_shield(&original) {
        return Some(original.to_string_lossy().into_owned());
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            if dir.is_empty() {
                continue;
            }
            let dir_path = Path::new(dir);
            if !dir_path.is_absolute() || dir_path == guard_bin_dir {
                continue;
            }
            let cand = dir_path.join("claude");
            if cand == self_wrapper {
                continue;
            }
            if is_exec_and_not_shield(&cand) {
                return Some(cand.to_string_lossy().to_string());
            }
        }
    }

    let common = [
        "/opt/homebrew/bin/claude".to_string(),
        "/usr/local/bin/claude".to_string(),
        home.join(".npm-global/bin/claude").to_string_lossy().to_string(),
        home.join(".volta/bin/claude").to_string_lossy().to_string(),
        home.join(".bun/bin/claude").to_string_lossy().to_string(),
        home.join(".claude/local/claude").to_string_lossy().to_string(),
    ];
    for c in common {
        let p = Path::new(&c);
        if is_exec_and_not_shield(p) {
            return Some(c);
        }
    }

    // Native Claude Code installer: ~/.local/share/claude/versions/<latest>
    let versions_dir = home.join(".local/share/claude/versions");
    if let Ok(entries) = fs::read_dir(&versions_dir) {
        let mut versions: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| is_exec_and_not_shield(p))
            .collect();
        versions.sort_by_key(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let nums: Vec<u64> = name
                .split(['.', '-', '_'])
                .filter_map(|part| part.parse::<u64>().ok())
                .collect();
            (nums, name.to_string())
        });
        if let Some(latest) = versions.pop() {
            return Some(latest.to_string_lossy().to_string());
        }
    }

    None
}

pub fn is_shield_managed_wrapper(path: &Path) -> bool {
    if fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() < 8192) {
        let Ok(bytes) = fs::read(path) else { return false };
        if bytes.len() < 8192 {
            let text = String::from_utf8_lossy(&bytes);
            if text.contains("claude-shield-core")
                || text.contains("claude-guard.sh")
                || text.contains("Claude Shield Managed Wrapper")
            {
                return true;
            }
        }
    }
    false
}

#[cfg(unix)]
fn is_exec_and_not_shield(path: &Path) -> bool {
    let is_exec = crate::platform::is_executable(path);
    if !is_exec {
        return false;
    }
    !is_shield_managed_wrapper(path)
}

pub(crate) async fn lookup_ip_geo(
    geo_clients: &[&reqwest::Client],
    exit_ip: &str,
    trace_loc: Option<&str>,
    claude_colo: Option<&str>,
) -> (Option<String>, Option<String>, String, String) {
    let Ok(parsed_ip) = exit_ip.trim().parse::<std::net::IpAddr>() else {
        return (None, None, String::new(), String::new());
    };
    let clean_ip = parsed_ip.to_string();
    // Concurrent 4-source HTTPS-only GeoIP voting (ipinfo.io, ipwho.is, ipapi.is, ipquery.io).
    let out = crate::geo_vote::fetch_and_vote_https_geo(geo_clients, &clean_ip, trace_loc, claude_colo).await;
    let cc = (out.country_code.len() == 2 && out.country_code != "??").then_some(out.country_code);
    let city = if out.city == "Unknown" { String::new() } else { out.city };
    let isp = if out.isp == "Unknown ISP" { String::new() } else { out.isp };
    (out.ip_timezone, cc, city, isp)
}

/// Common local HTTP/mixed proxy ports across Clash/Mihomo, Clearpath, Surge, V2Ray, sing-box, etc.
pub const COMMON_PROXY_PORTS: &[u16] = &[7897, 7890, 7891, 7900, 6152, 10809, 10808, 1087, 1080, 2080, 20171, 7899, 9910];

/// Probe local candidate ports concurrently (capped at 160ms total), preserving input order.
pub async fn open_ports_async(candidates: &[u16]) -> Vec<u16> {
    let mut handles = Vec::with_capacity(candidates.len());
    for &p in candidates {
        handles.push(tokio::spawn(async move { (p, is_port_open_async(p).await) }));
    }
    let mut open = Vec::new();
    for h in handles {
        if let Ok((p, true)) = h.await {
            open.push(p);
        }
    }
    candidates.iter().copied().filter(|p| open.contains(p)).collect()
}

fn proxy_candidates(preferred: Option<u16>, runtime: Option<u16>, configured: u16, gate: u16) -> Vec<u16> {
    let mut candidates = Vec::new();
    for port in preferred.into_iter().chain(runtime).chain([configured]).chain(COMMON_PROXY_PORTS.iter().copied()) {
        if port != 0 && port != gate && !candidates.contains(&port) {
            candidates.push(port);
        }
    }
    candidates
}

pub async fn detect_environment(cfg: &ShieldConfig, preferred_port: Option<u16>) -> DetectResult {
    let mihomo_port = crate::mihomo_ctl::runtime_config(cfg).and_then(|r| r.listen_port);
    let candidates = proxy_candidates(preferred_port, mihomo_port, cfg.proxy_port, cfg.gate_port);
    let system_vpn = cfg!(target_os = "macos") && preferred_port.unwrap_or(cfg.proxy_port) == 0;
    let open_ports = if system_vpn { Vec::new() } else { open_ports_async(&candidates).await };
    let chosen_port = if system_vpn { 0 } else { open_ports.first().copied().unwrap_or(candidates[0]) };

    let mut probe_cfg = cfg.clone();
    probe_cfg.proxy_port = chosen_port;
    let (proxy_client, direct_client) = if crate::gate_supervisor::block_service_probe(&probe_cfg).await {
        (None, None)
    } else {
        (build_proxy_client(&probe_cfg, 5).ok(), build_system_v4_client(&probe_cfg, 5).ok())
    };

    let (proxy_probe, mut tun_probe) = tokio::join!(
        async {
            match proxy_client.as_ref() {
                Some(c) => probe_primary_claude_trace(c).await,
                None => crate::probe::ChannelProbe::unreachable(),
            }
        },
        async {
            match direct_client.as_ref() {
                Some(c) => probe_trace_channel(c, "https://1.1.1.1/cdn-cgi/trace", false).await,
                None => crate::probe::ChannelProbe::unreachable(),
            }
        }
    );
    let has_tun = !crate::gate_net_watch::snapshot_utun_ipv4().is_empty();
    let system_canary = if crate::probe::should_confirm_split_egress_claude_on_route(
        &tun_probe,
        proxy_probe.reachable.then_some(proxy_probe.ip.as_str()),
        has_tun,
    ) {
        let raw = tun_probe;
        tun_probe = crate::service_route::confirm_system_web(chosen_port).await;
        Some(raw)
    } else { None };

    let api_edge = if crate::probe_pool::is_safe_to_probe_anthropic_api(&probe_cfg, &proxy_probe, &tun_probe) {
        Some(crate::service_route::probe_api_exit(chosen_port, &probe_cfg.expected_ip).await)
    } else { None };
    let exit_ip = if proxy_probe.reachable {
        proxy_probe.ip.clone()
    } else if !system_vpn && tun_probe.reachable {
        tun_probe.ip.clone()
    } else {
        String::new()
    };

    let tun_ip = if tun_probe.reachable {
        tun_probe.ip.clone()
    } else {
        String::new()
    };

    let mut detected_tz = cfg.target_tz.clone();
    let mut country_code = proxy_probe
        .loc
        .clone()
        .or_else(|| tun_probe.loc.clone())
        .unwrap_or_default();
    let mut city = String::new();
    let mut isp = String::new();

    if !exit_ip.is_empty() {
        let mut geo_clients: Vec<&reqwest::Client> = Vec::with_capacity(2);
        if proxy_probe.reachable {
            if let Some(pc) = proxy_client.as_ref() {
                geo_clients.push(pc);
            }
        }
        if has_tun {
            if let Some(dc) = direct_client.as_ref() {
                geo_clients.push(dc);
            }
        }
        let trace_loc = proxy_probe.loc.as_deref().or(tun_probe.loc.as_deref());
        let trace_colo = proxy_probe.colo.as_deref().or(tun_probe.colo.as_deref());
        let (tz_opt, cc_opt, g_city, g_isp) = lookup_ip_geo(&geo_clients, &exit_ip, trace_loc, trace_colo).await;
        if let Some(tz) = tz_opt {
            detected_tz = tz;
        }
        if let Some(cc) = cc_opt {
            country_code = cc;
        }
        city = g_city;
        isp = g_isp;
    }

    #[cfg(unix)] let orig_in_apps = !crate::app_vault::exposed_claude_app_paths(cfg).is_empty();
    #[cfg(windows)] let orig_in_apps = crate::platform::windows::detect_win::find_claude_desktop_exe(&cfg.home_dir).is_some();
    #[cfg(unix)] let orig_in_vault = cfg.home_dir.join(".local/apps/Claude.app").exists();
    #[cfg(unix)] let claude_app_installed = orig_in_apps || orig_in_vault;
    #[cfg(unix)] let claude_app_hidden = !orig_in_apps && orig_in_vault;
    #[cfg(windows)] let (claude_app_installed,claude_app_hidden)=(orig_in_apps,crate::platform::windows::guard_win::shortcuts_hidden(cfg));

    DetectResult {
        proxy_port: chosen_port,
        proxy_port_open: chosen_port != 0 && (!open_ports.is_empty() || proxy_probe.reachable),
        proxy_reachable: proxy_probe.reachable,
        tun_matches: proxy_probe.verified_for(&exit_ip) && tun_probe.verified_for(&exit_ip),
        exit_ip,
        tun_ip,
        system_canary,
        api_edge,
        detected_tz,
        country_code,
        city,
        isp,
        claude_app_installed,
        claude_app_hidden,
        claude_cli_path: find_real_claude_cli(&cfg.home_dir),
        already_configured: cfg.is_ip_configured(),
    }
}

/// Safely re-align the active profile's `target_tz` when the bound exit IP is unchanged but
/// multi-source GeoIP voting established a different timezone than a legacy single-source value.
/// Preserves name/color/port/bindings and never trips the 0ms gate or kills running sessions.
pub fn align_active_timezone(
    cfg: &ShieldConfig,
    expected_ip: &str,
    voted_tz: &str,
) -> crate::profiles::ProfileActionOutcome {
    let current = crate::profiles::active_profile(cfg);
    let clean_expected = expected_ip.trim();
    if clean_expected.is_empty() || current.expected_ip != clean_expected {
        return crate::profiles::ProfileActionOutcome {
            ok: false,
            message: format!(
                "当前空间绑定出口（{}）与检测出口（{}）不一致，未修改时区配置",
                current.expected_ip, clean_expected
            ),
            store: crate::profiles::load_profiles(cfg),
        };
    }
    let clean_tz = match crate::setup::validate_tz_input(voted_tz) {
        Ok(tz) => tz,
        Err(message) => {
            return crate::profiles::ProfileActionOutcome {
                ok: false,
                message,
                store: crate::profiles::load_profiles(cfg),
            }
        }
    };
    if crate::purity_score::timezones_match(Some(&clean_tz), &current.target_tz) {
        return crate::profiles::ProfileActionOutcome {
            ok: true,
            message: format!("当前空间时区已是 {}，与出口所在地一致", current.target_tz),
            store: crate::profiles::load_profiles(cfg),
        };
    }
    let prev_tz = current.target_tz.clone();
    let mut out = crate::profiles::upsert_if_current(
        cfg,
        crate::profiles::ProfileUpsertInput {
            id: Some(current.id.clone()),
            name: current.name.clone(),
            color: current.color.clone(),
            expected_ip: current.expected_ip.clone(),
            proxy_port: current.proxy_port,
            target_tz: clean_tz.clone(),
            mihomo_group: None,
            mihomo_node: None,
        },
        Some(&current),
    );
    if out.ok {
        let running = crate::aegis_install::is_real_home(cfg) && {
            let d = crate::guard::audit_local_defenses(cfg);
            !d.desktop_pids.is_empty()
                || !d.active_cli_pids.is_empty()
                || crate::aegis::aegis_status(cfg).running
        };
        let suffix = if running {
            "（运行中的会话未中断，重启后按新时区生效）"
        } else {
            ""
        };
        out.message = format!("已将当前空间时区从 {} 对齐为 {}{}", prev_tz, clean_tz, suffix);
    }
    out
}

/// Resolve the active profile's real exit timezone via cached purity (if exit IP matches) or
/// live multi-source HTTPS GeoIP voting, then safely align `profiles.json` + `target_tz`.
pub async fn align_active_profile_timezone_cli(
    cfg: &ShieldConfig,
    explicit_tz: Option<&str>,
) -> crate::profiles::ProfileActionOutcome {
    let active = crate::profiles::active_profile(cfg);
    if active.expected_ip.is_empty() || active.expected_ip == "未配置" {
        return crate::profiles::ProfileActionOutcome {
            ok: false,
            message: "尚未配置白名单出口 IP，无法对齐时区".into(),
            store: crate::profiles::load_profiles(cfg),
        };
    }
    let resolved_tz = if let Some(tz) = explicit_tz.map(str::trim).filter(|s| !s.is_empty()) {
        Some(tz.to_string())
    } else {
        let cached = std::fs::read_to_string(cfg.config_dir.join("last_purity.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<crate::purity::PurityReport>(&s).ok())
            .filter(|r| r.exit_ip == active.expected_ip)
            .and_then(|r| r.ip_timezone);
        match cached {
            Some(tz) => Some(tz),
            None => {
                let pc = build_proxy_client(cfg, 6).ok();
                let dc = build_system_v4_client(cfg, 6).ok();
                let clients: Vec<_> = pc.iter().chain(dc.iter()).collect();
                lookup_ip_geo(&clients, &active.expected_ip, None, None).await.0
            }
        }
    };
    match resolved_tz {
        Some(tz) => align_active_timezone(cfg, &active.expected_ip, &tz),
        None => crate::profiles::ProfileActionOutcome {
            ok: false,
            message: "暂未能通过多源 GeoIP 获取当前出口的真实时区，请先检查代理连通性".into(),
            store: crate::profiles::load_profiles(cfg),
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn proxy_discovery_excludes_gate_and_preserves_mixed_port_priority() {
        let ports = super::proxy_candidates(Some(7897), Some(7900), 7897, 7890);
        assert_eq!(&ports[..2], &[7897, 7900]);
        assert_eq!(ports.iter().filter(|&&p| p == 7897).count(), 1);
        assert!(!ports.contains(&7890));
        let ports = super::proxy_candidates(Some(7897), Some(7897), 0, 7897);
        assert!(!ports.contains(&7897) && !ports.contains(&0));
        assert_eq!(ports[0], 7890);
    }

    #[test]
    fn align_active_timezone_updates_only_matching_exit_and_preserves_profile() {
        let home = crate::TestTempPath(std::env::temp_dir().join(format!(
            "cs-align-tz-{}",
            std::process::id()
        )));
        let _ = std::fs::remove_dir_all(&home.0);
        let cfg_dir = home.0.join(".config/claude-guard");
        std::fs::create_dir_all(&cfg_dir).expect("mkdir");
        std::fs::create_dir_all(home.0.join(".claude")).expect("mkdir claude");
        std::fs::write(cfg_dir.join("expected_ip"), "198.104.81.66\n").expect("ip");
        std::fs::write(cfg_dir.join("proxy_port"), "7897\n").expect("port");
        std::fs::write(cfg_dir.join("target_tz"), "America/New_York\n").expect("tz");
        let cfg = super::ShieldConfig::from_home(home.0.clone());

        // Mismatched exit IP must be refused without mutating disk.
        let wrong_ip = super::align_active_timezone(&cfg, "203.0.113.9", "America/Los_Angeles");
        assert!(!wrong_ip.ok);
        assert_eq!(super::ShieldConfig::from_home(home.0.clone()).target_tz, "America/New_York");

        // Matching exit IP updates profiles.json, target_tz, and ~/.claude/settings.json atomically.
        let aligned = super::align_active_timezone(&cfg, "198.104.81.66", "America/Los_Angeles");
        assert!(aligned.ok, "{}", aligned.message);
        let reloaded = super::ShieldConfig::from_home(home.0.clone());
        assert_eq!(reloaded.target_tz, "America/Los_Angeles");
        assert_eq!(reloaded.expected_ip, "198.104.81.66");
        let settings = std::fs::read_to_string(home.0.join(".claude/settings.json")).expect("settings");
        assert!(settings.contains("America/Los_Angeles"));

        // Re-running is idempotent.
        let again = super::align_active_timezone(&reloaded, "198.104.81.66", "America/Los_Angeles");
        assert!(again.ok && again.message.contains("已是"));
    }
}
