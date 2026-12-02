#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IOS_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$IOS_DIR/../.." && pwd)"
FFI_DIR="$REPO_ROOT/mobile/core-ffi"
VENDOR_DIR="$IOS_DIR/Vendor"

TARGET="aarch64-apple-ios"
PROFILE="release"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --sim)
      TARGET="aarch64-apple-ios-sim"
      shift
      ;;
    --debug)
      PROFILE="debug"
      shift
      ;;
    -h|--help)
      echo "Usage: $0 [--sim] [--debug]"
      echo "  --sim    Build for Apple Silicon iOS Simulator (aarch64-apple-ios-sim)"
      echo "  --debug  Build debug profile instead of release"
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

echo "==> Building claude-shield-mobile-ffi for ${TARGET} (${PROFILE})..."

if command -v rustup >/dev/null 2>&1; then
  if ! rustup target list --installed | grep -qx "$TARGET"; then
    echo "==> Installing Rust target ${TARGET}..."
    rustup target add "$TARGET"
  fi
fi

export IPHONEOS_DEPLOYMENT_TARGET="17.0"

CARGO_ARGS=(build --manifest-path "$FFI_DIR/Cargo.toml" --target "$TARGET")
if [[ "$PROFILE" == "release" ]]; then
  CARGO_ARGS+=(--release)
fi

cargo "${CARGO_ARGS[@]}"

ARTIFACT="$FFI_DIR/target/$TARGET/$PROFILE/libclaude_shield_mobile_ffi.a"
if [[ ! -f "$ARTIFACT" ]]; then
  echo "Error: expected static library not found at $ARTIFACT" >&2
  exit 1
fi

mkdir -p "$VENDOR_DIR"
cp "$ARTIFACT" "$VENDOR_DIR/libclaude_shield_mobile_ffi.a"
echo "==> Copied staticlib to $VENDOR_DIR/libclaude_shield_mobile_ffi.a ($(du -h "$VENDOR_DIR/libclaude_shield_mobile_ffi.a" | awk '{print $1}'))"
