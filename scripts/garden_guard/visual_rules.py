"""Desktop navigation, collectible art, and SwiftUI design-token parity."""

from __future__ import annotations

import json
import re
from .common import ROOT, app_file, fail

_RGB_RE = re.compile(r"Color\(red:\s*([\d.]+),\s*green:\s*([\d.]+),\s*blue:\s*([\d.]+)\)")

def _rgb_close(actual: list[int], expected: list[int], tol: int = 1) -> bool:
    return len(actual) == 3 and all(abs(a - b) <= tol for a, b in zip(actual, expected))


def _swift_prop_block(swift_text: str, prop: str) -> str:
    m = re.search(rf"var\s+{re.escape(prop)}:\s*Color\s*\{{([^}}]+)\}}", swift_text)
    return m.group(1) if m else ""


def _swift_color_pair(block: str) -> tuple[list[int] | None, list[int] | None]:
    """Extract (dark_rgb, light_rgb) from `isDark ? Color(...) : Color(...)`."""
    matches = _RGB_RE.findall(block)
    if len(matches) == 2:
        dark = [round(float(x) * 255) for x in matches[0]]
        light = [round(float(x) * 255) for x in matches[1]]
        return dark, light
    if len(matches) == 1 and "Color.white" in block:
        dark = [round(float(x) * 255) for x in matches[0]]
        return dark, [255, 255, 255]
    return None, None


def _check_radii_and_motion(tokens: dict, swift: str, errors: list[str]) -> None:
    radius_block = swift.partition("enum ShieldRadius")[2].partition("}")[0]
    for name, expected in tokens["radius"].items():
        m = re.search(rf"static let {name}:\s*CGFloat\s*=\s*(\d+(?:\.\d+)?)", radius_block)
        if not m or float(m.group(1)) != float(expected):
            errors.append(fail("DESIGN_TOKEN_PARITY", f"ShieldRadius.{name} drifted from design/tokens.json ({expected}).",
                               "Align ShieldRadius in app/Sources/Design/ShieldPalette.swift with design/tokens.json."))

    motion_block = swift.partition("enum ShieldMotion")[2].partition("struct ShieldLocal")[0]
    for key, ms_key in (("fast", "fastMs"), ("hover", "hoverMs"), ("toggle", "toggleMs"), ("modal", "modalMs")):
        expected_ms = tokens["motion"][ms_key]
        m = re.search(rf"static let {key}:\s*Double\s*=\s*([\d.]+)", motion_block)
        if not m or abs(float(m.group(1)) * 1000 - expected_ms) > 0.5:
            errors.append(fail("DESIGN_TOKEN_PARITY", f"ShieldMotion.{key} drifted from design/tokens.json ({expected_ms}ms).",
                               "Align ShieldMotion durations with design/tokens.json."))
    _check_easing_curves(tokens["motion"], motion_block, errors)


def _parse_curve(pattern: str, text: str) -> list[float]:
    m = re.search(pattern, text, re.S)
    return [float(x) for x in m.group(1).split(",")] if m else []


def _curve_matches(nums: list[float], expected: list[float]) -> bool:
    return len(nums) == 4 and all(abs(a - b) <= 1e-6 for a, b in zip(nums, expected))


def _check_easing_curves(motion: dict, motion_block: str, errors: list[str]) -> None:
    for swift_fn, tok_key in (("modalEase", "easeModal"), ("decelEase", "easeDecel")):
        curve = motion[tok_key]
        if not _curve_matches(_parse_curve(rf"var {swift_fn}:.*?timingCurve\(([\d.,\s]+),", motion_block), curve):
            errors.append(fail("DESIGN_TOKEN_PARITY", f"ShieldMotion.{swift_fn} curve drifted from design/tokens.json.",
                               "Match the easing curves in design/tokens.json."))


def _pick_mode(pair: tuple[list[int] | None, list[int] | None], mode: str) -> list[int] | None:
    return pair[0] if mode == "dark" else pair[1]


