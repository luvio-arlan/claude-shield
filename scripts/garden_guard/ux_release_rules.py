"""Default-browser copy and the BoardUI design spec (docs/DESIGN_SYSTEM.md)."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403

BUTTONS_SWIFT = app_file("ShieldButtons.swift")
PRIMITIVES_SWIFT = app_file("ShieldPrimitives.swift")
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


def _check_design_doc_and_buttons(errors: list[str]) -> None:
    if not DESIGN_DOC.exists():
        errors.append(fail("DESIGN_SPEC_DOC", "docs/DESIGN_SYSTEM.md is missing.", "Restore the BoardUI design spec (tokens, 状态徽标, 液态玻璃按钮)."))
        return
    doc = read_text(DESIGN_DOC)
    for token in ("ShieldTitleBadge", "shieldLiquidGlass", "ShieldLiquidPressStyle", "firstTextBaseline"):
        if token not in doc:
            errors.append(fail("DESIGN_SPEC_DOC", f"docs/DESIGN_SYSTEM.md no longer documents `{token}`.", "Keep the spec in sync with app/Sources/Design/ShieldButtons.swift and ShieldPrimitives.swift."))
    prim = read_text(PRIMITIVES_SWIFT)
    row = prim[prim.find("struct ShieldSwitchRow"):prim.find("// MARK: - Text Field")]
    if not has_all(row, "ShieldTitleBadge(", "alignment: .firstTextBaseline"):
        errors.append(fail("DESIGN_TITLE_BADGE", "ShieldSwitchRow renders its title badge without the 20pt baseline-aligned ShieldTitleBadge.", "Use `HStack(alignment: .firstTextBaseline, spacing: 8)` + `ShieldTitleBadge`."))
    _check_liquid_glass_buttons(errors)


def _check_liquid_glass_buttons(errors: list[str]) -> None:
    buttons = read_text(BUTTONS_SWIFT)
    for name in ("ShieldPrimaryButton", "ShieldSecondaryButton"):
        start = buttons.find(f"struct {name}")
        body = buttons[start:buttons.find("\nstruct ", start + 1)] if start != -1 else ""
        if not has_all(body, ".shieldLiquidGlass(", "ShieldLiquidPressStyle()"):
            errors.append(fail("DESIGN_LIQUID_GLASS", f"{name} is not rendered with the shared liquid glass surface.", "Use `.shieldLiquidGlass(...)` + `.buttonStyle(ShieldLiquidPressStyle())`."))
    if "accessibilityReduceTransparency" not in buttons:
        errors.append(fail("DESIGN_LIQUID_GLASS", "ShieldLiquidGlass ignores Reduce Transparency.", "Fall back to an opaque fill when `accessibilityReduceTransparency` is on."))
    if "Glass.regular.tint(" in buttons:
        errors.append(fail("DESIGN_LIQUID_GLASS", "Native tinted glass washes dark CTA ink to grey in inactive windows (white label unreadable).", "Keep native `glassEffect` for clear glass only; prominent glass uses the layered body."))
    for rel in ("PopoverView.swift", "ShieldUsageGuard.swift"):
        if "accessibilityReduceMotion" not in read_text(app_file(rel)):
            errors.append(fail("DESIGN_REDUCE_MOTION", f"{rel} no longer honors Reduce Motion.", "Read `@Environment(\\.accessibilityReduceMotion)` and disable animations when it is on."))


def _check_active_badge_and_glass_legibility(errors: list[str]) -> None:
    dash_lines = read_text(app_file("DashboardProfilesSection.swift")).splitlines()
    badge_at = next((i for i, ln in enumerate(dash_lines) if "当前使用" in ln), None)
    if badge_at is None:
        errors.append(fail("DESIGN_TITLE_BADGE", "DashboardProfilesSection no longer renders the `当前使用` title badge.", "Keep the 当前使用 badge as a `ShieldTitleBadge` beside the profile name."))
    else:
        window = dash_lines[max(0, badge_at - 4):badge_at]
        has_badge = any("ShieldTitleBadge(" in ln for ln in window)
        if not has_badge and "ShieldTitleBadge(" not in dash_lines[badge_at]:
            errors.append(fail("DESIGN_TITLE_BADGE", "The `当前使用` title badge is not a ShieldTitleBadge.", "Wrap the 当前使用 badge in `ShieldTitleBadge(...)`."))
        if any("ShieldChip(" in ln for ln in window) and not has_badge:
            errors.append(fail("DESIGN_TITLE_BADGE", "The `当前使用` title badge uses ShieldChip.", "Title badges use `ShieldTitleBadge`; `ShieldChip` is only for standalone tag rows, counts and countdowns."))
    _check_glass_surface_legibility(errors)


def _check_glass_surface_legibility(errors: list[str]) -> None:
    glass_sw = read_text(app_file("ShieldGlassAppearance.swift"))
    palette_sw = read_text(app_file("ShieldPalette.swift"))
    dash_sw = read_text(app_file("DashboardView.swift"))
    if has_any(glass_sw, "prefersClearNativeGlass", ".glassEffect(.clear", "glass.style = .clear") or ".glassEffect(.clear" in dash_sw:
        errors.append(fail("LIQUID_GLASS_LEGIBILITY", "Text-bearing Liquid Glass surface uses unblurred `.clear` glass style.", "Always use `.regular` frosted Liquid Glass so underlying window text never bleeds through."))
    if not has_all(palette_sw, "var dialogCardSurface:", "var hoverGlassWash:"):
        errors.append(fail("LIQUID_GLASS_LEGIBILITY", "ShieldPalette.swift is missing `dialogCardSurface` or `hoverGlassWash` readability tokens.", "Keep dedicated high-legibility tokens for floating dialogs and hover cards."))
    for rel in ("LaunchGuardView.swift", "UsageAdviceDialog.swift"):
        if "palette.dialogCardSurface" not in read_text(app_file(rel)):
            errors.append(fail("LIQUID_GLASS_LEGIBILITY", f"{rel} inner cards do not use `palette.dialogCardSurface`.", "Back floating dialog inner cards with `palette.dialogCardSurface` to prevent text bleed-through at 88%–100% transparency."))
    if not has_all(glass_sw, "case .dialog, .hud: return palette.dialogGlassWash", "case .hover: return palette.hoverGlassWash"):
        errors.append(fail("LIQUID_GLASS_LEGIBILITY", "ShieldGlassSurfaceBackground does not route `.hud` to `dialogGlassWash` and `.hover` to `hoverGlassWash`.", "Keep calibrated readability veils per surface role in ShieldGlassAppearance.swift."))


def _check_console_floor_and_patrol_permission(errors: list[str]) -> None:
    dash_sw = read_text(app_file("DashboardView.swift"))
    dash_state_sw = read_text(app_file("DashboardState.swift"))
    floor_bad = (
        "NSHostingController(rootView: rootView)" in dash_state_sw
        or not has_all(dash_state_sw, "ConsoleWindowGeometry.aspectSize", "func windowWillResize(")
        or not app_file("ConsoleWindowGeometry.swift").exists()
    )
    if floor_bad:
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
    settings_sw = read_text(app_file("DashboardSettingsSection.swift"))
    patrol_mon = read_text(app_file("PatrolPermissionMonitor.swift"))
    if not (
        has_all(settings_sw, "vm.patrolPermission", "dailyPatrolPolicyRow")
        and has_all(patrol_mon, "UNUserNotificationCenter", "dumpbtm", "com.apple.launchd.calendarinterval")
    ):
        errors.append(fail(
            "PATROL_PERMISSION_HONEST_UI",
            "Daily patrol settings row no longer verifies real macOS background (BTM/launchd) and notification permissions.",
            "Keep PatrolPermissionMonitor + dailyPatrolPolicyRow surfacing real permission badges and System Settings actions.",
        ))


def check_design_system_spec(errors: list[str]) -> None:
    """Badges beside titles and liquid glass buttons follow docs/DESIGN_SYSTEM.md."""
    _check_design_doc_and_buttons(errors)
    if not DESIGN_DOC.exists():
        return
    _check_active_badge_and_glass_legibility(errors)
    _check_console_floor_and_patrol_permission(errors)


def check_auto_update_honesty(errors: list[str]) -> None:
    """Auto-update checks catch up after sleep/reconnect, never leave stale permanent '已是最新', and render structured highlights."""
    actions = read_text(app_file("ShieldViewModelUpdateActions.swift"))
    vm = read_text(app_file("ShieldViewModel.swift"))
    updater = read_text(app_file("Updater.swift"))
    settings = read_text(app_file("DashboardSettingsSection.swift"))
    if not has_all(actions, "scheduleUpToDateReset()", "lastUpdateCheckAt", "func checkForUpdatesIfStale("):
        errors.append(fail(
            "HONEST_AUTO_UPDATE_CADENCE",
            "ShieldViewModelUpdateActions.swift lacks transient `.upToDate` auto-reset, persisted `lastUpdateCheckAt`, or `checkForUpdatesIfStale`.",
            "Auto-expire `.upToDate` back to `.idle`, persist `lastUpdateCheckAt`, and check stale updates on wake/network/Settings open.",
        ))
    stale_fn = actions.split("func checkForUpdatesIfStale(", 1)[-1].split("private func recordSuccessfulUpdateCheck", 1)[0]
    perform_fn = actions.split("func performUpdate(", 1)[-1]
    win_updater_ts = read_text(ROOT / "windows" / "app" / "src" / "state" / "useAppUpdater.ts")
    win_stale_fn = win_updater_ts.split("const checkForUpdatesIfStale =", 1)[-1].split("useEffect(", 1)[0]
    recheck_bad = (
        "availableUpdate == nil" in stale_fn
        or "activeUpdateInfoRef.current" in win_stale_fn
        or 'title: "重新检测"' not in settings
        or "GitHubUpdater.checkLatestRelease(" not in perform_fn
    )
    if recheck_bad:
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
    if not (has_all(updater, "func parseReleaseNotes(", "struct AppUpdateHighlight") and "info.highlights" in settings):
        errors.append(fail(
            "STRUCTURED_UPDATE_NOTES",
            "Updater.swift / DashboardSettingsSection.swift no longer parse and render structured release highlights.",
            "Parse clean Markdown highlights via `parseReleaseNotes` and render `info.highlights` as a vertical list in `settingsUpdateCard`.",
        ))
