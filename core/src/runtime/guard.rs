#![cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
use crate::config::ShieldConfig;
#[cfg(unix)] use crate::{desktop_locale::ensure_desktop_locale_pin_fresh, gate_ipc::{ensure_gate_daemon_started, query_gate_status_brief}, pf_guard::is_pf_kernel_verified, proc_audit::{desktop_pid_matches_space, inspect_claude_processes_ports}};
use crate::proc_audit::inspect_claude_processes;
#[cfg(windows)] pub use crate::platform::windows::{guard_win::{audit_local_defenses,spawn_hardened_claude_desktop,hide_original_claude_app},proc_win::kill_pids};
use crate::profiles::active_profile;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(all(unix, not(target_os = "macos")))] use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

struct CachedSettingsFlags {
    path: PathBuf,
    mtime: Option<SystemTime>,
    len: u64,
    sandbox_enabled: bool,
    telemetry_disabled: bool,
}

pub(crate) fn read_settings_flags_cached(settings_path: &Path) -> (bool, bool) {
    static CACHE: OnceLock<Mutex<Option<CachedSettingsFlags>>> = OnceLock::new();
    let meta = fs::metadata(settings_path).ok();
    let mtime = meta.as_ref().and_then(|m| m.modified().ok());
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);

    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some(ref entry) = *guard {
            if entry.path == settings_path && entry.mtime == mtime && entry.len == len {
                return (entry.sandbox_enabled, entry.telemetry_disabled);
            }
        }
    }

    let settings_text = fs::read_to_string(settings_path).unwrap_or_default();
    let settings_json = serde_json::from_str::<serde_json::Value>(&settings_text).ok();
    let sandbox_enabled = settings_json
        .as_ref()
        .and_then(|v| v.pointer("/sandbox/enabled"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let is_truthy_env = |v: &serde_json::Value, key: &str| -> bool {
        match v.pointer(key) {
            Some(serde_json::Value::Bool(b)) => *b,
            Some(serde_json::Value::String(s)) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true"),
            Some(serde_json::Value::Number(n)) => n.as_i64() == Some(1),
            _ => false,
        }
    };
    let telemetry_disabled = settings_json
        .as_ref()
        .map(|v| {
            is_truthy_env(v, "/env/CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC")
                && is_truthy_env(v, "/env/DISABLE_TELEMETRY")
        })
        .unwrap_or(false);

    if let Ok(mut guard) = cache.lock() {
        *guard = Some(CachedSettingsFlags {
            path: settings_path.to_path_buf(),
            mtime,
            len,
            sandbox_enabled,
            telemetry_disabled,
        });
    }
    (sandbox_enabled, telemetry_disabled)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDefenseAudit {
    pub oauth_locked: bool,
    pub original_hidden: bool,
    pub original_app_exposed: bool,
    pub hide_original_enabled: bool,
    pub sandbox_enabled: bool,
    pub telemetry_disabled: bool,
    pub desktop_pid: Option<String>,
    #[serde(default)]
    pub desktop_pids: Vec<String>,
    pub desktop_proxy_bound: bool,
    #[serde(default = "default_true")]
    pub desktop_bypass_locked: bool,
    pub desktop_quic_disabled: bool,
    pub desktop_webrtc_locked: bool,
    #[serde(default)]
    pub active_cli_pids: Vec<String>,
    pub unprotected_cli_pids: Vec<String>,
    #[serde(default)]
    pub unprotected_cli_details: Vec<String>,
    pub cli_ready: bool,
    pub login_item_enabled: bool,
    pub daily_patrol_enabled: bool,
    #[serde(default)]
    pub gate_running: bool,
    #[serde(default)]
    pub gate_mode: String,
    #[serde(default)]
    pub pf_guard_configured: bool,
    /// 用法守则: AI-driven subscription calls and hourly output (see `usage_guard`).
    #[serde(default)]
    pub usage: crate::usage_guard::UsageReport,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchDesktopOutcome {
    pub ok: bool,
    pub already_running: bool,
    pub pid: Option<u32>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KillOutcome {
    pub killed_desktop: usize,
    pub killed_cli: usize,
}

#[cfg(unix)] use crate::platform::is_executable;

#[cfg(unix)] pub fn current_uid() -> u32 {
    extern "C" {
        fn getuid() -> u32;
    }
    unsafe { getuid() }
}

pub fn escape_applescript(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "'")
        .replace(['\r', '\n'], " ")
}

fn is_native_versioned_claude_path(comm: &str) -> bool {
    comm.contains("/.local/share/claude/versions/") || comm.contains("/claude/versions/")
}

fn is_npm_native_claude_binary(comm: &str) -> bool {
    let norm = comm.replace('\\', "/").to_ascii_lowercase();
    let base = norm.rsplit('/').next().unwrap_or(&norm);
    base == "claude.exe"
        && (norm.contains("/@anthropic-ai/claude-code/")
            || norm.contains("/claude-code/")
            || norm.contains("/anthropic.claude-code"))
}

fn is_shield_wrapper_token(token: &str) -> bool {
    token.contains("claude-shield")
        || token.contains("ClaudeShield")
        || token.contains("claude-guard")
        || token.contains("claude-desktop-safe")
        || token.contains("Claude.app/")
}

fn matches_claude_code_js_path(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    normalized.ends_with("/@anthropic-ai/claude-code/cli.js")
        || normalized.ends_with("/@anthropic-ai/claude-code/cli.mjs")
        || normalized.ends_with("/@anthropic-ai/claude-code/cli.cjs")
        || normalized.ends_with("/@anthropic-ai/claude-code/bin/claude")
        || normalized.ends_with("/@anthropic-ai/claude-code/bin/claude.js")
        || normalized.ends_with("/@anthropic-ai/claude-code/bin/claude.mjs")
        || normalized.ends_with("/@anthropic-ai/claude-code/bin/claude.exe")
        || normalized.ends_with("/claude-code/cli.js")
        || normalized.ends_with("/claude-code/cli.mjs")
        || normalized.ends_with("/claude-code/cli.cjs")
        || normalized.ends_with("/claude-code/bin/claude")
        || normalized.ends_with("/claude-code/bin/claude.js")
        || normalized.ends_with("/claude-code/bin/claude.mjs")
}

fn is_claude_code_js_entrypoint(script: &str) -> bool {
    if matches_claude_code_js_path(script) {
        return true;
    }
    // Resolve npm / Homebrew symlinks (e.g., `/opt/homebrew/bin/claude` -> `.../claude-code/cli.js`) via bounded cache.
    let base = script.rsplit(['/', '\\']).next().unwrap_or(script);
    if base == "claude" && !is_shield_wrapper_token(script) {
        use std::collections::HashMap;
        static CANON_CACHE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
        let cache = CANON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(g) = cache.lock() {
            if let Some(&hit) = g.get(script) {
                return hit;
            }
        }
        let resolved = fs::canonicalize(script)
            .ok()
            .and_then(|p| p.to_str().map(matches_claude_code_js_path))
            .unwrap_or(false);
        if let Ok(mut g) = cache.lock() {
            if g.len() > 32 {
                g.clear();
            }
            g.insert(script.to_string(), resolved);
        }
        return resolved;
    }
    false
}

fn extract_js_runtime_entrypoint(args: &[String]) -> Option<(usize, &str)> {
    let mut i = 1usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg.is_empty() {
            i += 1;
            continue;
        }
        if arg == "--" {
            let next = i + 1;
            return args.get(next).map(|s| (next, s.as_str()));
        }
        if matches!(
            arg,
            "-e" | "--eval" | "-p" | "--print" | "-c" | "--check" | "-i" | "--interactive" | "-v" | "--version" | "-h" | "--help"
        ) {
            return None;
        }
        if matches!(
            arg,
            "-r" | "--require"
                | "--import"
                | "--loader"
                | "--experimental-loader"
                | "-C"
                | "--conditions"
                | "--env-file"
                | "--env-file-if-exists"
                | "--title"
                | "--redirect-warnings"
                | "--diagnostic-dir"
                | "--heapsnapshot-signal"
                | "--cpu-prof-dir"
                | "--cpu-prof-name"
                | "--heap-prof-dir"
                | "--heap-prof-name"
                | "--max-old-space-size"
                | "--cwd"
                | "--config"
                | "-b"
                | "--preload"
        ) {
            i += 2;
            continue;
        }
        if arg.starts_with('-') {
            i += 1;
            continue;
        }
        if arg == "run" && i + 1 < args.len() {
            i += 1;
            continue;
        }
        return Some((i, arg));
    }
    None
}

pub(crate) fn is_embedded_multicall_applet_argv0(args: &[String]) -> bool {
    let Some(raw) = args.first() else {
        return false;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let base = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .to_ascii_lowercase();
    matches!(
        base.as_str(),
        "rg" | "ripgrep"
            | "ugrep"
            | "ug"
            | "grep"
            | "egrep"
            | "fgrep"
            | "zgrep"
            | "zegrep"
            | "zfgrep"
            | "bfs"
            | "find"
            | "fd"
    )
}

pub(crate) fn is_offline_claude_cli_args(cli_args: &[String]) -> bool {
    let non_empty: Vec<&str> = cli_args
        .iter()
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .collect();
    if let Some(first) = non_empty.first().copied() {
        if matches!(
            first,
            "--ripgrep"
                | "--chrome-native-host"
                | "--claude-in-chrome-mcp"
                | "--computer-use-mcp"
                | "--bg-pty-host"
                | "--check-against-schema"
        ) {
            return true;
        }
    }
    matches!(
        non_empty.as_slice(),
        ["--version"]
            | ["-v"]
            | ["-V"]
            | ["--help"]
            | ["-h"]
            | ["help"]
            | [_, "--help"]
            | [_, "-h"]
            | ["help", _]
    )
}

pub(crate) fn is_candidate_cli_comm(comm: &str) -> bool {
    if is_shield_wrapper_token(comm) {
        return false;
    }
    let base = comm.rsplit('/').next().unwrap_or(comm);
    matches!(base, "claude" | "node" | "bun")
        || is_native_versioned_claude_path(comm)
        || is_npm_native_claude_binary(comm)
}

pub(crate) fn is_genuine_claude_cli_args(comm: &str, args: &[String]) -> bool {
    if is_shield_wrapper_token(comm)
        || args.first().map(|a| is_shield_wrapper_token(a)).unwrap_or(false)
    {
        return false;
    }
    let base = comm.rsplit('/').next().unwrap_or(comm);
    let is_claude_bin = base == "claude"
        || is_native_versioned_claude_path(comm)
        || is_npm_native_claude_binary(comm);
    if is_claude_bin {
        if is_embedded_multicall_applet_argv0(args) {
            return false;
        }
        let cli_args = args.get(1..).unwrap_or(&[]);
        return !is_offline_claude_cli_args(cli_args);
    }
    if matches!(base, "node" | "bun") {
        let Some((script_idx, script)) = extract_js_runtime_entrypoint(args) else {
            return false;
        };
        if !is_claude_code_js_entrypoint(script) || is_shield_wrapper_token(script) {
            return false;
        }
        let cli_args = args.get(script_idx + 1..).unwrap_or(&[]);
        return !is_offline_claude_cli_args(cli_args);
    }
    false
}

pub fn apply_hardened_env(cmd: &mut Command, cfg: &ShieldConfig) {
    let http = cfg.client_proxy_http_url();
    let socks = cfg.client_proxy_socks_url();
    let guard_bin = cfg.home_dir.join(".local/lib/claude-guard-bin");
    let guard_bin_str = guard_bin.to_string_lossy().to_string();
    let orig_path = std::env::var("PATH").unwrap_or_default();
    let sep = crate::platform::path_list_separator();
    let new_path = if orig_path.split(sep).next() == Some(guard_bin_str.as_str()) {
        orig_path
    } else if orig_path.is_empty() {
        guard_bin_str
    } else {
        format!("{guard_bin_str}{sep}{orig_path}")
    };

    let existing_node_opts = std::env::var("NODE_OPTIONS").unwrap_or_default();
    let stripped_node_opts: Vec<&str> = existing_node_opts
        .split_whitespace()
        .filter(|tok| !tok.starts_with("--dns-result-order="))
        .collect();
    let node_opts = if stripped_node_opts.is_empty() {
        "--dns-result-order=ipv4first".to_string()
    } else {
        format!("{} --dns-result-order=ipv4first", stripped_node_opts.join(" "))
    };

    cmd.env("TZ", &cfg.target_tz)
        .env("LANG", "en_US.UTF-8")
        .env("LC_ALL", "en_US.UTF-8")
        .env("HTTP_PROXY", &http)
        .env("HTTPS_PROXY", &http)
        .env("ALL_PROXY", &socks)
        .env("http_proxy", &http)
        .env("https_proxy", &http)
        .env("all_proxy", &socks)
        .env("NO_PROXY", "localhost,127.0.0.1,::1")
        .env("no_proxy", "localhost,127.0.0.1,::1")
        .env("NODE_OPTIONS", node_opts)
        .env("NODE_USE_ENV_PROXY", "1")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env("CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY", "1")
        .env("CLAUDE_CODE_ENABLE_TELEMETRY", "0")
        .env("DISABLE_TELEMETRY", "1")
        .env("DISABLE_ERROR_REPORTING", "1")
        .env("DISABLE_BUG_COMMAND", "1")
        .env("DISABLE_AUTOUPDATER", "1")
        .env("OTEL_SDK_DISABLED", "1")
        .env("DO_NOT_TRACK", "1")
        .env("PATH", new_path)
        .env("BROWSER", browser_env_path(cfg, &guard_bin));

    let prof = active_profile(cfg);
    if let Some(ref cli_dir) = prof.cli_config_dir {
        let _ = fs::create_dir_all(cli_dir);
        cmd.env("CLAUDE_CONFIG_DIR", cli_dir);
    } else {
        // Prevent inheriting another space's CLAUDE_CONFIG_DIR from the parent shell into primary space.
        cmd.env_remove("CLAUDE_CONFIG_DIR");
    }
}

fn browser_env_path(cfg: &ShieldConfig, guard_bin: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let _ = guard_bin;
        crate::platform::windows::aegis_win::oauth_browser_exe(cfg)
    }
    #[cfg(not(windows))]
    {
        let _ = cfg;
        guard_bin.join("open")
    }
}

#[cfg(unix)] pub fn audit_local_defenses(cfg: &ShieldConfig) -> LocalDefenseAudit {
    let oauth_path = cfg.home_dir.join(".local/lib/claude-guard-bin/open");
    let oauth_locked = is_executable(&oauth_path);

    let orig_in_apps = !crate::app_vault::exposed_claude_app_paths(cfg).is_empty();
    let orig_in_vault = cfg.home_dir.join(".local/apps/Claude.app").exists();
    let original_hidden = !orig_in_apps && orig_in_vault;

    let active_prof = active_profile(cfg);
    let settings_path = active_prof
        .cli_config_dir
        .as_ref()
        .map(|d| PathBuf::from(d).join("settings.json"))
        .unwrap_or_else(|| cfg.home_dir.join(".claude/settings.json"));
    let (sandbox_enabled, telemetry_disabled) = read_settings_flags_cached(&settings_path);

    let gate_st = query_gate_status_brief(cfg);
    // When the 0ms gate is enabled & running, processes bypassing it directly to upstream proxy_port
    // MUST NOT be marked protected (otherwise they survive fail-closed drift/sleep cuts).
    let allowed_ports: Vec<u16> = if cfg.gate_enabled && gate_st.running {
        let live_gate_port = if gate_st.gate_port > 0 { gate_st.gate_port } else { cfg.gate_port };
        vec![live_gate_port]
    } else if cfg.client_proxy_port() != cfg.proxy_port {
        vec![cfg.client_proxy_port(), cfg.proxy_port]
    } else {
        vec![cfg.proxy_port]
    };
    let procs = inspect_claude_processes_ports(&allowed_ports);
    let usage = crate::usage_guard::evaluate(cfg, &procs);
    let pf_guard_configured = is_pf_kernel_verified();

    let claude_bin = cfg.home_dir.join(".local/bin/claude");
    let cli_ready = is_executable(&claude_bin) && crate::detect::is_shield_managed_wrapper(&claude_bin);
    let login_item_enabled = cfg
        .home_dir
        .join("Library/LaunchAgents/com.local.claude.shield.radar.plist")
        .exists();
    let daily_patrol_enabled = cfg
        .home_dir
        .join("Library/LaunchAgents/com.local.claude.shield.patrol.plist")
        .exists();

    LocalDefenseAudit {
        oauth_locked,
        original_hidden,
        original_app_exposed: orig_in_apps,
        hide_original_enabled: cfg.hide_original,
        sandbox_enabled,
        telemetry_disabled,
        desktop_pid: procs.desktop_pid,
        desktop_pids: procs.desktop_pids,
        desktop_proxy_bound: procs.desktop_proxy_bound,
        desktop_bypass_locked: procs.desktop_bypass_locked,
        desktop_quic_disabled: procs.desktop_quic_disabled,
        desktop_webrtc_locked: procs.desktop_webrtc_locked,
        active_cli_pids: procs.active_cli_pids,
        unprotected_cli_pids: procs.unprotected_cli_pids,
        unprotected_cli_details: procs.unprotected_cli_details,
        cli_ready,
        login_item_enabled,
        daily_patrol_enabled,
        gate_running: gate_st.running,
        gate_mode: gate_st.mode,
        pf_guard_configured,
        usage,
    }
}

