"""Security invariants: what runs as root, and no calls to the retired public services."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403

# Personal-use build (AGENTS.md §0): the site, Guardian registry, phone-check relay and public
# GitHub Releases are retired. Active macOS / Android code must never call them again.
_RETIRED_ENDPOINTS = (
    "claudeshield.cn",
    "luvio8888.workers.dev",
    "api.github.com/repos",
    "/releases/latest",
    "/releases/download/",
)
_ACTIVE_TREES = (
    (ROOT / "app" / "Sources", ("*.swift",)),
    (ROOT / "browser" / "Sources", ("*.swift",)),
    (ROOT / "core" / "src", ("*.rs",)),
    (ROOT / "core" / "assets", ("*.html", "*.js")),
    (ROOT / "mobile" / "core-ffi" / "src", ("*.rs",)),
    (ROOT / "mobile" / "android" / "app" / "src", ("*.kt", "*.xml")),
    (ROOT / ".github" / "workflows", ("*.yml",)),
)
_LOCAL_SERIAL_STORES = (
    APP_SOURCES_DIR / "GuardianSerialStore.swift",
    ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "core" / "GuardianSerialStore.kt",
)


def _swift_funcs(text: str) -> list[str]:
    starts = [m.start() for m in re.finditer(r"\bfunc\s+\w+", text)]
    return [text[a:b] for a, b in zip(starts, starts[1:] + [len(text)])]


def check_root_runs_bundled_core_only(errors: list[str]) -> None:
    """A privileged AppleScript must never execute a binary from a user-writable location."""
    for path in swift_files():
        text = path.read_text(encoding="utf-8")
        if "with administrator privileges" not in text:
            continue
        for body in _swift_funcs(text):
            if "with administrator privileges" not in body:
                continue
            script = body[body.find("on run argv"):body.find("end run")]
            if "coreBinaryPath" in body or ".local/bin" in script:
                errors.append(fail(
                    "ROOT_RUNS_BUNDLED_CORE_ONLY",
                    f"{path.name}: a `with administrator privileges` path can run a user-writable binary.",
                    "Resolve the binary from `Bundle.main.executableURL` only; never fall back to `coreBinaryPath` / ~/.local/bin.",
                ))


def check_self_use_no_retired_endpoints(errors: list[str]) -> None:
    """The public site, registry and relay were taken down (China legal risk); nothing may call them."""
    for tree, globs in _ACTIVE_TREES:
        for pattern in globs:
            for path in sorted(tree.rglob(pattern)):
                text = path.read_text(encoding="utf-8", errors="replace")
                for idx, line in enumerate(text.splitlines(), start=1):
                    hit = next((e for e in _RETIRED_ENDPOINTS if e in line), None)
                    if hit:
                        errors.append(fail(
                            "SELF_USE_NO_RETIRED_ENDPOINTS",
                            f"{path.relative_to(ROOT).as_posix()}:{idx} references retired `{hit}`.",
                            "Personal use only (AGENTS.md §0): remove the call; never re-add the site, registry, relay or public releases.",
                        ))
    for path in _LOCAL_SERIAL_STORES:
        text = path.read_text(encoding="utf-8") if path.exists() else ""
        if not text or re.search(r"URLSession|HttpURLConnection|URL\(|https?://", text):
            errors.append(fail(
                "SELF_USE_LOCAL_SERIAL",
                f"{path.relative_to(ROOT).as_posix()} is missing or touches the network.",
                "The Guardian serial is local only: keep the saved serial or store founder NO.0001 on this device.",
            ))


# Retired-for-good paths (AGENTS.md §0): site, Guardian registry, relay, public Releases,
# auto-updater and the OPS decommissioning diary must never come back into the tree.
_RETIRED_PREFIXES = ("site/", "server/")
_RETIRED_FILES = (
    "SKILL.md",
    "scripts/publish-release.sh",
    "scripts/deploy-site.sh",
    "app/Sources/Updater.swift",
    "app/Sources/AppUpdateView.swift",
    ".github/workflows/deploy-site.yml",
    ".github/workflows/release-windows.yml",
    "docs/OPS.md",
)
# Stale / leaked / promotional tokens that must not survive in agent-facing docs.
_DOC_STALE_TOKENS = (
    "AltStore",
    "SideStore",
    "TrollStore",
    "AppUpdateView",
    "Updater.swift",
    "publish-release.sh",
    "deploy-site.sh",
    "img.shields.io",
    "核对安装包完整性",
    "不联网领号",
    "编号待领取",
    "v* 标签后 CI 自动产出",
    "talent-ecs",
    "docs/OPS.md",
    "showcase-hero.png",
    "screenshot-console-",
)


def check_repo_hygiene_and_docs_truth(errors: list[str]) -> None:
    """Retired files stay deleted and the docs never resurrect stale/leaked claims."""
    tracked = subprocess.run(
        ["git", "ls-files"], cwd=ROOT, capture_output=True, text=True, check=False
    ).stdout.splitlines()
    for rel in tracked:
        if rel.startswith(_RETIRED_PREFIXES) or rel in _RETIRED_FILES:
            errors.append(fail(
                "RETIRED_FILES_ABSENT",
                f"Retired path is still tracked: `{rel}`.",
                "Delete it (AGENTS.md §0): the site, registry, relay, public releases, updater and OPS diary are gone for good.",
            ))
        if rel.endswith(".DS_Store") or "/.cc-writes/" in f"/{rel}/":
            errors.append(fail(
                "NO_JUNK_TRACKED_FILES",
                f"Junk file is tracked: `{rel}`.",
                "Remove .DS_Store / .cc-writes from the index; they belong in .gitignore.",
            ))

    doc_paths = [ROOT / "AGENTS.md", ROOT / "README.md", *sorted((ROOT / "docs").glob("*.md"))]
    for path in doc_paths:
        if not path.exists():
            continue
        for idx, line in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
            hit = next((t for t in _DOC_STALE_TOKENS if t in line), None)
            if hit:
                errors.append(fail(
                    "DOCS_TRUTH_NO_STALE_REFS",
                    f"{path.relative_to(ROOT).as_posix()}:{idx} contains stale token `{hit}`.",
                    "Remove retired-service, sideload, auto-updater, badge, IP and deleted-asset references; docs must match the current personal-use build.",
                ))

    agents = ROOT / "AGENTS.md"
    agents_lines = len(agents.read_text(encoding="utf-8").splitlines()) if agents.exists() else 0
    total = sum(len(p.read_text(encoding="utf-8").splitlines()) for p in doc_paths if p.exists())
    if agents_lines > 55 or total > 165:
        errors.append(fail(
            "AGENTS_MD_CONCISE",
            f"Docs too long: AGENTS.md {agents_lines}L (max 55), all docs {total}L (max 165).",
            "Keep docs terse and AI-scannable; move detail into code or guard rules.",
        ))
