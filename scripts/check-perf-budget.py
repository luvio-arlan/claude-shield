#!/usr/bin/env python3
"""Enforce Claude Shield v7 performance and artifact-size budgets from perf/budget.json."""

from __future__ import annotations

import argparse
import gzip
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUDGET_PATH = ROOT / "perf/budget.json"


def _load_budget() -> dict:
    if not BUDGET_PATH.is_file():
        raise SystemExit(f"Missing budget manifest: {BUDGET_PATH}")
    return json.loads(BUDGET_PATH.read_text(encoding="utf-8"))


def check_assets(budget: dict, failures: list[str]) -> None:
    limits = budget["assets"]
    guardian_bytes = sum((ROOT / f"assets/guardian/scene-{i}.jpg").stat().st_size for i in range(1, 10))
    guardian_kb = guardian_bytes / 1024.0
    if guardian_kb > limits["guardian_assets_total_kb"]:
        failures.append(
            f"[PERF_BUDGET] Guardian artwork total is {guardian_kb:.1f} KB "
            f"(budget <= {limits['guardian_assets_total_kb']} KB)."
        )

    icon_files = [p for p in (ROOT / "assets").glob("*.png") if p.is_file()]
    icon_kb = sum(p.stat().st_size for p in icon_files) / 1024.0
    if icon_kb > limits["app_icons_total_kb"]:
        failures.append(
            f"[PERF_BUDGET] App PNG icons total is {icon_kb:.1f} KB "
            f"(budget <= {limits['app_icons_total_kb']} KB)."
        )
    print(f"  assets: guardian={guardian_kb:.1f}/{limits['guardian_assets_total_kb']} KB, "
          f"icons={icon_kb:.1f}/{limits['app_icons_total_kb']} KB")


def check_frontend(budget: dict, failures: list[str]) -> None:
    limits = budget["frontend"]
    assets_dir = ROOT / "windows/app/dist/assets"
    if not assets_dir.is_dir():
        failures.append(f"[PERF_BUDGET] Missing frontend build output: {assets_dir}")
        return

    entry_js = sorted(assets_dir.glob("index-*.js"))
    entry_css = sorted(assets_dir.glob("index-*.css"))
    all_js = sorted(assets_dir.glob("*.js"))
    if not entry_js or not entry_css:
        failures.append("[PERF_BUDGET] Missing index-*.js or index-*.css in windows/app/dist/assets.")
        return

    entry_raw = entry_js[0].read_bytes()
    entry_raw_kb = len(entry_raw) / 1024.0
    entry_gz_kb = len(gzip.compress(entry_raw, compresslevel=9)) / 1024.0
    total_js_kb = sum(p.stat().st_size for p in all_js) / 1024.0
    total_js_gz_kb = sum(len(gzip.compress(p.read_bytes(), compresslevel=9)) for p in all_js) / 1024.0
    css_gz_kb = len(gzip.compress(entry_css[0].read_bytes(), compresslevel=9)) / 1024.0

    if entry_raw_kb > limits["entry_js_raw_kb"]:
        failures.append(f"[PERF_BUDGET] Entry JS raw {entry_raw_kb:.2f} KB > {limits['entry_js_raw_kb']} KB.")
    if entry_gz_kb > limits["entry_js_gzip_kb"]:
        failures.append(f"[PERF_BUDGET] Entry JS gzip {entry_gz_kb:.2f} KB > {limits['entry_js_gzip_kb']} KB.")
    if total_js_kb > limits["total_js_kb"]:
        failures.append(f"[PERF_BUDGET] Total JS {total_js_kb:.2f} KB > {limits['total_js_kb']} KB.")
    if total_js_gz_kb > limits["total_js_gzip_kb"]:
        failures.append(f"[PERF_BUDGET] Total JS gzip {total_js_gz_kb:.2f} KB > {limits['total_js_gzip_kb']} KB.")
    if css_gz_kb > limits["css_gzip_kb"]:
        failures.append(f"[PERF_BUDGET] Entry CSS gzip {css_gz_kb:.2f} KB > {limits['css_gzip_kb']} KB.")

    print(
        f"  frontend: entry={entry_raw_kb:.1f}/{limits['entry_js_raw_kb']} KB raw "
        f"({entry_gz_kb:.2f}/{limits['entry_js_gzip_kb']} KB gz), "
        f"total_js={total_js_kb:.1f}/{limits['total_js_kb']} KB "
        f"({total_js_gz_kb:.1f}/{limits['total_js_gzip_kb']} KB gz), "
        f"css_gz={css_gz_kb:.2f}/{limits['css_gzip_kb']} KB"
    )


def check_artifacts(budget: dict, pairs: list[tuple[str, str]], failures: list[str]) -> None:
    limits = budget["installers"]
    for path_str, key in pairs:
        if key not in limits:
            failures.append(f"[PERF_BUDGET] Unknown installer budget key: {key}")
            continue
        p = Path(path_str)
        if not p.is_file():
            failures.append(f"[PERF_BUDGET] Missing artifact: {p}")
            continue
        mib = p.stat().st_size / (1024.0 * 1024.0)
        limit = float(limits[key])
        if mib > limit:
            failures.append(f"[PERF_BUDGET] {p.name} is {mib:.2f} MiB (budget <= {limit:.2f} MiB).")
        print(f"  artifact: {p.name}={mib:.2f}/{limit:.2f} MiB")


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify Claude Shield performance budgets.")
    parser.add_argument("--assets", action="store_true", help="Check repository artwork/icon budgets.")
    parser.add_argument("--frontend", action="store_true", help="Check built Windows frontend bundle budgets.")
    parser.add_argument(
        "--artifact",
        nargs=2,
        action="append",
        metavar=("PATH", "KEY"),
        default=[],
        help="Check release artifact size against perf/budget.json installers.<KEY>.",
    )
    args = parser.parse_args()
    if not (args.assets or args.frontend or args.artifact):
        args.assets = True

    budget = _load_budget()
    failures: list[str] = []
    if args.assets:
        check_assets(budget, failures)
    if args.frontend:
        check_frontend(budget, failures)
    if args.artifact:
        check_artifacts(budget, [(p, k) for p, k in args.artifact], failures)

    if failures:
        print("❌ Performance budget gate failed:", file=sys.stderr)
        for item in failures:
            print(f"  {item}", file=sys.stderr)
        return 1
    print("✅ Performance budget gate passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
