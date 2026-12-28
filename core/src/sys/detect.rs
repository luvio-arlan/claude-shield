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
) -> (Option<String>, Option<String>, String, String) {
    let mut detected_tz: Option<String> = None;
    let mut country_code: Option<String> = None;
    let mut city = String::new();
    let mut isp = String::new();

    let Ok(parsed_ip) = exit_ip.trim().parse::<std::net::IpAddr>() else {
        return (detected_tz, country_code, city, isp);
    };
    let clean_ip = parsed_ip.to_string();

    // HTTPS-only geo lookups so exit IP metadata never crosses plaintext HTTP.
    let ipinfo_url = format!("https://ipinfo.io/{}/json", clean_ip);
    for client in geo_clients {
        if let Ok(resp) = client.get(&ipinfo_url).send().await {
            if let Some(bytes) = crate::probe::read_bounded_bytes(resp, 64 * 1024).await {
                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                    if let Some(tz) = val.get("timezone").and_then(|s| s.as_str()).filter(|s| !s.is_empty()) {
                        detected_tz = Some(tz.to_string());
                    }
                    if let Some(cc) = val.get("countryCode").or_else(|| val.get("country")).and_then(|s| s.as_str()).filter(|s| !s.is_empty()) {
                        country_code = Some(cc.to_string());
                    }
                    if let Some(c) = val.get("city").and_then(|s| s.as_str()) {
                        city = c.to_string();
                    }
                    if let Some(org) = val.get("org").and_then(|s| s.as_str()) {
                        isp = org.to_string();
                    }
                    if detected_tz.is_some() || !city.is_empty() {
                        break;
                    }
                }
            }
        }
    }
    if detected_tz.is_none() || city.is_empty() {
        let ipquery_url = format!("https://api.ipquery.io/{}", clean_ip);
        for client in geo_clients {
            if let Ok(resp) = client.get(&ipquery_url).send().await {
                if let Some(bytes) = crate::probe::read_bounded_bytes(resp, 64 * 1024).await {
                    if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        if detected_tz.is_none() {
                            detected_tz = val.pointer("/location/timezone").and_then(|s| s.as_str()).filter(|s| !s.is_empty()).map(String::from);
                        }
                        if country_code.is_none() {
                            country_code = val.pointer("/location/country_code").and_then(|s| s.as_str()).filter(|s| !s.is_empty()).map(String::from);
                        }
                        if city.is_empty() {
                            if let Some(c) = val.pointer("/location/city").and_then(|s| s.as_str()) { city = c.to_string(); }
                        }
                        if isp.is_empty() {
                            if let Some(i) = val.pointer("/isp/isp").or_else(|| val.pointer("/isp/org")).and_then(|s| s.as_str()) { isp = i.to_string(); }
                        }
                        if detected_tz.is_some() || !city.is_empty() {
                            break;
                        }
                    }
                }
            }
        }
    }
    (detected_tz, country_code, city, isp)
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
    if crate::probe::should_confirm_split_egress_claude_on_route(
        &tun_probe,
        proxy_probe.reachable.then_some(proxy_probe.ip.as_str()),
        has_tun,
    ) {
        if let Some(dc) = direct_client.as_ref() {
            tun_probe = probe_primary_claude_trace(dc).await;
        }
    }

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
        let (tz_opt, cc_opt, g_city, g_isp) = lookup_ip_geo(&geo_clients, &exit_ip).await;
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
        exit_ip,
        tun_ip: tun_ip.clone(),
        tun_matches: proxy_probe.reachable && tun_probe.reachable && proxy_probe.ip == tun_ip,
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
}
