#!/usr/bin/env bash
# Single source of truth for compiling Claude Shield (menu bar + Console) and Aegis (browser).
# Sourced by build-release.sh, install.sh, check.sh and dev-reload.sh — never duplicate swiftc
# flags, frameworks or Info.plist keys anywhere else (enforced by scripts/garden-guard.py).
# Compatible with macOS /bin/bash 3.2 under `set -u` (empty arrays use the ${a[@]+...} idiom).

TOOLCHAIN_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# Prefer the official rustup toolchain over a Homebrew `rust` earlier in PATH: Homebrew compiles the
# Rust std for the HOST macOS, which `verify_core_min_macos` rejects for anything we ship.
if [[ -x "${HOME}/.cargo/bin/cargo" && "$(command -v cargo)" != "${HOME}/.cargo/bin/cargo" ]]; then
  export PATH="${HOME}/.cargo/bin:${PATH}"
fi
TOOLCHAIN_ARCH="$(uname -m)"
CORE_STATICLIB="${TOOLCHAIN_ROOT}/core/target/release/libclaude_shield_core.a"
CORE_HEADER="${TOOLCHAIN_ROOT}/app/Sources/Shell/ClaudeShieldCore.h"

SHIELD_MIN_MACOS="13.0"
AEGIS_MIN_MACOS="14.0"
SHIELD_FRAMEWORKS=(-framework Cocoa -framework SwiftUI -framework Network -framework QuartzCore -framework Security -framework SystemConfiguration -framework IOKit -framework UserNotifications)
AEGIS_FRAMEWORKS=(-framework Cocoa -framework SwiftUI -framework WebKit -framework Network)
# Sources compiled verbatim into both apps.
AEGIS_SHARED_SOURCES=("app/Sources/State/AppVersion.swift" "app/Sources/State/AegisIdentityModel.swift" "app/Sources/Design/ShieldPalette.swift" "app/Sources/Design/ShieldPrimitives.swift" "app/Sources/Design/ShieldButtons.swift" "app/Sources/Design/AegisEmblem.swift")
AEGIS_BUNDLE_ID="com.local.claude.shield.aegis"

# Remap at compile time, before static linking, digest stamping or signing.
build_release_core() (
  local flags
  cd "${TOOLCHAIN_ROOT}/core" || return 1
  flags="$(python3 "${TOOLCHAIN_ROOT}/scripts/build-paths.py" flags "${TOOLCHAIN_ROOT}")" || return 1
  CARGO_ENCODED_RUSTFLAGS="${flags}" MACOSX_DEPLOYMENT_TARGET="${SHIELD_MIN_MACOS}" \
    SHIELD_EXPECTED_TEAM_ID="${SHIELD_EXPECTED_TEAM_ID:-}" cargo build --locked --release --quiet
)

verify_build_paths() {
  python3 "${TOOLCHAIN_ROOT}/scripts/build-paths.py" verify "${TOOLCHAIN_ROOT}" "$@"
}

# shield_swiftc -typecheck | shield_swiftc -Osize -o <out>   (links the Rust staticlib when -o is given)
shield_swiftc() {
  local link=() extra=() sources=() src
  [[ " $* " == *" -O "* || " $* " == *" -Osize "* ]] && extra+=(-whole-module-optimization)
  if [[ " $* " == *" -o "* ]]; then
    link=("${CORE_STATICLIB}")
    extra+=(-Xlinker -dead_strip -file-prefix-map "${TOOLCHAIN_ROOT}=/build/claude-shield")
  fi
  while IFS= read -r src; do
    sources+=("${src}")
  done < <(find "${TOOLCHAIN_ROOT}/app/Sources" -name '*.swift' | sort)
  swiftc "$@" ${extra[@]+"${extra[@]}"} -target "${TOOLCHAIN_ARCH}-apple-macos${SHIELD_MIN_MACOS}" \
    -import-objc-header "${CORE_HEADER}" "${SHIELD_FRAMEWORKS[@]}" \
    "${sources[@]}" ${link[@]+"${link[@]}"}
}

compile_update_signer() {
  swiftc -target "${TOOLCHAIN_ARCH}-apple-macos${SHIELD_MIN_MACOS}" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/UpdateStatement.swift" \
    "${TOOLCHAIN_ROOT}/scripts/UpdateSigner.swift" -o "$1"
}

