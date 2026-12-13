#!/usr/bin/env python3
"""Generate or prepend a Conventional Commits CHANGELOG section for Claude Shield."""

from __future__ import annotations

import argparse
import datetime as dt
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CHANGELOG = ROOT / "CHANGELOG.md"
HEADER = "# Changelog\n\nAll notable changes to Claude Shield are documented in this file.\n\n"

COMMIT_RE = re.compile(r"^(?P<type>[a-z]+)(?:\((?P<scope>[^)]+)\))?(?P<bang>!)?:\s*(?P<subject>.+)$")

GROUP_ORDER = [
    ("feat", "新特性"),
    ("fix", "缺陷修复"),
    ("perf", "性能优化"),
    ("polish", "界面与体验优化"),
    ("refactor", "架构重构"),
    ("chore", "工程与质量门禁"),
    ("docs", "文档与规范"),
]


def _prev_tag(exclude_tag: str) -> str:
    proc = subprocess.run(
        ["git", "tag", "--list", "v*", "--sort=-v:refname"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    for tag in proc.stdout.splitlines():
        tag = tag.strip()
        if tag and tag != exclude_tag:
            return tag
    return ""


def _collect_commits(since_ref: str) -> list[tuple[str, str]]:
    rev = f"{since_ref}..HEAD" if since_ref else "HEAD"
    proc = subprocess.run(
        ["git", "log", rev, "--no-merges", "--pretty=format:%h%x09%s"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    out: list[tuple[str, str]] = []
    for line in proc.stdout.splitlines():
        if "\t" in line:
            sha, subj = line.split("\t", 1)
            out.append((sha.strip(), subj.strip()))
    return out


def render_section(version: str, since_ref: str) -> str:
    date_str = dt.date.today().isoformat()
    commits = _collect_commits(since_ref)
    buckets: dict[str, list[str]] = {k: [] for k, _ in GROUP_ORDER}
    other: list[str] = []

    for sha, subject in commits:
        if subject.startswith("chore(release):"):
            continue
        m = COMMIT_RE.match(subject)
        if not m:
            other.append(f"- {subject} (`{sha}`)")
            continue
        ctype = m.group("type")
        scope = m.group("scope")
        desc = m.group("subject")
        prefix = f"**{scope}**: " if scope else ""
        line = f"- {prefix}{desc} (`{sha}`)"
        if ctype in buckets:
            buckets[ctype].append(line)
        elif ctype in {"ci", "build", "test", "style"}:
            buckets["chore"].append(line)
        else:
            other.append(line)

    lines = [f"## [v{version}] - {date_str}", ""]
    has_entries = False
    for key, title in GROUP_ORDER:
        if buckets[key]:
            has_entries = True
            lines.append(f"### {title}")
            lines.extend(buckets[key])
            lines.append("")
    if other:
        has_entries = True
        lines.append("### 其他变更")
        lines.extend(other)
        lines.append("")
    if not has_entries:
        lines.append("- Maintenance release.\n")
    return "\n".join(lines).rstrip() + "\n"


def update_changelog(version: str, section_md: str) -> None:
    existing = CHANGELOG.read_text(encoding="utf-8") if CHANGELOG.is_file() else HEADER
    if not existing.startswith("# Changelog"):
        existing = HEADER + existing
    # Replace an existing section for the same version cleanly if re-running.
    sec_re = re.compile(rf"^## \[v{re.escape(version)}\].*?(?=^## \[|\Z)", re.M | re.S)
    if sec_re.search(existing):
        updated = sec_re.sub(section_md + "\n", existing, count=1)
    else:
        first_sec = re.search(r"^## \[", existing, re.M)
        if first_sec:
            idx = first_sec.start()
            updated = existing[:idx] + section_md + "\n" + existing[idx:]
        else:
            updated = existing.rstrip() + "\n\n" + section_md
    CHANGELOG.write_text(updated, encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate CHANGELOG section from Conventional Commits.")
    parser.add_argument("version", help="Release semver X.Y.Z (without leading v).")
    parser.add_argument("--from-ref", dest="from_ref", default="", help="Base git ref/tag (defaults to latest previous v* tag).")
    parser.add_argument("--notes-only", action="store_true", help="Print the rendered release section to stdout without editing CHANGELOG.md.")
    parser.add_argument("--extract", action="store_true", help="Extract existing version section from CHANGELOG.md, falling back to git log.")
    args = parser.parse_args()

    if not re.fullmatch(r"\d+\.\d+\.\d+", args.version):
        print(f"❌ Invalid semver: {args.version!r}", file=sys.stderr)
        return 1
    if args.extract and CHANGELOG.is_file():
        text = CHANGELOG.read_text(encoding="utf-8")
        sec_re = re.compile(rf"^## \[v{re.escape(args.version)}\].*?(?=^## \[|\Z)", re.M | re.S)
        m = sec_re.search(text)
        if m:
            sys.stdout.write(m.group(0).strip() + "\n")
            return 0
    since = args.from_ref or _prev_tag(f"v{args.version}")
    section = render_section(args.version, since)
    if args.notes_only or args.extract:
        sys.stdout.write(section)
        return 0
    update_changelog(args.version, section)
    print(f"✅ Updated CHANGELOG.md for v{args.version} (since {since or 'repo start'}).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
