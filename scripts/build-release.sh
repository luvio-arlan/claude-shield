#!/usr/bin/env bash
# Claude Shield — Standalone macOS .app (+ embedded Aegis.app) + .dmg + .zip Release Packager
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/toolchain.sh
source "${SCRIPT_DIR}/toolchain.sh"
REPO_ROOT="${TOOLCHAIN_ROOT}"
CARGO_VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "${REPO_ROOT}/core/Cargo.toml")"
VERSION="${1:-${CARGO_VERSION}}"
ARCH="${TOOLCHAIN_ARCH}"
DIST_DIR="${REPO_ROOT}/dist"
APP_NAME="Claude Shield.app"
APP_DIR="${DIST_DIR}/${APP_NAME}"
DMG_STAGING="${DIST_DIR}/dmg-staging"
DMG_OUT="${DIST_DIR}/Claude-Shield-v${VERSION}-macOS-${ARCH}.dmg"
ZIP_OUT="${DIST_DIR}/Claude-Shield-v${VERSION}-macOS-${ARCH}.zip"

rm -rf "${DIST_DIR}"
mkdir -p "${DIST_DIR}" "${DMG_STAGING}"

echo "🦀 [1/3] Building native Rust core engine v${VERSION} (release, LTO + strip)..."
(cd "${REPO_ROOT}/core" && MACOSX_DEPLOYMENT_TARGET="${SHIELD_MIN_MACOS}" cargo build --release --quiet)

echo "🦅 [2/3] Assembling Claude Shield.app (SwiftUI + static Rust FFI) + embedded Aegis.app (WebKit), signed..."
assemble_shield_bundle "${APP_DIR}" "${VERSION}"

echo "📦 [3/3] Creating DMG & ZIP release artifacts..."
cp -R "${APP_DIR}" "${DMG_STAGING}/${APP_NAME}"
ln -s /Applications "${DMG_STAGING}/Applications"

hdiutil create \
  -volname "Claude Shield v${VERSION}" \
  -srcfolder "${DMG_STAGING}" \
  -ov -format UDZO \
  -imagekey zlib-level=9 \
  "${DMG_OUT}" >/dev/null

(cd "${DIST_DIR}" && ditto -c -k --sequesterRsrc --keepParent "${APP_NAME}" "${ZIP_OUT}")
(cd "${DIST_DIR}" && shasum -a 256 "$(basename "${DMG_OUT}")" "$(basename "${ZIP_OUT}")" > SHA256SUMS.txt)

rm -rf "${DMG_STAGING}"
echo "✅ Release artifacts ready in ${DIST_DIR}:"
ls -lh "${DMG_OUT}" "${ZIP_OUT}" "${DIST_DIR}/SHA256SUMS.txt"
