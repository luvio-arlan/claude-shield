#!/usr/bin/env bash
# Verify a pair of Claude Shield release packages without installing or opening either app.
set -euo pipefail
source "$(dirname "$0")/toolchain.sh"
version="$(tr -d '[:space:]' < "$TOOLCHAIN_ROOT/VERSION")"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$TOOLCHAIN_ARCH" == arm64 ]]
cd "${1:-$TOOLCHAIN_ROOT/dist}"
name="Claude-Shield-v$version-macOS-arm64"
dmg="$name.dmg"
zip="$name.zip"
python3 "$TOOLCHAIN_ROOT/scripts/release_checks.py" files "$dmg" "$zip" SHA256SUMS.txt
# Never let a downloaded manifest choose which files are opened.
shasum -a 256 "$dmg" "$zip" | cmp - SHA256SUMS.txt
echo "Verified SHA-256 for both v$version packages."
work="$(mktemp -d "${TMPDIR:-/tmp}/shield-verify.XXXXXXXX")"
volume="$work/volume"
mounted=0
cleanup() {
  if [[ $mounted == 1 ]]; then
    hdiutil detach -quiet "$volume" || {
      echo "Could not detach $volume. Verification directory preserved." >&2
      exit 1
    }
  fi
  rm -rf "$work"
}
trap cleanup EXIT
mkdir "$work/zip" "$volume"
ditto -x -k "$zip" "$work/zip"
hdiutil verify -quiet "$dmg"
hdiutil attach -quiet -readonly -nobrowse -noautoopen -mountpoint "$volume" "$dmg"
mounted=1
python3 "$TOOLCHAIN_ROOT/scripts/release_checks.py" layout "$zip" "$work/zip" "$volume"

check_bundle() {
  local app="$1" id="$2" executable="$3" minimum="$4" icon="$5" artwork="$6"
  local plist="$app/Contents/Info.plist"
  local resource="$app/Contents/Resources/$icon"
  [[ -d "$app" && ! -L "$app" && -f "$plist" && ! -L "$plist" ]]
  for key in CFBundleShortVersionString CFBundleVersion; do
    [[ "$(plutil -extract "$key" raw "$plist")" == "$version" ]]
  done
  [[ "$(plutil -extract CFBundleIdentifier raw "$plist")" == "$id" ]]
  [[ "$(plutil -extract CFBundleExecutable raw "$plist")" == "$executable" ]]
  [[ "$(plutil -extract LSMinimumSystemVersion raw "$plist")" == "$minimum" ]]
  [[ "$(plutil -extract CFBundleIconFile raw "$plist")" == "$icon" && -f "$resource" && ! -L "$resource" ]]
  # The full-resolution Retina entry must contain the source artwork without re-encoding.
  python3 - "$resource" "$TOOLCHAIN_ROOT/assets/$artwork" <<'PY'
from pathlib import Path
import struct, sys
container, png = (Path(arg).read_bytes() for arg in sys.argv[1:])
if b"ic10" + struct.pack(">I", len(png) + 8) + png not in container:
    sys.exit(f"Incorrect full-size artwork in {Path(sys.argv[1]).name}")
PY
  codesign --verify --deep --strict "$app"
  check_binary "$app/Contents/MacOS/$executable"
}

check_binary() {
  [[ -f "$1" && ! -L "$1" && -x "$1" && "$(lipo -archs "$1")" == arm64 ]]
  codesign --verify --strict "$1"
  verify_build_paths "$1"
}

for folder in "$work/zip" "$volume"; do
  app="$folder/Claude Shield.app"
  check_bundle "$app" com.local.claude.shield ClaudeShield "$SHIELD_MIN_MACOS" app.icns icon.png
  check_bundle "$app/Contents/Helpers/Aegis.app" "$AEGIS_BUNDLE_ID" Aegis "$AEGIS_MIN_MACOS" aegis.icns aegis-icon.png
  core="$app/Contents/MacOS/claude-shield-core"
  check_binary "$core"
  digest="$(plutil -extract ShieldCoreSHA256 raw "$app/Contents/Info.plist")"
  [[ "$digest" == "$(shasum -a 256 "$core" | awk '{print $1}')" ]]
done
diff -qr "$work/zip/Claude Shield.app" "$volume/Claude Shield.app"
# The build and CI always test the CLI. The publisher Mac only inspects downloaded binaries.
if [[ "${2:-}" != --static ]]; then
  [[ "$("$work/zip/Claude Shield.app/Contents/MacOS/claude-shield-core" --version)" == "claude-shield-core $version" ]]
fi
echo "Verified matching DMG and ZIP contents, arm64, signatures, versions, deployment targets, build paths, icons and embedded core."
