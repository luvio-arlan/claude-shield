"""Shared paths, constants and helpers for the Claude Shield garden guardrails."""


from __future__ import annotations

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
APP_SOURCES_DIR = ROOT / "app" / "Sources"
BROWSER_SOURCES_DIR = ROOT / "browser" / "Sources"
CORE_SRC_DIR = ROOT / "core" / "src"
CARGO_TOML = ROOT / "core" / "Cargo.toml"
BUILD_SH = ROOT / "scripts" / "build-release.sh"
CHECK_SH = ROOT / "scripts" / "check.sh"
INSTALL_SH = ROOT / "scripts" / "install.sh"
DEV_RELOAD_SH = ROOT / "scripts" / "dev-reload.sh"
TOOLCHAIN_SH = ROOT / "scripts" / "toolchain.sh"


def app_file(name: str) -> pathlib.Path:
    direct = APP_SOURCES_DIR / name
    if direct.exists():
        return direct
    for match in sorted(APP_SOURCES_DIR.rglob(name)):
        if match.is_file():
            return match
    return direct


def core_file(name: str) -> pathlib.Path:
    direct = CORE_SRC_DIR / name
    if direct.exists() or "/" in name:
        return direct
    for match in sorted(CORE_SRC_DIR.rglob(name)):
        rel_parts = match.relative_to(CORE_SRC_DIR).parts
        if match.is_file() and rel_parts[0] not in ("mobile", "platform"):
            return match
    return direct


MODELS_SWIFT = app_file("Models.swift")
FFI_HEADER = app_file("ClaudeShieldCore.h")

# Zero ratchet debt: every source file in app/Sources, browser/Sources and core/src must stay <= 800 lines.
LINE_RATCHET: dict[str, int] = {}
DEFAULT_MAX_LINES = 800


def fail(code: str, message: str, fix: str) -> str:
    return f"[{code}] {message}\n  -> Fix: {fix}"


def read_text(path: pathlib.Path) -> str:
    try:
        return path.read_text(encoding="utf-8") if path.exists() else ""
    except (OSError, UnicodeDecodeError):
        return ""


def read_prod(path: pathlib.Path) -> str:
    return read_text(path).split("#[cfg(test)]", 1)[0]


def has_all(text: str, *needles: str) -> bool:
    return all(n in text for n in needles)


def has_any(text: str, *needles: str) -> bool:
    return any(n in text for n in needles)


def missing_tokens(text: str, tokens: tuple[str, ...]) -> list[str]:
    return [tok for tok in tokens if tok not in text]


def check_invariants(
    errors: list[str],
    checks: list[tuple[str, bool, str]] | tuple[tuple[str, bool, str], ...],
    label: str = "Invariant",
) -> None:
    for code, ok, fix in checks:
        if not ok:
            errors.append(fail(code, f"{label} `{code}` is violated.", fix))


def swift_files() -> list[pathlib.Path]:
    return sorted(APP_SOURCES_DIR.rglob("*.swift"))


def browser_swift_files() -> list[pathlib.Path]:
    return sorted(BROWSER_SOURCES_DIR.rglob("*.swift"))


def rust_files() -> list[pathlib.Path]:
    files = sorted((ROOT / "core" / "src").rglob("*.rs"))
    for extra_root in (ROOT / "windows", ROOT / "mobile" / "core-ffi" / "src"):
        if extra_root.exists():
            for p in sorted(extra_root.rglob("*.rs")):
                if "target" not in p.parts and "node_modules" not in p.parts:
                    files.append(p)
    return files


def mobile_source_files() -> list[pathlib.Path]:
    out: list[pathlib.Path] = []
    android_root = ROOT / "mobile" / "android"
    if android_root.exists():
        for p in sorted(android_root.rglob("*.kt")):
            if "build" not in p.parts:
                out.append(p)
    ios_root = ROOT / "mobile" / "ios"
    if ios_root.exists():
        for p in sorted(ios_root.rglob("*.swift")):
            if "build" not in p.parts and ".build" not in p.parts:
                out.append(p)
    return out


def parse_rust_struct_fields(rust_src: str, struct_name: str) -> list[str]:
    m = re.search(rf"(?:pub\s+)?struct\s+{re.escape(struct_name)}\b[^{{]*\{{(.*?)\n\}}", rust_src, re.S)
    if not m:
        return []
    return re.findall(r"^\s*(?:pub(?:\([^)]*\))?\s+)?([a-zA-Z_][a-zA-Z0-9_]*)\s*:", m.group(1), re.M)


def parse_swift_struct_fields(swift_src: str, struct_name: str) -> list[str]:
    m = re.search(rf"(?:public\s+|private\s+|internal\s+)?struct\s+{re.escape(struct_name)}\b[^{{]*\{{(.*?)\n\}}", swift_src, re.S)
    if not m:
        return []
    return re.findall(r"^\s*(?:let|var)\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*:[^\n{=]+$", m.group(1), re.M)