def _resolve_swift_rgb(key: str, mode: str, swift: str, cta_rgbs: list[list[int]], profile_block: str) -> list[int] | None:
    if key in ("primaryCtaTop", "primaryCtaBottom") and len(cta_rgbs) == 4:
        offset = 0 if mode == "dark" else 2
        return cta_rgbs[offset + (1 if key == "primaryCtaBottom" else 0)]
    if key == "primaryCtaFg":
        return _pick_mode(_swift_color_pair(_swift_prop_block(swift, "primaryCTAForeground")), mode)
    if key.startswith("profile"):
        case_name = key[len("profile"):].lower()
        m_case = re.search(rf'case "{case_name}":\s*return\s*([^\n]+)', profile_block)
        return _pick_mode(_swift_color_pair(m_case.group(1)), mode) if m_case else None
    return _pick_mode(_swift_color_pair(_swift_prop_block(swift, key)), mode)


def _check_color_token(
    mode: str,
    key: str,
    expected_rgb: list[int],
    swift: str,
    cta_rgbs: list[list[int]],
    profile_block: str,
    errors: list[str],
) -> None:
    swift_rgb = _resolve_swift_rgb(key, mode, swift, cta_rgbs, profile_block)
    if not swift_rgb or not _rgb_close(swift_rgb, expected_rgb, tol=1):
        errors.append(fail("DESIGN_TOKEN_PARITY",
                           f"Swift {mode} ShieldPalette.{key} ({swift_rgb}) drifted from design/tokens.json ({expected_rgb}).",
                           "Align ShieldPalette.swift with design/tokens.json."))


def _check_palette_parity(
    tokens: dict, swift: str, errors: list[str]
) -> None:
    swift_cta = swift.partition("var primaryCTAGradient")[2].partition("var primaryCTATint")[0]
    cta_rgbs = [[round(float(x) * 255) for x in m] for m in _RGB_RE.findall(swift_cta)]
    profile_block = swift.partition("func profileColor")[2].partition("var primaryCTAGradient")[0]
    for mode, expected_map in (("light", tokens["palette"]["light"]), ("dark", tokens["palette"]["dark"])):
        for key, expected_rgb in expected_map.items():
            _check_color_token(mode, key, expected_rgb, swift, cta_rgbs, profile_block, errors)


def _check_design_token_parity(errors: list[str]) -> None:
    tok_path = ROOT / "design/tokens.json"
    if not tok_path.is_file():
        errors.append(fail("DESIGN_TOKEN_PARITY", "design/tokens.json is missing.",
                           "Maintain design/tokens.json as the canonical macOS token source."))
        return
    tokens = json.loads(tok_path.read_text(encoding="utf-8"))
    swift = app_file("ShieldPalette.swift").read_text(encoding="utf-8")
    _check_radii_and_motion(tokens, swift, errors)
    _check_palette_parity(tokens, swift, errors)

    sw = tokens["layout"]["sidebarWidth"]
    dash_swift = app_file("DashboardView.swift").read_text(encoding="utf-8")
    if f".frame(width: {sw})" not in dash_swift:
        errors.append(fail("DESIGN_TOKEN_PARITY", f"Console sidebar width drifted from {sw}px.",
                           "Keep macOS DashboardView.swift aligned with design/tokens.json."))


def _extract_catalog_values(text: str, key: str) -> list[str]:
    pattern = rf'\b{key}:\s*(?:"([^"]+)"|(\d+))'
    return [s or n for s, n in re.findall(pattern, text)]


