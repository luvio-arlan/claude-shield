"""Update compatibility, default-browser copy and the BoardUI design spec (docs/DESIGN_SYSTEM.md)."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403

PUBLISH_SH = ROOT / "scripts" / "publish-release.sh"
BUTTONS_SWIFT = APP_SOURCES_DIR / "ShieldButtons.swift"
PRIMITIVES_SWIFT = APP_SOURCES_DIR / "ShieldPrimitives.swift"
DESIGN_DOC = ROOT / "docs" / "DESIGN_SYSTEM.md"


def check_update_checksum_compat(errors: list[str]) -> None:
    """macOS clients <= v4.5.8 verify against the FIRST release asset whose name contains "SHA256";
    a per-platform list without macOS rows made every one of their auto-updates fail (v5.0.x)."""
    pub = PUBLISH_SH.read_text(encoding="utf-8")
    create = pub.find("gh release create")
    rm = pub.find("rm -f SHA256SUMS-Android.txt SHA256SUMS-iOS.txt")
    cp = pub.find("cp SHA256SUMS.txt SHA256SUMS-Windows.txt")
    if min(rm, cp) == -1 or max(rm, cp) > create:
        errors.append(fail(
            "RELEASE_CHECKSUM_LISTS_COMPLETE",
            "publish-release.sh may upload a platform-only checksum list (no macOS rows) that old updaters pick first.",
            "Before `gh release create`: `rm -f SHA256SUMS-Android.txt SHA256SUMS-iOS.txt` and `cp SHA256SUMS.txt SHA256SUMS-Windows.txt`.",
        ))
    if "has no row for" not in pub:
        errors.append(fail(
            "RELEASE_CHECKSUM_LISTS_COMPLETE",
            "publish-release.sh no longer proves every published SHA256 list carries the macOS + Windows rows.",
            "Keep the post-upload loop that downloads each SHA256 asset and greps the installer rows.",
        ))
    updater = UPDATER_SWIFT.read_text(encoding="utf-8")
    for bad, why in (
        ('$0.name.uppercased().contains("SHA256") })', "falls back to any platform's checksum list"),
        ('!$0.name.lowercased().contains("windows")', "falls back to a zip built for another CPU"),
        ('contains("macos") })', "falls back to a zip built for another CPU"),
    ):
        if bad in updater:
            errors.append(fail("UPDATER_NO_FOREIGN_ASSET", f"Updater.swift {why} (`{bad}`).", "Match SHA256SUMS.txt / a macOS list and an arch- or universal-named zip only; otherwise open the release page."))
    if "checksumCandidates(" not in updater or "codesign verify failed" not in updater:
        errors.append(fail("UPDATER_DIAGNOSABLE", "Updater.swift lost the canonical checksum fallback or the codesign failure log.", "Keep `checksumCandidates` + `logUpdate(\"codesign verify failed ...\")` so a failed update is diagnosable."))


def check_default_browser_copy(errors: list[str]) -> None:
    """Copy names the user's default browser generically; a resolved app name (e.g. "Google Chrome")
    goes stale or wrong the moment Claude Shield itself becomes the system http(s) handler."""
    pat = re.compile(r'(其他|日常)网页[^"\n]*\\\(')
    for path in [*swift_files(), *browser_swift_files()]:
        text = path.read_text(encoding="utf-8")
        for idx, line in enumerate(text.splitlines(), start=1):
            if pat.search(line) or "dailyBrowserName" in line:
                errors.append(fail(
                    "COPY_DEFAULT_BROWSER",
                    f"{path.relative_to(ROOT).as_posix()}:{idx} interpolates a browser name into user copy.",
                    "Say 「其他网页仍在你的默认浏览器打开」 instead of naming a resolved browser app.",
                ))


def check_design_system_spec(errors: list[str]) -> None:
    """Badges beside titles and liquid glass buttons follow docs/DESIGN_SYSTEM.md."""
    if not DESIGN_DOC.exists():
        errors.append(fail("DESIGN_SPEC_DOC", "docs/DESIGN_SYSTEM.md is missing.", "Restore the BoardUI design spec (tokens, 状态徽标, 液态玻璃按钮)."))
        return
    doc = DESIGN_DOC.read_text(encoding="utf-8")
    for token in ("ShieldTitleBadge", "shieldLiquidGlass", "ShieldLiquidPressStyle", "firstTextBaseline"):
        if token not in doc:
            errors.append(fail("DESIGN_SPEC_DOC", f"docs/DESIGN_SYSTEM.md no longer documents `{token}`.", "Keep the spec in sync with app/Sources/ShieldButtons.swift and ShieldPrimitives.swift."))
    prim = PRIMITIVES_SWIFT.read_text(encoding="utf-8")
    row = prim[prim.find("struct ShieldSwitchRow"):prim.find("// MARK: - Text Field")]
    if "ShieldTitleBadge(" not in row or "alignment: .firstTextBaseline" not in row:
        errors.append(fail("DESIGN_TITLE_BADGE", "ShieldSwitchRow renders its title badge without the 20pt baseline-aligned ShieldTitleBadge.", "Use `HStack(alignment: .firstTextBaseline, spacing: 8)` + `ShieldTitleBadge`."))
    buttons = BUTTONS_SWIFT.read_text(encoding="utf-8") if BUTTONS_SWIFT.exists() else ""
    for name in ("ShieldPrimaryButton", "ShieldSecondaryButton"):
        start = buttons.find(f"struct {name}")
        body = buttons[start:buttons.find("\nstruct ", start + 1)] if start != -1 else ""
        if ".shieldLiquidGlass(" not in body or "ShieldLiquidPressStyle()" not in body:
            errors.append(fail("DESIGN_LIQUID_GLASS", f"{name} is not rendered with the shared liquid glass surface.", "Use `.shieldLiquidGlass(...)` + `.buttonStyle(ShieldLiquidPressStyle())`."))
    if "accessibilityReduceTransparency" not in buttons:
        errors.append(fail("DESIGN_LIQUID_GLASS", "ShieldLiquidGlass ignores Reduce Transparency.", "Fall back to an opaque fill when `accessibilityReduceTransparency` is on."))
    if "Glass.regular.tint(" in buttons:
        errors.append(fail("DESIGN_LIQUID_GLASS", "Native tinted glass washes dark CTA ink to grey in inactive windows (white label unreadable).", "Keep native `glassEffect` for clear glass only; prominent glass uses the layered body."))
