"""Architecture layering, cycle detection, dead files, banned APIs & git hooks (L2/L3)."""

from __future__ import annotations

import pathlib
import re

from .common import ROOT, fail

WIN_SRC = ROOT / "windows" / "app" / "src"
_IMPORT_RE = re.compile(
    r"""(?:import|export)\s+(?:type\s+)?(?:[^'";]+?\s+from\s+)?['"]([^'"]+)['"]|import\(\s*['"]([^'"]+)['"]\s*\)"""
)
_EMPTY_CATCH_RE = re.compile(r"catch\s*(?:\([^)]*\))?\s*\{\s*(?://[^\n]*\s*|/\*[\s\S]*?\*/\s*)*\}")
_BANNED_TS_PATTERNS = (
    (re.compile(r"\beval\s*\("), "eval()", "Remove dynamic eval(); use structured parsing."),
    (re.compile(r"\bnew\s+Function\s*\("), "new Function()", "Remove dynamic Function constructor."),
    (re.compile(r"\bdangerouslySetInnerHTML\b"), "dangerouslySetInnerHTML", "Render safe React elements instead of raw HTML."),
    (re.compile(r"\.innerHTML\s*="), ".innerHTML =", "Avoid DOM innerHTML assignment; use React state."),
)


def _resolve_ts(base: pathlib.Path, spec: str) -> str | None:
    if spec.startswith("@/"):
        cand = WIN_SRC / spec[2:]
    elif spec.startswith("."):
        try:
            cand = (base.parent / spec).resolve().relative_to(ROOT.resolve())
            cand = ROOT / cand
        except ValueError:
            return None
    else:
        return None
    for suffix in ("", ".ts", ".tsx", "/index.ts", "/index.tsx"):
        target = pathlib.Path(f"{cand}{suffix}")
        if target.is_file():
            return target.relative_to(ROOT).as_posix()
    return None


def _scan_ts_file(
    path: pathlib.Path,
    graph: dict[str, list[str]],
    imported: set[str],
    errors: list[str],
) -> None:
    rel = path.relative_to(ROOT).as_posix()
    txt = path.read_text(encoding="utf-8")
    graph[rel] = []
    sub = path.relative_to(WIN_SRC).as_posix()

    for m in _IMPORT_RE.finditer(txt):
        spec = m.group(1) or m.group(2)
        if not spec:
            continue
        if spec.startswith("@tauri-apps/api") and not sub.startswith("bridge/"):
            errors.append(fail(
                "TS_LAYER_BOUNDARIES",
                f"{rel} imports `{spec}` directly outside windows/app/src/bridge/.",
                "Call typed methods via `getShieldBridge()` from `@/bridge/tauri` instead of raw `@tauri-apps/api`.",
            ))
        target = _resolve_ts(path, spec)
        if not target:
            continue
        graph[rel].append(target)
        imported.add(target)
        _check_layer_edge(rel, sub, target, errors)

    _check_ts_hygiene(rel, sub, txt, errors)


def _check_layer_edge(rel: str, sub: str, target: str, errors: list[str]) -> None:
    target_sub = pathlib.Path(target).relative_to(WIN_SRC.relative_to(ROOT)).as_posix()
    if sub.startswith("state/") and target_sub.startswith("components/"):
        errors.append(fail(
            "TS_LAYER_BOUNDARIES",
            f"State layer `{rel}` imports view layer `{target}`.",
            "Keep dependencies unidirectional: components -> state -> bridge -> types.",
        ))
    if sub.startswith("types/") and target_sub.startswith(("state/", "bridge/", "components/")):
        errors.append(fail(
            "TS_LAYER_BOUNDARIES",
            f"Types layer `{rel}` imports higher layer `{target}`.",
            "Keep windows/app/src/types/ as a pure leaf layer.",
        ))


def _check_ts_hygiene(rel: str, sub: str, txt: str, errors: list[str]) -> None:
    for m in _EMPTY_CATCH_RE.finditer(txt):
        line = txt[: m.start()].count("\n") + 1
        errors.append(fail(
            "TS_NO_EMPTY_CATCH",
            f"Empty catch block at {rel}:{line} swallows errors silently.",
            "Handle the error explicitly (recover state or log via `console.warn`/`console.debug`).",
        ))
    for pat, name, fix in _BANNED_TS_PATTERNS:
        m = pat.search(txt)
        if m:
            line = txt[: m.start()].count("\n") + 1
            errors.append(fail("TS_BANNED_APIS", f"Forbidden API `{name}` at {rel}:{line}.", fix))
    if sub != "state/trustedUrl.ts" and "window.open(" in txt:
        line = txt[: txt.find("window.open(")].count("\n") + 1
        errors.append(fail(
            "TS_BANNED_APIS",
            f"Unvalidated `window.open(` at {rel}:{line}.",
            "Use `openTrustedGitHubUrl()` from `@/state/trustedUrl` so external URLs stay allowlisted.",
        ))


def _find_ts_cycles(graph: dict[str, list[str]], errors: list[str]) -> None:
    visited: set[str] = set()
    stack: list[str] = []
    in_stack: set[str] = set()

    def dfs(node: str) -> None:
        visited.add(node)
        stack.append(node)
        in_stack.add(node)
        for nxt in graph.get(node, []):
            if nxt in in_stack:
                cycle = " -> ".join(stack[stack.index(nxt):] + [nxt])
                errors.append(fail(
                    "TS_NO_CIRCULAR_IMPORTS",
                    f"Circular import detected: {cycle}.",
                    "Extract shared leaf types so the module graph remains a strict DAG.",
                ))
            elif nxt not in visited:
                dfs(nxt)
        stack.pop()
        in_stack.remove(node)

    for node in graph:
        if node not in visited:
            dfs(node)


def _check_ts_graph_and_layers(errors: list[str]) -> None:
    if not WIN_SRC.exists():
        return
    prod_files = [
        p for p in sorted(WIN_SRC.rglob("*"))
        if p.is_file() and p.suffix in {".ts", ".tsx"} and "test" not in p.parts
    ]
    graph: dict[str, list[str]] = {}
    imported: set[str] = set()
    for path in prod_files:
        _scan_ts_file(path, graph, imported, errors)
    _find_ts_cycles(graph, errors)
    for rel in graph:
        if rel not in imported and not rel.endswith(("/main.tsx", "/vite-env.d.ts")):
            errors.append(fail(
                "TS_NO_DEAD_FILES",
                f"Dead unimported source file `{rel}`.",
                "Delete unused source files or wire them into an active entry point.",
            ))


def _check_hooks_and_cli(errors: list[str]) -> None:
    for rel in ("scripts/shield.sh", "Makefile", ".githooks/commit-msg", ".githooks/pre-commit"):
        if not (ROOT / rel).is_file():
            errors.append(fail(
                "UNIFIED_CLI_AND_HOOKS",
                f"Missing required repo entrypoint/hook `{rel}`.",
                "Maintain unified CLI (`scripts/shield.sh`, `Makefile`) and `.githooks/`.",
            ))


def check_architecture_and_hygiene(errors: list[str]) -> None:
    _check_ts_graph_and_layers(errors)
    _check_hooks_and_cli(errors)
