"""Desktop navigation, collectible art, and shared design-token parity across SwiftUI and BoardUI."""

from __future__ import annotations

import json
import re
from .common import ROOT, APP_SOURCES_DIR, fail

_RGB_RE = re.compile(r"Color\(red:\s*([\d.]+),\s*green:\s*([\d.]+),\s*blue:\s*([\d.]+)\)")
_CSS_RGB_RE = re.compile(r"rgb\(\s*(\d+)\s+(\d+)\s+(\d+)\s*\)")

_COLOR_CSS_MAP = {
    "canvasBg": "--canvas-bg",
    "sidebarBg": "--sidebar-bg",
    "inkPrimary": "--ink-primary",
    "claudeSpark": "--claude-spark",
    "safeGreen": "--safe-green",
    "warnAmber": "--warn-amber",
    "dangerRed": "--danger-red",
    "titaniumAccent": "--titanium-accent",
    "primaryCtaTop": "--primary-cta-top",
    "primaryCtaBottom": "--primary-cta-bottom",
    "primaryCtaFg": "--primary-cta-fg",
    "updateProgressStart": "--update-progress-start",
    "updateProgressEnd": "--update-progress-end",
    "profileIndigo": "--profile-indigo",
    "profileViolet": "--profile-violet",
    "profileCoral": "--profile-coral",
    "profileTeal": "--profile-teal",
    "profileSlate": "--profile-slate",
}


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


def _parse_css_vars(block: str) -> dict[str, str]:
    return {k: " ".join(v.split()) for k, v in re.findall(r"(--[a-z0-9-]+):\s*([^;]+);", block)}


