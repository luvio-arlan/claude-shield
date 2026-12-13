#!/usr/bin/env bash
# Unified single entry point for Claude Shield: dev | lint | test | build | release | hooks
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "${REPO_ROOT}"

usage() {
  cat <<'EOF'
Usage: ./scripts/shield.sh <command> [args...]
  dev                 Rebuild and live-reload Claude Shield on this machine
  lint                Run all static guardrails, clippy, swiftc typecheck & frontend tsc/eslint
  test                Run all Rust, Aegis, and Windows BoardUI unit tests
  build [X.Y.Z]       Run full quality gate and build release artifacts
  release <X.Y.Z>     Sync version, update CHANGELOG, run full gate, tag & push release
  hooks               Configure git core.hooksPath to .githooks
EOF
}

cmd="${1:-help}"
shift || true

case "${cmd}" in
  dev)
    if [[ "$(uname -s)" == "Darwin" ]]; then
      exec "${SCRIPT_DIR}/dev-reload.sh" "$@"
    fi
    exec pnpm --dir windows/app run dev "$@"
    ;;
  lint)
    python3 "${SCRIPT_DIR}/garden-guard.py"
    cargo clippy --manifest-path core/Cargo.toml --all-targets --quiet -- -D warnings
    cargo clippy --manifest-path windows/firewall-svc/Cargo.toml --all-targets --quiet -- -D warnings
    cargo clippy --manifest-path windows/aegis/Cargo.toml --all-targets --quiet -- -D warnings
    cargo clippy --manifest-path windows/app/src-tauri/Cargo.toml --all-targets --quiet -- -D warnings
    cargo clippy --manifest-path mobile/core-ffi/Cargo.toml --all-targets --quiet -- -D warnings
    if [[ "$(uname -s)" == "Darwin" ]]; then
      bash -c 'source scripts/toolchain.sh && shield_swiftc -typecheck && aegis_swiftc -typecheck'
    fi
    if [[ -d "${REPO_ROOT}/windows/app/node_modules" ]]; then
      pnpm --dir windows/app run typecheck
      pnpm --dir windows/app run lint
    fi
    echo "✅ shield lint passed."
    ;;
  test)
    if [[ "$(uname -s)" == "Darwin" ]]; then
      exec "${SCRIPT_DIR}/check.sh" "$@"
    fi
    exec pwsh -File "${SCRIPT_DIR}/check.ps1" "$@"
    ;;
  build)
    if [[ "$(uname -s)" == "Darwin" ]]; then
      exec "${SCRIPT_DIR}/build-release.sh" "$@"
    fi
    exec pwsh -File "${REPO_ROOT}/windows/installer/build-release.ps1" "$@"
    ;;
  release)
    exec "${SCRIPT_DIR}/release.sh" "$@"
    ;;
  hooks)
    git config core.hooksPath .githooks
    chmod +x .githooks/commit-msg .githooks/pre-commit
    echo "✅ Git hooks enabled (.githooks)."
    ;;
  *)
    usage
    [[ "${cmd}" == "help" || "${cmd}" == "-h" || "${cmd}" == "--help" ]] || exit 1
    ;;
esac
