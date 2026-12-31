#!/usr/bin/env python3
"""Enforce Claude Shield performance and artifact-size budgets from perf/budget.json."""

from __future__ import annotations

import argparse
import gzip
import json
import re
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
    city_files = list((ROOT / "assets/cities").glob("city-*.heic"))
    required = {f"city-{i}.heic" for i in range(6)} | {"city-los-angeles.heic"}
    missing_cities = required - {p.name for p in city_files if p.stat().st_size}
    if missing_cities:
        failures.append(f"[PERF_BUDGET] Missing city artwork: {sorted(missing_cities)}")
    city_kb = sum(p.stat().st_size for p in city_files) / 1024
    _enforce_max("City artwork total", city_kb, limits["city_assets_total_kb"], "KB", failures)
    print(f"  assets: cities={city_kb:.1f}/{limits['city_assets_total_kb']} KB")
    guardian_paths = [ROOT / f"assets/guardian/scene-{i}.jpg" for i in range(1, 10)]
    missing = [p.name for p in guardian_paths if not p.is_file()]
    if missing:
        failures.append(f"[PERF_BUDGET] Missing guardian artwork files: {', '.join(missing)}")
        return
    guardian_kb = sum(p.stat().st_size for p in guardian_paths) / 1024.0
    icon_kb = sum(p.stat().st_size for p in (ROOT / "assets").glob("*.png") if p.is_file()) / 1024.0
    _enforce_max("Guardian artwork total", guardian_kb, limits["guardian_assets_total_kb"], "KB", failures)
    _enforce_max("App PNG icons total", icon_kb, limits["app_icons_total_kb"], "KB", failures)
    print(f"  assets: guardian={guardian_kb:.1f}/{limits['guardian_assets_total_kb']} KB, "
          f"icons={icon_kb:.1f}/{limits['app_icons_total_kb']} KB")


def _enforce_max(label: str, actual: float, limit: float, unit: str, failures: list[str]) -> None:
    if actual > limit:
        failures.append(f"[PERF_BUDGET] {label} {actual:.2f} {unit} > {limit} {unit}.")


def check_frontend(budget: dict, failures: list[str]) -> None:
    limits = budget["frontend"]
    assets_dir = ROOT / "windows/app/dist/assets"
    entry_js = sorted(assets_dir.glob("index-*.js")) if assets_dir.is_dir() else []
    entry_css = sorted(assets_dir.glob("index-*.css")) if assets_dir.is_dir() else []
    if not entry_js or not entry_css:
        failures.append("[PERF_BUDGET] Missing built index-*.js/css in windows/app/dist/assets.")
        return

    # Vite lists the entry and static module preloads in index.html. Lazy views are separate.
    html = (assets_dir.parent / "index.html").read_text(encoding="utf-8")
    startup = set(re.findall(r'(?:src|href)="\/assets\/([^"/]+\.js)"', html))
    if entry_js[0].name not in startup or any(not (assets_dir / name).is_file() for name in startup):
        failures.append("[PERF_BUDGET] Invalid startup JS references in dist/index.html.")
        return
    startup_kb = sum((assets_dir / name).stat().st_size for name in startup) / 1024.0
    all_js = sorted(assets_dir.glob("*.js"))
    all_css = sorted(assets_dir.glob("*.css"))
    entry_raw = entry_js[0].read_bytes()
    entry_raw_kb = len(entry_raw) / 1024.0
    entry_gz_kb = len(gzip.compress(entry_raw, compresslevel=9)) / 1024.0
    total_js_kb = sum(p.stat().st_size for p in all_js) / 1024.0
    total_js_gz_kb = sum(len(gzip.compress(p.read_bytes(), compresslevel=9)) for p in all_js) / 1024.0
    css_gz_kb = sum(len(gzip.compress(p.read_bytes(), compresslevel=9)) for p in all_css) / 1024.0

    for label, actual, key in (
        ("Startup JS raw", startup_kb, "startup_js_raw_kb"),
        ("Entry JS raw", entry_raw_kb, "entry_js_raw_kb"),
        ("Entry JS gzip", entry_gz_kb, "entry_js_gzip_kb"),
        ("Total JS", total_js_kb, "total_js_kb"),
        ("Total JS gzip", total_js_gz_kb, "total_js_gzip_kb"),
        ("Entry CSS gzip", css_gz_kb, "css_gzip_kb"),
    ):
        _enforce_max(label, actual, limits[key], "KB", failures)

    print(
        f"  frontend: startup={startup_kb:.1f}/{limits['startup_js_raw_kb']} KB "
        f"entry={entry_raw_kb:.1f}/{limits['entry_js_raw_kb']} KB raw "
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
