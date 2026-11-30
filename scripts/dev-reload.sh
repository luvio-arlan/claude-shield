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

STAGE="${TMPDIR:-/tmp}/claude-shield-reload.$$"
rm -rf "${STAGE}" && mkdir -p "${STAGE}"
(cd "${REPO_ROOT}/core" && MACOSX_DEPLOYMENT_TARGET="${SHIELD_MIN_MACOS}" cargo build --release --quiet)
verify_core_min_macos
assemble_shield_bundle "${STAGE}/Claude Shield.app" "${VERSION}"
quit_process ClaudeShield
swap_app_bundle "${STAGE}/Claude Shield.app" "${APP}"
rm -rf "${STAGE}"

# Keep the CLI used by wrappers / the gate LaunchAgent in lockstep (atomic rename).
if [[ -d "${HOME}/.local/bin" ]]; then
  cp "${APP}/Contents/MacOS/claude-shield-core" "${HOME}/.local/bin/.claude-shield-core.tmp.$$"
  chmod +x "${HOME}/.local/bin/.claude-shield-core.tmp.$$"
  mv -f "${HOME}/.local/bin/.claude-shield-core.tmp.$$" "${HOME}/.local/bin/claude-shield-core"
fi
# Restart the running 0ms gate daemon (if loaded) so it immediately runs the fresh binary.
launchctl kickstart -k "gui/$(id -u)/com.local.claude.shield.gate" >/dev/null 2>&1 || true
"${APP}/Contents/MacOS/claude-shield-core" aegis install --from "${APP}" || true

# Founder-only opt-in (`SHIELD_FOUNDER_BUILD=1`) reserves Guardian Pass NO.0001 once (never overwrites).
SERIAL_FILE="${HOME}/.config/claude-guard/guardian-serial.json"
if [[ "${SHIELD_FOUNDER_BUILD:-0}" == "1" && ! -f "${SERIAL_FILE}" ]]; then
  mkdir -p "$(dirname "${SERIAL_FILE}")"
  chmod 700 "$(dirname "${SERIAL_FILE}")"
  umask 077
  printf '{"serial":1,"source":"founder","assigned_at":%s}\n' "$(date +%s)" > "${SERIAL_FILE}"
  chmod 600 "${SERIAL_FILE}"
fi

open -a "${APP}" --args --radar-only
echo "✅ Reloaded Claude Shield v${VERSION} + Aegis"