def _check_nine_scenes_catalog(mac: str, errors: list[str]) -> None:
    for key in ("level", "title", "minPower", "inscription", "editionName", "soundName", "lightName"):
        left = (
            re.findall(r'"([^"]+)"', mac.partition("var lightName:")[2].partition("}")[0])
            if key == "lightName"
            else _extract_catalog_values(mac, key)
        )
        if not all((len(left) == 9, len(set(left)) == 9)):
            errors.append(fail("NINE_SCENES", f"Missing or repeated {key} in the macOS catalog.",
                               "Match each edition in GuardianRankCatalog.swift."))
        if key == "inscription" and any(not re.fullmatch(r'[^，]{5}，[^，]{5}', s) for s in left):
            errors.append(fail("CARD_VERSE", "The two-line card poem will not fit.", "Use two five-character lines joined with ，."))
        if key == "minPower" and left != ["0", "40", "100", "200", "350", "550", "800", "1200", "1800"]:
            errors.append(fail("CARD_PROGRESS", "Existing unlock thresholds changed.", "Preserve the rolling 30-day progression."))


def _is_valid_guardian_jpeg(data: bytes, seen: set[bytes]) -> bool:
    # SOF0/2 stores height and width after length and precision.
    frame = re.search(rb'\xff[\xc0\xc2]..\x08(.{4})', data, re.S)
    return (
        data.startswith(b'\xff\xd8')
        and data.endswith(b'\xff\xd9')
        and frame is not None
        and frame[1] == b'\x02\x80\x04\x00'
        and data not in seen
    )


def _check_guardian_art_and_budgets(errors: list[str]) -> None:
    assets = ROOT / "assets/guardian"
    faces: set[bytes] = set()
    guardian_bytes = 0
    for level in range(1, 10):
        path = assets / f"scene-{level}.jpg"
        data = path.read_bytes() if path.is_file() else b""
        guardian_bytes += len(data)
        if not _is_valid_guardian_jpeg(data, faces):
            errors.append(fail("CARD_ART", f"Invalid or duplicate {path.name}.", "Export a unique 1024 × 640 JPEG for each level."))
        faces.add(data)
    _check_asset_budgets(guardian_bytes, errors)


def _check_asset_budgets(guardian_bytes: int, errors: list[str]) -> None:
    budget_path = ROOT / "perf/budget.json"
    if not budget_path.is_file():
        return
    asset_limits = json.loads(budget_path.read_text(encoding="utf-8")).get("assets", {})
    max_guard_kb = asset_limits.get("guardian_assets_total_kb", 1300)
    if guardian_bytes / 1024.0 > max_guard_kb:
        errors.append(fail("PERF_ASSET_BUDGET",
                           f"Guardian artwork total is {guardian_bytes / 1024.0:.1f} KB (budget <= {max_guard_kb} KB).",
                           "Re-encode scene-1..9.jpg cleanly within perf/budget.json."))
    icon_bytes = sum(p.stat().st_size for p in (ROOT / "assets").glob("*.png") if p.is_file())
    max_icon_kb = asset_limits.get("app_icons_total_kb", 800)
    if icon_bytes / 1024.0 > max_icon_kb:
        errors.append(fail("PERF_ASSET_BUDGET",
                           f"App PNG icons total is {icon_bytes / 1024.0:.1f} KB (budget <= {max_icon_kb} KB).",
                           "Losslessly compress assets/*.png within perf/budget.json."))


def check_desktop_visuals(errors: list[str]) -> None:
    _check_design_token_parity(errors)
    mac = app_file("GuardianRankCatalog.swift").read_text(encoding="utf-8")
    _check_nine_scenes_catalog(mac, errors)
    _check_guardian_art_and_budgets(errors)
    nav = app_file("DashboardState.swift").read_text(encoding="utf-8").partition("enum ShieldDashboardSection")[2]
    swift_items = re.findall(r'case \.(\w+): return "([^"]+)"', nav.partition("var icon:")[0])
    if len(swift_items) != 7 or any(len(title) > 6 for _, title in swift_items):
        errors.append(fail("CONSOLE_NAV", "Invalid sidebar labels or count.", "Keep seven short single-line destinations."))
