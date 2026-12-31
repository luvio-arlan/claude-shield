#!/usr/bin/env bash
# Local Install & Live Reload: rebuild core + Claude Shield + Aegis into /Applications and relaunch
# the menu bar radar. Uses the same toolchain as release builds (scripts/toolchain.sh).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/toolchain.sh
source "${SCRIPT_DIR}/toolchain.sh"
REPO_ROOT="${TOOLCHAIN_ROOT}"
APP="/Applications/Claude Shield.app"
VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "${REPO_ROOT}/core/Cargo.toml")"

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/claude-shield-reload.XXXXXX")"
trap 'rm -rf "${STAGE}"' EXIT
(cd "${REPO_ROOT}/core" && MACOSX_DEPLOYMENT_TARGET="${SHIELD_MIN_MACOS}" cargo build --locked --release --quiet)
verify_core_min_macos
assemble_shield_bundle "${STAGE}/Claude Shield.app" "${VERSION}"
codesign --verify --strict --deep "${STAGE}/Claude Shield.app"
domain="gui/$(id -u)"
gate_job="${domain}/com.local.claude.shield.gate"
patrol_job="${domain}/com.local.claude.shield.patrol"
patrol_plist="${HOME}/Library/LaunchAgents/com.local.claude.shield.patrol.plist"
core="${APP}/Contents/MacOS/claude-shield-core"
old_pid="$("${STAGE}/Claude Shield.app/Contents/MacOS/claude-shield-core" gate-control status --json |
  python3 -c 'import json, sys; print(json.load(sys.stdin).get("daemon_pid") or "")')"
quit_process ClaudeShield
swap_app_bundle "${STAGE}/Claude Shield.app" "${APP}"

# Keep the CLI used by wrappers / the gate LaunchAgent in lockstep (atomic rename).
if [[ -d "${HOME}/.local/bin" ]]; then
  TMP_CORE="$(mktemp "${HOME}/.local/bin/.claude-shield-core.tmp.XXXXXXXX")"
  cp "${APP}/Contents/MacOS/claude-shield-core" "${TMP_CORE}"
  chmod 755 "${TMP_CORE}"
  mv -f "${TMP_CORE}" "${HOME}/.local/bin/claude-shield-core"
fi
# A replaced ad-hoc binary can fail the previous launchd registration's launch constraint.
# Re-register loaded jobs. The core owns the gate bootstrap, bind retry and fallback.
if [[ -n "${old_pid}" ]] || launchctl print "${gate_job}" >/dev/null 2>&1; then
  if launchctl print "${gate_job}" >/dev/null 2>&1; then
    launchctl bootout "${gate_job}"
  fi
  "${core}" gate-control shutdown >/dev/null 2>&1 || true
  for _ in {1..40}; do
    [[ -n "${old_pid}" ]] && kill -0 "${old_pid}" 2>/dev/null || break
    sleep 0.05
  done
  "${core}" gate-control start --json | python3 -c '
import json, sys
status = json.load(sys.stdin)
if not status.get("running") or not status.get("daemon_pid") or str(status["daemon_pid"]) == sys.argv[1] or status.get("core_version") != sys.argv[2]:
    sys.exit("Gate did not restart with the new core")
' "${old_pid}" "${VERSION}"
fi
if [[ -f "${patrol_plist}" ]] && launchctl print "${patrol_job}" >/dev/null 2>&1; then
  launchctl bootout "${patrol_job}"
  launchctl bootstrap "${domain}" "${patrol_plist}"
fi
"${APP}/Contents/MacOS/claude-shield-core" aegis install --from "${APP}" || true

# Founder-only opt-in (`SHIELD_FOUNDER_BUILD=1`) reserves Guardian Pass NO.0001 once (never overwrites).
SERIAL_FILE="${HOME}/.config/claude-guard/guardian-serial.json"
if [[ "${SHIELD_FOUNDER_BUILD:-0}" == "1" && ! -e "${SERIAL_FILE}" && ! -L "${SERIAL_FILE}" ]]; then
  mkdir -p "$(dirname "${SERIAL_FILE}")"
  chmod 700 "$(dirname "${SERIAL_FILE}")"
  umask 077
  printf '{"serial":1,"source":"founder","assigned_at":%s}\n' "$(date +%s)" > "${SERIAL_FILE}"
  chmod 600 "${SERIAL_FILE}"
fi

open -a "${APP}" --args --radar-only
echo "✅ Reloaded Claude Shield v${VERSION} + Aegis"
