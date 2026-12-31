#!/usr/bin/env bash
# Claude Shield — Unified macOS Protection Suite Installer (Rust Core + SwiftUI Radar)
# Delegates all wrapper/settings/LaunchAgent setup to `claude-shield-core setup` (Single Source of Truth).
set -euo pipefail

EXPECTED_IP=""
PROXY_PORT="7897"
TARGET_TZ="America/Los_Angeles"
ENABLE_AUTOSTART="1"
ENABLE_DAILY_PATROL="1"
HIDE_ORIGINAL="1"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/toolchain.sh
source "${SCRIPT_DIR}/toolchain.sh"
REPO_ROOT="${TOOLCHAIN_ROOT}"
VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "${REPO_ROOT}/core/Cargo.toml")"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --ip) [[ $# -ge 2 ]] || { echo "Error: --ip requires a value." >&2; exit 1; }; EXPECTED_IP="$2"; shift 2 ;;
    --port) [[ $# -ge 2 ]] || { echo "Error: --port requires a value." >&2; exit 1; }; PROXY_PORT="$2"; shift 2 ;;
    --tz) [[ $# -ge 2 ]] || { echo "Error: --tz requires a value." >&2; exit 1; }; TARGET_TZ="$2"; shift 2 ;;
    --no-autostart) ENABLE_AUTOSTART="0"; shift ;;
    --no-patrol) ENABLE_DAILY_PATROL="0"; shift ;;
    --no-hide) HIDE_ORIGINAL="0"; shift ;;
    -h|--help)
      echo "Usage: $0 --ip <DEDICATED_IP> [--port 7897] [--tz America/Los_Angeles] [--no-autostart] [--no-patrol] [--no-hide]"
      exit 0
      ;;
    *) echo "Unknown arg: $1" >&2; exit 1 ;;
  esac
done

if [[ -z "${EXPECTED_IP}" ]]; then
  if [[ -f "$HOME/.config/claude-guard/expected_ip" ]]; then
    EXPECTED_IP="$(tr -d '[:space:]' < "$HOME/.config/claude-guard/expected_ip")"
  else
    echo "Error: --ip <DEDICATED_IP> is required." >&2
    exit 1
  fi
fi

mkdir -p "$HOME/.local/bin"

# 1. Build Native Rust Core Engine (claude-shield-core)
CORE_BIN="$HOME/.local/bin/claude-shield-core"
if command -v cargo >/dev/null 2>&1 && [[ -f "${REPO_ROOT}/core/Cargo.toml" ]]; then
  echo "🦀 Building native Rust core engine v${VERSION} (claude-shield-core)..."
  (cd "${REPO_ROOT}/core" && MACOSX_DEPLOYMENT_TARGET="${SHIELD_MIN_MACOS}" cargo build --locked --release --quiet)
  verify_core_min_macos
  CORE_TMP="$(mktemp "${CORE_BIN}.tmp.XXXXXXXX")"
  cp "${REPO_ROOT}/core/target/release/claude-shield-core" "${CORE_TMP}"
  chmod 755 "${CORE_TMP}"
  mv -f "${CORE_TMP}" "${CORE_BIN}"
  echo "✅ Built native Rust core: ${CORE_BIN}"
elif [[ ! -x "${CORE_BIN}" ]]; then
  echo "❌ Neither cargo nor an existing ${CORE_BIN} was found. Install Rust via rustup (https://rustup.rs) or use the .dmg installer." >&2
  exit 1
fi

# Remove legacy split apps if present
quit_process ClaudeGuard
quit_process ClaudeShield
quit_process Aegis
rm -rf "/Applications/Claude Safe.app" "/Applications/Claude Guard.app"

# 2. Build Unified Native SwiftUI App + Embed Rust Core Binary
SHIELD_APP="/Applications/Claude Shield.app"
if command -v swiftc >/dev/null 2>&1 && [[ -n "$(find "${REPO_ROOT}/app/Sources" -name '*.swift' -print -quit 2>/dev/null)" ]]; then
  STAGE="$(mktemp -d "${TMPDIR:-/tmp}/claude-shield-install.XXXXXX")"
  trap 'rm -rf "${STAGE}"' EXIT
  echo "🦅 Assembling Claude Shield.app + embedded Aegis.app (static Rust FFI, signed)..."
  assemble_shield_bundle "${STAGE}/Claude Shield.app" "${VERSION}"
  swap_app_bundle "${STAGE}/Claude Shield.app" "${SHIELD_APP}"
  echo "✅ Built ${SHIELD_APP} v${VERSION} (Rust Core + SwiftUI Console & Radar + Aegis browser)"
fi

# 3. Delegate all local hardening, wrappers, settings.json & LaunchAgents to Rust Core (Single Source of Truth)
SETUP_ARGS=(
  --ip "${EXPECTED_IP}"
  --port "${PROXY_PORT}"
  --tz "${TARGET_TZ}"
  --app-path "${SHIELD_APP}"
)
[[ "${HIDE_ORIGINAL}" == "0" ]] && SETUP_ARGS+=(--no-hide)
[[ "${ENABLE_AUTOSTART}" == "0" ]] && SETUP_ARGS+=(--no-autostart)
[[ "${ENABLE_DAILY_PATROL}" == "0" ]] && SETUP_ARGS+=(--no-patrol)

"${CORE_BIN}" setup "${SETUP_ARGS[@]}"

echo ""
echo "🎉 Claude Shield v${VERSION} installed successfully!"
echo "👉 Run 'claude-shield purity' for a multi-source IP purity & DNS/IPv6 leak audit in terminal."
echo "👉 Open /Applications/Claude Shield.app from Spotlight/Launchpad to launch Claude & radar."
echo "👉 Open /Applications/Aegis.app for the isolated, identity-pinned browser."