compile_updater_test() {
  swiftc -target "${TOOLCHAIN_ARCH}-apple-macos${SHIELD_MIN_MACOS}" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/AegisIdentityModel.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/Models.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/GateUpdates.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/AppVersion.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/UpdateRoute.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/UpdateStatement.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/UpdateCandidate.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/Updater.swift" \
    "${TOOLCHAIN_ROOT}/app/Tests/$1.swift" -o "$2"
}

# Standalone model tests share the app deployment target without linking its entry point.
shield_gate_tests() (
  local tmp_gate
  tmp_gate="$(mktemp -d)"
  trap 'rm -rf "${tmp_gate}"' EXIT
  swiftc -target "${TOOLCHAIN_ARCH}-apple-macos${SHIELD_MIN_MACOS}" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/AegisIdentityModel.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/Models.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/GateUpdates.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/CityScene.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/ApplicationProtection.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/ProtectionReadiness.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/PatrolNotice.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/DiagnosticsSummary.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/SetupWizardState.swift" \
    "${TOOLCHAIN_ROOT}/app/Tests/SetupFormTests.swift" \
    "${TOOLCHAIN_ROOT}/app/Tests/GateUpdateTests.swift" -o "${tmp_gate}/gate-tests"
  "${tmp_gate}/gate-tests"
  swiftc -target "${TOOLCHAIN_ARCH}-apple-macos${SHIELD_MIN_MACOS}" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/AegisIdentityModel.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/Models.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/State/GateUpdates.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/Gallery/GuardianRankCatalog.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/Gallery/ShieldEventsStore.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/Gallery/ShieldEventsAnalytics.swift" \
    "${TOOLCHAIN_ROOT}/app/Sources/Gallery/ShieldEventsDeepAnalytics.swift" \
    "${TOOLCHAIN_ROOT}/app/Tests/EventsTests.swift" -o "${tmp_gate}/events-tests"
  "${tmp_gate}/events-tests"
  compile_updater_test UpdaterTests "${tmp_gate}/updater-tests"
  "${tmp_gate}/updater-tests"
  compile_update_signer "${tmp_gate}/update-signer"
  compile_updater_test SignedUpdateSmoke "${tmp_gate}/update-smoke"
  swiftc -target "${TOOLCHAIN_ARCH}-apple-macos${SHIELD_MIN_MACOS}" -framework JavaScriptCore \
    "${TOOLCHAIN_ROOT}/app/Tests/PhonePageTests.swift" -o "${tmp_gate}/phone-tests"
  "${tmp_gate}/phone-tests" "${TOOLCHAIN_ROOT}/core/assets/phone-check.html"
)

# aegis_swiftc -typecheck | aegis_swiftc -Osize -o <out>
aegis_swiftc() {
  local link=() shared=() extra=() f
  [[ " $* " == *" -O "* || " $* " == *" -Osize "* ]] && extra+=(-whole-module-optimization)
  if [[ " $* " == *" -o "* ]]; then
    link=("${CORE_STATICLIB}")
    extra+=(-Xlinker -dead_strip -file-prefix-map "${TOOLCHAIN_ROOT}=/build/claude-shield")
  fi
  for f in "${AEGIS_SHARED_SOURCES[@]}"; do shared+=("${TOOLCHAIN_ROOT}/${f}"); done
  swiftc "$@" ${extra[@]+"${extra[@]}"} -target "${TOOLCHAIN_ARCH}-apple-macos${AEGIS_MIN_MACOS}" \
    -import-objc-header "${CORE_HEADER}" "${AEGIS_FRAMEWORKS[@]}" \
    "${TOOLCHAIN_ROOT}/browser/Sources/"*.swift "${shared[@]}" ${link[@]+"${link[@]}"}
}

