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

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "ERROR: macOS (swiftc) is required to verify app/Sources and browser/Sources" >&2
  exit 1
fi

# Separate toolchains and output directories. Each subshell is fail-fast.
(
  echo "🦀 [2/5] Running Rust clippy (-D warnings)..."
  cargo clippy --manifest-path "${REPO_ROOT}/core/Cargo.toml" --all-targets --quiet -- -D warnings

  echo "🧪 [3/5] Running Rust test suite..."
  cargo test --manifest-path "${REPO_ROOT}/core/Cargo.toml" --quiet

  if [[ -f "${REPO_ROOT}/mobile/core-ffi/Cargo.toml" ]]; then
    echo "📱 [Mobile-FFI] Clippy (-D warnings) & tests for claude-shield-mobile-ffi..."
    cargo clippy --manifest-path "${REPO_ROOT}/mobile/core-ffi/Cargo.toml" --all-targets --quiet -- -D warnings
    cargo test --manifest-path "${REPO_ROOT}/mobile/core-ffi/Cargo.toml" --quiet
  fi
) &
rust_pid=$!
(
  echo "🦅 [4/5] Typechecking Claude Shield (app/Sources, macOS ${SHIELD_MIN_MACOS}+)..."
  shield_swiftc -typecheck
  shield_gate_tests

  echo "🛡️  [5/5] Typechecking Aegis browser (browser/Sources, macOS ${AEGIS_MIN_MACOS}+)..."
  aegis_swiftc -typecheck
  bash "${SCRIPT_DIR}/test-aegis-store.sh"
  bash "${SCRIPT_DIR}/test-aegis-purge.sh"
  bash "${SCRIPT_DIR}/test-aegis-security.sh"
) &
swift_pid=$!
failed=0
wait "$rust_pid" || failed=1
wait "$swift_pid" || failed=1
if (( failed )); then exit 1; fi

echo "✅ All Claude Shield quality gates passed."
