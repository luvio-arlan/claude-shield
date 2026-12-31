#!/usr/bin/env bash
# Networked gate. Audit both released Rust lockfiles against the same advisory snapshot.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/toolchain.sh
source "${SCRIPT_DIR}/toolchain.sh"
cd "${TOOLCHAIN_ROOT}"
umask 077
work="$(mktemp -d "${TMPDIR:-/tmp}/shield-audit.XXXXXXXX")"
trap 'rm -rf "$work"' EXIT
version=0.23.0
audit="$(command -v cargo-audit || true)"
if [[ -z "$audit" || "$("$audit" --version)" != "cargo-audit $version" ]]; then
  echo "Installing cargo-audit $version in a temporary directory…"
  CARGO_TARGET_DIR="$work/target" cargo install --locked --quiet --debug --version "=$version" --root "$work" cargo-audit
  audit="$work/bin/cargo-audit"
fi
"$audit" --version
"$audit" audit --db "$work/advisories" --deny warnings --file core/Cargo.lock
"$audit" audit --db "$work/advisories" --no-fetch --deny warnings --file mobile/core-ffi/Cargo.lock
