#!/usr/bin/env bash
# Exercise the actual packager with spaces, a symlinked Cargo cache and an absolute file!().
set -euo pipefail
source "$(dirname "$0")/toolchain.sh"
work="$(mktemp -d "${TMPDIR:-/tmp}/shield-path-test.XXXXXXXX")"
trap 'rm -rf "$work"' EXIT
project="$work/Project With Spaces"
mkdir -p "$project/core/src" "$work/Private Registry"
ln -s "$TOOLCHAIN_ROOT/scripts" "$project/scripts"
cp "$TOOLCHAIN_ROOT/rust-toolchain.toml" "$project/"
ln -s "$work/Private Registry" "$work/Registry Link"
export CARGO_HOME="$work/Registry Link" CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$project/core/target"
TOOLCHAIN_ROOT="$project"
cd "$project/core"
cat > Cargo.toml <<'TOML'
[package]
name = "path-check"
version = "0.0.0"
edition = "2021"
[lints.rust]
unexpected_cfgs = { level = "deny", check-cfg = ["cfg(path_check)"] }
TOML
echo "fn location() -> &'static str { file!() }" > "$CARGO_HOME/location.rs"
cat > src/main.rs <<'RUST'
include!(concat!(env!("CARGO_HOME"), "/location.rs"));
#[cfg(not(path_check))]
compile_error!("caller flags dropped");
fn main() { println!("{} {}", env!("SHIELD_EXPECTED_TEAM_ID"), location()); }
RUST
cargo generate-lockfile --offline
unset CARGO_ENCODED_RUSTFLAGS
export RUSTFLAGS="--cfg  path_check"
probe="$CARGO_TARGET_DIR/release/path-check"
SHIELD_EXPECTED_TEAM_ID=TEST build_release_core
[[ "$("$probe")" == "TEST /build/cargo/location.rs" ]]
verify_build_paths "$probe"
export RUSTFLAGS="--invalid-flag" CARGO_ENCODED_RUSTFLAGS=$'--cfg\x1fpath_check'
SHIELD_EXPECTED_TEAM_ID=AGAIN build_release_core
[[ "$("$probe")" == "AGAIN /build/cargo/location.rs" ]]
verify_build_paths "$probe"
for dir in "$CARGO_HOME" "$(cd "$CARGO_HOME" && pwd -P)" "$project" /Users/runner/.cargo; do
  printf '\0%s/location.rs' "$dir" > "$work/unsafe"
  if verify_build_paths "$work/unsafe" 2>/dev/null; then
    echo "Build path check accepted an unredacted fixture" >&2
    exit 1
  fi
done
echo "✓ Build path redaction and rejection checks passed."