#[cfg(unix)] pub use crate::app_vault::hide_original_claude_app;

#[cfg(unix)] fn posix_sigkill(pid: i32) -> bool {
    if pid <= 1 || pid == std::process::id() as i32 {
        return false;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    unsafe { kill(pid, SIGKILL) == 0 }
}

#[cfg(unix)] pub fn kill_pids(pids: &[String]) -> usize {
    let mut killed = 0usize;
    for pid_str in pids {
        if let Ok(pid) = pid_str.trim().parse::<i32>() {
            if posix_sigkill(pid) {
                killed += 1;
            }
        }
    }
    killed
}

pub fn kill_claude_desktop() -> usize {
    let mut pids = crate::proc_audit::find_all_claude_desktop_bundle_pids();
    if pids.is_empty() {
        pids = inspect_claude_processes(0).desktop_pids;
    }
    let mut killed = kill_pids(&pids);
    // Native sysctl follow-up sweep for any transient Electron helper spawned mid-kill (zero pkill).
    let stragglers = crate::proc_audit::find_all_claude_desktop_bundle_pids();
    if !stragglers.is_empty() {
        killed += kill_pids(&stragglers);
    }
    killed
}

pub fn kill_claude_sessions(cfg: &ShieldConfig, include_cli: bool) -> KillOutcome {
    let procs = inspect_claude_processes(cfg.client_proxy_port());
    let killed_desktop = kill_claude_desktop();
    let killed_cli = if include_cli {
        crate::proc_audit::kill_live_claude_pids(&procs.active_cli_pids)
    } else {
        0
    };
    KillOutcome {
        killed_desktop,
        killed_cli,
    }
}

