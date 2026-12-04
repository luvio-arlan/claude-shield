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
