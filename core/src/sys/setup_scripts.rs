//! Shell wrappers and LaunchAgent plist templates rendered by `setup.rs`.

#[cfg(unix)]
use crate::setup::xml_escape;

/// OAuth interceptor placed first on PATH for Claude Code sessions (`open` / `$BROWSER`).
/// Strictly matches Claude/Anthropic hosts or known OAuth IdPs carrying Claude redirect targets,
/// and delegates to `claude-shield-core aegis open-oauth` without double-copying/double-notifying.
#[cfg(unix)]
pub(crate) const OAUTH_INTERCEPTOR_SCRIPT: &str = r#"#!/usr/bin/env bash
# Claude Shield Managed Wrapper
set -euo pipefail
shopt -s nocasematch
is_claude_oauth_arg() {
  local u="$1"
  if [[ "${u}" =~ ^https?://([^/?#]*\.)?(claude\.ai|anthropic\.com|claude\.com)(:|/|\?|#|$) ]]; then
    return 0
  fi
  if [[ "${u}" =~ ^https?://([^/?#]*\.)?(accounts\.google\.com|appleid\.apple\.com|login\.microsoftonline\.com|login\.live\.com)(:|/|\?) ]]; then
    if [[ "${u}" == *"claude.ai"* || "${u}" == *"anthropic.com"* || "${u}" == *"claude.com"* ]]; then
      return 0
    fi
  fi
  return 1
}
for arg in "$@"; do
  if is_claude_oauth_arg "${arg}"; then
    CORE="$HOME/.local/bin/claude-shield-core"
    if [[ -x "${CORE}" ]]; then
      if OUT="$(printf '%s' "${arg}" | "${CORE}" aegis open-oauth --url-stdin --json 2>/dev/null)"; then
        if [[ "${OUT}" == *'"action":"opened"'* ]]; then
          printf '\n\033[1;32m🛡️ [Claude Shield] 已在 Aegis 独立浏览器中打开授权页\033[0m\n' >&2
          exit 0
        fi
      fi
    fi
    printf 'Claude Shield: 授权页未打开，请检查 Aegis 登录接管设置后重试。\n' >&2
    exit 1
  fi
done
exec /usr/bin/open "$@"
"#;

#[cfg(unix)]
pub(crate) fn render_guard_sh(clean_ip: &str, proxy_port: u16, gate_port: u16, clean_tz: &str) -> String {
    format!(
        r#"# Claude Shield Managed Wrapper (safe to source in interactive shells)
EXPECTED_IP="${{EXPECTED_IP:-$(tr -d '[:space:]' < "$HOME/.config/claude-guard/expected_ip" 2>/dev/null || echo "{ip}")}}"
PROXY_PORT="${{PROXY_PORT:-$(tr -d '[:space:]' < "$HOME/.config/claude-guard/proxy_port" 2>/dev/null || echo "{port}")}}"
GATE_ENABLED="$(tr -d '[:space:]' < "$HOME/.config/claude-guard/gate_enabled" 2>/dev/null || echo "1")"
GATE_PORT="$(tr -d '[:space:]' < "$HOME/.config/claude-guard/gate_port" 2>/dev/null || echo "{gport}")"
ACTIVE_PORT="${{PROXY_PORT}}"
if [[ "${{GATE_ENABLED}}" == "1" || "${{GATE_ENABLED}}" == "true" ]]; then
  ACTIVE_PORT="${{GATE_PORT}}"
fi
TARGET_TZ="${{TARGET_TZ:-$(tr -d '[:space:]' < "$HOME/.config/claude-guard/target_tz" 2>/dev/null || echo "{tz}")}}"
PROXY_HTTP="http://127.0.0.1:${{ACTIVE_PORT}}"
PROXY_SOCKS="socks5h://127.0.0.1:${{ACTIVE_PORT}}"
check_claude_guard() {{
  if [[ -x "$HOME/.local/bin/claude-shield-core" ]]; then
    "$HOME/.local/bin/claude-shield-core" gate
    return $?
  fi
  echo "CLAUDE_GUARD_ERR:claude-shield-core not found"
  return 1
}}
export_claude_env() {{
  export TZ="${{TARGET_TZ}}"
  export LANG="en_US.UTF-8"
  export LC_ALL="en_US.UTF-8"
  export HTTP_PROXY="${{PROXY_HTTP}}" HTTPS_PROXY="${{PROXY_HTTP}}" ALL_PROXY="${{PROXY_SOCKS}}"
  export http_proxy="${{PROXY_HTTP}}" https_proxy="${{PROXY_HTTP}}" all_proxy="${{PROXY_SOCKS}}"
  export NO_PROXY="localhost,127.0.0.1,::1" no_proxy="localhost,127.0.0.1,::1"
  export NODE_OPTIONS="${{NODE_OPTIONS:+${{NODE_OPTIONS}} }}--dns-result-order=ipv4first --no-network-family-autoselection"
  export NODE_USE_ENV_PROXY="1"
  export CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1"
  export CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY="1"
  export CLAUDE_CODE_ENABLE_TELEMETRY="0"
  export DISABLE_TELEMETRY="1"
  export DISABLE_ERROR_REPORTING="1"
  export DISABLE_BUG_COMMAND="1"
  export DISABLE_AUTOUPDATER="1"
  export OTEL_SDK_DISABLED="1"
  export DO_NOT_TRACK="1"
  if [[ -x "$HOME/.local/lib/claude-guard-bin/open" ]]; then
    case ":${{PATH}}:" in
      *":$HOME/.local/lib/claude-guard-bin:"*) ;;
      *) export PATH="$HOME/.local/lib/claude-guard-bin:${{PATH}}" ;;
    esac
    export BROWSER="$HOME/.local/lib/claude-guard-bin/open"
  fi
}}
"#,
        ip = clean_ip,
        port = proxy_port,
        gport = gate_port,
        tz = clean_tz
    )
}

#[cfg(unix)]
pub(crate) fn render_cli_wrapper(real_claude: &str) -> String {
    format!(
        r#"#!/usr/bin/env bash
# Claude Shield Managed Wrapper
set -euo pipefail
REAL_CLAUDE='{real}'
if [[ ! -x "${{REAL_CLAUDE}}" ]]; then
  REAL_CLAUDE="$(which -a claude 2>/dev/null | grep -Fxv "$HOME/.local/bin/claude" | head -n 1 || true)"
fi
exec "$HOME/.local/bin/claude-shield-core" exec-cli "${{REAL_CLAUDE}}" "$@"
"#,
        real = real_claude.replace('\'', "'\\''")
    )
}

/// Radar LaunchAgent plist (`AbandonProcessGroup=true` keeps detached updater helper alive across app restart).
#[cfg(unix)]
pub(crate) fn render_radar_plist(app_bundle_path: &str) -> String {
    let app_exec = format!("{}/Contents/MacOS/ClaudeShield", app_bundle_path.trim_end_matches('/'));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>com.local.claude.shield.radar</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exec}</string>
    <string>--radar-only</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><false/>
  <key>AbandonProcessGroup</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#,
        exec = xml_escape(&app_exec)
    )
}

