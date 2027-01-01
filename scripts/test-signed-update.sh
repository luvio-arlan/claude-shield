#!/usr/bin/env bash
# Exercise the client against an independently signed draft, or a live release API response.
set -euo pipefail
umask 077
source "$(dirname "$0")/toolchain.sh"
[[ $# == 1 || $# == 2 ]] || { echo "Expected a release directory [and release JSON]." >&2; exit 2; }
root="$(cd "$1" && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/shield-update-test.XXXXXXXX")"
trap 'rm -rf "$work"' EXIT
version="$(cat "$TOOLCHAIN_ROOT/VERSION")"
python3 "$TOOLCHAIN_ROOT/scripts/gen-changelog.py" "$version" --extract > "$work/notes.md"
app="$work/Updater Test.app"
mkdir -p "$app/Contents/MacOS"
plist="$app/Contents/Info.plist"
plutil -create xml1 "$plist"
plutil -insert CFBundleIdentifier -string com.local.claude.shield "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
plutil -insert CFBundleExecutable -string Smoke "$plist"
plutil -insert CFBundleShortVersionString -string 0.0.0 "$plist"
plutil -insert CFBundleVersion -string 0.0.0 "$plist"
compile_updater_test SignedUpdateSmoke "$app/Contents/MacOS/Smoke"
codesign --force --sign - "$app"
shift
"$app/Contents/MacOS/Smoke" "$root" "$work" "v$version" "$work/notes.md" "$@"