# build_icns <src.png> <out.icns>
build_icns() (
  local src_png="$1" out_icns="$2" tmp_dir sz
  tmp_dir="$(mktemp -d)" || return 1
  trap 'rm -rf "${tmp_dir}"' EXIT
  # Generate each smaller raster once. Re-encoding the 1024 px originals adds hundreds
  # of KiB to the ZIP. ICNS can carry the original PNG bytes in its Retina slots.
  cp "${src_png}" "${tmp_dir}/1024.png" || return 1
  for sz in 16 32 64 128 256 512; do
    sips -z "${sz}" "${sz}" "${src_png}" --out "${tmp_dir}/${sz}.png" >/dev/null 2>&1 || return 1
  done
  /usr/bin/perl - "${tmp_dir}" "${tmp_dir}/packed.icns" <<'PERL' || return 1
use strict;
use warnings;
my ($dir, $out) = @ARGV;
my $body = "";
my @types = qw(icp4 ic11 icp5 ic12 ic07 ic13 ic08 ic14 ic09 ic10);
for my $size (16, 32, 128, 256, 512) {
  for my $pixels ($size, $size * 2) {
    my $path = "$dir/$pixels.png";
    open my $file, "<:raw", $path or die "$path: $!";
    local $/;
    my $png = <$file>;
    my ($width, $height) = unpack("x16NN", $png);
    die "Expected a ${pixels}px square PNG" unless
        substr($png, 0, 8) eq "\x89PNG\r\n\x1a\n" && $width == $pixels && $height == $pixels;
    $body .= pack("a4N", shift @types, length($png) + 8) . $png;
  }
}
open my $file, ">:raw", $out or die "$out: $!";
print $file pack("a4N", "icns", length($body) + 8), $body or die $!;
close $file or die $!;
PERL
  # Require Apple's decoder to recover all ten logical size / scale combinations.
  iconutil -c iconset "${tmp_dir}/packed.icns" -o "${tmp_dir}/decoded.iconset" || return 1
  for sz in 16 32 128 256 512; do
    [[ -s "${tmp_dir}/decoded.iconset/icon_${sz}x${sz}.png" &&
       -s "${tmp_dir}/decoded.iconset/icon_${sz}x${sz}@2x.png" ]] || return 1
  done
  mv -f "${tmp_dir}/packed.icns" "${out_icns}"
)

# write_shield_info_plist <Claude Shield.app> <version> <icon file name>
write_shield_info_plist() {
  local app_dir="$1" version="$2" icon="$3"
  cat > "${app_dir}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>ClaudeShield</string>
  <key>CFBundleIdentifier</key><string>com.local.claude.shield</string>
  <key>CFBundleName</key><string>Claude Shield</string>
  <key>CFBundleDisplayName</key><string>Claude Shield</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>${icon}</string>
  <key>LSMinimumSystemVersion</key><string>${SHIELD_MIN_MACOS}</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Claude Shield System Login Router</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>CFBundleURLSchemes</key>
      <array>
        <string>http</string>
        <string>https</string>
      </array>
    </dict>
  </array>
  <key>NSServices</key>
  <array>
    <dict>
      <key>NSMenuItem</key>
      <dict>
        <key>default</key><string>在 Aegis 中打开</string>
      </dict>
      <key>NSMessage</key><string>openURLInAegis</string>
      <key>NSPortName</key><string>ClaudeShield</string>
      <key>NSRequiredContext</key>
      <array>
        <dict>
          <key>NSTextContent</key><string>URL</string>
        </dict>
        <dict>
          <key>NSLinkSchemes</key>
          <array>
            <string>http</string>
            <string>https</string>
          </array>
        </dict>
      </array>
      <key>NSSendTypes</key>
      <array>
        <string>public.url</string>
        <string>public.rtf</string>
        <string>public.utf8-plain-text</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
EOF
}

# assemble_aegis_bundle <path/to/Aegis.app> <version>
# Aegis deliberately declares no URL types: it never registers as an http(s) handler, so
# links from other apps can never land inside the isolated Claude identity.
assemble_aegis_bundle() {
  local app_dir="$1" version="$2"
  rm -rf "${app_dir}"
  mkdir -p "${app_dir}/Contents/MacOS" "${app_dir}/Contents/Resources"
  aegis_swiftc -Osize -o "${app_dir}/Contents/MacOS/Aegis"
  strip -x "${app_dir}/Contents/MacOS/Aegis" 2>/dev/null || true
  chmod +x "${app_dir}/Contents/MacOS/Aegis"
  build_icns "${TOOLCHAIN_ROOT}/assets/aegis-icon.png" "${app_dir}/Contents/Resources/aegis.icns"
  cat > "${app_dir}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>Aegis</string>
  <key>CFBundleIdentifier</key><string>${AEGIS_BUNDLE_ID}</string>
  <key>CFBundleName</key><string>Aegis</string>
  <key>CFBundleDisplayName</key><string>Aegis</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>aegis.icns</string>
  <key>LSMinimumSystemVersion</key><string>${AEGIS_MIN_MACOS}</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>LSFileQuarantineEnabled</key><true/>
  <key>NSAppTransportSecurity</key>
  <dict>
    <key>NSAllowsArbitraryLoadsInWebContent</key><true/>
  </dict>
  <key>NSMicrophoneUsageDescription</key><string>网站（例如 Claude 语音输入）在你允许后才能使用麦克风。</string>
  <key>NSCameraUsageDescription</key><string>网站在你允许后才能使用摄像头。</string>
</dict>
</plist>
EOF
}

