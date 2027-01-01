#!/usr/bin/env bash
# The verification path works without Secure Enclave access.
set -euo pipefail
umask 077
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${SCRIPT_DIR}/toolchain.sh"
work="$(mktemp -d "${TMPDIR:-/tmp}/shield-sign.XXXXXXXX")"
trap 'rm -rf "$work"' EXIT
compile_update_signer "$work/signer"
case "${1:-}" in
  check) "$work/signer" check ;;
  verify|sign)
    [[ $# == 2 ]] || { echo "Expected a release folder." >&2; exit 2; }
    version="$(cat "$TOOLCHAIN_ROOT/VERSION")"
    python3 "$SCRIPT_DIR/gen-changelog.py" "$version" --extract > "$work/notes.md"
    test -s "$work/notes.md"
    "$work/signer" "$1" "v$version" "$2" "$work/notes.md" ;;
  *) echo "Usage: update-signature.sh check | verify <release-folder>" >&2; exit 2 ;;
esac
