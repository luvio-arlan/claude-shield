//! 用法守则 (usage guard): local detection of subscription usage patterns that look like
//! automation rather than a person at a keyboard.
//!
//! - **AI 代跑**: a headless Claude Code process (`-p` / `--print` / Agent SDK entrypoint) billed to
//!   the consumer subscription (no API key in its environment) whose launcher is another program
//!   (Gemini, Codex, a Python/Node script, another Claude session, a scheduled job) rather than a
//!   person in a terminal or the official Claude desktop app. Strict mode ends such processes.
//! - **用量过猛**: output tokens of the active identity in the last hour, read incrementally from the
//!   local Claude Code session logs at most once a minute. Warn only.
//!
//! Performance: piggybacks on `proc_audit`'s single process sweep; ancestry is walked only for the
//! (rare) headless processes; session logs are read from a cursor, never re-read in full.
//! Honesty: these rules lower risk; they never prove an account is safe (product principle 5).

use crate::config::ShieldConfig;
use crate::proc_audit::ClaudeProcessInspection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

pub const KIND_ORCHESTRATED: &str = "orchestrated";
pub const KIND_BURST: &str = "burst";
/// `~/.config/claude-guard/usage_guard_strict` = `1` → end AI-driven headless processes.
pub const STRICT_FILE: &str = "usage_guard_strict";
/// Output tokens in a rolling hour above which usage no longer looks like a person typing.
pub const BURST_OUTPUT_TOKENS_PER_HOUR: u64 = 600_000;
pub const BURST_CACHE_TOKENS_PER_HOUR: u64 = 60_000_000;
pub const BURST_TURNS_PER_HOUR: u32 = 350;
/// Tightened thresholds during the 72-hour warmup window after Space Purify (new-account trust score).
pub const WARMUP_OUTPUT_TOKENS_PER_HOUR: u64 = 150_000;
pub const WARMUP_CACHE_TOKENS_PER_HOUR: u64 = 25_000_000;
pub const WARMUP_TURNS_PER_HOUR: u32 = 150;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HourlyUsageStats {
    pub output_tokens: u64,
    pub cache_tokens: u64,
    pub turns: u32,
}

#[cfg(any(target_os = "macos", windows))]
const MAX_ANCESTRY_DEPTH: usize = 10;
const BURST_WINDOW_SECS: i64 = 3600;
const BURST_EVAL_EVERY: Duration = Duration::from_secs(60);
/// First look at a large transcript reads only its tail (an hour of output never needs more).
const FIRST_READ_TAIL_BYTES: u64 = 8 * 1024 * 1024;
const MAX_READ_PER_PASS: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageFinding {
    /// `orchestrated` | `burst`.
    pub kind: String,
    /// Processes this finding is about (empty for `burst`).
    #[serde(default)]
    pub pids: Vec<String>,
    /// Plain-Chinese name of whatever launched the process (`orchestrated` only).
    #[serde(default)]
    pub driver: String,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageReport {
    pub strict: bool,
    #[serde(default)]
    pub findings: Vec<UsageFinding>,
    /// `None` = not measured yet (no session logs / first minute). Never shown as zero.
    #[serde(default)]
    pub hourly_output_tokens: Option<u64>,
    #[serde(default)]
    pub hourly_cache_tokens: Option<u64>,
    #[serde(default)]
    pub hourly_turns: Option<u32>,
    #[serde(default)]
    pub warmup_elapsed_hours: Option<u32>,
    /// Claude sessions running right now (desktop app counts once, each CLI process once).
    #[serde(default)]
    pub concurrent_sessions: u32,
}

impl UsageReport {
    pub fn orchestrated_pids(&self) -> Vec<String> {
        self.findings
            .iter()
            .filter(|f| f.kind == KIND_ORCHESTRATED)
            .flat_map(|f| f.pids.iter().cloned())
            .collect()
    }
}

pub fn strict_enabled(cfg: &ShieldConfig) -> bool {
    fs::read_to_string(cfg.config_dir.join(STRICT_FILE))
        .map(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true"))
        .unwrap_or(false)
}

pub fn set_strict(cfg: &ShieldConfig, on: bool) -> std::io::Result<()> {
    crate::fs_atomic::ensure_dir_private(&cfg.config_dir)?;
    crate::fs_atomic::write_atomic(&cfg.config_dir.join(STRICT_FILE), if on { b"1\n" } else { b"0\n" }, 0o600)
}

// MARK: - Process classification (pure, tested)

pub(crate) fn env_value<'a>(envp: &'a [String], key: &str) -> Option<&'a str> {
    envp.iter().rev().find_map(|entry| {
        let (name, value) = entry.split_once('=')?;
        (name == key || (cfg!(windows) && name.eq_ignore_ascii_case(key))).then_some(value)
    })
}

