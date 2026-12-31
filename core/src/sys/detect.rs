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
    client: &reqwest::Client,
    exit_ip: &str,
    trace_loc: Option<&str>,
    claude_colo: Option<&str>,
) -> (Option<String>, Option<String>, String, String) {
    let Ok(parsed_ip) = exit_ip.trim().parse::<std::net::IpAddr>() else {
        return (None, None, String::new(), String::new());
    };
    if !crate::fs_atomic::is_public_global_ip(parsed_ip) {
        return Default::default();
    }
    let clean_ip = parsed_ip.to_string();
    // Concurrent 4-source HTTPS-only GeoIP voting (ipinfo.io, ipwho.is, ipapi.is, ipquery.io).
    let out = crate::geo_vote::fetch_and_vote_https_geo(client, &clean_ip, trace_loc, claude_colo).await;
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

/// System canaries are comparison evidence only. Never treat their address as a
/// failed proxy's exit or submit it to third-party providers as a fallback.
fn detected_exit(proxy: &crate::probe::ChannelProbe) -> &str {
    if proxy.reachable && proxy.ip.parse().is_ok_and(crate::fs_atomic::is_public_global_ip) {
        &proxy.ip
    } else {
        ""
    }
}

pub(crate) fn agreed_exit(proxy: &crate::probe::ChannelProbe, system: &crate::probe::ChannelProbe) -> bool {
    let ip = detected_exit(proxy);
    !ip.is_empty() && proxy.verified_for(ip) && system.verified_for(ip)
}

fn allow_setup_geo(expected: &str, ip: &str, agreed: bool, api: Option<&crate::probe::ChannelProbe>) -> bool {
    agreed && !ip.is_empty() && (matches!(expected, "" | "未配置") || (ip == expected && api.is_some_and(|a| a.verified_for(ip))))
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
    let exit_ip = detected_exit(&proxy_probe).to_owned();
    let tun_ip = detected_exit(&tun_probe).to_owned();
    let tun_matches = agreed_exit(&proxy_probe, &tun_probe);
    let mut detected_tz = String::new();
    let mut country_code = proxy_probe.loc.clone().unwrap_or_default();
    let mut city = String::new();
    let mut isp = String::new();

    if let Some(client) = proxy_client.as_ref().filter(|_| {
        allow_setup_geo(&cfg.expected_ip, &exit_ip, tun_matches, api_edge.as_ref())
    }) {
        let (tz_opt, cc_opt, g_city, g_isp) = lookup_ip_geo(
            client, &exit_ip, proxy_probe.loc.as_deref(), proxy_probe.colo.as_deref(),
        ).await;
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
        proxy_reachable: !exit_ip.is_empty(),
        tun_matches,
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

fn timezone_error(cfg: &ShieldConfig, message: &str) -> crate::profiles::ProfileActionOutcome {
    crate::profiles::ProfileActionOutcome {
        ok: false,
        message: message.into(),
        store: crate::profiles::load_profiles(cfg),
    }
}

/// Re-check the complete identity, even if multiple spaces share the same exit IP.
/// upsert_if_current repeats this comparison under the profile write lock.
fn align_reviewed_timezone(
    cfg: &ShieldConfig,
    reviewed: &crate::profiles::IdentityProfile,
    voted_tz: &str,
) -> crate::profiles::ProfileActionOutcome {
    let _route = match crate::space_switch::acquire_route_op_lock(cfg) {
        Ok(lock) => lock,
        Err(message) => return timezone_error(cfg, &message),
    };
    let fresh = ShieldConfig::from_home(cfg.home_dir.clone());
    let Ok(current) = crate::profiles::strict_active_profile(&fresh) else {
        return timezone_error(&fresh, "无法确认当前身份空间，未修改时区。");
    };
    if current != *reviewed || !fresh.is_ip_configured() || current.expected_ip != fresh.expected_ip {
        return timezone_error(&fresh, "空间配置已变化，请重新检测出口。");
    }
    let cfg = &fresh;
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

pub fn align_active_timezone(
    cfg: &ShieldConfig,
    expected_ip: &str,
    voted_tz: &str,
) -> crate::profiles::ProfileActionOutcome {
    match crate::profiles::strict_active_profile(cfg) {
        Ok(active) if active.expected_ip == expected_ip.trim() => align_reviewed_timezone(cfg, &active, voted_tz),
        _ => timezone_error(cfg, "无法确认当前空间与检测出口一致，未修改时区。"),
    }
}

/// A cached report is neither proof of the current route nor a binding to an identity.
pub async fn align_active_profile_timezone_cli(
    cfg: &ShieldConfig,
    explicit_tz: Option<&str>,
) -> crate::profiles::ProfileActionOutcome {
    if !cfg.is_ip_configured() {
        return timezone_error(cfg, "尚未配置白名单出口 IP，无法对齐时区。");
    }
    if let Some(tz) = explicit_tz.map(str::trim).filter(|s| !s.is_empty()) {
        return align_active_timezone(cfg, &cfg.expected_ip, tz);
    }
    let Some(route) = crate::exit_lease::verified_gate_route(cfg) else {
        return timezone_error(cfg, "请先核验当前出口并确认闸门已放行，再对齐时区。");
    };
    let mut gated = cfg.clone();
    gated.proxy_port = route.port;
    let Ok(client) = build_proxy_client(&gated, 6) else {
        return timezone_error(cfg, "无法连接保护闸门，未修改时区。");
    };
    let Some(tz) = lookup_ip_geo(&client, &route.profile.expected_ip, route.country.as_deref(), None).await.0 else {
        return timezone_error(cfg, "当前出口的时区信息不足，请稍后重试或手动指定时区。");
    };
    if crate::exit_lease::verified_gate_route(cfg).as_ref() != Some(&route) {
        return timezone_error(cfg, "核验期间线路已变化，请重新检测。");
    }
    align_reviewed_timezone(cfg, &route.profile, &tz)
}

#[cfg(test)]
mod tests {
    #[test]
    fn system_canary_alone_never_fills_the_exit_or_authorizes_geolocation() {
        use super::{agreed_exit, allow_setup_geo, detected_exit};
        use crate::probe::ChannelProbe;
        let offline = ChannelProbe::unreachable();
        let mut web = ChannelProbe {
            reachable: true, ip: "1.1.1.1".into(), loc: Some("US".into()), ..offline.clone()
        };
        let mut system = web.clone();
        assert!(detected_exit(&offline).is_empty());
        assert!(!agreed_exit(&offline, &system));
        assert!(agreed_exit(&web, &system));
        assert!(allow_setup_geo("未配置", &web.ip, true, None));
        assert!(!allow_setup_geo("未配置", &web.ip, false, None));
        assert!(!allow_setup_geo("8.8.8.8", &web.ip, true, Some(&web)));
        assert!(!allow_setup_geo(&web.ip, &web.ip, true, None));
        assert!(allow_setup_geo(&web.ip, &web.ip, true, Some(&web)));
        system.ip = "8.8.8.8".into();
        assert!(!agreed_exit(&web, &system));
        assert!(!allow_setup_geo(&web.ip, &web.ip, true, Some(&system)));
        system.ip = web.ip.clone();
        system.loc = None;
        assert!(!agreed_exit(&web, &system));
        for ip in ["127.0.0.1", "10.0.0.1", "198.18.0.25", "::1", ""] {
            web.ip = ip.into();
            assert!(detected_exit(&web).is_empty());
            assert!(!agreed_exit(&web, &web));
        }
    }

    #[tokio::test]
    async fn automatic_timezone_requires_a_live_route_and_an_unchanged_identity() {
        let home = crate::TestTempPath(std::env::temp_dir().join(format!(
            "cs-tz-offline-{}", std::process::id()
        )));
        let cfg_dir = home.0.join(".config/claude-guard");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::write(cfg_dir.join("expected_ip"), "1.1.1.1").unwrap();
        std::fs::write(cfg_dir.join("proxy_port"), "7897").unwrap();
        std::fs::write(cfg_dir.join("target_tz"), "America/New_York").unwrap();
        let cfg = super::ShieldConfig::from_home(home.0.clone());
        let mut reviewed = crate::profiles::strict_active_profile(&cfg).unwrap();
        reviewed.id = "other".into();
        assert!(!super::align_reviewed_timezone(&cfg, &reviewed, "Asia/Tokyo").ok);
        assert!(!super::align_active_profile_timezone_cli(&cfg, None).await.ok);
        std::fs::write(cfg_dir.join("profiles.json"), "{").unwrap();
        assert!(!super::align_active_profile_timezone_cli(&cfg, Some("Asia/Tokyo")).await.ok);
        assert_eq!(std::fs::read_to_string(cfg_dir.join("target_tz")).unwrap(), "America/New_York");
    }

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
