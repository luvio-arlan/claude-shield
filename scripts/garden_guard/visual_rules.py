"""Desktop navigation and collectible art shared by SwiftUI and BoardUI."""

import re
from .common import ROOT, APP_SOURCES_DIR, fail


def check_desktop_visuals(errors: list[str]) -> None:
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
    for level in range(1, 10):
        path = assets / f"scene-{level}.jpg"
        data = path.read_bytes() if path.is_file() else b""
        # SOF0/2 stores height and width after length and precision.
        frame = re.search(rb'\xff[\xc0\xc2]..\x08(.{4})', data, re.S)
        if (not data.startswith(b'\xff\xd8') or not data.endswith(b'\xff\xd9') or
                not frame or frame[1] != b'\x02\x80\x04\x00' or data in faces):
            errors.append(fail("CARD_ART", f"Invalid or duplicate {path.name}.", "Export a unique 1024 × 640 JPEG for each level."))
        faces.add(data)
    nav = (APP_SOURCES_DIR / "DashboardState.swift").read_text(encoding="utf-8").partition("enum ShieldDashboardSection")[2]
    console = (win / "components/console/DashboardConsoleView.tsx").read_text(encoding="utf-8")
    swift_items = re.findall(r'case \.(\w+): return "([^"]+)"', nav.partition("var icon:")[0])
    ts_items = re.findall(r'id: "(\w+)", title: "([^"]+)", icon:', console.partition("const ALL_SECTIONS")[0])
    if len(swift_items) != 7 or swift_items != ts_items or any(len(title) > 6 for _, title in swift_items):
        errors.append(fail("CONSOLE_NAV", "Sidebar labels or order differ.", "Keep seven short single-line destinations in identical order."))