/// Billed to the pay-as-you-go API (or a cloud provider), not the consumer subscription.
pub fn is_api_billed(envp: &[String]) -> bool {
    let set = |k: &str| env_value(envp, k).is_some_and(|v| !v.trim().is_empty());
    let on = |k: &str| {
        env_value(envp, k)
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true"))
    };
    set("ANTHROPIC_API_KEY")
        || set("ANTHROPIC_AUTH_TOKEN")
        || on("CLAUDE_CODE_USE_BEDROCK")
        || on("CLAUDE_CODE_USE_VERTEX")
        || on("CLAUDE_CODE_USE_FOUNDRY")
}

/// `claude -p` / `--print`, or launched through the Agent SDK (`CLAUDE_CODE_ENTRYPOINT=sdk-*`).
pub fn is_headless_invocation(args: &[String], envp: &[String]) -> bool {
    let flag = args
        .iter()
        .skip(1)
        .take_while(|a| a.as_str() != "--")
        .any(|a| a == "-p" || a == "--print" || a.starts_with("--print="));
    flag || env_value(envp, "CLAUDE_CODE_ENTRYPOINT").is_some_and(|v| v.starts_with("sdk-"))
}

pub fn is_subscription_headless(args: &[String], envp: &[String]) -> bool {
    is_headless_invocation(args, envp) && !is_api_billed(envp)
}

fn non_empty_str(v: Option<&serde_json::Value>) -> bool {
    v.and_then(serde_json::Value::as_str).is_some_and(|s| !s.trim().is_empty())
}

fn truthy(v: Option<&serde_json::Value>) -> bool {
    match v {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_i64() == Some(1),
        Some(serde_json::Value::String(s)) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true"),
        _ => false,
    }
}

/// A Claude `settings.json` that bills the API or a cloud provider (Company API / CC Switch).
pub fn is_api_billed_settings_json(raw: &str) -> bool {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else { return false };
    non_empty_str(v.get("apiKeyHelper"))
        || non_empty_str(v.pointer("/env/ANTHROPIC_API_KEY"))
        || non_empty_str(v.pointer("/env/ANTHROPIC_AUTH_TOKEN"))
        || truthy(v.pointer("/env/CLAUDE_CODE_USE_BEDROCK"))
        || truthy(v.pointer("/env/CLAUDE_CODE_USE_VERTEX"))
        || truthy(v.pointer("/env/CLAUDE_CODE_USE_FOUNDRY"))
}

const MAX_USAGE_SETTINGS_BYTES: u64 = 512 * 1024;

pub fn is_api_billed_in_config_dir(dir: &Path) -> bool {
    ["settings.json", "settings.local.json"].iter().any(|name| {
        crate::fs_atomic::read_bounded_string(&dir.join(name), MAX_USAGE_SETTINGS_BYTES)
            .is_some_and(|raw| is_api_billed_settings_json(&raw))
    })
}

fn claude_config_dir(cfg: &ShieldConfig) -> PathBuf {
    crate::profiles::active_profile(cfg)
        .cli_config_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| cfg.home_dir.join(".claude"))
}

