#!/usr/bin/env bash
# Unified single entry point for Claude Shield: dev | lint | audit | test | build | release | clean | hooks
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
cd "${REPO_ROOT}"

usage() {
  cat <<'EOF'
Usage: ./scripts/shield.sh <command> [args...]
  dev                 Rebuild and live-reload Claude Shield on this machine
  lint                Run all static guardrails, clippy, swiftc typecheck
  audit               Check both Cargo.lock files against RustSec (online)
  test                Run macOS quality checks and Rust tests
  build [X.Y.Z]       Run full quality gate and build release artifacts
  release <X.Y.Z>     Sync version, update CHANGELOG, run full gate, tag & push release
  clean               Remove local target/, dist/ and tool caches (keep .claude/)
  hooks               Configure git core.hooksPath to .githooks
EOF
}

cmd="${1:-help}"
shift || true

case "${cmd}" in
  dev|lint|audit|test|build|release)
    [[ "$(uname -s)" == Darwin ]] || { echo "Claude Shield requires macOS." >&2; exit 1; }
    ;;
esac

case "${cmd}" in
  dev)
    exec "${SCRIPT_DIR}/dev-reload.sh" "$@"
    ;;
  lint)
    python3 "${SCRIPT_DIR}/garden-guard.py"
    cargo clippy --locked --manifest-path core/Cargo.toml --all-targets --quiet -- -D warnings
    cargo clippy --locked --manifest-path mobile/core-ffi/Cargo.toml --all-targets --quiet -- -D warnings
    bash -c 'source scripts/toolchain.sh && shield_swiftc -typecheck && aegis_swiftc -typecheck'
    echo "✅ shield lint passed."
    ;;
  audit)
    exec "${SCRIPT_DIR}/audit-deps.sh"
    ;;
  test)
    exec "${SCRIPT_DIR}/check.sh" "$@"
    ;;
  build)
    exec "${SCRIPT_DIR}/build-release.sh" "$@"
    ;;
  release)
    exec "${SCRIPT_DIR}/release.sh" "$@"
    ;;
  clean)
    rm -rf \
      "${REPO_ROOT}/core/target" \
      "${REPO_ROOT}/mobile/core-ffi/target" \
      "${REPO_ROOT}/dist"
    find "${REPO_ROOT}" -maxdepth 4 -not -path '*/.git/*' -not -path '*/.claude/*' -not -path '*/node_modules/*' \
      \( -name '__pycache__' -o -name '.DS_Store' \) -exec rm -rf {} + 2>/dev/null || true
    echo "✅ Cleaned local build caches and workspace junk."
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
