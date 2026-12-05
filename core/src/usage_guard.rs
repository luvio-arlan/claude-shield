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

#[cfg(target_os = "macos")]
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

fn env_value<'a>(envp: &'a [String], key: &str) -> Option<&'a str> {
    envp.iter().find_map(|e| e.strip_prefix(key).and_then(|rest| rest.strip_prefix('=')))
}

/// Billed to the pay-as-you-go API (or a cloud provider), not the consumer subscription.
pub fn is_api_billed(envp: &[String]) -> bool {
    let set = |k: &str| env_value(envp, k).map(|v| !v.trim().is_empty()).unwrap_or(false);
    let on = |k: &str| env_value(envp, k).map(|v| matches!(v.trim(), "1" | "true")).unwrap_or(false);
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
    flag || env_value(envp, "CLAUDE_CODE_ENTRYPOINT").map(|v| v.starts_with("sdk-")).unwrap_or(false)
}

pub fn is_subscription_headless(args: &[String], envp: &[String]) -> bool {
    is_headless_invocation(args, envp) && !is_api_billed(envp)
}

fn non_empty_str(v: Option<&serde_json::Value>) -> bool {
    v.and_then(serde_json::Value::as_str).map(|s| !s.trim().is_empty()).unwrap_or(false)
}

fn truthy(v: Option<&serde_json::Value>) -> bool {
    match v {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_i64() == Some(1),
        Some(serde_json::Value::String(s)) => matches!(s.trim(), "1" | "true"),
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

pub fn is_api_billed_in_config_dir(dir: &Path) -> bool {
    ["settings.json", "settings.local.json"].iter().any(|name| {
        fs::read_to_string(dir.join(name)).map(|raw| is_api_billed_settings_json(&raw)).unwrap_or(false)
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
    let dir = match crate::proc_ancestry::env_lookup(pid, "CLAUDE_CONFIG_DIR") {
        None => return true,
        Some(Some(d)) if !d.trim().is_empty() => PathBuf::from(d.trim()),
        // No override: Claude bills to $HOME/.claude, never the active secondary Shield space.
        _ => crate::proc_ancestry::env_lookup(pid, "HOME").flatten().filter(|h| !h.trim().is_empty())
            .map(|h| PathBuf::from(h.trim()).join(".claude")).unwrap_or_else(|| cfg.home_dir.join(".claude")),
    };
    #[cfg(not(target_os = "macos"))]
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
    path.rsplit('/').next().unwrap_or(path)
}

fn script_mentions_package_runner(args: &[String]) -> bool {
    args.iter().skip(1).take(3).any(|a| {
        let b = base_name(a);
        matches!(b, "npx" | "npm" | "npm-cli.js" | "npx-cli.js" | "pnpm" | "yarn" | "bunx" | "pnpx")
    })
}

/// Classify one ancestor by its executable path (and argv for script runtimes).
pub fn classify_ancestor(exec_path: &str, argv: Option<&[String]>) -> Ancestor {
    if exec_path.contains("/Claude.app/Contents/") {
        return Ancestor::ClaudeDesktop;
    }
    if exec_path.contains("/Claude Shield.app/") {
        return Ancestor::Transparent;
    }
    let base = base_name(exec_path);
    let lower = base.to_ascii_lowercase();
    match lower.as_str() {
        "zsh" | "bash" | "sh" | "dash" | "fish" | "ksh" | "tcsh" | "csh" | "nu" | "login" | "sudo" | "su"
        | "env" | "nohup" | "timeout" | "gtimeout" | "time" | "tmux" | "screen" | "script" | "caffeinate"
        | "make" | "gmake" | "just" | "xargs" | "watch" | "claude-shield-core" | "claudeshield" => {
            return Ancestor::Transparent
        }
        "terminal" | "iterm2" | "warp" | "stable" | "ghostty" | "kitty" | "wezterm-gui" | "alacritty" | "hyper"
        | "tabby" | "rio" | "sshd" | "sshd-session" | "mosh-server" | "zed" | "nova" | "emacs" | "nvim"
        | "vim" => return Ancestor::Human,
        _ => {}
    }
    if lower.starts_with("code helper") || lower.starts_with("cursor helper") || lower.starts_with("windsurf helper")
        || matches!(lower.as_str(), "idea" | "pycharm" | "webstorm" | "goland" | "clion" | "rustrover" | "fleet")
    {
        return Ancestor::Human;
    }
    if exec_path.contains("/Antigravity.app/") {
        return if lower.starts_with("antigravity helper") {
            Ancestor::Human
        } else {
            Ancestor::Driver("Antigravity".into())
        };
    }
    if exec_path.contains("/OpenCode.app/") || matches!(lower.as_str(), "opencode" | "opencode-cli") {
        return Ancestor::Driver("OpenCode".into());
    }
    if exec_path.contains("/.local/share/claude/versions/") || exec_path.contains("/claude/versions/") {
        return Ancestor::Driver("另一个 Claude 会话".into());
    }
    if matches!(lower.as_str(), "node" | "bun" | "deno") {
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
    if lower.starts_with("python") {
        return Ancestor::Driver("Python 脚本".into());
    }
    let label = match lower.as_str() {
        "gemini" => "Gemini",
        "codex" => "Codex",
        "cursor-agent" => "Cursor Agent",
        "aider" => "Aider",
        "opencode" => "OpenCode",
        "goose" => "Goose",
        "claude" => "另一个 Claude 会话",
        "cron" => "定时任务",
        "launchd" => "后台任务",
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
            Ancestor::Driver(name) => return Some(name.clone()),
        }
    }
    // Running out of chain (empty / unreadable / depth limit) proves nothing.
    None
}

#[cfg(target_os = "macos")]
fn launcher_chain(pid: i32) -> Vec<Ancestor> {
    let mut chain = Vec::new();
    let mut cur = pid;
    for _ in 0..MAX_ANCESTRY_DEPTH {
        let Some(ppid) = crate::proc_ancestry::parent_pid(cur) else { break };
        if ppid <= 1 {
            chain.push(Ancestor::Driver("后台任务".into()));
            break;
        }
        let Some(path) = crate::proc_ancestry::exec_path_of(ppid) else { break };
        let base = base_name(&path).to_ascii_lowercase();
        let argv = if matches!(base.as_str(), "node" | "bun" | "deno") { crate::proc_ancestry::argv_of(ppid) } else { None };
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

#[cfg(not(target_os = "macos"))]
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
            "进程 #{} 由{}{}{}启动{}。订阅账号只适合本人手动使用，让程序或其他 AI 批量调用是封号的高发原因；需要自动化请改用按量付费的 API Key。",
            pid, pad(driver, true), driver, pad(driver, false), tail
        ),
    }
}

pub fn burst_finding(tokens: u64) -> UsageFinding {
    let wan = (tokens as f64 / 10_000.0).round() as u64;
    UsageFinding {
        kind: KIND_BURST.into(),
        pids: vec![],
        driver: String::new(),
        title: "最近一小时用量明显偏高".into(),
        detail: format!(
            "最近一小时 Claude 输出了约 {} 万 token，远高于正常手动使用的强度。建议放慢节奏，避免多个会话同时满负荷运行。",
            wan
        ),
    }
}

/// Build the report from the process sweep already taken by `audit_local_defenses`.
pub fn evaluate(cfg: &ShieldConfig, procs: &ClaudeProcessInspection) -> UsageReport {
    let concurrent = concurrent_sessions(procs);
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
    let hourly = hourly_output_tokens(&projects_dir(cfg));
    if !settings_billed {
        if let Some(t) = hourly.filter(|&t| t >= BURST_OUTPUT_TOKENS_PER_HOUR) {
            findings.push(burst_finding(t));
        }
    }
    UsageReport { strict: strict_enabled(cfg), findings, hourly_output_tokens: hourly, concurrent_sessions: concurrent }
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
    /// message id → (unix ts, output tokens); a message is logged once per content block.
    messages: HashMap<String, (i64, u64)>,
    value: Option<u64>,
}

fn burst_state() -> &'static Mutex<BurstState> {
    static S: OnceLock<Mutex<BurstState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(BurstState::default()))
}

fn hourly_output_tokens(root: &Path) -> Option<u64> {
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

fn recent_transcripts(root: &Path, cutoff: SystemTime) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let path = entry.path();
            if meta.is_dir() {
                if depth < 3 {
                    stack.push((path, depth + 1));
                }
            } else if path.extension().map(|e| e == "jsonl").unwrap_or(false)
                && meta.modified().map(|m| m >= cutoff).unwrap_or(false)
            {
                out.push((path, meta.len()));
            }
        }
    }
    out
}