/// A live PID is API-billed when its own `CLAUDE_CONFIG_DIR` (or default `$HOME/.claude`) or the
/// active space settings point at an API/cloud provider, so those processes are never flagged.
fn pid_is_api_billed_by_settings(cfg: &ShieldConfig, pid: i32) -> bool {
    // Zero-fake: if the process environment is unreadable, billing cannot be ruled out.
    #[cfg(target_os = "macos")]
    let dir = match crate::proc_ancestry::env_lookup_first(pid, &["CLAUDE_CONFIG_DIR", "HOME"]) {
        None => return true,
        Some(Some((0, d))) => PathBuf::from(d),
        // No override: Claude bills to $HOME/.claude, never the active secondary Shield space.
        Some(Some((_, h))) => PathBuf::from(h).join(".claude"),
        Some(None) => cfg.home_dir.join(".claude"),
    };
    #[cfg(windows)]
    let dir = match crate::platform::windows::proc_win::env_lookup_first(
        pid as u32,
        &["CLAUDE_CONFIG_DIR", "USERPROFILE", "HOME"],
    ) {
        None => return true,
        Some(Some((0, d))) => PathBuf::from(d),
        Some(Some((_, h))) => PathBuf::from(h).join(".claude"),
        Some(None) => cfg.home_dir.join(".claude"),
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let dir = { let _ = pid; claude_config_dir(cfg) };
    is_api_billed_in_config_dir(&dir)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ancestor {
    /// Shells and wrappers: keep walking up.
    Transparent,
    /// A person is at the keyboard (terminal app, IDE terminal, SSH).
    Human,
    /// The official Claude desktop app runs it (Code tab, Cowork): first-party, not flagged.
    ClaudeDesktop,
    /// Another program drives Claude; plain-Chinese label.
    Driver(String),
}

fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn script_mentions_package_runner(args: &[String]) -> bool {
    args.iter().skip(1).take(3).any(|a| {
        let b = base_name(a);
        matches!(b, "npx" | "npm" | "npm-cli.js" | "npx-cli.js" | "pnpm" | "yarn" | "bunx" | "pnpx")
    })
}

/// Classify one ancestor by its executable path (and argv for script runtimes).
pub fn classify_ancestor(exec_path: &str, argv: Option<&[String]>) -> Ancestor {
    let path = exec_path.replace('\\', "/").to_ascii_lowercase();
    if path.contains("/claude.app/contents/") || path.ends_with("/anthropicclaude/claude.exe")
        || path.contains("/windowsapps/claude_") {
        return Ancestor::ClaudeDesktop;
    }
    if path.contains("/claude shield.app/") || path.contains("/claude shield/") || base_name(&path) == "claude shield.exe" {
        return Ancestor::Transparent;
    }
    let base = base_name(exec_path);
    let lower = base.to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    match stem {
        "zsh" | "bash" | "sh" | "dash" | "fish" | "ksh" | "tcsh" | "csh" | "nu" | "login" | "sudo" | "su"
        | "env" | "nohup" | "timeout" | "gtimeout" | "time" | "script" | "caffeinate"
        | "make" | "gmake" | "just" | "xargs" | "watch" | "claude-shield-core" | "claudeshield"
        | "cmd" | "powershell" | "pwsh" | "conhost" | "openconsole" | "wsl" | "wslhost" => {
            return Ancestor::Transparent
        }
        "terminal" | "iterm2" | "tmux" | "screen" | "warp" | "ghostty" | "kitty" | "wezterm-gui" | "alacritty" | "hyper"
        | "tabby" | "rio" | "sshd" | "sshd-session" | "mosh-server" | "zed" | "nova" | "emacs" | "nvim"
        | "vim" | "windowsterminal" | "wt" | "mintty" | "explorer" | "code" | "cursor" | "windsurf" => return Ancestor::Human,
        "stable" if path.contains("/warp.app/") => return Ancestor::Human,
        _ => {}
    }
    if lower.starts_with("itermserver") || path.contains("/iterm.app/")
        || lower.starts_with("code helper") || lower.starts_with("cursor helper") || lower.starts_with("windsurf helper")
        || matches!(stem, "idea" | "pycharm" | "webstorm" | "goland" | "clion" | "rustrover" | "fleet")
    {
        return Ancestor::Human;
    }
    if path.contains("/antigravity.app/") || path.contains("/antigravity/") {
        return if lower.starts_with("antigravity helper") {
            Ancestor::Human
        } else {
            Ancestor::Driver("Antigravity".into())
        };
    }
    if path.contains("/opencode.app/") || matches!(stem, "opencode" | "opencode-cli") {
        return Ancestor::Driver("OpenCode".into());
    }
    if path.contains("/.local/share/claude/versions/") || path.contains("/claude/versions/") {
        return Ancestor::Driver("另一个 Claude 会话".into());
    }
    if matches!(stem, "node" | "bun" | "deno") {
        if argv.map(script_mentions_package_runner).unwrap_or(false) {
            return Ancestor::Transparent;
        }
        if let Some(args) = argv {
            for a in args.iter().skip(1).take(3) {
                let b = base_name(a).to_ascii_lowercase();
                if a.contains("claude-code") || matches!(b.as_str(), "claude" | "claude.js" | "claude.mjs") {
                    return Ancestor::Driver("另一个 Claude 会话".into());
                }
                if b == "gemini" || a.contains("gemini-cli") {
                    return Ancestor::Driver("Gemini".into());
                }
                if b == "codex" || a.contains("/codex") {
                    return Ancestor::Driver("Codex".into());
                }
                if matches!(b.as_str(), "opencode" | "opencode-cli") {
                    return Ancestor::Driver("OpenCode".into());
                }
                if b == "cursor-agent" {
                    return Ancestor::Driver("Cursor Agent".into());
                }
            }
        }
        return Ancestor::Driver("Node 脚本".into());
    }
    if stem == "py" || stem.starts_with("python") {
        return Ancestor::Driver("Python 脚本".into());
    }
    let label = match stem {
        "gemini" => "Gemini",
        "codex" => "Codex",
        "cursor-agent" => "Cursor Agent",
        "aider" => "Aider",
        "opencode" => "OpenCode",
        "goose" => "Goose",
        "claude" => "另一个 Claude 会话",
        "cron" | "taskeng" | "schtasks" => "定时任务",
        "launchd" | "svchost" | "services" => "后台任务",
        "osascript" => "自动化脚本",
        "ruby" | "perl" | "php" => "脚本程序",
        _ if lower.contains("claude") && exec_path.contains("/claude-code/") => "另一个 Claude 会话",
        _ => base,
    };
    Ancestor::Driver(label.to_string())
}

/// First decisive ancestor in a launcher chain (nearest first). `None` = human, desktop-hosted or inconclusive.
pub fn decide_driver(chain: &[Ancestor]) -> Option<String> {
    for a in chain {
        match a {
            Ancestor::Transparent => continue,
            Ancestor::Human | Ancestor::ClaudeDesktop => return None,
            Ancestor::Driver(name) => return Some(name.to_owned()),
        }
    }
    // Running out of chain (empty / unreadable / depth limit) proves nothing.
    None
}

#[cfg(any(target_os = "macos", windows))]
fn launcher_chain(pid: i32) -> Vec<Ancestor> {
    #[cfg(target_os = "macos")]
    use crate::proc_ancestry::{argv_of, exec_path_of, parent_pid};
    #[cfg(windows)]
    use crate::platform::windows::proc_win::{argv_of, exec_path_of, process_parent_map};
    #[cfg(windows)]
    let (pid, win_parents) = (pid as u32, process_parent_map());
    let mut chain = Vec::new();
    let mut cur = pid;
    for _ in 0..MAX_ANCESTRY_DEPTH {
        #[cfg(target_os = "macos")]
        let Some(ppid) = parent_pid(cur) else { break };
        #[cfg(windows)]
        let Some(&ppid) = win_parents.get(&cur) else { break };
        #[cfg(windows)]
        let system = matches!(ppid, 0 | 4);
        #[cfg(target_os = "macos")]
        let system = ppid <= 1;
        if system {
            chain.push(Ancestor::Driver("后台任务".into()));
            break;
        }
        let Some(path) = exec_path_of(ppid) else { break };
        let base = base_name(&path).to_ascii_lowercase();
        let stem = base.strip_suffix(".exe").unwrap_or(&base);
        let argv = if matches!(stem, "node" | "bun" | "deno") { argv_of(ppid) } else { None };
        let a = classify_ancestor(&path, argv.as_deref());
        let decisive = a != Ancestor::Transparent;
        chain.push(a);
        if decisive {
            break;
        }
        cur = ppid;
    }
    chain
}

#[cfg(not(any(target_os = "macos", windows)))]
fn launcher_chain(_pid: i32) -> Vec<Ancestor> {
    // Unknown ancestry is never reported as a finding (zero-fake).
    vec![Ancestor::Human]
}

pub fn concurrent_sessions(procs: &ClaudeProcessInspection) -> u32 {
    let desktop = u32::from(!procs.desktop_pids.is_empty() || procs.desktop_pid.is_some());
    desktop + procs.active_cli_pids.len() as u32
}

pub fn orchestrated_finding(pid: &str, driver: &str, concurrent: u32) -> UsageFinding {
    let others = concurrent.saturating_sub(1);
    let tail = if others > 0 { format!("，同时还有 {} 个 Claude 会话在运行", others) } else { String::new() };
    // CJK typography: a space between Chinese and Latin text ("由 Gemini 启动", "由另一个…启动").
    let pad = |s: &str, at_start: bool| {
        let c = if at_start { s.chars().next() } else { s.chars().last() };
        if c.map(|c| c.is_ascii_alphanumeric()).unwrap_or(false) { " " } else { "" }
    };
    UsageFinding {
        kind: KIND_ORCHESTRATED.into(),
        pids: vec![pid.to_string()],
        driver: driver.to_string(),
        title: format!("{}{}正在用你的订阅账号后台调用 Claude", driver, pad(driver, false)),
        detail: format!(
            "进程 #{} 由{}{}{}启动{}。订阅账号仅适合本人交互式使用，由程序或其他 AI 后台批量调用可能违反上游服务条款；需要自动化请改用按量付费的 API Key。",
            pid, pad(driver, true), driver, pad(driver, false), tail
        ),
    }
}

pub fn burst_finding_for_stats(stats: HourlyUsageStats, warmup_elapsed_hours: Option<u32>) -> UsageFinding {
    let out_wan = (stats.output_tokens as f64 / 10_000.0).round() as u64;
    let cache_wan = (stats.cache_tokens as f64 / 10_000.0).round() as u64;
    let mut metrics = vec![format!("输出约 {} 万 token", out_wan)];
    if stats.turns > 0 {
        metrics.push(format!("{} 次模型调用", stats.turns));
    }
    if cache_wan >= 100 {
        metrics.push(format!("约 {} 万缓存读写", cache_wan));
    }
    let summary = metrics.join("、");
    if let Some(hours) = warmup_elapsed_hours {
        let h_label = if hours == 0 {
            "净尘后首小时".to_string()
        } else {
            format!("净尘后第 {} 小时", hours)
        };
        UsageFinding {
            kind: KIND_BURST.into(),
            pids: vec![],
            driver: String::new(),
            title: format!("新环境观察期用量偏高（{}）", h_label),
            detail: format!(
                "环境重置后前 72 小时已启用更严格的本地频次提醒。最近一小时已达 {}，高于平稳交互基准。建议放慢节奏，改用轻量对话与小步编辑，避免连续长上下文与频繁自动压缩。",
                summary
            ),
        }
    } else {
        UsageFinding {
            kind: KIND_BURST.into(),
            pids: vec![],
            driver: String::new(),
            title: "最近一小时用量明显偏高".into(),
            detail: format!(
                "最近一小时 Claude 已达{}，明显高于正常手动使用的强度。建议放慢节奏，避免多个会话同时满负荷运行或连续触发上下文压缩。",
                summary
            ),
        }
    }
}

pub fn check_burst_usage(stats: HourlyUsageStats, warmup_elapsed_hours: Option<u32>) -> Option<UsageFinding> {
    let tripped = if warmup_elapsed_hours.is_some() {
        stats.output_tokens >= WARMUP_OUTPUT_TOKENS_PER_HOUR
            || stats.cache_tokens >= WARMUP_CACHE_TOKENS_PER_HOUR
            || stats.turns >= WARMUP_TURNS_PER_HOUR
    } else {
        stats.output_tokens >= BURST_OUTPUT_TOKENS_PER_HOUR
            || stats.cache_tokens >= BURST_CACHE_TOKENS_PER_HOUR
            || stats.turns >= BURST_TURNS_PER_HOUR
    };
    tripped.then(|| burst_finding_for_stats(stats, warmup_elapsed_hours))
}

/// Build the report from the process sweep already taken by `audit_local_defenses`.
pub fn evaluate(cfg: &ShieldConfig, procs: &ClaudeProcessInspection) -> UsageReport {
    let concurrent = concurrent_sessions(procs);
    let active = crate::profiles::active_profile(cfg);
    let settings_billed = is_api_billed_in_config_dir(&claude_config_dir(cfg));
    let mut findings = Vec::new();
    for pid_str in &procs.headless_cli_pids {
        let Ok(pid) = pid_str.parse::<i32>() else { continue };
        if pid_is_api_billed_by_settings(cfg, pid) {
            continue;
        }
        if let Some(driver) = decide_driver(&launcher_chain(pid)) {
            findings.push(orchestrated_finding(pid_str, &driver, concurrent));
        }
    }
    let stats = hourly_usage_stats(&projects_dir(cfg));
    let warmup_h = crate::purify_history::warmup_elapsed_hours(cfg, &active.id);
    if !settings_billed {
        if let Some(s) = stats {
            if let Some(finding) = check_burst_usage(s, warmup_h) {
                findings.push(finding);
            }
        }
    }
    UsageReport {
        strict: strict_enabled(cfg),
        findings,
        hourly_output_tokens: stats.map(|s| s.output_tokens),
        hourly_cache_tokens: stats.map(|s| s.cache_tokens),
        hourly_turns: stats.map(|s| s.turns),
        warmup_elapsed_hours: warmup_h,
        concurrent_sessions: concurrent,
    }
}

/// End the AI-driven processes in `pids` that a fresh sweep still confirms (PID reuse safe).
pub fn block_orchestrated(cfg: &ShieldConfig, pids: &[String]) -> usize {
    let procs = crate::proc_audit::inspect_claude_processes(cfg.client_proxy_port());
    let confirmed: Vec<String> = pids
        .iter()
        .map(|p| p.trim().to_string())
        .filter(|p| procs.headless_cli_pids.contains(p))
        .filter(|p| p.parse::<i32>().ok().map(|pid| !pid_is_api_billed_by_settings(cfg, pid)).unwrap_or(true))
        .filter(|p| p.parse::<i32>().ok().and_then(|pid| decide_driver(&launcher_chain(pid))).is_some())
        .collect();
    let killed = crate::proc_audit::kill_live_claude_pids(&confirmed);
    if killed > 0 {
        crate::shield_events::record(crate::shield_events::KIND_USAGE_BLOCKED, KIND_ORCHESTRATED, killed as u64);
        crate::shield_events::flush(cfg);
    }
    killed
}

// MARK: - Launch-time check (`claude-shield-core exec-cli`, zero polling latency)

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchVerdict {
    Allow,
    Warn(UsageFinding),
    Block(UsageFinding),
}

const LAUNCH_ALERT_STAMP: &str = "usage_alert_stamp";
const LAUNCH_ALERT_EVERY: Duration = Duration::from_secs(600);

/// Decide whether a guarded CLI launch is an AI-driven subscription call. Runs in the
/// `exec-cli` process itself, so the chain starts at whoever invoked the `claude` wrapper.
pub fn launch_verdict(cfg: &ShieldConfig, pass_args: &[String]) -> LaunchVerdict {
    let envp: Vec<String> = std::env::vars_os().map(|(k, v)| format!("{}={}", k.to_string_lossy(), v.to_string_lossy())).collect();
    let mut argv = vec!["claude".to_string()];
    argv.extend(pass_args.iter().cloned());
    if !is_subscription_headless(&argv, &envp) {
        return LaunchVerdict::Allow;
    }
    let local = std::env::current_dir().ok().map(|d| d.join(".claude")).filter(|d| is_api_billed_in_config_dir(d));
    if is_api_billed_in_config_dir(&claude_config_dir(cfg)) || local.is_some() {
        return LaunchVerdict::Allow;
    }
    let Some(driver) = decide_driver(&launcher_chain(std::process::id() as i32)) else {
        return LaunchVerdict::Allow;
    };
    let finding = orchestrated_finding(&std::process::id().to_string(), &driver, 1);
    if strict_enabled(cfg) {
        crate::shield_events::record_now(cfg, crate::shield_events::KIND_USAGE_BLOCKED, KIND_ORCHESTRATED);
        LaunchVerdict::Block(finding)
    } else {
        // One timeline entry per 10 minutes, not one per call (an agent may call 60+ times an hour).
        let stamp = cfg.config_dir.join(LAUNCH_ALERT_STAMP);
        let fresh = fs::metadata(&stamp)
            .and_then(|m| m.modified())
            .map(|t| t.elapsed().map(|e| e < LAUNCH_ALERT_EVERY).unwrap_or(false))
            .unwrap_or(false);
        if !fresh {
            let _ = crate::fs_atomic::write_atomic(&stamp, b"1\n", 0o600);
            crate::shield_events::record_now(cfg, crate::shield_events::KIND_USAGE_ALERT, KIND_ORCHESTRATED);
        }
        LaunchVerdict::Warn(finding)
    }
}

/// `exec-cli` entry: refuse (strict, exit 1) or print one warning line, then return to launch.
pub fn enforce_at_launch(cfg: &ShieldConfig, pass_args: &[String]) {
    match launch_verdict(cfg, pass_args) {
        LaunchVerdict::Block(f) => {
            eprintln!("\x1b[1;31m[Claude Shield 用法守则]\x1b[0m 已拦截：{}。订阅账号只适合本人手动使用。", f.title);
            eprintln!("如确需自动化，请设置 ANTHROPIC_API_KEY 改用按量付费的 API，或在 Claude Shield 设置中关闭严格模式。");
            std::process::exit(1);
        }
        LaunchVerdict::Warn(f) => eprintln!("\x1b[1;33m[Claude Shield 用法守则]\x1b[0m {}。{}", f.title, f.detail),
        LaunchVerdict::Allow => {}
    }
}

/// `claude-shield-core usage-guard` · `usage-guard strict on|off` · `usage-guard block <pid,...>`.
pub fn cli(cfg: &ShieldConfig, args: &[String]) -> serde_json::Value {
    match args.first().map(String::as_str) {
        Some("strict") => match args.get(1).map(String::as_str) {
            Some("on") => serde_json::json!({ "ok": set_strict(cfg, true).is_ok(), "strict": true }),
            Some("off") => serde_json::json!({ "ok": set_strict(cfg, false).is_ok(), "strict": false }),
            _ => serde_json::json!({ "ok": false }),
        },
        Some("block") => {
            let pids: Vec<String> = args
                .get(1)
                .map(|s| s.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect())
                .unwrap_or_default();
            serde_json::json!({ "killed": block_orchestrated(cfg, &pids) })
        }
        _ => serde_json::to_value(crate::guard::audit_local_defenses(cfg).usage).unwrap_or_default(),
    }
}

// MARK: - Hourly output from local session logs (incremental, throttled)

fn projects_dir(cfg: &ShieldConfig) -> PathBuf {
    claude_config_dir(cfg).join("projects")
}

#[derive(Default)]
struct BurstState {
    root: PathBuf,
    last_eval: Option<Instant>,
    cursors: HashMap<PathBuf, u64>,
    /// message id → (unix ts, output tokens, cache tokens); a message is logged once per content block.
    messages: HashMap<String, (i64, u64, u64)>,
    value: Option<HourlyUsageStats>,
}

fn burst_state() -> &'static Mutex<BurstState> {
    static S: OnceLock<Mutex<BurstState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(BurstState::default()))
}