#[cfg(unix)]
fn desktop_binary(cfg: &ShieldConfig) -> Result<PathBuf, String> {
    let vault = cfg.home_dir.join(".local/apps/Claude.app");
    let exposed = crate::app_vault::exposed_claude_app_paths(cfg);
    if !vault.exists() && exposed.is_empty() {
        return Err("未检测到 Claude 桌面版（Claude.app），请先安装 Claude Desktop。".into());
    }
    std::iter::once(vault)
        .chain(exposed)
        .map(|app| app.join("Contents/MacOS/Claude"))
        .find(|bin| is_executable(bin))
        .ok_or_else(|| "Claude.app 缺少可执行文件，请等待安装完成或重新安装 Claude Desktop。".into())
}

/// Spawn or focus hardened Claude Desktop in-process (zero CLI subprocess fork).
/// Caller is responsible for running gate verification unless `verified_ip` is already approved.
#[cfg(unix)] pub fn spawn_hardened_claude_desktop(
    cfg: &ShieldConfig,
    verified_ip: Option<&str>,
) -> LaunchDesktopOutcome {
    if cfg.hide_original && !crate::app_vault::exposed_claude_app_paths(cfg).is_empty() {
        hide_original_claude_app(cfg);
    }

    let failed = |message| LaunchDesktopOutcome { ok: false, already_running: false, pid: None, message };
    let bin = match desktop_binary(cfg) {
        Ok(bin) => bin,
        Err(message) => return failed(message),
    };

    let active_prof = active_profile(cfg);
    let expected_data_dir = crate::profiles::desktop_user_data_dir(cfg, &active_prof);
    // Validate the new space before terminating a running Desktop instance.
    if let Some(dir) = &expected_data_dir {
        let writable = fs::create_dir_all(dir).and_then(|_| {
            let probe = dir.join(format!(".launch-check-{}-{}", std::process::id(), crate::exit_lease::current_unix_ms()));
            let _file = fs::File::create_new(&probe)?;
            fs::remove_file(probe)
        });
        if let Err(err) = writable {
            return failed(format!("无法写入当前身份空间的桌面版数据目录：{err}"));
        }
    }
    let mut effective_cfg = cfg.clone();
    if cfg.gate_enabled {
        match ensure_gate_daemon_started(cfg).and_then(|st| st.desktop_launch_port(cfg)) {
            Ok(port) => effective_cfg.gate_port = port,
            Err(err) => {
                return LaunchDesktopOutcome {
                    ok: false,
                    already_running: false,
                    pid: None,
                    message: format!("启动已中止：{err}"),
                };
            }
        }
    }

    let defenses = audit_local_defenses(cfg);
    if let Some(ref pid_str) = defenses.desktop_pid {
        let space_matches = pid_str
            .parse::<i32>()
            .map(|pid| desktop_pid_matches_space(pid, expected_data_dir.as_deref(), &cfg.target_tz))
            .unwrap_or(false);
        if space_matches
            && defenses.desktop_proxy_bound
            && defenses.desktop_bypass_locked
            && defenses.desktop_quic_disabled
            && defenses.desktop_webrtc_locked
        {
            // Never call `/usr/bin/open -a ~/.local/apps/Claude.app`: LaunchServices fails on
            // hidden/unregistered vault bundles ("应用程序“Claude”已不能再打开。") and can
            // cold-launch an unprotected instance without `--proxy-server`. Callers focus the PID.
            return LaunchDesktopOutcome {
                ok: true,
                already_running: true,
                pid: pid_str.parse::<u32>().ok(),
                message: "已将受保护的 Claude 桌面版拉至前台".to_string(),
            };
        }
        kill_claude_desktop();
        std::thread::sleep(std::time::Duration::from_millis(320));
    }

    // `--lang` does not reach Chromium's Cocoa language list (navigator.languages,
    // window.desktopPreferredLanguages): re-verify uncached right before Desktop starts.
    let _ = ensure_desktop_locale_pin_fresh(&effective_cfg);

    let mut cmd = Command::new(&bin);
    cmd.args([
        &format!("--proxy-server=http://127.0.0.1:{}", effective_cfg.client_proxy_port()),
        "--proxy-bypass-list=<-loopback>",
        "--disable-quic",
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
        "--disable-features=DnsOverHttps",
        "--lang=en-US",
    ]);
    // Every non-primary 身份空间 gets its own Desktop data folder = its own Claude login.
    if let Some(dir) = expected_data_dir {
        cmd.arg(format!("--user-data-dir={}", dir.display()));
    }
    apply_hardened_env(&mut cmd, &effective_cfg);

    #[cfg(target_os = "macos")]
    let spawn_result = crate::macos_spawn::spawn_disclaimed(&cmd);
    #[cfg(not(target_os = "macos"))]
    let spawn_result = {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn()
    };

    match spawn_result {
        Ok(mut child) => {
            let pid = child.id();
            std::thread::sleep(std::time::Duration::from_millis(450));
            if let Ok(Some(status)) = child.try_wait() {
                #[cfg(target_os = "macos")]
                let code = status;
                #[cfg(not(target_os = "macos"))]
                let code = status.code();
                return LaunchDesktopOutcome {
                    ok: false,
                    already_running: false,
                    pid: None,
                    message: format!("Claude 桌面版异常退出 (code: {:?})", code),
                };
            }
            if let Some(ip) = verified_ip.filter(|ip| ip.parse::<std::net::IpAddr>().is_ok()) {
                let _ = crate::fs_atomic::write_atomic(&cfg.config_dir.join("last_launch_ip"), format!("{ip}\n").as_bytes(), 0o600);
            }
            // Reap the child process asynchronously on exit so ClaudeShield never leaks zombie PIDs.
            let _ = std::thread::Builder::new()
                .name("cs-desktop-reaper".to_string())
                .spawn(move || {
                    let _ = child.wait();
                });
            LaunchDesktopOutcome {
                ok: true,
                already_running: false,
                pid: Some(pid),
                message: "已安全启动 Claude 桌面版".to_string(),
            }
        }
        Err(e) => LaunchDesktopOutcome {
            ok: false,
            already_running: false,
            pid: None,
            message: format!("Claude 桌面版启动失败: {}", e),
        },
    }
}

pub fn send_macos_notification(title: &str, body: &str, sound: Option<&str>) {
    #[cfg(target_os = "macos")]
    {
        let safe_title = escape_applescript(title);
        let safe_body = escape_applescript(body);
        let script = match sound {
            Some(s) => format!(
                "display notification \"{}\" with title \"{}\" sound name \"{}\"",
                safe_body,
                safe_title,
                escape_applescript(s)
            ),
            None => format!(
                "display notification \"{}\" with title \"{}\"",
                safe_body, safe_title
            ),
        };
        let _ = Command::new("/usr/bin/osascript").args(["-e", &script]).status();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = sound;
        eprintln!("[Claude Shield] {}: {}", title, body);
    }
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
