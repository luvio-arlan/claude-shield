#!/usr/bin/env bash
# Single Source of Truth Quality Gate for Claude Shield + Aegis (Local + CI + Release)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/toolchain.sh
source "${SCRIPT_DIR}/toolchain.sh"
REPO_ROOT="${TOOLCHAIN_ROOT}"
cd "${REPO_ROOT}"

echo "🌱 [1/5] Running AI-Native Garden guardrails..."
python3 "${REPO_ROOT}/scripts/garden-guard.py"

echo "🦀 [2/5] Running Rust clippy (-D warnings)..."
cargo clippy --manifest-path "${REPO_ROOT}/core/Cargo.toml" --all-targets --quiet -- -D warnings

echo "🧪 [3/5] Running Rust test suite..."
cargo test --manifest-path "${REPO_ROOT}/core/Cargo.toml" --quiet

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "ERROR: macOS (swiftc) is required to verify app/Sources and browser/Sources" >&2
  exit 1
fi

echo "🦅 [4/5] Typechecking Claude Shield (app/Sources, macOS ${SHIELD_MIN_MACOS}+)..."
shield_swiftc -typecheck
shield_gate_tests

echo "🛡️  [5/5] Typechecking Aegis browser (browser/Sources, macOS ${AEGIS_MIN_MACOS}+)..."
aegis_swiftc -typecheck
bash "${SCRIPT_DIR}/test-aegis-store.sh"
bash "${SCRIPT_DIR}/test-aegis-purge.sh"

if [[ -f "${REPO_ROOT}/windows/firewall-svc/Cargo.toml" ]]; then
  echo "🪟 [Win-FW] Testing Windows WFP firewall planner & protocol..."
  cargo clippy --manifest-path "${REPO_ROOT}/windows/firewall-svc/Cargo.toml" --all-targets --quiet -- -D warnings
  cargo test --manifest-path "${REPO_ROOT}/windows/firewall-svc/Cargo.toml" --quiet
fi

if [[ -f "${REPO_ROOT}/windows/aegis/Cargo.toml" ]]; then
  echo "🪟 [Win-Aegis] Testing Windows Aegis rules, guard & store..."
  cargo clippy --manifest-path "${REPO_ROOT}/windows/aegis/Cargo.toml" --all-targets --quiet -- -D warnings
  cargo test --manifest-path "${REPO_ROOT}/windows/aegis/Cargo.toml" --quiet
fi

if [[ -d "${REPO_ROOT}/windows/app/node_modules" ]]; then
  echo "🪟 [Win-UI] Running Windows BoardUI frontend typecheck, lint, unit tests & build..."
  pnpm --dir windows/app run typecheck
  pnpm --dir windows/app run lint
  pnpm --dir windows/app run test:unit
  pnpm --dir windows/app run build
  python3 "${REPO_ROOT}/scripts/check-perf-budget.py" --assets --frontend
else
  echo "⚠️  [Win-UI] SKIPPED (no windows/app/node_modules): run 'pnpm install' in windows/app to enable; scripts/check.ps1 always enforces it in Windows CI."
fi

if [[ -f "${REPO_ROOT}/windows/app/src-tauri/Cargo.toml" ]]; then
  echo "🪟 [Win-Tauri] Clippy (-D warnings) & host tests for Windows Tauri backend..."
  cargo clippy --manifest-path "${REPO_ROOT}/windows/app/src-tauri/Cargo.toml" --all-targets --quiet -- -D warnings
  cargo test --manifest-path "${REPO_ROOT}/windows/app/src-tauri/Cargo.toml" --quiet
fi

if [[ -f "${REPO_ROOT}/mobile/core-ffi/Cargo.toml" ]]; then
  echo "📱 [Mobile-FFI] Clippy (-D warnings) & tests for claude-shield-mobile-ffi..."
  cargo clippy --manifest-path "${REPO_ROOT}/mobile/core-ffi/Cargo.toml" --all-targets --quiet -- -D warnings
  cargo test --manifest-path "${REPO_ROOT}/mobile/core-ffi/Cargo.toml" --quiet
fi

echo "✅ All Claude Shield quality gates passed."
