"""Security invariants: what runs as root, and no calls to the retired public services."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403

# The claudeshield.cn site, Guardian
# registry and phone-check relay are permanently retired. Only macOS updates are published.
_RETIRED_ENDPOINTS = (
    "claudeshield.cn",
    "luvio8888.workers.dev",
)
_ACTIVE_TREES = (
    (ROOT / "app" / "Sources", ("*.swift",)),
    (ROOT / "browser" / "Sources", ("*.swift",)),
    (ROOT / "core" / "src", ("*.rs",)),
    (ROOT / "core" / "assets", ("*.html", "*.js")),
    (ROOT / "windows" / "app" / "src-tauri" / "src", ("*.rs",)),
    (ROOT / "windows" / "app" / "src", ("*.ts", "*.tsx")),
    (ROOT / "windows" / "aegis" / "src", ("*.rs",)),
    (ROOT / "windows" / "firewall-svc" / "src", ("*.rs",)),
    (ROOT / "windows" / "installer", ("*.ps1", "*.nsi")),
    (ROOT / "scripts", ("*.sh", "*.ps1")),
    (ROOT / "mobile" / "core-ffi" / "src", ("*.rs",)),
    (ROOT / "mobile" / "android" / "app" / "src", ("*.kt", "*.xml")),
    (ROOT / "mobile" / "ios", ("*.swift",)),
    (ROOT / ".github" / "workflows", ("*.yml",)),
)
_LOCAL_SERIAL_STORES = (
    app_file("GuardianSerialStore.swift"),
    ROOT / "windows" / "app" / "src-tauri" / "src" / "serial.rs",
    ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "core" / "GuardianSerialStore.kt",
    ROOT / "mobile" / "ios" / "ClaudeShieldMobile" / "Core" / "MobileGuardianSerialStore.swift",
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


def _scan_retired_endpoints_in_file(path: pathlib.Path, errors: list[str]) -> None:
    text = path.read_text(encoding="utf-8", errors="replace")
    rel = path.relative_to(ROOT).as_posix()
    for idx, line in enumerate(text.splitlines(), start=1):
        hit = next((e for e in _RETIRED_ENDPOINTS if e in line), None)
        if hit:
            errors.append(fail(
                "SELF_USE_NO_RETIRED_ENDPOINTS",
                f"{rel}:{idx} references retired `{hit}`.",
                "Retired public service (AGENTS.md Scope Boundary): remove the call; never re-add the site, registry or relay.",
            ))


def _active_tree_files() -> list[pathlib.Path]:
    paths: list[pathlib.Path] = []
    for tree, globs in _ACTIVE_TREES:
        for pattern in globs:
            paths.extend(sorted(tree.rglob(pattern)))
    return paths


def check_self_use_no_retired_endpoints(errors: list[str]) -> None:
    """The public site, registry and relay were taken down (China legal risk); nothing may call them."""
    for path in _active_tree_files():
        _scan_retired_endpoints_in_file(path, errors)
    for path in _LOCAL_SERIAL_STORES:
        text = read_text(path)
        if not text or re.search(r"URLSession|HttpURLConnection|URL\(|https?://", text):
            errors.append(fail(
                "SELF_USE_LOCAL_SERIAL",
                f"{path.relative_to(ROOT).as_posix()} is missing or touches the network.",
                "The Guardian serial is local only: keep the saved serial or store founder NO.0001 on this device.",
            ))


# Retired-for-good paths: site, Guardian registry, relay, SKILL.md, OPS diary & retired/duplicate docs.
_RETIRED_PREFIXES = ("site/", "server/", "docs/adr/")
_RETIRED_FILES = (
    "SKILL.md",
    "V7_PROGRESS.md",
    ".garden-baseline.json",
    "scripts/deploy-site.sh",
    ".github/workflows/deploy-site.yml",
    "docs/OPS.md",
    "docs/AUDIT.md",
    "docs/PARITY.md",
    "docs/ARCHITECTURE.md",
    "docs/PERFORMANCE.md",
    "docs/MOBILE_ARCHITECTURE.md",
    "docs/baseline.md",
    "windows/installer/README.md",
)
# Stale / leaked / promotional / retired-doc tokens that must not survive in active docs.
_DOC_STALE_TOKENS = (
    "AltStore",
    "SideStore",
    "TrollStore",
    "deploy-site.sh",
    "img.shields.io",
    "不联网领号",
    "编号待领取",
    "talent-ecs",
    "docs/OPS.md",
    "docs/AUDIT.md",
    "docs/PARITY.md",
    "docs/ARCHITECTURE.md",
    "docs/PERFORMANCE.md",
    "docs/MOBILE_ARCHITECTURE.md",
    "docs/baseline.md",
    "docs/adr/",
    "V7_PROGRESS.md",
    "windows/installer/README.md",
    "AGENTS.md §0",
    "showcase-hero.png",
    "screenshot-console-",
)
_ROOT_ALLOWED_DOCS = frozenset({"README.md", "AGENTS.md", "CHANGELOG.md"})
_JUNK_DOC_RE = re.compile(
    r"(?:^|/)(?:todo|todos|progress|notes|scratch|wip|audit)(?:[._-].*)?\.md$|(?:_progress|_todo|_audit)\.md$",
    re.I,
)
_CHECKBOX_DONE_RE = re.compile(r"^\s*[-*]\s+\[[xX]\]\s+", re.M)
_CHECKBOX_OPEN_RE = re.compile(r"^\s*[-*]\s+\[\s\]\s+", re.M)
# Legal-hygiene tokens that must never appear in public-facing repo docs.
_DOC_LEGAL_BANNED_TOKENS = (
    "防封号",
    "防封",
    "养号",
    "烧脏",
    "翻墙",
    "科学上网",
    "绕过风控",
    "规避风控",
    "突破封锁",
    "多账号串号",
)


def _check_tracked_hygiene(errors: list[str]) -> None:
    tracked = subprocess.run(
        ["git", "ls-files"], cwd=ROOT, capture_output=True, text=True, check=False
    ).stdout.splitlines()
    for rel in tracked:
        if rel.startswith(_RETIRED_PREFIXES) or rel in _RETIRED_FILES:
            errors.append(fail(
                "RETIRED_FILES_ABSENT",
                f"Retired path is still tracked: `{rel}`.",
                "Delete retired site/registry/relay/SKILL/OPS and duplicate doc files.",
            ))
        if rel.endswith(".DS_Store") or "/.cc-writes/" in f"/{rel}/":
            errors.append(fail(
                "NO_JUNK_TRACKED_FILES",
                f"Junk file is tracked: `{rel}`.",
                "Remove .DS_Store / .cc-writes from the index; they belong in .gitignore.",
            ))


def _scan_doc_tokens(path: pathlib.Path, errors: list[str]) -> None:
    if not path.exists():
        return
    rel = path.relative_to(ROOT).as_posix()
    for idx, line in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        hit = next((t for t in _DOC_STALE_TOKENS if t in line), None)
        if hit:
            errors.append(fail(
                "DOCS_TRUTH_NO_STALE_REFS",
                f"{rel}:{idx} contains stale token `{hit}`.",
                "Remove retired-service, sideload, badge, IP and deleted-asset references so docs match the current build.",
            ))
        legal_hit = next((t for t in _DOC_LEGAL_BANNED_TOKENS if t in line), None)
        if legal_hit:
            errors.append(fail(
                "DOCS_LEGAL_HYGIENE",
                f"{rel}:{idx} contains high-risk public term `{legal_hit}`.",
                "Keep public docs in neutral geek tech-sharing / environment-config framing (AGENTS.md Scope Boundary).",
            ))


def _active_markdown_files() -> list[str]:
    proc = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "--", "*.md"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    return sorted({line.strip() for line in proc.stdout.splitlines() if line.strip()})


def _check_doc_governance(errors: list[str]) -> None:
    """Enforce 'one topic, one authoritative doc' and immediate removal of completed TODOs."""
    for rel in _active_markdown_files():
        path = ROOT / rel
        if not path.is_file():
            continue
        is_canonical_root = rel in _ROOT_ALLOWED_DOCS
        is_flat_topic_doc = rel.startswith("docs/") and "/" not in rel[5:]
        if not is_canonical_root and not is_flat_topic_doc:
            errors.append(fail(
                "DOCS_SINGLE_AUTHORITY",
                f"Stray or nested Markdown doc `{rel}` breaks 'one topic, one authoritative doc'.",
                "Keep only root README.md/AGENTS.md/CHANGELOG.md and flat topic docs in docs/<TOPIC>.md.",
            ))
        if _JUNK_DOC_RE.search(rel):
            errors.append(fail(
                "DOCS_NO_COMPLETED_CHECKLISTS",
                f"Transient/scratch doc `{rel}` does not belong in the repository.",
                "Remove finished checklist/progress/audit/notes files instead of archiving them in git.",
            ))
        if rel != "CHANGELOG.md":
            text = path.read_text(encoding="utf-8")
            if _CHECKBOX_DONE_RE.search(text) and not _CHECKBOX_OPEN_RE.search(text):
                errors.append(fail(
                    "DOCS_NO_COMPLETED_CHECKLISTS",
                    f"`{rel}` contains only completed checklist items (- [x]).",
                    "Remove finished checklist files or completed checklist blocks immediately.",
                ))


_LINK = re.compile(r"""\]\(\s*<?([^\s)>]+)|\b(?:href|src|srcset)=["']([^"'\s]+)""")
_FENCE = re.compile(r"(?ms)^ {0,3}(```+|~~~+)[^\n]*\n.*?^ {0,3}\1\s*$")


def _check_local_links(root: pathlib.Path, paths: list[pathlib.Path], errors: list[str]) -> None:
    """Check inline Markdown and HTML links without posting user data to a URL checker."""
    from urllib.parse import unquote, urlsplit

    def content(path: pathlib.Path) -> str:
        return _FENCE.sub("", path.read_text(encoding="utf-8"))

    root = root.resolve()
    for path in paths:
        if not path.is_file():
            continue
        for match in _LINK.finditer(content(path)):
            ref = match[1] or match[2]
            link = urlsplit(ref)
            if link.scheme or link.netloc:
                continue
            dest = (path.parent / unquote(link.path)).resolve() if link.path else path.resolve()
            valid = dest.is_relative_to(root) and dest.exists()
            if valid and link.fragment and dest.suffix.lower() == ".md":
                body = content(dest)
                headings = re.findall(r"^#{1,6}\s+(.+)$", body, re.M)
                anchors = {re.sub(r"[^\w -]", "", h.strip().lower()).replace(" ", "-") for h in headings}
                anchors.update(re.findall(r"""\bid=["']([^"']+)["']""", body))
                valid = unquote(link.fragment) in anchors
            if not valid:
                errors.append(fail("DOCS_LOCAL_LINK", f"Broken local link in {path.resolve().relative_to(root)}: {ref}",
                                   "Update the file, image or heading reference."))


def check_repo_hygiene_and_docs_truth(errors: list[str]) -> None:
    """Retired files stay deleted and docs enforce single-authority + zero completed TODOs."""
    _check_tracked_hygiene(errors)
    _check_doc_governance(errors)
    doc_paths = [
        ROOT / "AGENTS.md",
        ROOT / "README.md",
        *sorted((ROOT / "docs").glob("*.md")),
    ]
    for path in doc_paths:
        _scan_doc_tokens(path, errors)
    readme = ROOT / "README.md"
    if readme.exists():
        readme_text = readme.read_text(encoding="utf-8")
        for must in ("免责声明", "不提供", "非官方"):
            if must not in readme_text:
                errors.append(fail("DOCS_LEGAL_HYGIENE", f"README.md is missing legal-compliance statement `{must}`.", "Keep the non-proxy, non-affiliation and legal disclaimer section in README.md."))
    _check_local_links(ROOT, doc_paths, errors)
