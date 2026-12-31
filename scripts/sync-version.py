#!/usr/bin/env python3
"""Single-source version synchronizer driven by repo-root VERSION."""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VERSION_FILE = ROOT / "VERSION"
SEMVER_RE = re.compile(r"^\d+\.\d+\.\d+$")

def _replace_once(path: Path, pattern: str, replacement: str, check_only: bool, mismatches: list[str]) -> bool:
    if not path.is_file():
        mismatches.append(f"Missing file: {path.relative_to(ROOT)}")
        return False
    original = path.read_text(encoding="utf-8")
    updated, count = re.subn(pattern, replacement, original, flags=re.M)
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
        (ROOT / "README.md", r'^TAG=v[0-9]+\.[0-9]+\.[0-9]+$', f'TAG=v{version}'),
        (ROOT / "design/tokens.json", r'"version": "[0-9]+\.[0-9]+\.[0-9]+"', f'"version": "{version}"'),
        (ROOT / "core/Cargo.toml", r'^version = "[0-9]+\.[0-9]+\.[0-9]+"', f'version = "{version}"'),
        (ROOT / "app/Sources/State/AppVersion.swift", r'return "[0-9]+\.[0-9]+\.[0-9]+"', f'return "{version}"'),
        (ROOT / "mobile/core-ffi/Cargo.toml", r'^version = "[0-9]+\.[0-9]+\.[0-9]+"', f'version = "{version}"'),
        (ROOT / "mobile/android/app/build.gradle.kts", r'versionName = "[0-9]+\.[0-9]+\.[0-9]+"', f'versionName = "{version}"'),
        (ROOT / "mobile/ios/project.yml", r'MARKETING_VERSION: "[0-9]+\.[0-9]+\.[0-9]+"', f'MARKETING_VERSION: "{version}"'),
    ]
    # Bumping local packages must never resolve or silently update third-party dependencies.
    for lock, packages in (
        ("core/Cargo.lock", ("claude-shield-core",)),
        ("mobile/core-ffi/Cargo.lock", ("claude-shield-core", "claude-shield-mobile-ffi")),
    ):
        for package in packages:
            pattern = rf'^name = "{re.escape(package)}"\nversion = "[0-9]+\.[0-9]+\.[0-9]+"'
            rules.append((ROOT / lock, pattern, f'name = "{package}"\nversion = "{version}"'))
    for path, pattern, replacement in rules:
        if _replace_once(path, pattern, replacement, check_only, mismatches):
            changed.append(str(path.relative_to(ROOT)))

    if mismatches:
        print("❌ Version sync check failed:\n" + "\n".join(f"  - {m}" for m in mismatches), file=sys.stderr)
        return 1
    msg = (
        f"✅ Active manifests match VERSION ({version})." if check_only
        else (f"✅ Synced version {version} across {len(set(changed))} file(s)." if changed else f"✅ Already at {version}.")
    )
    print(msg)
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Sync Claude Shield version from repo-root VERSION.")
    parser.add_argument("version", nargs="?", help="Optional new semver X.Y.Z to write into VERSION and sync.")
    parser.add_argument("--check", action="store_true", help="Verify active files match VERSION without modifying.")
    args = parser.parse_args()

    target = args.version or (VERSION_FILE.read_text(encoding="utf-8").strip() if VERSION_FILE.is_file() else "")
    return sync_all(target, check_only=args.check)


if __name__ == "__main__":
    raise SystemExit(main())