def _check_design_token_parity(errors: list[str]) -> None:
    tok_path = ROOT / "design/tokens.json"
    if not tok_path.is_file():
        errors.append(fail("DESIGN_TOKEN_PARITY", "design/tokens.json is missing.",
                           "Maintain design/tokens.json as the canonical macOS + Windows token source."))
        return
    tokens = json.loads(tok_path.read_text(encoding="utf-8"))
    swift = (APP_SOURCES_DIR / "ShieldPalette.swift").read_text(encoding="utf-8")
    css = (ROOT / "windows/app/src/styles/tokens.css").read_text(encoding="utf-8")

    # Split tokens.css into light (:root), auto-dark (@media), and explicit dark ([data-theme="dark"]).
    media_marker = "@media (prefers-color-scheme: dark)"
    explicit_marker = ':root[data-theme="dark"]'
    if media_marker not in css or explicit_marker not in css:
        errors.append(fail("DESIGN_TOKEN_PARITY", "tokens.css is missing light/auto-dark/explicit-dark blocks.",
                           "Keep :root, @media (prefers-color-scheme: dark), and :root[data-theme=\"dark\"] in sync."))
        return
    light_block, rest = css.split(media_marker, 1)
    auto_dark_block, explicit_dark_block = rest.split(explicit_marker, 1)
    light_vars = _parse_css_vars(light_block)
    auto_dark_vars = _parse_css_vars(auto_dark_block)
    explicit_dark_vars = _parse_css_vars(explicit_dark_block)

    if auto_dark_vars != explicit_dark_vars:
        diff_keys = sorted(set(auto_dark_vars) ^ set(explicit_dark_vars)
                           | {k for k in auto_dark_vars if auto_dark_vars.get(k) != explicit_dark_vars.get(k)})
        errors.append(fail("DESIGN_TOKEN_PARITY",
                           f"tokens.css auto-dark vs [data-theme=dark] drift: {', '.join(diff_keys[:6])}",
                           "Keep @media dark and :root[data-theme=\"dark\"] declarations identical."))

    # 1. Corner radii
    radius_block = swift.partition("enum ShieldRadius")[2].partition("}")[0]
    for name, expected in tokens["radius"].items():
        m = re.search(rf"static let {name}:\s*CGFloat\s*=\s*(\d+(?:\.\d+)?)", radius_block)
        if not m or float(m.group(1)) != float(expected):
            errors.append(fail("DESIGN_TOKEN_PARITY", f"ShieldRadius.{name} drifted from design/tokens.json ({expected}).",
                               "Align ShieldRadius in app/Sources/ShieldPalette.swift with design/tokens.json."))
        css_val = light_vars.get(f"--radius-{name}")
        if css_val != f"{expected}px":
            errors.append(fail("DESIGN_TOKEN_PARITY", f"CSS --radius-{name} is {css_val!r}, expected '{expected}px'.",
                               "Align windows/app/src/styles/tokens.css with design/tokens.json."))

    # 2. Motion durations & curves
    motion_block = swift.partition("enum ShieldMotion")[2].partition("struct ShieldLocal")[0]
    for key, ms_key in (("fast", "fastMs"), ("hover", "hoverMs"), ("toggle", "toggleMs"), ("modal", "modalMs")):
        expected_ms = tokens["motion"][ms_key]
        m = re.search(rf"static let {key}:\s*Double\s*=\s*([\d.]+)", motion_block)
        if not m or abs(float(m.group(1)) * 1000 - expected_ms) > 0.5:
            errors.append(fail("DESIGN_TOKEN_PARITY", f"ShieldMotion.{key} drifted from design/tokens.json ({expected_ms}ms).",
                               "Align ShieldMotion durations with design/tokens.json."))
        if light_vars.get(f"--motion-{key}") != f"{expected_ms}ms":
            errors.append(fail("DESIGN_TOKEN_PARITY", f"CSS --motion-{key} drifted from {expected_ms}ms.",
                               "Align windows/app/src/styles/tokens.css motion tokens with design/tokens.json."))
    for swift_fn, css_var, tok_key in (
        ("modalEase", "--ease-modal", "easeModal"),
        ("decelEase", "--ease-decel", "easeDecel"),
    ):
        curve = tokens["motion"][tok_key]
        m = re.search(rf"var {swift_fn}:.*?timingCurve\(([\d.,\s]+),", motion_block, re.S)
        swift_nums = [float(x) for x in m.group(1).split(",")] if m else []
        if len(swift_nums) != 4 or any(abs(a - b) > 1e-6 for a, b in zip(swift_nums, curve)):
            errors.append(fail("DESIGN_TOKEN_PARITY", f"ShieldMotion.{swift_fn} curve drifted from design/tokens.json.",
                               "Keep Swift and CSS cubic-bezier curves identical."))
        m_css = re.match(r"cubic-bezier\(([\d.,\s]+)\)", light_vars.get(css_var, ""))
        css_nums = [float(x) for x in m_css.group(1).split(",")] if m_css else []
        if len(css_nums) != 4 or any(abs(a - b) > 1e-6 for a, b in zip(css_nums, curve)):
            errors.append(fail("DESIGN_TOKEN_PARITY", f"CSS {css_var} curve drifted from design/tokens.json.",
                               "Keep Swift and CSS cubic-bezier curves identical."))

    # 3. Light & Dark semantic colors across Swift & CSS
    swift_cta = swift.partition("var primaryCTAGradient")[2].partition("var primaryCTATint")[0]
    cta_rgbs = [[round(float(x) * 255) for x in m] for m in _RGB_RE.findall(swift_cta)]
    profile_block = swift.partition("func profileColor")[2].partition("var primaryCTAGradient")[0]

    for mode, expected_map in (("light", tokens["palette"]["light"]), ("dark", tokens["palette"]["dark"])):
        css_vars = light_vars if mode == "light" else explicit_dark_vars
        for key, expected_rgb in expected_map.items():
            # Verify CSS
            css_var = _COLOR_CSS_MAP[key]
            cm = _CSS_RGB_RE.fullmatch(css_vars.get(css_var, ""))
            css_rgb = [int(cm.group(i)) for i in (1, 2, 3)] if cm else []
            if not _rgb_close(css_rgb, expected_rgb, tol=0):
                errors.append(fail("DESIGN_TOKEN_PARITY",
                                   f"CSS {mode} {css_var} is {css_vars.get(css_var)!r}, expected rgb({' '.join(map(str, expected_rgb))}).",
                                   "Align tokens.css with design/tokens.json."))

            # Verify Swift
            swift_rgb = None
            if key == "primaryCtaTop" and len(cta_rgbs) == 4:
                swift_rgb = cta_rgbs[0] if mode == "dark" else cta_rgbs[2]
            elif key == "primaryCtaBottom" and len(cta_rgbs) == 4:
                swift_rgb = cta_rgbs[1] if mode == "dark" else cta_rgbs[3]
            elif key == "primaryCtaFg":
                d, l = _swift_color_pair(_swift_prop_block(swift, "primaryCTAForeground"))
                swift_rgb = d if mode == "dark" else l
            elif key.startswith("profile"):
                case_name = key[len("profile"):].lower()
                m_case = re.search(rf'case "{case_name}":\s*return\s*([^\n]+)', profile_block)
                if m_case:
                    d, l = _swift_color_pair(m_case.group(1))
                    swift_rgb = d if mode == "dark" else l
            else:
                d, l = _swift_color_pair(_swift_prop_block(swift, key))
                swift_rgb = d if mode == "dark" else l

            if not swift_rgb or not _rgb_close(swift_rgb, expected_rgb, tol=1):
                errors.append(fail("DESIGN_TOKEN_PARITY",
                                   f"Swift {mode} ShieldPalette.{key} ({swift_rgb}) drifted from design/tokens.json ({expected_rgb}).",
                                   "Align ShieldPalette.swift with design/tokens.json."))

    # 4. Layout dimensions
    sw = tokens["layout"]["sidebarWidth"]
    dash_swift = (APP_SOURCES_DIR / "DashboardView.swift").read_text(encoding="utf-8")
    dash_ts = (ROOT / "windows/app/src/components/console/DashboardConsoleView.tsx").read_text(encoding="utf-8")
    if f".frame(width: {sw})" not in dash_swift or f"w-[{sw}px]" not in dash_ts:
        errors.append(fail("DESIGN_TOKEN_PARITY", f"Console sidebar width drifted from {sw}px.",
                           "Keep macOS DashboardView.swift and Windows DashboardConsoleView.tsx aligned with design/tokens.json."))


