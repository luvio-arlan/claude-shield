#!/usr/bin/env bash
# Single Source of Truth Quality Gate for Claude Shield + Aegis (Local + CI + Release)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/toolchain.sh
source "${SCRIPT_DIR}/toolchain.sh"
REPO_ROOT="${TOOLCHAIN_ROOT}"
cd "${REPO_ROOT}"

echo "🌱 [1/6] Running AI-Native Garden guardrails..."
python3 "${REPO_ROOT}/scripts/garden-guard.py"
python3 -B "${SCRIPT_DIR}/test-release-checks.py"
python3 -B "${SCRIPT_DIR}/test-publication.py"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "ERROR: macOS (swiftc) is required to verify app/Sources and browser/Sources" >&2
  exit 1
fi

# Three independent lanes, each fail-fast in its own subshell.
(
  echo "🦀 [2/6] Running Rust clippy (-D warnings)..."
  cargo clippy --locked --manifest-path "${REPO_ROOT}/core/Cargo.toml" --all-targets --quiet -- -D warnings

  echo "🧪 [3/6] Running Rust test suite..."
  bash "${SCRIPT_DIR}/test-build-paths.sh"
  cargo test --locked --manifest-path "${REPO_ROOT}/core/Cargo.toml" --quiet

  if [[ -f "${REPO_ROOT}/mobile/core-ffi/Cargo.toml" ]]; then
    echo "📱 [Mobile-FFI] Clippy (-D warnings) & tests for claude-shield-mobile-ffi..."
    cargo clippy --locked --manifest-path "${REPO_ROOT}/mobile/core-ffi/Cargo.toml" --all-targets --quiet -- -D warnings
    cargo test --locked --manifest-path "${REPO_ROOT}/mobile/core-ffi/Cargo.toml" --quiet
  fi
) &
rust_pid=$!
(
  echo "🦅 [4/6] Typechecking Claude Shield (app/Sources, macOS ${SHIELD_MIN_MACOS}+)..."
  shield_swiftc -typecheck
  shield_gate_tests
) &
app_pid=$!
(
  echo "🛡️  [5/6] Typechecking Aegis browser (browser/Sources, macOS ${AEGIS_MIN_MACOS}+)..."
  aegis_swiftc -typecheck
  echo "🧭 [6/6] Running Aegis behavior suites..."
  bash "${SCRIPT_DIR}/test-aegis-store.sh"
  bash "${SCRIPT_DIR}/test-aegis-purge.sh"
  bash "${SCRIPT_DIR}/test-aegis-security.sh"
) &
aegis_pid=$!
failed=0
wait "$rust_pid" || { echo "❌ Rust lane failed." >&2; failed=1; }
wait "$app_pid" || { echo "❌ Claude Shield typecheck/tests failed." >&2; failed=1; }
wait "$aegis_pid" || { echo "❌ Aegis typecheck/tests failed." >&2; failed=1; }
if (( failed )); then exit 1; fi

echo "✅ All Claude Shield quality gates passed."
