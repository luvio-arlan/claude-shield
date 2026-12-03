#!/usr/bin/env bash
# Publish GitHub Release vX.Y.Z with all six installers + checksums, then prove the downloads.
#
# Prerequisites: tag vX.Y.Z pushed and its tag CI green (release-windows.yml + build-mobile.yml),
# and `bash scripts/build-release.sh X.Y.Z` already produced dist/ (macOS .dmg/.zip).
# Usage: bash scripts/publish-release.sh X.Y.Z [notes.md]
#
# Besides the versioned assets it uploads version-less copies (Claude-Shield-Android.apk,
# Claude-Shield-iOS-unsigned.ipa): the site QR codes encode `releases/latest/download/<stable>`,
# so a page cached from an older release can never scan to a 404 (garden_guard SITE_MOBILE_QR_*).
set -euo pipefail

VERSION="${1:?usage: publish-release.sh X.Y.Z [notes.md]}"
NOTES="${2:-}"
[[ -z "${NOTES}" ]] || NOTES="$(cd "$(dirname "${NOTES}")" && pwd)/$(basename "${NOTES}")"  # survives the cd into STAGE
TAG="v${VERSION}"
REPO="luvio-arlan/claude-shield"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
STAGE="$(mktemp -d)"
trap 'rm -rf "${STAGE}"' EXIT
P="Claude-Shield-${TAG}"

echo "▶ Collecting tag CI artifacts for ${TAG}..."
for wf in release-windows.yml build-mobile.yml; do
  run_id="$(gh run list --repo "${REPO}" --workflow "${wf}" --branch "${TAG}" --status success --limit 1 --json databaseId -q '.[0].databaseId')"
  [[ -n "${run_id}" ]] || { echo "❌ No successful ${wf} run for ${TAG}" >&2; exit 1; }
  gh run download "${run_id}" --repo "${REPO}" --dir "${STAGE}/ci-${wf%.yml}"
done
find "${STAGE}" -mindepth 3 -type f -exec mv {} "${STAGE}/" \;
find "${STAGE}" -mindepth 1 -type d -empty -delete
cp "${ROOT}/dist/${P}-macOS-arm64.dmg" "${ROOT}/dist/${P}-macOS-arm64.zip" "${STAGE}/"

cd "${STAGE}"
for f in SHA256SUMS-*.txt; do shasum -a 256 -c "${f}"; done
for f in "${P}-macOS-arm64.dmg" "${P}-macOS-arm64.zip" "${P}-Windows-x64-Setup.exe" "${P}-Windows-x64.zip" "${P}-Android.apk" "${P}-iOS-unsigned.ipa"; do
  [[ -s "${f}" ]] || { echo "❌ Missing release asset ${f}" >&2; exit 1; }
done
cp "${P}-Android.apk" Claude-Shield-Android.apk
cp "${P}-iOS-unsigned.ipa" Claude-Shield-iOS-unsigned.ipa
# Combined SHA256SUMS.txt is what the macOS Updater verifies against.
shasum -a 256 Claude-Shield-*.apk Claude-Shield-*.ipa Claude-Shield-*.dmg Claude-Shield-*.zip Claude-Shield-*.exe > SHA256SUMS.txt
shasum -a 256 -c SHA256SUMS.txt
# Every macOS client ≤ v4.5.8 verifies against the FIRST asset whose name contains "SHA256",
# so a per-platform list (SHA256SUMS-Android.txt has no macOS row) broke their auto-update.
# Ship only lists that carry every row: the combined file, plus an identical copy under the
# name the Windows updater looks up first.
rm -f SHA256SUMS-Android.txt SHA256SUMS-iOS.txt
cp SHA256SUMS.txt SHA256SUMS-Windows.txt

echo "▶ Publishing ${TAG}..."
notes_args=(--generate-notes)
[[ -n "${NOTES}" ]] && notes_args=(--notes-file "${NOTES}")
gh release create "${TAG}" --repo "${REPO}" --verify-tag --latest --title "Claude Shield ${TAG}" "${notes_args[@]}" ./*

# Probe only AFTER the upload finished: GitHub's CDN caches a 404 hit mid-upload for minutes.
echo "▶ Verifying downloads..."
for url in \
  "https://github.com/${REPO}/releases/download/${TAG}/${P}-Android.apk" \
  "https://github.com/${REPO}/releases/download/${TAG}/${P}-iOS-unsigned.ipa" \
  "https://github.com/${REPO}/releases/download/${TAG}/${P}-macOS-arm64.dmg" \
  "https://github.com/${REPO}/releases/download/${TAG}/${P}-Windows-x64-Setup.exe" \
  "https://github.com/${REPO}/releases/latest/download/Claude-Shield-Android.apk" \
  "https://github.com/${REPO}/releases/latest/download/Claude-Shield-iOS-unsigned.ipa"; do
  code="$(curl -sL -m 30 --retry 3 --retry-delay 5 -r 0-0 -o /dev/null -w '%{http_code}' "${url}" || true)"
  echo "  ${code}  ${url}"
  [[ "${code}" == "200" || "${code}" == "206" ]] || { echo "❌ Download check failed" >&2; exit 1; }
done
echo "▶ Verifying every published checksum list covers the macOS + Windows updaters..."
for sums in $(gh release view "${TAG}" --repo "${REPO}" --json assets -q '.assets[].name' | grep -i sha256); do
  body="$(curl -sL -m 30 --retry 3 --retry-delay 5 "https://github.com/${REPO}/releases/download/${TAG}/${sums}")"
  for row in "${P}-macOS-arm64.zip" "${P}-Windows-x64-Setup.exe"; do
    grep -q "  ${row}\$" <<<"${body}" || { echo "❌ ${sums} has no row for ${row}" >&2; exit 1; }
  done
  echo "  ok  ${sums}"
done
echo "✅ ${TAG} published. Next: write the real SHA-256 rows into site/index.html, then fast-forward main."
