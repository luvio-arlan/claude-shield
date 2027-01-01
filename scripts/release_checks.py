"""Validate the shipped macOS resources and the updater's real download limits."""

from __future__ import annotations

import argparse
import base64
import json
from pathlib import Path, PurePosixPath
import re
import stat
import zipfile

ROOT = Path(__file__).resolve().parent.parent


def check_update_key(executable: bytes) -> None:
    source = ROOT / "app/Sources/State/UpdateStatement.swift"
    keys = re.findall(rb'static let publisherKey = "([A-Za-z0-9+/=]+)"', source.read_bytes())
    if len(keys) != 1 or keys[0] not in executable:
        raise ValueError("Missing embedded update verification key")
    point = base64.b64decode(keys[0], validate=True)
    if len(point) != 65 or point[0] != 4:
        raise ValueError("Invalid P-256 public key encoding")


def check_size(name: str, size: int, limit: int) -> None:
    if type(limit) is not int or not 0 < size <= limit:
        raise ValueError(f"{name}: {size} bytes outside updater range 1…{limit}")


def artwork() -> list[Path]:
    directory = ROOT / "assets"
    return [
        *(directory / "cities" / f"city-{i}.heic" for i in (*range(6), "los-angeles")),
        *(directory / "guardian" / f"scene-{i}.jpg" for i in range(1, 10)),
        directory / "claude-spark-template.png",
    ]


def check_permissions(name: str, mode: int) -> None:
    if mode & 0o7022 or (mode & 0o011 and not mode & stat.S_IXUSR):
        raise ValueError(f"Unsafe permissions on {name!r}: {oct(mode)}")


def check_archive(archive: zipfile.ZipFile, files: dict[str, bytes | None], executables: set[str]) -> None:
    """Check every member before extraction. Stapling may add a ticket to either bundle."""
    tickets = {str(PurePosixPath(exe).parents[1] / "CodeResources") for exe in executables}
    folders = {str(parent) + "/" for path in files for parent in PurePosixPath(path).parents if parent.parts}
    seen = set()
    for entry in archive.infolist():
        name = entry.filename
        mode = entry.external_attr >> 16
        if name in seen or entry.flag_bits & 1 or name != entry.orig_filename:
            raise ValueError(f"Duplicate, encrypted or ambiguous ZIP member: {name!r}")
        seen.add(name)
        check_permissions(name, mode)
        if entry.is_dir():
            if name not in folders or not stat.S_ISDIR(mode):
                raise ValueError(f"Unexpected directory: {name!r}")
            continue
        if (name not in files and name not in tickets) or not stat.S_ISREG(mode) or not entry.file_size:
            raise ValueError(f"Unexpected, linked or empty file: {name!r}")
        if bool(mode & 0o111) != (name in executables):
            raise ValueError(f"Unexpected executable permissions: {name!r}")
        data = files.get(name)
        if data is not None and (entry.file_size != len(data) or archive.read(entry) != data):
            raise ValueError(f"Packaged artwork differs from source: {name!r}")
    missing = files.keys() - seen
    if missing:
        raise ValueError(f"Missing package files: {sorted(missing)}")


def check_layout(root: Path, expected: dict[str, int], *, mounted: bool) -> None:
    """Compare the complete volume and unpacked ZIP with the approved ZIP inventory."""
    link = root / "Applications"
    if mounted and (not link.is_symlink() or link.readlink() != Path("/Applications")):
        raise ValueError("Missing or incorrect Applications link")
    found = {}
    for item in root.rglob("*"):
        if mounted and item == link:
            continue
        name = item.relative_to(root).as_posix()
        mode = item.lstat().st_mode
        check_permissions(name, mode)
        found[name] = stat.S_IFMT(mode) | (mode & stat.S_IXUSR)
        if expected.get(name) != found[name]:
            raise ValueError(f"Unexpected path, type or executable mode: {name!r}")
    if expected.keys() - found.keys():
        raise ValueError(f"Missing paths: {sorted(expected.keys() - found.keys())}")


def verify_layout(archive: Path, extracted: Path, mounted: Path) -> None:
    with zipfile.ZipFile(archive) as package:
        expected = {}
        for item in package.infolist():
            mode = item.external_attr >> 16
            expected[item.filename.rstrip("/")] = stat.S_IFMT(mode) | (mode & stat.S_IXUSR)
    check_layout(extracted, expected, mounted=False)
    check_layout(mounted, expected, mounted=True)
    print("Verified extracted file types, permissions and complete disk image inventory.")


def verify(dmg: Path, archive: Path, sums: Path) -> None:
    limits = json.loads((ROOT / "perf/budget.json").read_text(encoding="utf-8"))["updater"]
    for item in (dmg, archive, sums):
        if item.is_symlink() or not item.is_file() or not item.stat().st_size:
            raise ValueError(f"Missing or empty release file: {item}")
        print(f"  {item.name}: {item.stat().st_size / 1048576:.2f} MiB" if item != sums
              else f"  {item.name}: {item.stat().st_size} bytes")
    check_size(archive.name, archive.stat().st_size, limits["zip_bytes"])
    check_size(sums.name, sums.stat().st_size, limits["checksums_bytes"])

    app = "Claude Shield.app/Contents/"
    browser = app + "Helpers/Aegis.app/Contents/"
    executables = {app + "MacOS/ClaudeShield", app + "MacOS/claude-shield-core", browser + "MacOS/Aegis"}
    files: dict[str, bytes | None] = dict.fromkeys(executables)
    for base, icon in ((app, "app.icns"), (browser, "aegis.icns")):
        for name in ("Info.plist", "_CodeSignature/CodeResources", "Resources/" + icon):
            files[base + name] = None
    for path in artwork():
        files[app + "Resources/" + path.name] = path.read_bytes()
    with zipfile.ZipFile(archive) as package:
        check_archive(package, files, executables)
        check_update_key(package.read(app + "MacOS/ClaudeShield"))
    print("Verified updater compatibility, package inventory, permissions and bundled artwork.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    before = commands.add_parser("files")
    before.add_argument("dmg", type=Path)
    before.add_argument("archive", type=Path)
    before.add_argument("sums", type=Path)
    after = commands.add_parser("layout")
    after.add_argument("archive", type=Path)
    after.add_argument("extracted", type=Path)
    after.add_argument("mounted", type=Path)
    args = parser.parse_args()
    try:
        if args.action == "files":
            verify(args.dmg, args.archive, args.sums)
        else:
            verify_layout(args.archive, args.extracted, args.mounted)
    except (OSError, ValueError, zipfile.BadZipFile) as exc:
        parser.exit(1, f"Invalid release package: {exc}\n")