def check_desktop_visuals(errors: list[str]) -> None:
    _check_design_token_parity(errors)
    win = ROOT / "windows/app/src"
    mac = (APP_SOURCES_DIR / "GuardianRankCatalog.swift").read_text(encoding="utf-8")
    ts = (win / "state/guardianCatalog.ts").read_text(encoding="utf-8")
    for key in ("level", "title", "minPower", "inscription", "editionName", "soundName", "lightName"):
        pattern = rf'\b{key}:\s*(?:"([^"]+)"|(\d+))'
        def values(text):
            return [s or n for s, n in re.findall(pattern, text)]
        left, right = values(mac), values(ts)
        if key == "lightName":
            left = re.findall(r'"([^"]+)"', mac.partition("var lightName:")[2].partition("}")[0])
        if len(left) != 9 or left != right or len(set(left)) != 9:
            errors.append(fail("NINE_SCENES", f"Missing, repeated or unequal {key} in the desktop catalogs.",
                               "Match each edition in GuardianRankCatalog.swift and guardianCatalog.ts."))
        if key == "inscription" and any(not re.fullmatch(r'[^，]{5}，[^，]{5}', s) for s in left):
            errors.append(fail("CARD_VERSE", "The two-line card poem will not fit.", "Use two five-character lines joined with ，."))
        if key == "minPower" and left != ["0", "40", "100", "200", "350", "550", "800", "1200", "1800"]:
            errors.append(fail("CARD_PROGRESS", "Existing unlock thresholds changed.", "Preserve the rolling 30-day progression."))
    assets = ROOT / "assets/guardian"
    faces = set()
    guardian_bytes = 0
    for level in range(1, 10):
        path = assets / f"scene-{level}.jpg"
        data = path.read_bytes() if path.is_file() else b""
        guardian_bytes += len(data)
        # SOF0/2 stores height and width after length and precision.
        frame = re.search(rb'\xff[\xc0\xc2]..\x08(.{4})', data, re.S)
        if (not data.startswith(b'\xff\xd8') or not data.endswith(b'\xff\xd9') or
                not frame or frame[1] != b'\x02\x80\x04\x00' or data in faces):
            errors.append(fail("CARD_ART", f"Invalid or duplicate {path.name}.", "Export a unique 1024 × 640 JPEG for each level."))
        faces.add(data)
    budget_path = ROOT / "perf/budget.json"
    if budget_path.is_file():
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
    nav = (APP_SOURCES_DIR / "DashboardState.swift").read_text(encoding="utf-8").partition("enum ShieldDashboardSection")[2]
    console = (win / "components/console/DashboardConsoleView.tsx").read_text(encoding="utf-8")
    swift_items = re.findall(r'case \.(\w+): return "([^"]+)"', nav.partition("var icon:")[0])
    ts_items = re.findall(r'id: "(\w+)", title: "([^"]+)", icon:', console.partition("const ALL_SECTIONS")[0])
    if len(swift_items) != 7 or swift_items != ts_items or any(len(title) > 6 for _, title in swift_items):
        errors.append(fail("CONSOLE_NAV", "Sidebar labels or order differ.", "Keep seven short single-line destinations in identical order."))
