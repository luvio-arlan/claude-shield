#!/usr/bin/env python3
"""Single-source version synchronizer driven by repo-root VERSION."""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VERSION_FILE = ROOT / "VERSION"
SEMVER_RE = re.compile(r"^\d+\.\d+\.\d+$")

CARGO_MANIFESTS = [
    ROOT / "core/Cargo.toml",
    ROOT / "windows/app/src-tauri/Cargo.toml",
    ROOT / "windows/aegis/Cargo.toml",
    ROOT / "windows/firewall-svc/Cargo.toml",
    ROOT / "mobile/core-ffi/Cargo.toml",
]


def _replace_once(path: Path, pattern: str, replacement: str, check_only: bool, mismatches: list[str]) -> bool:
    if not path.is_file():
        mismatches.append(f"Missing file: {path.relative_to(ROOT)}")
        return False
    original = path.read_text(encoding="utf-8")
    updated, count = re.subn(pattern, replacement, original, count=1, flags=re.M)
    if count != 1:
        mismatches.append(f"Pattern not uniquely matched in {path.relative_to(ROOT)}: {pattern}")
        return False
    if updated != original:
        if check_only:
            mismatches.append(f"Version drift in {path.relative_to(ROOT)}")
        else:
            path.write_text(updated, encoding="utf-8")
        return True
    return False


def _refresh_cargo_locks() -> None:
    for manifest in CARGO_MANIFESTS:
        if not manifest.is_file():
            continue
        proc = subprocess.run(
            ["cargo", "metadata", "--manifest-path", str(manifest), "--format-version", "1", "--offline"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode != 0:
            print(f"⚠️ cargo metadata offline failed for {manifest.relative_to(ROOT)}: {proc.stderr.strip()}", file=sys.stderr)


def _sync_version_file(version: str, check_only: bool, mismatches: list[str], changed: list[str]) -> None:
    current = VERSION_FILE.read_text(encoding="utf-8").strip() if VERSION_FILE.is_file() else ""
    if current == version:
        return
    if check_only:
        mismatches.append(f"VERSION has {current!r}, expected {version!r}")
    else:
        VERSION_FILE.write_text(f"{version}\n", encoding="utf-8")
        changed.append("VERSION")


def sync_all(version: str, check_only: bool) -> int:
    if not SEMVER_RE.fullmatch(version):
        print(f"❌ Invalid semver: {version!r} (expected X.Y.Z)", file=sys.stderr)
        return 1

    mismatches: list[str] = []
    changed: list[str] = []
    _sync_version_file(version, check_only, mismatches, changed)

    rules: list[tuple[Path, str, str]] = [
        (ROOT / "design/tokens.json", r'"version": "[0-9]+\.[0-9]+\.[0-9]+"', f'"version": "{version}"'),
        (ROOT / "core/Cargo.toml", r'^version = "[0-9]+\.[0-9]+\.[0-9]+"', f'version = "{version}"'),
        (ROOT / "app/Sources/State/AppVersion.swift", r'return "[0-9]+\.[0-9]+\.[0-9]+"', f'return "{version}"'),
        (ROOT / "windows/app/package.json", r'"version": "[0-9]+\.[0-9]+\.[0-9]+"', f'"version": "{version}"'),
        (ROOT / "windows/app/src/types/constants.ts", r'^export const APP_VERSION = "[0-9]+\.[0-9]+\.[0-9]+";', f'export const APP_VERSION = "{version}";'),
        (ROOT / "windows/app/src-tauri/Cargo.toml", r'^version = "[0-9]+\.[0-9]+\.[0-9]+"', f'version = "{version}"'),
        (ROOT / "windows/app/src-tauri/tauri.conf.json", r'"version": "[0-9]+\.[0-9]+\.[0-9]+"', f'"version": "{version}"'),
        (ROOT / "windows/aegis/Cargo.toml", r'^version = "[0-9]+\.[0-9]+\.[0-9]+"', f'version = "{version}"'),
        (ROOT / "windows/firewall-svc/Cargo.toml", r'^version = "[0-9]+\.[0-9]+\.[0-9]+"', f'version = "{version}"'),
        (ROOT / "mobile/core-ffi/Cargo.toml", r'^version = "[0-9]+\.[0-9]+\.[0-9]+"', f'version = "{version}"'),
        (ROOT / "mobile/android/app/build.gradle.kts", r'versionName = "[0-9]+\.[0-9]+\.[0-9]+"', f'versionName = "{version}"'),
        (ROOT / "mobile/ios/project.yml", r'MARKETING_VERSION: "[0-9]+\.[0-9]+\.[0-9]+"', f'MARKETING_VERSION: "{version}"'),
    ]
    for path, pattern, replacement in rules:
        if _replace_once(path, pattern, replacement, check_only, mismatches):
            changed.append(str(path.relative_to(ROOT)))

    if not check_only and changed:
        _refresh_cargo_locks()
    if mismatches:
        print("❌ Version sync check failed:\n" + "\n".join(f"  - {m}" for m in mismatches), file=sys.stderr)
        return 1
    msg = (
        f"✅ All manifests match VERSION ({version})." if check_only
        else (f"✅ Synced version {version} across {len(changed)} file(s)." if changed else f"✅ Already at {version}.")
    )
    print(msg)
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Sync Claude Shield version from repo-root VERSION.")
    parser.add_argument("version", nargs="?", help="Optional new semver X.Y.Z to write into VERSION and sync.")
    parser.add_argument("--check", action="store_true", help="Verify all files match VERSION without modifying.")
    args = parser.parse_args()

    target = args.version or (VERSION_FILE.read_text(encoding="utf-8").strip() if VERSION_FILE.is_file() else "")
    return sync_all(target, check_only=args.check)


if __name__ == "__main__":
    raise SystemExit(main())