# assemble_shield_bundle <path/to/Claude Shield.app> <version>
# Complete, signed Claude Shield bundle (Rust CLI + app + embedded Aegis + icons). Requires
# `cargo build --release` to have produced core/target/release/{claude-shield-core,libclaude_shield_core.a}.
assemble_shield_bundle() {
  local app_dir="$1" version="$2"
  rm -rf "${app_dir}"
  mkdir -p "${app_dir}/Contents/MacOS" "${app_dir}/Contents/Resources" "${app_dir}/Contents/Helpers"
  cp "${TOOLCHAIN_ROOT}/core/target/release/claude-shield-core" "${app_dir}/Contents/MacOS/claude-shield-core"
  chmod +x "${app_dir}/Contents/MacOS/claude-shield-core"
  # The two apps compile independently; overlapping them saves a full Swift frontend pass.
  local app_pid aegis_pid failed=0
  shield_swiftc -Osize -o "${app_dir}/Contents/MacOS/ClaudeShield" &
  app_pid=$!
  assemble_aegis_bundle "${app_dir}/Contents/Helpers/Aegis.app" "${version}" &
  aegis_pid=$!
  wait "${app_pid}" || failed=1
  wait "${aegis_pid}" || failed=1
  (( failed == 0 )) || return 1
  strip -x "${app_dir}/Contents/MacOS/ClaudeShield" 2>/dev/null || true
  chmod +x "${app_dir}/Contents/MacOS/ClaudeShield"
  verify_build_paths "${app_dir}/Contents/MacOS/ClaudeShield" \
    "${app_dir}/Contents/MacOS/claude-shield-core" \
    "${app_dir}/Contents/Helpers/Aegis.app/Contents/MacOS/Aegis" || return 1
  cp "${TOOLCHAIN_ROOT}/assets/cities/"city-*.heic "${app_dir}/Contents/Resources/"
  cp "${TOOLCHAIN_ROOT}/assets/guardian/"scene-*.jpg "${app_dir}/Contents/Resources/"
  build_icns "${TOOLCHAIN_ROOT}/assets/icon.png" "${app_dir}/Contents/Resources/app.icns"
  if [[ -f "${TOOLCHAIN_ROOT}/assets/claude-spark-template.png" ]]; then
    cp "${TOOLCHAIN_ROOT}/assets/claude-spark-template.png" "${app_dir}/Contents/Resources/claude-spark-template.png"
  fi
  write_shield_info_plist "${app_dir}" "${version}" "app.icns"
  /usr/bin/xattr -cr "${app_dir}" 2>/dev/null || true
  sign_shield_bundle "${app_dir}"
}

# Seal the exact privileged payload in the outer bundle after signing the CLI.
stamp_core_digest() {
  local digest
  digest="$(/usr/bin/shasum -a 256 "$1/Contents/MacOS/claude-shield-core" | /usr/bin/awk '{print $1}')"
  [[ "$digest" =~ ^[0-9a-f]{64}$ ]] || return 1
  /usr/bin/plutil -replace ShieldCoreSHA256 -string "$digest" "$1/Contents/Info.plist"
}