fn hourly_usage_stats(root: &Path) -> Option<HourlyUsageStats> {
    let mut st = burst_state().lock().ok()?;
    if st.root != root {
        *st = BurstState { root: root.to_path_buf(), ..BurstState::default() };
    }
    if st.last_eval.map(|t| t.elapsed() < BURST_EVAL_EVERY).unwrap_or(false) {
        return st.value;
    }
    st.last_eval = Some(Instant::now());
    let now = crate::shield_events::now_ts();
    st.value = scan_projects(&mut st, root, now);
    st.value
}

fn recent_transcripts(root: &Path, cutoff: SystemTime) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                if depth < 3 {
                    stack.push((path, depth + 1));
                }
            } else if ft.is_file()
                && path.extension().map(|e| e == "jsonl").unwrap_or(false)
            {
                let Ok(meta) = entry.metadata() else { continue };
                if meta.modified().map(|m| m >= cutoff).unwrap_or(false) {
                    out.push(path);
                }
            }
        }
    }
    out
}

fn scan_projects(st: &mut BurstState, root: &Path, now: i64) -> Option<HourlyUsageStats> {
    if fs::read_dir(root).is_err() { return None; }
    let cutoff = SystemTime::now()
        .checked_sub(Duration::from_secs(BURST_WINDOW_SECS as u64 + 120))
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let files = recent_transcripts(root, cutoff);
    let mut budget = MAX_READ_PER_PASS;
    for path in &files {
        if budget == 0 { break; }
        // Re-check the opened file: a directory entry can change after enumeration.
        let Ok((mut f, len)) = crate::fs_atomic::open_regular_file(path) else { continue };
        let fresh_read = !matches!(st.cursors.get(path), Some(&off) if off <= len);
        let start = match st.cursors.get(path) {
            Some(&off) if off <= len => off,
            _ => len.saturating_sub(FIRST_READ_TAIL_BYTES),
        };
        if start >= len {
            continue;
        }
        let want = (len - start).min(budget);
        if f.seek(SeekFrom::Start(start)).is_err() {
            continue;
        }
        use std::io::BufRead;
        let mut reader = std::io::BufReader::with_capacity(64 * 1024, f.take(want));
        let mut line_buf = Vec::with_capacity(4096);
        let mut consumed: u64 = 0;
        let mut skipped_partial = !(start > 0 && fresh_read);
        let mut advanced_to = start;
        loop {
            line_buf.clear();
            let Ok(n) = reader.read_until(b'\n', &mut line_buf) else { break };
            if n == 0 {
                break;
            }
            consumed = consumed.saturating_add(n as u64);
            let ended_with_nl = line_buf.last() == Some(&b'\n');
            if !ended_with_nl {
                if consumed >= MAX_READ_PER_PASS {
                    advanced_to = start.saturating_add(consumed);
                }
                break;
            }
            advanced_to = start.saturating_add(consumed);
            if !skipped_partial {
                skipped_partial = true;
                continue;
            }
            if let Some((id, ts, tokens, cache_tokens)) = parse_usage_line(&line_buf) {
                if ts <= now + 60 && now - ts <= BURST_WINDOW_SECS {
                    let e = st.messages.entry(id).or_insert((ts, 0, 0));
                    e.1 = e.1.max(tokens);
                    e.2 = e.2.max(cache_tokens);
                }
            }
        }
        budget = budget.saturating_sub(consumed);
        let next_pos = advanced_to;
        if next_pos == start {
            continue;
        }
        if let Some(cur) = st.cursors.get_mut(path.as_path()) {
            *cur = next_pos;
        } else {
            st.cursors.insert(path.to_path_buf(), next_pos);
        }
    }
    st.messages.retain(|_, (ts, _, _)| *ts <= now + 60 && now - *ts <= BURST_WINDOW_SECS);
    let live: std::collections::HashSet<&PathBuf> = files.iter().collect();
    st.cursors.retain(|p, _| live.contains(p));
    let mut output_tokens = 0u64;
    let mut cache_tokens = 0u64;
    for (_, out, cache) in st.messages.values() {
        output_tokens = output_tokens.saturating_add(*out);
        cache_tokens = cache_tokens.saturating_add(*cache);
    }
    Some(HourlyUsageStats {
        output_tokens,
        cache_tokens,
        turns: st.messages.len() as u32,
    })
}