fn scan_projects(st: &mut BurstState, root: &Path, now: i64) -> Option<u64> {
    if fs::read_dir(root).is_err() { return None; }
    let cutoff = SystemTime::now() - Duration::from_secs(BURST_WINDOW_SECS as u64 + 120);
    let files = recent_transcripts(root, cutoff);
    let mut budget = MAX_READ_PER_PASS;
    for (path, len) in &files {
        let fresh_read = !matches!(st.cursors.get(path), Some(&off) if off <= *len);
        let start = match st.cursors.get(path) {
            Some(&off) if off <= *len => off,
            _ => len.saturating_sub(FIRST_READ_TAIL_BYTES),
        };
        if start >= *len || budget == 0 {
            continue;
        }
        let want = (len - start).min(budget);
        let Ok(mut f) = fs::File::open(path) else { continue };
        if f.seek(SeekFrom::Start(start)).is_err() {
            continue;
        }
        let mut buf = Vec::with_capacity(want as usize);
        if f.take(want).read_to_end(&mut buf).is_err() {
            continue;
        }
        budget -= buf.len() as u64;
        // Only consume complete lines; a half-written last line is read next pass.
        let Some(last_nl) = buf.iter().rposition(|&b| b == b'\n') else { continue };
        let mut body = &buf[..=last_nl];
        if start > 0 && fresh_read {
            // Tail read (or truncated file) began mid-line: drop the fragment.
            match body.iter().position(|&b| b == b'\n') {
                Some(i) => body = &body[i + 1..],
                None => continue,
            }
        }
        for line in body.split(|&b| b == b'\n') {
            if let Some((id, ts, tokens)) = parse_usage_line(line) {
                if ts <= now + 60 && now - ts <= BURST_WINDOW_SECS {
                    let e = st.messages.entry(id).or_insert((ts, 0));
                    e.1 = e.1.max(tokens);
                }
            }
        }
        st.cursors.insert(path.clone(), start + last_nl as u64 + 1);
    }
    st.messages.retain(|_, (ts, _)| *ts <= now + 60 && now - *ts <= BURST_WINDOW_SECS);
    let live: std::collections::HashSet<&PathBuf> = files.iter().map(|(p, _)| p).collect();
    st.cursors.retain(|p, _| live.contains(p));
    Some(st.messages.values().map(|(_, t)| *t).sum())
}