#[cfg(unix)]
pub(crate) fn render_patrol_plist(core_path: &str, log_path: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>com.local.claude.shield.patrol</string>
  <key>ProgramArguments</key>
  <array>
    <string>{core}</string>
    <string>patrol</string>
    <string>--notify</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>StartCalendarInterval</key>
  <dict>
    <key>Hour</key><integer>9</integer>
    <key>Minute</key><integer>30</integer>
  </dict>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#,
        core = xml_escape(core_path),
        log = xml_escape(log_path)
    )
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    use super::OAUTH_INTERCEPTOR_SCRIPT;

    #[cfg(target_os = "macos")]
    #[test]
    fn managed_oauth_handoff_uses_stdin_and_never_prints_the_url() -> Result<(), Box<dyn std::error::Error>> {
        let home = crate::TestTempPath(std::env::temp_dir().join(format!("shield-pipe-{}", std::process::id())));
        let bin = home.join(".local/bin");
        std::fs::create_dir_all(&bin)?;
        let shim = bin.join("open");
        crate::setup::write_executable(&shim, OAUTH_INTERCEPTOR_SCRIPT)?;
        crate::setup::write_executable(
            &bin.join("claude-shield-core"),
            r#"#!/bin/bash
set -eu
[[ "$*" == "aegis open-oauth --url-stdin --json" ]]
[[ "$(cat)" == 'https://claude.ai/oauth?code=private-marker&state=%26' ]]
echo '{"action":"opened"}'
"#,
        )?;
        let output = std::process::Command::new(shim)
            .env("HOME", &home.0)
            .arg("https://claude.ai/oauth?code=private-marker&state=%26")
            .output()?;
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("private-marker"));
        Ok(())
    }
}
