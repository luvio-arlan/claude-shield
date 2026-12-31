#!/usr/bin/env bash
# Claude Shield — Standalone macOS .app (+ embedded Aegis.app) + .dmg + .zip Release Packager
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=scripts/toolchain.sh
source "${SCRIPT_DIR}/toolchain.sh"
REPO_ROOT="${TOOLCHAIN_ROOT}"
CARGO_VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "${REPO_ROOT}/core/Cargo.toml")"
VERSION="${1:-${CARGO_VERSION}}"
if [[ ! "${VERSION}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "❌ Invalid release version '${VERSION}' (expected X.Y.Z)." >&2
  exit 1
fi
if [[ "${VERSION}" != "${CARGO_VERSION}" ]]; then
  echo "❌ Version argument '${VERSION}' does not match core/Cargo.toml ('${CARGO_VERSION}')." >&2
  exit 1
fi
"${SCRIPT_DIR}/check.sh"
ARCH="${TOOLCHAIN_ARCH}"
DIST_DIR="${REPO_ROOT}/dist"
APP_NAME="Claude Shield.app"
WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/claude-shield-release.XXXXXX")"
trap 'rm -rf "${WORK_DIR}"' EXIT
APP_DIR="${WORK_DIR}/${APP_NAME}"
DMG_STAGING="${WORK_DIR}/dmg-staging"
PACKAGE_DIR="${WORK_DIR}/packages"
DMG_OUT="${PACKAGE_DIR}/Claude-Shield-v${VERSION}-macOS-${ARCH}.dmg"
ZIP_OUT="${PACKAGE_DIR}/Claude-Shield-v${VERSION}-macOS-${ARCH}.zip"

mkdir -p "${PACKAGE_DIR}" "${DMG_STAGING}"

# Optional Developer ID + notarization (secrets live ONLY in the keychain / environment):
#   SHIELD_SIGN_IDENTITY="Developer ID Application: Name (TEAMID)"
#   SHIELD_NOTARY_PROFILE=<profile created by `xcrun notarytool store-credentials`>
# Neither set → ad-hoc build exactly as before. Notarization requires a Developer ID identity.
NOTARY_PROFILE="${SHIELD_NOTARY_PROFILE:-}"
if [[ -n "${NOTARY_PROFILE}" && -z "${SHIELD_SIGN_IDENTITY:-}" ]]; then
  echo "❌ SHIELD_NOTARY_PROFILE is set but SHIELD_SIGN_IDENTITY is not (ad-hoc builds cannot be notarized)." >&2
  exit 1
fi
TEAM_ID="$(signing_team_id)"
if [[ -n "${SHIELD_SIGN_IDENTITY:-}" && -z "${TEAM_ID}" ]]; then
  echo "❌ SHIELD_SIGN_IDENTITY must look like 'Developer ID Application: Name (TEAMID)'." >&2
  exit 1
fi

echo "🦀 [1/4] Building native Rust core engine v${VERSION} (release, LTO + strip)..."
SHIELD_EXPECTED_TEAM_ID="${TEAM_ID}" build_release_core
verify_core_min_macos strict

echo "🦅 [2/4] Assembling Claude Shield.app (SwiftUI + static Rust FFI) + embedded Aegis.app (WebKit), signed (${SHIELD_SIGN_IDENTITY:-ad-hoc})..."
assemble_shield_bundle "${APP_DIR}" "${VERSION}"

# notarize_and_staple <artifact> <stapled bundle/dmg> — fail closed (set -e): submit --wait,
# staple, then `stapler validate`; a rejected or unvalidated ticket aborts the whole release.
notarize_and_staple() {
  local submit="$1" target="$2"
  xcrun notarytool submit "${submit}" --keychain-profile "${NOTARY_PROFILE}" --wait
  xcrun stapler staple "${target}"
  xcrun stapler validate "${target}"
}

if [[ -n "${NOTARY_PROFILE}" ]]; then
  echo "🔏 [3/4] Notarizing Claude Shield.app (fail closed: nothing half-notarized ships)..."
  APP_SUBMIT_ZIP="${WORK_DIR}/notary-submit.zip"
  (cd "${WORK_DIR}" && ditto -c -k --sequesterRsrc --keepParent "${APP_NAME}" "${APP_SUBMIT_ZIP}")
  notarize_and_staple "${APP_SUBMIT_ZIP}" "${APP_DIR}"
  rm -f "${APP_SUBMIT_ZIP}"
  spctl -a -vv --type execute "${APP_DIR}"
else
  echo "ℹ️  [3/4] Notarization skipped (SHIELD_NOTARY_PROFILE not set)."
fi

echo "📦 [4/4] Creating DMG & ZIP release artifacts (from the stapled app when notarized)..."
if [[ -z "${NOTARY_PROFILE}" ]]; then
  /usr/bin/xattr -cr "${APP_DIR}" 2>/dev/null || true
fi
/usr/bin/ditto --norsrc "${APP_DIR}" "${DMG_STAGING}/${APP_NAME}"
ln -s /Applications "${DMG_STAGING}/Applications"

# Prefer the current image creator when it supports our format. Older Apple Silicon
# builders still need hdiutil. A creation failure must stop the release on either path.
if image_help="$(/usr/sbin/diskutil image create from --help 2>&1)" &&
   [[ "${image_help}" == *"--volumeName"* && "${image_help}" == *"ULMO"* ]]; then
  /usr/sbin/diskutil image create from --volumeName "Claude Shield v${VERSION}" \
    --format ULMO "${DMG_STAGING}" "${DMG_OUT}" >/dev/null
else
  hdiutil create -volname "Claude Shield v${VERSION}" -srcfolder "${DMG_STAGING}" \
    -format ULMO "${DMG_OUT}" >/dev/null
fi

if [[ -n "${SHIELD_SIGN_IDENTITY:-}" ]]; then
  codesign --force --timestamp --sign "${SHIELD_SIGN_IDENTITY}" "${DMG_OUT}"
fi
if [[ -n "${NOTARY_PROFILE}" ]]; then
  notarize_and_staple "${DMG_OUT}" "${DMG_OUT}"
  spctl -a -vv --type open --context context:primary-signature "${DMG_OUT}"
fi

(cd "${WORK_DIR}" && ditto -c -k --norsrc --zlibCompressionLevel 9 --keepParent "${APP_NAME}" "${ZIP_OUT}")
python3 "${REPO_ROOT}/scripts/check-perf-budget.py" --assets --artifact "${DMG_OUT}" macos_dmg_max_mib --artifact "${ZIP_OUT}" macos_zip_max_mib
(cd "${PACKAGE_DIR}" && shasum -a 256 "$(basename "${DMG_OUT}")" "$(basename "${ZIP_OUT}")" > SHA256SUMS.txt)

# Keep the previous build available until both replacement packages pass.
"${SCRIPT_DIR}/verify-release.sh" "${PACKAGE_DIR}"
mkdir -p "${DIST_DIR}"
[[ ! -L "${DIST_DIR}" ]] || { echo "Refusing linked dist directory" >&2; exit 1; }
mv -f "${DMG_OUT}" "${ZIP_OUT}" "${PACKAGE_DIR}/SHA256SUMS.txt" "${DIST_DIR}/"
for old in "${DIST_DIR}"/Claude-Shield-v*-macOS-*.{dmg,zip}; do
  [[ "$old" == "${DIST_DIR}/$(basename "$DMG_OUT")" || "$old" == "${DIST_DIR}/$(basename "$ZIP_OUT")" ]] && continue
  [[ ! -f "$old" ]] || rm -f "$old"
done
echo "✅ Release artifacts ready in ${DIST_DIR}:"
ls -lh "${DIST_DIR}/$(basename "$DMG_OUT")" "${DIST_DIR}/$(basename "$ZIP_OUT")" "${DIST_DIR}/SHA256SUMS.txt"