/// `(message id, unix ts, output tokens)` of an assistant transcript line, cheap pre-filter first.
pub fn parse_usage_line(line: &[u8]) -> Option<(String, i64, u64)> {
    const NEEDLE: &[u8] = b"\"output_tokens\"";
    if line.len() < NEEDLE.len() || !line.windows(NEEDLE.len()).any(|w| w == NEEDLE) {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(line).ok()?;
    if v.get("type").and_then(|t| t.as_str()) != Some("assistant") {
        return None;
    }
    let msg = v.get("message")?;
    let id = msg.get("id").and_then(|x| x.as_str())?.to_string();
    let tokens = msg.pointer("/usage/output_tokens").and_then(|x| x.as_u64())?;
    let ts = chrono::DateTime::parse_from_rfc3339(v.get("timestamp")?.as_str()?).ok()?.timestamp();
    Some((id, ts, tokens))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn headless_detection_covers_print_flag_and_sdk_entrypoint() {
        let env = v(&["HOME=/Users/x"]);
        assert!(is_headless_invocation(&v(&["claude", "-p", "hi"]), &env));
        assert!(is_headless_invocation(&v(&["claude", "--model", "opus", "--print", "hi"]), &env));
        assert!(is_headless_invocation(&v(&["claude"]), &v(&["CLAUDE_CODE_ENTRYPOINT=sdk-cli"])));
        assert!(is_headless_invocation(&v(&["claude"]), &v(&["CLAUDE_CODE_ENTRYPOINT=sdk-ts"])));
        // Interactive / desktop Code tab sessions are not headless.
        assert!(!is_headless_invocation(&v(&["claude"]), &env));
        assert!(!is_headless_invocation(
            &v(&["claude", "--output-format", "stream-json", "--input-format", "stream-json"]),
            &v(&["CLAUDE_CODE_ENTRYPOINT=claude-desktop"])
        ));
        // `-p` after `--` is a prompt word, not the flag; argv[0] is never a flag.
        assert!(!is_headless_invocation(&v(&["claude", "--", "-p"]), &env));
        assert!(!is_headless_invocation(&v(&["-p"]), &env));
    }

    #[test]
    fn api_key_or_cloud_billing_is_never_flagged() {
        let args = v(&["claude", "-p", "x"]);
        assert!(is_subscription_headless(&args, &v(&["PATH=/bin"])));
        assert!(!is_subscription_headless(&args, &v(&["ANTHROPIC_API_KEY=sk-ant-api03-x"])));
        assert!(!is_subscription_headless(&args, &v(&["CLAUDE_CODE_USE_BEDROCK=1"])));
        // An empty key is not API billing.
        assert!(is_subscription_headless(&args, &v(&["ANTHROPIC_API_KEY="])));
    }

    #[test]
    fn ancestors_split_into_people_desktop_and_drivers() {
        assert_eq!(classify_ancestor("/bin/zsh", None), Ancestor::Transparent);
        assert_eq!(classify_ancestor("/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal", None), Ancestor::Human);
        assert_eq!(classify_ancestor("/Applications/iTerm.app/Contents/MacOS/iTerm2", None), Ancestor::Human);
        assert_eq!(
            classify_ancestor("/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper (Plugin).app/Contents/MacOS/Code Helper (Plugin)", None),
            Ancestor::Human
        );
        assert_eq!(classify_ancestor("/Users/x/.local/apps/Claude.app/Contents/Helpers/disclaimer", None), Ancestor::ClaudeDesktop);
        assert_eq!(classify_ancestor("/opt/homebrew/bin/gemini", None), Ancestor::Driver("Gemini".into()));
        assert_eq!(classify_ancestor("/usr/bin/python3", None), Ancestor::Driver("Python 脚本".into()));
        assert_eq!(classify_ancestor("/Users/x/.local/bin/claude", None), Ancestor::Driver("另一个 Claude 会话".into()));
        assert_eq!(classify_ancestor("/opt/homebrew/bin/node", Some(&v(&["node", "/usr/local/bin/npx", "claude"]))), Ancestor::Transparent);
        assert_eq!(classify_ancestor("/opt/homebrew/bin/node", Some(&v(&["node", "/tmp/agent.js"]))), Ancestor::Driver("Node 脚本".into()));
    }

    #[test]
    fn api_billed_settings_json_recognizes_keys_and_cloud() {
        assert!(is_api_billed_settings_json(r#"{"apiKeyHelper":"/usr/bin/get-key"}"#));
        assert!(is_api_billed_settings_json(r#"{"env":{"ANTHROPIC_API_KEY":"sk-ant-x"}}"#));
        assert!(is_api_billed_settings_json(r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"tok"}}"#));
        assert!(is_api_billed_settings_json(r#"{"env":{"CLAUDE_CODE_USE_BEDROCK":true}}"#));
        assert!(is_api_billed_settings_json(r#"{"env":{"CLAUDE_CODE_USE_VERTEX":1}}"#));
        assert!(is_api_billed_settings_json(r#"{"env":{"CLAUDE_CODE_USE_FOUNDRY":"1"}}"#));
        assert!(!is_api_billed_settings_json(r#"{"apiKeyHelper":"","env":{"ANTHROPIC_API_KEY":""}}"#));
        assert!(!is_api_billed_settings_json(r#"{"env":{"CLAUDE_CODE_USE_BEDROCK":false}}"#));
        assert!(!is_api_billed_settings_json("not json"));
    }

    #[test]
    fn api_billed_config_dir_reads_settings_files() {
        let dir = std::env::temp_dir().join(format!("cs-api-{}-{}", std::process::id(), crate::shield_events::now_ts()));
        fs::create_dir_all(&dir).unwrap();
        assert!(!is_api_billed_in_config_dir(&dir));
        fs::write(dir.join("settings.local.json"), r#"{"env":{"ANTHROPIC_API_KEY":"sk-ant"}}"#).unwrap();
        assert!(is_api_billed_in_config_dir(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn strict_cli_accepts_only_on_or_off() {
        let cfg = ShieldConfig::from_home(std::env::temp_dir().join(format!("cs-strict-{}-{}", std::process::id(), crate::shield_events::now_ts())));
        for bad in [&["strict"][..], &["strict", "onn"], &["strict", "1"]] {
            assert_eq!(cli(&cfg, &v(bad))["ok"], serde_json::Value::Bool(false));
        }
        assert!(!cfg.config_dir.exists(), "invalid arguments must not write the setting");
    }

    #[test]
    fn ancestor_fixes_cover_ide_terminals_and_js_drivers() {
        use Ancestor::*;
        assert_eq!(
            classify_ancestor("/Applications/Antigravity.app/Contents/Resources/bin/language_server", None),
            Driver("Antigravity".into())
        );
        assert_eq!(
            classify_ancestor("/Applications/Antigravity.app/Contents/MacOS/Antigravity Helper", None),
            Human
        );
        assert_eq!(classify_ancestor("/usr/local/bin/opencode-cli", None), Driver("OpenCode".into()));
        assert_eq!(
            classify_ancestor("/opt/homebrew/bin/node", Some(&v(&["node", "/x/@anthropic-ai/claude-code/cli.js"]))),
            Driver("另一个 Claude 会话".into())
        );
        assert_eq!(
            classify_ancestor("/Users/x/.local/share/claude/versions/2.0.1/claude", None),
            Driver("另一个 Claude 会话".into())
        );
        assert_eq!(
            classify_ancestor("/opt/homebrew/bin/node", Some(&v(&["node", "/usr/local/bin/gemini"]))),
            Driver("Gemini".into())
        );
        assert_eq!(classify_ancestor("/opt/homebrew/bin/node", Some(&v(&["node", "npx", "claude"]))), Transparent);
    }

    #[test]
    fn driver_decision_stops_at_first_decisive_ancestor() {
        use Ancestor::*;
        // Terminal → zsh → claude -p: a person.
        assert_eq!(decide_driver(&[Transparent, Human]), None);
        // Desktop Code tab: first-party.
        assert_eq!(decide_driver(&[ClaudeDesktop]), None);
        // Gemini → zsh → claude -p (the reported ban case).
        assert_eq!(decide_driver(&[Transparent, Driver("Gemini".into())]), Some("Gemini".into()));
        // A desktop Claude session shelling out to `claude -p`: Claude drives Claude.
        assert_eq!(
            decide_driver(&[Transparent, Driver("另一个 Claude 会话".into()), ClaudeDesktop]),
            Some("另一个 Claude 会话".into())
        );
        // Detached job gets an explicit driver at the root of the chain.
        assert_eq!(decide_driver(&[Transparent, Driver("后台任务".into())]), Some("后台任务".into()));
        // Empty chain or shells only: inconclusive, never an invented driver.
        assert_eq!(decide_driver(&[Transparent]), None);
        assert_eq!(decide_driver(&[]), None);
    }

    #[test]
    fn findings_use_plain_copy_and_count_other_sessions() {
        let f = orchestrated_finding("4242", "Gemini", 3);
        assert_eq!(f.kind, KIND_ORCHESTRATED);
        assert_eq!(f.pids, vec!["4242".to_string()]);
        assert!(f.detail.contains("同时还有 2 个 Claude 会话"), "{}", f.detail);
        assert!(f.detail.contains("由 Gemini 启动") && f.title.starts_with("Gemini 正在"), "{}", f.detail);
        assert!(orchestrated_finding("1", "Python 脚本", 1).detail.contains("由 Python 脚本启动"));
        assert!(!orchestrated_finding("1", "Gemini", 1).detail.contains("同时还有"));
        assert!(burst_finding(729_000).detail.contains("约 73 万 token"));
        for s in [&f.title, &f.detail] {
            assert!(!s.contains('!') && !s.contains('！'), "no bang copy: {s}");
            assert!(!s.contains("保证"), "never promise safety: {s}");
        }
    }

    #[test]
    fn usage_lines_parse_and_ignore_noise() {
        let line = br#"{"type":"assistant","timestamp":"2026-12-04T14:50:01.082Z","message":{"id":"msg_1","usage":{"input_tokens":2,"output_tokens":1832}}}"#;
        let (id, ts, t) = parse_usage_line(line).expect("parse");
        assert_eq!((id.as_str(), t), ("msg_1", 1832));
        assert_eq!(ts, 1_796_395_801);
        assert!(parse_usage_line(br#"{"type":"user","message":{"content":"output_tokens"}}"#).is_none());
        assert!(parse_usage_line(b"not json \"output_tokens\"").is_none());
        assert!(parse_usage_line(b"").is_none());
    }

    #[test]
    fn hourly_scan_is_incremental_deduplicated_and_windowed() {
        let root = std::env::temp_dir().join(format!("cs-usage-{}-{}", std::process::id(), crate::shield_events::now_ts()));
        let proj = root.join("-Users-x-proj");
        fs::create_dir_all(&proj).unwrap();
        let now = crate::shield_events::now_ts();
        let iso = |ts: i64| chrono::DateTime::from_timestamp(ts, 0).unwrap().to_rfc3339();
        let line = |id: &str, ts: i64, t: u64| {
            format!(r#"{{"type":"assistant","timestamp":"{}","message":{{"id":"{}","usage":{{"output_tokens":{}}}}}}}"#, iso(ts), id, t)
        };
        let file = proj.join("s.jsonl");
        // Same message logged twice (two content blocks) counts once; 2h-old and future messages are outside the window.
        let body = format!("{}\n{}\n{}\n{}\n", line("a", now - 60, 500), line("a", now - 60, 500), line("old", now - 7200, 9_000), line("future", now + 600, 50_000));
        fs::write(&file, body).unwrap();
        let mut st = BurstState { root: root.clone(), ..BurstState::default() };
        assert_eq!(scan_projects(&mut st, &root, now), Some(500));
        // Append: only new bytes are read; a half-written line waits for the next pass.
        let mut f = fs::OpenOptions::new().append(true).open(&file).unwrap();
        use std::io::Write;
        write!(f, "{}\n{{\"type\":\"assist", line("b", now - 10, 700)).unwrap();
        assert_eq!(scan_projects(&mut st, &root, now), Some(1200));
        assert_eq!(scan_projects(&mut BurstState::default(), &root.join("missing"), now), None);
        let _ = fs::remove_dir_all(&root);
    }
}