# sign_shield_bundle <Claude Shield.app>
# No SHIELD_SIGN_IDENTITY  → ad-hoc `--sign -` (local dev + CI, unchanged behaviour).
# SHIELD_SIGN_IDENTITY set → Developer ID, inside-out (never --deep): embedded Aegis.app, then the
# Rust CLI (also the root pf helper source), then the main app — hardened runtime + secure timestamp.
sign_shield_bundle() {
  local app_dir="$1" identity="${SHIELD_SIGN_IDENTITY:-}"
  if [[ -z "${identity}" ]]; then
    codesign --force --deep --sign - "${app_dir}" >/dev/null
    stamp_core_digest "${app_dir}"
    codesign --force --sign - "${app_dir}" >/dev/null
    codesign --verify --deep --strict "${app_dir}"
    return 0
  fi
  local opts=(--force --options runtime --timestamp --sign "${identity}")
  codesign "${opts[@]}" --entitlements "${TOOLCHAIN_ROOT}/browser/Aegis.entitlements" \
    "${app_dir}/Contents/Helpers/Aegis.app"
  codesign "${opts[@]}" --identifier com.local.claude.shield.core \
    "${app_dir}/Contents/MacOS/claude-shield-core"
  stamp_core_digest "${app_dir}"
  codesign "${opts[@]}" --entitlements "${TOOLCHAIN_ROOT}/app/Shield.entitlements" "${app_dir}"
  codesign --verify --strict --deep --verbose=2 "${app_dir}"
}

# signing_team_id — TEAMID parsed from `Developer ID Application: Name (TEAMID)`; empty for ad-hoc.
# Baked into the Rust core at compile time (SHIELD_EXPECTED_TEAM_ID) so the pf helper install can
# refuse a binary that was re-signed or stripped down to ad-hoc.
signing_team_id() {
  local identity="${SHIELD_SIGN_IDENTITY:-}"
  [[ "${identity}" =~ \(([A-Z0-9]{10})\)$ ]] && printf '%s' "${BASH_REMATCH[1]}"
  return 0
}

# swap_app_bundle <staged.app> <destination.app> — prepare on the destination volume first so a
# failed cross-volume copy never strands the existing app bundle, and roll back cleanly on error.
swap_app_bundle() (
  local staged="$1" dest="$2" prepared backup
  prepared="$(mktemp -d "${dest}.stage.XXXXXXXX")" || return 1
  trap 'rm -rf "${prepared}"' EXIT
  /usr/bin/ditto "${staged}" "${prepared}/app" || return 1
  [[ ! -L "${prepared}/app" ]] || return 1
  backup="${dest%.app}.previous.$(basename "${prepared}").app"
  [[ ! -e "${backup}" && ! -L "${backup}" ]] || return 1
  if [[ -e "${dest}" || -L "${dest}" ]]; then
    mv "${dest}" "${backup}" || return 1
  fi
  if [[ ! -e "${dest}" && ! -L "${dest}" ]] && mv "${prepared}/app" "${dest}"; then
    rm -rf "${backup}"
  else
    [[ -e "${backup}" || -L "${backup}" ]] && [[ ! -e "${dest}" && ! -L "${dest}" ]] && mv "${backup}" "${dest}"
    return 1
  fi
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "${dest}" >/dev/null 2>&1 || true
)

# quit_process <exact process name> — the procps-style p-kill/p-grep tools fail on recent macOS (sysmond unavailable);
# `killall` uses sysctl directly. Waits up to 3s for the process to exit.
quit_process() {
  local name="$1" _
  killall "${name}" >/dev/null 2>&1 || return 0
  for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30; do
    killall -s "${name}" >/dev/null 2>&1 || return 0
    sleep 0.1
  done
  killall -9 "${name}" >/dev/null 2>&1 || true
}

# verify_core_min_macos [strict] — every Mach-O object in the core staticlib must target
# <= SHIELD_MIN_MACOS. A Homebrew-built Rust ships std / compiler_builtins compiled for the HOST
# macOS, so the app would claim 13.0+ while embedding code built for a newer OS. `strict` fails
# (release); otherwise it only warns (local reload). Fix: build with the official rustup toolchain.
verify_core_min_macos() {
  local lib="${CORE_STATICLIB}" min="${SHIELD_MIN_MACOS}" worst
  [[ -f "${lib}" ]] || return 0
  worst="$(otool -l "${lib}" 2>/dev/null | awk '/minos/ {print $2}' | sort -t. -k1,1n -k2,2n | tail -n 1)"
  [[ -z "${worst}" ]] && return 0
  if [[ "$(printf '%s\n%s\n' "${worst}" "${min}" | sort -t. -k1,1n -k2,2n | tail -n 1)" != "${min}" ]]; then
    echo "⚠️  Rust core contains objects built for macOS ${worst} (> ${min}); rustc: $(rustc -V 2>/dev/null)." >&2
    echo "   Homebrew's Rust compiles std for this Mac. Use rustup's official toolchain for builds you ship." >&2
    [[ "${1:-}" == "strict" ]] && return 1
  fi
  return 0
}
