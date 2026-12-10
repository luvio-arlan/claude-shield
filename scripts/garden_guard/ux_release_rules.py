"""Default-browser copy and the BoardUI design spec (docs/DESIGN_SYSTEM.md)."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403

BUTTONS_SWIFT = APP_SOURCES_DIR / "ShieldButtons.swift"
PRIMITIVES_SWIFT = APP_SOURCES_DIR / "ShieldPrimitives.swift"
DESIGN_DOC = ROOT / "docs" / "DESIGN_SYSTEM.md"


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

    # Reduce Motion must be honored wherever the popover / usage guard animate.
    for rel in ("PopoverView.swift", "ShieldUsageGuard.swift"):
        path = APP_SOURCES_DIR / rel
        text = path.read_text(encoding="utf-8") if path.exists() else ""
        if "accessibilityReduceMotion" not in text:
            errors.append(fail("DESIGN_REDUCE_MOTION", f"{rel} no longer honors Reduce Motion.", "Read `@Environment(\\.accessibilityReduceMotion)` and disable animations when it is on."))

    # The `当前使用` title badge must stay a baseline-aligned ShieldTitleBadge, never a ShieldChip.
    dash = APP_SOURCES_DIR / "DashboardProfilesSection.swift"
    dash_lines = dash.read_text(encoding="utf-8").splitlines() if dash.exists() else []
    badge_at = next((i for i, ln in enumerate(dash_lines) if "当前使用" in ln), None)
    if badge_at is None:
        errors.append(fail("DESIGN_TITLE_BADGE", "DashboardProfilesSection no longer renders the `当前使用` title badge.", "Keep the 当前使用 badge as a `ShieldTitleBadge` beside the profile name."))
    else:
        window = dash_lines[max(0, badge_at - 4):badge_at]
        if not any("ShieldTitleBadge(" in ln for ln in window) and "ShieldTitleBadge(" not in dash_lines[badge_at]:
            errors.append(fail("DESIGN_TITLE_BADGE", "The `当前使用` title badge is not a ShieldTitleBadge.", "Wrap the 当前使用 badge in `ShieldTitleBadge(...)`."))
        if any("ShieldChip(" in ln for ln in window) and not any("ShieldTitleBadge(" in ln for ln in window):
            errors.append(fail("DESIGN_TITLE_BADGE", "The `当前使用` title badge uses ShieldChip.", "Title badges use `ShieldTitleBadge`; `ShieldChip` is only for standalone tag rows, counts and countdowns."))

    # Text-bearing Liquid Glass surfaces must never use unblurred `.clear` glass or let floating dialog cards drop to low opacity.
    glass_sw = (APP_SOURCES_DIR / "ShieldGlassAppearance.swift").read_text(encoding="utf-8")
    palette_sw = (APP_SOURCES_DIR / "ShieldPalette.swift").read_text(encoding="utf-8")
    dash_sw = (APP_SOURCES_DIR / "DashboardView.swift").read_text(encoding="utf-8")
    if "prefersClearNativeGlass" in glass_sw or ".glassEffect(.clear" in glass_sw or ".glassEffect(.clear" in dash_sw or "glass.style = .clear" in glass_sw:
        errors.append(fail("LIQUID_GLASS_LEGIBILITY", "Text-bearing Liquid Glass surface uses unblurred `.clear` glass style.", "Always use `.regular` frosted Liquid Glass so underlying window text never bleeds through."))
    if "var dialogCardSurface:" not in palette_sw or "var hoverGlassWash:" not in palette_sw:
        errors.append(fail("LIQUID_GLASS_LEGIBILITY", "ShieldPalette.swift is missing `dialogCardSurface` or `hoverGlassWash` readability tokens.", "Keep dedicated high-legibility tokens for floating dialogs and hover cards."))
    for rel in ("LaunchGuardView.swift", "UsageAdviceDialog.swift"):
        if "palette.dialogCardSurface" not in (APP_SOURCES_DIR / rel).read_text(encoding="utf-8"):
            errors.append(fail("LIQUID_GLASS_LEGIBILITY", f"{rel} inner cards do not use `palette.dialogCardSurface`.", "Back floating dialog inner cards with `palette.dialogCardSurface` to prevent text bleed-through at 88%–100% transparency."))
    if "case .dialog, .hud: return palette.dialogGlassWash" not in glass_sw or "case .hover: return palette.hoverGlassWash" not in glass_sw:
        errors.append(fail("LIQUID_GLASS_LEGIBILITY", "ShieldGlassSurfaceBackground does not route `.hud` to `dialogGlassWash` and `.hover` to `hoverGlassWash`.", "Keep calibrated readability veils per surface role in ShieldGlassAppearance.swift."))

    # Console window must preserve a proportional 10:7 floor and never use bare NSHostingController
    # (macOS 26+ resets win.minSize to (0, 0) on first layout when sizingOptions = []).
    dash_state_sw = (APP_SOURCES_DIR / "DashboardState.swift").read_text(encoding="utf-8")
    if (
        "NSHostingController(rootView: rootView)" in dash_state_sw
        or "ConsoleWindowGeometry.aspectSize" not in dash_state_sw
        or "func windowWillResize(" not in dash_state_sw
        or not (APP_SOURCES_DIR / "ConsoleWindowGeometry.swift").exists()
    ):
        errors.append(fail(
            "CONSOLE_WINDOW_PROPORTIONAL_FLOOR",
            "DashboardState.swift lost container-hosted NSHostingView, 10:7 aspect lock, or windowWillResize clamping.",
            "Keep ConsoleWindowGeometry + plain NSViewController/NSHostingView hosting so macOS 26+ never resets win.minSize to (0, 0).",
        ))
    if re.search(r"\.frame\(\s*minWidth:\s*\d+", dash_sw):
        errors.append(fail(
            "CONSOLE_WINDOW_PROPORTIONAL_FLOOR",
            "DashboardView.swift hardcodes a root `.frame(minWidth: ...)` which clips all 4 sides if smaller than window bounds.",
            "Enforce minimum window size solely in ShieldDashboardWindowController via ConsoleWindowGeometry.",
        ))

    # Daily 09:30 patrol switch must surface real macOS background + notification permission state (never blind green).
    settings_sw = (APP_SOURCES_DIR / "DashboardSettingsSection.swift").read_text(encoding="utf-8")
    patrol_mon = (APP_SOURCES_DIR / "PatrolPermissionMonitor.swift").read_text(encoding="utf-8") if (APP_SOURCES_DIR / "PatrolPermissionMonitor.swift").exists() else ""
    if (
        "vm.patrolPermission" not in settings_sw
        or "dailyPatrolPolicyRow" not in settings_sw
        or "UNUserNotificationCenter" not in patrol_mon
        or "dumpbtm" not in patrol_mon
        or "com.apple.launchd.calendarinterval" not in patrol_mon
    ):
        errors.append(fail(
            "PATROL_PERMISSION_HONEST_UI",
            "Daily patrol settings row no longer verifies real macOS background (BTM/launchd) and notification permissions.",
            "Keep PatrolPermissionMonitor + dailyPatrolPolicyRow surfacing real permission badges and System Settings actions.",
        ))


def check_auto_update_honesty(errors: list[str]) -> None:
    """Auto-update checks catch up after sleep/reconnect, never leave stale permanent '已是最新', and render structured highlights."""
    actions = (APP_SOURCES_DIR / "ShieldViewModelUpdateActions.swift").read_text(encoding="utf-8")
    vm = (APP_SOURCES_DIR / "ShieldViewModel.swift").read_text(encoding="utf-8")
    updater = (APP_SOURCES_DIR / "Updater.swift").read_text(encoding="utf-8")
    settings = (APP_SOURCES_DIR / "DashboardSettingsSection.swift").read_text(encoding="utf-8")
    if "scheduleUpToDateReset()" not in actions or "lastUpdateCheckAt" not in actions or "func checkForUpdatesIfStale(" not in actions:
        errors.append(fail(
            "HONEST_AUTO_UPDATE_CADENCE",
            "ShieldViewModelUpdateActions.swift lacks transient `.upToDate` auto-reset, persisted `lastUpdateCheckAt`, or `checkForUpdatesIfStale`.",
            "Auto-expire `.upToDate` back to `.idle`, persist `lastUpdateCheckAt`, and check stale updates on wake/network/Settings open.",
        ))
    stale_fn = actions.split("func checkForUpdatesIfStale(", 1)[-1].split("private func recordSuccessfulUpdateCheck", 1)[0]
    perform_fn = actions.split("func performUpdate(", 1)[-1]
    win_updater_ts = (ROOT / "windows" / "app" / "src" / "state" / "useAppUpdater.ts").read_text(encoding="utf-8")
    win_stale_fn = win_updater_ts.split("const checkForUpdatesIfStale =", 1)[-1].split("useEffect(", 1)[0]
    if (
        "availableUpdate == nil" in stale_fn
        or "activeUpdateInfoRef.current" in win_stale_fn
        or 'title: "重新检测"' not in settings
        or "GitHubUpdater.checkLatestRelease(" not in perform_fn
    ):
        errors.append(fail(
            "HONEST_AUTO_UPDATE_CADENCE",
            "Stale cached update blocks future re-checks, lacks explicit `重新检测` button, or installs cached release without pre-install latest refresh.",
            "Keep `checkForUpdatesIfStale` re-checking even when an older update is cached, expose `重新检测` on `settingsUpdateCard`, and refresh against `checkLatestRelease` inside `performUpdate`.",
        ))
    wake_idx = vm.find("didWakeNotification")
    if wake_idx == -1 or "checkForUpdatesIfStale(" not in vm[wake_idx:wake_idx + 1200]:
        errors.append(fail(
            "HONEST_AUTO_UPDATE_CADENCE",
            "ShieldViewModel.swift does not catch up overdue update checks on system wake (`didWakeNotification`).",
            "Call `checkForUpdatesIfStale(delaySeconds:)` after wake so a sleeping Mac does not miss 6h update checks.",
        ))
    if "func parseReleaseNotes(" not in updater or "struct AppUpdateHighlight" not in updater or "info.highlights" not in settings:
        errors.append(fail(
            "STRUCTURED_UPDATE_NOTES",
            "Updater.swift / DashboardSettingsSection.swift no longer parse and render structured release highlights.",
            "Parse clean Markdown highlights via `parseReleaseNotes` and render `info.highlights` as a vertical list in `settingsUpdateCard`.",
        ))
