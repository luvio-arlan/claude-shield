pub(super) fn upstream_arg(args: &[String]) -> Option<u16> {
    let index = args.iter().position(|arg| arg == "--port")?;
    let port = args
        .get(index + 1)
        .and_then(|raw| claude_shield_core::config::parse_upstream_port(raw));
    if port.is_none() {
        eprintln!("--port 需要有效的本地代理端口（1–65535）或 macOS 系统 VPN 模式（0）");
        std::process::exit(2);
    }
    port
}

pub(super) fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].to_owned())
}

/// Consume each value exactly once. Names and paths are data, including names
/// that happen to look like switches.
pub(super) fn setup_options(
    cfg: &claude_shield_core::config::ShieldConfig, args: &[String],
) -> Result<claude_shield_core::setup::SetupOptions, &'static str> {
    let mut options = claude_shield_core::setup::SetupOptions {
        expected_ip: cfg.expected_ip.clone(), proxy_port: cfg.proxy_port, target_tz: cfg.target_tz.clone(),
        hide_original: true, enable_autostart: true, enable_daily_patrol: true, enable_proxy_gate: true,
        gate_keep_alive: true, gate_block_telemetry: true, install_aegis: true,
        oauth_browser_mode: cfg.oauth_browser_mode.clone(),
        app_bundle_path: "/Applications/Claude Shield.app".into(), profile_name: None,
    };
    let mut args = args.iter();
    let mut seen = std::collections::HashSet::new();
    while let Some(arg) = args.next() {
        if !seen.insert(arg) { return Err("设置选项重复，请检查命令。"); }
        let mut value = || args.next().cloned().ok_or("设置选项缺少参数。");
        match arg.as_str() {
            "--json" => {}
            "--ip" => options.expected_ip = value()?,
            "--port" => options.proxy_port = claude_shield_core::config::parse_upstream_port(&value()?).ok_or("本地代理端口无效。")?,
            "--tz" => options.target_tz = value()?,
            "--oauth-mode" => options.oauth_browser_mode = value()?,
            "--app-path" => options.app_bundle_path = value()?,
            "--profile-name" => options.profile_name = Some(value()?),
            "--no-hide" => options.hide_original = false,
            "--no-autostart" => options.enable_autostart = false,
            "--no-patrol" => options.enable_daily_patrol = false,
            "--no-gate" => options.enable_proxy_gate = false,
            "--no-gate-keepalive" => options.gate_keep_alive = false,
            "--no-telemetry-block" => options.gate_block_telemetry = false,
            "--no-aegis" => options.install_aegis = false,
            _ => return Err("设置选项无法识别，请检查命令。"),
        }
    }
    Ok(options)
}

/// The built-in interceptor uses a pipe so the child process does not publish
/// the authorization URL as an argument. Retain --url for older wrappers.
pub(super) fn oauth_url(args: &[String]) -> String {
    if args.get(3).is_some_and(|s| s == "--url-stdin") {
        return read_url(std::io::stdin().lock()).unwrap_or_default();
    }
    arg_value(args, "--url")
        .or_else(|| args.get(3).filter(|a| !a.starts_with("--")).cloned())
        .unwrap_or_else(|| "https://claude.ai/login".to_string())
}

fn read_url(input: impl std::io::Read) -> Option<String> {
    use std::io::Read;
    let limit = claude_shield_core::aegis::MAX_URL_LEN;
    let mut url = String::new();
    input.take(limit as u64 + 1).read_to_string(&mut url).ok()?;
    (url.len() <= limit && !url.is_empty()).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_values_never_toggle_configuration_switches() {
        let cfg = claude_shield_core::config::ShieldConfig::from_home(std::env::temp_dir().join("shield-cli-arguments"));
        let parse = |args: &[&str]| setup_options(&cfg, &args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        let opts = parse(&["--json", "--profile-name", "--no-gate", "--no-hide", "--port", "7931"]).unwrap();
        assert_eq!(opts.profile_name.as_deref(), Some("--no-gate"));
        assert!(opts.enable_proxy_gate);
        assert!(!opts.hide_original);
        assert_eq!(opts.proxy_port, 7931);
        assert!(!parse(&["--no-gate"]).unwrap().enable_proxy_gate);
        for invalid in [&["--ip"][..], &["--port", "99999"], &["--port", "80", "--port", "81"], &["--typo"]] {
            assert!(parse(invalid).is_err());
        }
    }

    #[test]
    fn oauth_pipe_rejects_oversize_and_non_utf8_input_without_truncating() {
        let url = "https://example.org/oauth?state=a%20b#fragment";
        assert_eq!(read_url(url.as_bytes()).as_deref(), Some(url));
        assert!(read_url(&[255][..]).is_none());
        assert!(read_url("".as_bytes()).is_none());
        assert!(read_url("a".repeat(claude_shield_core::aegis::MAX_URL_LEN + 1).as_bytes()).is_none());
        let old: Vec<_> = ["core", "aegis", "open-oauth", "--url", url].map(String::from).into();
        assert_eq!(oauth_url(&old), url);
    }
}
