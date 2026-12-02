#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ANDROID_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
MOBILE_DIR="$(cd "${ANDROID_DIR}/.." && pwd)"
FFI_DIR="${MOBILE_DIR}/core-ffi"
JNI_OUT="${ANDROID_DIR}/app/src/main/jniLibs"

if ! command -v cargo-ndk >/dev/null 2>&1; then
  echo "cargo-ndk is required. Install with: cargo install cargo-ndk" >&2
  exit 1
fi

mkdir -p "${JNI_OUT}"

echo "Building libclaude_shield_mobile_ffi.so for arm64-v8a and x86_64..."
(
  cd "${FFI_DIR}"
  cargo ndk \
    -t arm64-v8a \
    -t x86_64 \
    -o "${JNI_OUT}" \
    build --release
)

echo "Built JNI libraries into ${JNI_OUT}:"
ls -lh "${JNI_OUT}/arm64-v8a/libclaude_shield_mobile_ffi.so" "${JNI_OUT}/x86_64/libclaude_shield_mobile_ffi.so"
