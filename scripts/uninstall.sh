#!/usr/bin/env bash
# Claude Shield — One-Click Uninstall & Full System Restore
set -euo pipefail

killall ClaudeShield 2>/dev/null || true
killall Aegis 2>/dev/null || true

CORE_BIN=""
if [[ -x "/Applications/Claude Shield.app/Contents/MacOS/claude-shield-core" ]]; then
  CORE_BIN="/Applications/Claude Shield.app/Contents/MacOS/claude-shield-core"
elif [[ -x "$HOME/.local/bin/claude-shield-core" ]]; then
  CORE_BIN="$HOME/.local/bin/claude-shield-core"
fi

if [[ -n "${CORE_BIN}" ]]; then
  "${CORE_BIN}" uninstall --remove-app
else
  echo "⚠️  未找到 claude-shield-core，正在执行兜底还原..."
  USER_UID="$(id -u)"
  for plist in \
    "$HOME/Library/LaunchAgents/com.local.claude.shield.radar.plist" \
    "$HOME/Library/LaunchAgents/com.local.claude.shield.patrol.plist" \
    "$HOME/Library/LaunchAgents/com.local.claude.shield.gate.plist"; do
    if [[ -f "${plist}" ]]; then
      launchctl bootout "gui/${USER_UID}" "${plist}" 2>/dev/null || true
      rm -f "${plist}"
    fi
  done
  killall claude-shield-core 2>/dev/null || true
  if [[ -d "$HOME/.local/apps/Claude.app" && ! -d "/Applications/Claude.app" ]]; then
    chflags nohidden "$HOME/.local/apps" "$HOME/.local/apps/Claude.app" 2>/dev/null || true
    mv "$HOME/.local/apps/Claude.app" "/Applications/Claude.app"
    /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "/Applications/Claude.app" >/dev/null 2>&1 || true
    echo "✅ 已还原原版 /Applications/Claude.app"
  fi
  if [[ -f "$HOME/.local/bin/claude" && ! -L "$HOME/.local/bin/claude" ]] && grep -qE "claude-shield|claude-guard" "$HOME/.local/bin/claude" 2>/dev/null; then
    rm -f "$HOME/.local/bin/claude"
  fi
  for rc in "$HOME/.zshrc" "$HOME/.zshenv" "$HOME/.zprofile" "$HOME/.bash_profile" "$HOME/.bashrc" "$HOME/.config/fish/config.fish"; do
    if [[ -f "${rc}" ]] && grep -q "# >>> Claude Shield >>>" "${rc}" 2>/dev/null; then
      target_rc="${rc}"
      if [[ -L "${rc}" ]]; then
        target_rc="$(python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "${rc}" 2>/dev/null || echo "${rc}")"
      fi
      tmp_rc="$(mktemp "${target_rc}.shield-uninstall.XXXXXXXX")"
      if awk '
        /^[[:space:]]*# >>> Claude Shield >>>[[:space:]]*$/ {
          if (in_block) { printf "%s", buf; buf = "" }
          in_block = 1; buf = $0 ORS; next
        }
        in_block && /^[[:space:]]*# <<< Claude Shield <<<[[:space:]]*$/ { in_block = 0; buf = ""; next }
        in_block { buf = buf $0 ORS; next }
        { print }
        END { if (in_block) printf "%s", buf }
      ' "${target_rc}" > "${tmp_rc}"; then
        mv -f "${tmp_rc}" "${target_rc}"
      else
        rm -f "${tmp_rc}"
      fi
    fi
  done
  rm -rf "$HOME/.local/lib/claude-guard-bin" "$HOME/.config/claude-guard" "$HOME/Applications/Claude Shield 空间" "$HOME/Applications/Aegis.app" "/Applications/Claude Shield.app" "/Applications/Aegis.app"
  rm -f "$HOME/.local/bin/claude-shield" "$HOME/.local/bin/claude-shield-core" "$HOME/.local/bin/claude-guard.sh" "$HOME/.local/bin/claude-desktop-safe"
  echo "✅ Claude Shield 已卸载并还原"
fi