/// `(message id, unix ts, output tokens, cache tokens)` of an assistant transcript line.
pub fn parse_usage_line(line: &[u8]) -> Option<(String, i64, u64, u64)> {
    use crate::json_object::JsonObject;
    use std::borrow::Cow;
    // Skip message content, tool arguments and results without building a JSON tree.
    #[derive(Deserialize)]
    struct Entry<'a> {
        #[serde(borrow, rename = "type")]
        kind: Cow<'a, str>,
        #[serde(borrow)]
        timestamp: Cow<'a, str>,
        message: JsonObject<Message>,
    }
    #[derive(Deserialize)]
    struct Message {
        id: String,
        usage: JsonObject<Usage>,
    }
    #[derive(Deserialize)]
    struct Usage {
        output_tokens: u64,
        // Older logs can omit these optional counters or contain non-numeric values.
        #[serde(default)]
        cache_read_input_tokens: serde_json::Value,
        #[serde(default)]
        cache_creation_input_tokens: serde_json::Value,
    }
    let text = std::str::from_utf8(line).ok()?;
    if !text.contains("\"output_tokens\"") { return None; }
    let JsonObject(entry): JsonObject<Entry<'_>> = serde_json::from_str(text).ok()?;
    if entry.kind != "assistant" { return None; }
    let ts = entry.timestamp.parse::<jiff::Timestamp>().ok()?.as_second();
    let Message { id, usage: JsonObject(usage) } = entry.message.0;
    let read = usage.cache_read_input_tokens.as_u64().unwrap_or(0);
    let created = usage.cache_creation_input_tokens.as_u64().unwrap_or(0);
    Some((id, ts, usage.output_tokens, read.saturating_add(created)))
}

#[cfg(test)]
pub fn burst_finding(tokens: u64) -> UsageFinding {
    burst_finding_for_stats(
        HourlyUsageStats { output_tokens: tokens, cache_tokens: 0, turns: 0 },
        None,
    )
}

#[cfg(test)]
#[path = "usage_guard_tests.rs"]
mod tests;
