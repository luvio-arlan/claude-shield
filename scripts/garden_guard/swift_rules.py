"""Swift / SwiftUI app + Aegis invariants."""

from __future__ import annotations

import re
import subprocess

from .common import *  # noqa: F401,F403

# Single source of truth for non-Dashboard* Console UI files checked for typography,
# window-drag safety, plain commercial copy, and no manual gate controls.
CONSOLE_UI_FILES = {
    "ClawdGuardianCard.swift",
    "GuardianCardReverse.swift",
    "SpaceEditorSheet.swift",
    "SpaceEditorComponents.swift",
    "SpacePurifySheet.swift",
    "SpacePurifyVisuals.swift",
    "PhoneCheckSheet.swift",
    "LaunchGuardView.swift",
    "OnboardingWizardView.swift",
    "DeploymentCompletionView.swift",
    "PfRulesInspectorView.swift",
    "NodeSwitchViews.swift",
    "ShieldSelectors.swift",
    "ShieldSpaceSwitcher.swift",
}


def _small_fonts(text: str, min_pt: float) -> list[str]:
    return sorted({s for s in re.findall(r"\.font\(\.system\(size:\s*([0-9]+(?:\.[0-9]+)?)", text) if float(s) < min_pt})


def _check_console_and_popover_fonts(files: list[pathlib.Path], errors: list[str]) -> None:
    for p in files:
        if not ((p.name.startswith("Dashboard") and p.name != "DashboardState.swift") or p.name in CONSOLE_UI_FILES):
            continue
        body = read_text(p)
        if ".onTapGesture" in body:
            errors.append(fail("NO_ROOT_TAP_GESTURE_ON_WINDOW", f"Found .onTapGesture inside {p.name}.", "Remove .onTapGesture so AppKit's isMovableByWindowBackground = true can drag the window smoothly."))
        too_small = _small_fonts(body, 10.0)
        if too_small:
            errors.append(fail("NO_MICRO_FONT_IN_CONSOLE", f"Found sub-10pt micro-fonts in {p.name}: {too_small}.", "Keep all Console typography >= 10pt (>= 11pt for captions/metadata, >= 13.5pt for nav/values)."))

    for pop_name in ("PopoverView.swift", "PopoverSections.swift", "StatusBarContextMenuView.swift"):
        too_small_pop = _small_fonts(read_text(app_file(pop_name)), 11.0)
        if too_small_pop:
            errors.append(fail("NO_MICRO_FONT_POPOVER", f"Found sub-11pt micro-fonts in app/Sources/{pop_name}: {too_small_pop}.", "Keep Popover typography >= 11pt so status text, badges, and purity scores remain crisp on Retina displays."))


def _check_swift_safety_per_file(files: list[pathlib.Path], errors: list[str]) -> None:
    for p in [*files, *browser_swift_files()]:
        text, rel = read_text(p), p.relative_to(ROOT).as_posix()
        if re.search(r"@State(?!Object)\b", text):
            errors.append(fail("NO_SWIFTUI_STATE_MACRO", f"Found the `@State` macro in {rel}.", "Plain `swiftc` builds cannot load the SwiftUI macro plugin; use `@StateObject private var x = LocalState(...)` (app) or `AegisLocal(...)` (browser)."))
        if ".repeatForever(" in text and not has_all(text, "disablesAnimations = true", ".onDisappear"):
            errors.append(fail("NO_UNGATED_REPEAT_FOREVER", f"Found ungated `.repeatForever(` animation in {rel}.", "Gate repeating SwiftUI animations on view visibility and cancel via `disablesAnimations = true` in `.onDisappear` so hidden windows consume 0% CPU."))
        if re.search(r"withAnimation\s*\([^)]*\.repeatForever\(", text):
            errors.append(fail("NO_EXPLICIT_WITH_ANIMATION_REPEAT_FOREVER", f"Found `withAnimation(...repeatForever(` in {rel}.", "Never pass `.repeatForever` to explicit `withAnimation` (it leaks infinite repeating transactions into sibling layout/position updates); use `PulsingOpacityView` or value-scoped `.animation(..., value:)` on an isolated leaf view."))
        for pat in ("fatalError(", "try!", " as! "):
            if pat in text:
                errors.append(fail("NO_SWIFT_FORCE_UNWRAP_DANGEROUS", f"Found unsafe `{pat.strip()}` in {rel}.", "Handle errors explicitly or return a safe fallback instead of crashing the resident menu bar app."))
        if re.search(r"static\s+let\s+decoder\s*=\s*JSONDecoder\(\)", text):
            errors.append(fail("NO_SHARED_JSON_DECODER", f"Found shared `static let decoder = JSONDecoder()` in {rel}.", "Instantiate `JSONDecoder()` per call since Foundation's JSONDecoder is not thread-safe across concurrent Swift tasks."))


def _check_app_lifecycle_and_vm(errors: list[str]) -> None:
    delegate_text = read_text(app_file("AppDelegate.swift"))
    launch_block = re.search(r"func applicationDidFinishLaunching\(.*?\n    \}", delegate_text, re.S)
    hero_text = read_text(app_file("DashboardEventsHero.swift"))
    vm_text = read_text(app_file("ShieldViewModel.swift"))
    screen_sleep_match = re.search(r"screensDidSleepNotification.*?workspaceObservers\s*=", vm_text, re.S)
    checks = (
        ("POPOVER_TEARDOWN_ON_CLOSE", not delegate_text or has_all(delegate_text, "hostingController = nil", "contextMenuHostingController = nil"), "Tear down both hidden SwiftUI NSHostingControllers in popoverDidClose to eliminate idle CPU and memory footprint."),
        ("NO_PREWARM_HIDDEN_POPOVER", not (launch_block and has_any(launch_block.group(0), "ensurePopover()", "ensureContextMenuPopover()")), "Lazily construct NSPopover on user click so `--radar-only` launches with zero hidden SwiftUI view trees."),
        ("EVENTS_ZERO_FAKE_GATE_STATE", not hero_text or has_all(hero_text, "gateState: LiveGateState", "case .stopped:", "case .unknown:"), "Pass 4-state `LiveGateState` (`.open`, `.paused`, `.stopped`, `.unknown`) so a stopped gate never displays green '静默守护中'."),
        ("NO_SCREEN_SLEEP_BLINDING", not (screen_sleep_match and "isSystemAsleep = true" in screen_sleep_match.group(0)), "Track screen lock/dim via `isScreenOff` and reserve `isSystemAsleep` strictly for `willSleepNotification` so background Claude sessions stay guarded while the display is off."),
        ("DEBOUNCED_PATH_MONITOR_REFRESH", not vm_text or "pathDebounceTask?.cancel()" in vm_text, "Cancel and reschedule `pathDebounceTask` on pathUpdateHandler changes so Wi-Fi/TUN flaps never trigger redundant pool resets."),
        ("NO_BLIND_CLI_KILL_NOTIFICATION", "_ = RustCoreBridge.killPIDs(" not in read_text(app_file("ShieldViewModelActions.swift")), "Confirm the killed count (`killed > 0`) after re-verifying unprotected PIDs so already-exited transient processes never trigger false breach alerts."),
    )
    check_invariants(errors, checks, "Swift lifecycle invariant")


def _check_honest_ui_and_ffi_link(all_swift: str, errors: list[str]) -> None:
    radar_ui = read_text(app_file("DashboardRadarSection.swift")) + read_text(app_file("DashboardProtectionSection.swift"))
    router_ok = all((
        "isSystemURLRouterActive" in read_text(app_file("DashboardBrowserSection.swift")),
        "isSystemURLRouterActive" in radar_ui,
        "isDesktopLoginTakeoverVerified" in radar_ui or "ProtectionReadiness.build" in radar_ui,
        "isDesktopLoginTakeoverVerified" in read_text(app_file("PopoverSections.swift")),
    ))
    if not router_ok:
        errors.append(fail("SYSTEM_OAUTH_ROUTER_HONEST_UI", "Login takeover UI does not verify live macOS default http(s) routing (`isSystemURLRouterActive` / `isDesktopLoginTakeoverVerified`).", "Never display green '在 Aegis 中打开' unless `SystemURLRouter.isDefaultForHTTPS()` is confirmed; surface 1-click authorization when unconfirmed."))
    for ui_name in ("DashboardPuritySection.swift", "PopoverSections.swift"):
        ui_text = read_text(app_file(ui_name))
        if ui_text and (re.search(r"dns_leak\s*\?[^:\n]+:\s*\"零泄露\"", ui_text) or "p.dnsStatus" not in ui_text):
            errors.append(fail("NO_BINARY_DNS_LEAK_UI", f"app/Sources/{ui_name} uses a binary dns_leak check instead of 3-state `p.dnsStatus`.", "Render DNS status via `p.dnsStatus` (`.clean` / `.unverified` / `.leaked`) so an incomplete EDNS probe never shows green \"零泄露\"."))
    if "p.factors.prefix(" in read_text(app_file("PopoverSections.swift")):
        errors.append(fail("NO_TRUNCATED_PURITY_FACTORS", "app/Sources/Shell/PopoverSections.swift hard-truncates audit factors via `p.factors.prefix(...)`.", "Render all `p.factors` inside a bounded `ScrollView` so warnings at index 6+ (e.g. timezone/WARP) are never silently hidden."))
    _check_macos_patterns_and_ffi(all_swift, errors)


def _check_macos_patterns_and_ffi(all_swift: str, errors: list[str]) -> None:
    required_patterns = (
        ("NSPopoverDelegate", "POPOVER_ANTI_FLICKER", "AppDelegate must conform to NSPopoverDelegate and track lastPopoverClosedAt."),
        ("lastPopoverClosedAt", "POPOVER_ANTI_FLICKER", "Track popoverDidClose timestamp and guard togglePopover."),
        ("sendAction(on: [.leftMouseDown, .rightMouseDown])", "STATUS_BUTTON_RESPONSIVENESS", "Trigger statusItem.button on .leftMouseDown and .rightMouseDown for zero-lag clicks and right-click context menu."),
        ("setDockVisible(true)", "CONSOLE_DOCK_INTEGRATION", "Show Claude Shield in the Dock (.regular) when the Console opens."),
        ("setDockVisible(false)", "MENUBAR_RESIDENT_ACCESSORY", "Return to .accessory when the Console hides to the menu bar."),
        ("sizingOptions = .preferredContentSize", "POPOVER_NATIVE_SIZING", "Use NSHostingController.sizingOptions = .preferredContentSize."),
        ("pop.behavior = .applicationDefined", "POPOVER_NO_TRANSIENT_RACE", "Use .applicationDefined with explicit event monitors instead of .transient."),
    )
    for needle, code, fix in required_patterns:
        if needle not in all_swift:
            errors.append(fail(code, f"Missing required macOS invariant `{needle}` in app/Sources/.", fix))
    if not FFI_HEADER.exists():
        errors.append(fail("SINGLE_PROCESS_FFI_HEADER", "Missing app/Sources/Shell/ClaudeShieldCore.h C-ABI bridging header.", "Keep ClaudeShieldCore.h so ClaudeShield static-links libclaude_shield_core.a in a single process."))
    toolchain_text = read_text(TOOLCHAIN_SH)
    if "libclaude_shield_core.a" not in toolchain_text or toolchain_text.count('link=("${CORE_STATICLIB}")') < 2:
        errors.append(fail("SINGLE_PROCESS_FFI_LINK", "scripts/toolchain.sh does not static-link libclaude_shield_core.a into BOTH ClaudeShield and Aegis.", "Keep `shield_swiftc` and `aegis_swiftc` linking ${CORE_STATICLIB} so each app is a single process with the in-process Rust core."))


def check_swift_guardrails(errors: list[str]) -> None:
    files = swift_files()
    if not files:
        errors.append(fail("SWIFT_SOURCES_MISSING", "No Swift files found in app/Sources/.", "Keep modular Swift sources in app/Sources/*.swift."))
        return
    all_swift = "\n".join(read_text(p) for p in files)
    _check_console_and_popover_fonts(files, errors)
    if "cacheDisplay(in:" in all_swift:
        errors.append(fail("NO_SYNC_BITMAP_CAPTURE", "Found synchronous NSView.cacheDisplay(in:to:) in app/Sources/.", "Animate the GPU-composited NSWindow directly instead of capturing Retina bitmaps on the main thread."))
    _check_swift_safety_per_file(files, errors)
    _check_app_lifecycle_and_vm(errors)
    _check_honest_ui_and_ffi_link(all_swift, errors)


def _aegis_core_checks(texts: dict[str, str]) -> list[tuple[str, bool, str]]:
    engine, tab, main = texts.get("AegisEngine.swift", ""), texts.get("AegisTab.swift", ""), texts.get("main.swift", "")
    toolbar, win_ctrl, store = texts.get("AegisToolbarView.swift", ""), texts.get("AegisWindowController.swift", ""), texts.get("AegisStore.swift", "")
    delegate, tab_del = texts.get("AegisAppDelegate.swift", ""), texts.get("AegisTabDelegates.swift", "")
    pin_idx, app_idx = main.find("AegisIdentityPin.pinLanguage()"), main.find("NSApplication.shared")
    return [
        ("AEGIS_ENGINE_TIMEZONE_PIN", has_all(engine, "timeZoneOverride", 'responds(to: NSSelectorFromString("setTimeZoneOverride:"))'), "Pin the timezone at the ENGINE level via a guarded `_WKProcessPoolConfiguration.timeZoneOverride` (pages + iframes + Web Workers)."),
        ("AEGIS_FAIL_CLOSED_PROXY", has_all(engine, "allowFailover = false", "proxyConfigurations"), "Route every request through the 0ms gate with `ProxyConfiguration(httpCONNECTProxy:)` and `allowFailover = false` (never fall back to direct)."),
        ("AEGIS_WEBRTC_DISABLED", '"peerConnectionEnabled"' in engine, "Disable RTCPeerConnection at the engine level (`peerConnectionEnabled = false`, guarded by responds(to:))."),
        ("AEGIS_PERSISTENT_ISOLATED_STORE", "WKWebsiteDataStore(forIdentifier:" in engine, "Use persistent per-identity `WKWebsiteDataStore(forIdentifier:)` containers, isolated from Safari/Chrome."),
        ("AEGIS_LOADS_WAIT_FOR_GUARD", "host?.guardReady == true" in tab, "AegisTab.load must hold the URL until AegisGuard has verified the exit (no network before verification)."),
        ("AEGIS_CONTENT_BLOCKER_HARDENING", all((has_all(engine, "WKContentRuleListStore", "127\\\\.", "third-party"), "^(https?|wss?)" not in engine, not re.search(r'"\^[^"]*\{[0-9,]+\}', engine))), "Compile native 0ms C++ WKContentRuleList blocking remote localhost/LAN port scans and third-party trackers (zero `|` disjunctions and zero `{n}` brace quantifiers)."),
        ("AEGIS_NO_INTERFERING_NSTOOLBAR", all(("window.toolbar =" not in win_ctrl, "safeAreaRegions = []" in win_ctrl)), "Do not attach an empty NSToolbar on AegisWindowController (macOS 26+ clips the top tab strip); keep safeAreaRegions = []."),
        ("AEGIS_NO_GLOBAL_BG_WINDOW_DRAG", "isMovableByWindowBackground = true" not in win_ctrl, "Keep `isMovableByWindowBackground = false` on AegisWindowController and scope window dragging to the tab strip so start-page SwiftUI buttons (e.g. Recheck) never lose clicks."),
        ("AEGIS_ESSENTIAL_NAV_CONTROLS", has_all(toolbar, '"house"', "goHomeSelected()", '"arrow.clockwise"'), "Keep Back, Forward, Reload and Home controls visible and functional in AegisToolbarView."),
        ("AEGIS_LOCAL_ONLY_OMNIBOX", all((bool(store), "URLSession" not in store)), "Keep AegisStore omnibox suggestions 100% local (never call URLSession on keystrokes)."),
        ("AEGIS_PER_PROFILE_SESSION", all(("AegisSession.load(profileID:" in delegate, "session.json" in win_ctrl)), "Namespace AegisSession storage per profile ID (`profiles/<id>/session.json`) so switching identity spaces never leaks open tabs."),
        ("AEGIS_NO_CRYPTIC_BANG_UI", all("bangPrefix" not in t and not re.search(r'"!(g|d|p|b)"', t) for t in texts.values()), "Do not expose cryptic `!g`/`!d`/`!p`/`!b` bang symbols in Aegis UI; use clear plain-language search engine subtitles."),
        ("AEGIS_HARDENED_SECURITY", all(('case profileChanged(' in texts.get("AegisGuard.swift", ""), has_all(engine, 'proxy.excludedDomains = ["localhost", "127.0.0.1", "::1"]', "localTopWhitelist"), "saveTask?.cancel()" in store)), "Keep Aegis `.profileChanged` terminal, exclude loopback from CONNECT proxy, anchor `localTopWhitelist`, and reset AegisStore synchronously on profile switch."),
        ("AEGIS_PRIVATE_WINDOW_FAIL_CLOSED", all((has_all(engine, "func makePrivateDataStore()", "WKWebsiteDataStore.nonPersistent()", "ephemeral.proxyConfigurations = proxies"), "host?.isPrivate != true" in tab_del, "controllers.filter { !$0.model.isPrivate }" in delegate, "共用出口 IP" in texts.get("AegisStartPage.swift", ""))), "Keep macOS Aegis Private Window fail-closed (proxy-bound nonPersistent store, zero history/session leakage, honest shared-IP notice)."),
        ("AEGIS_LANGUAGE_PINNED_FIRST", 0 <= pin_idx < app_idx, "Call `AegisIdentityPin.pinLanguage()` in browser/Sources/main.swift BEFORE NSApplication/WebKit initialise."),
    ]


def check_aegis_invariants(errors: list[str]) -> None:
    files = browser_swift_files()
    if not files:
        errors.append(fail("AEGIS_SOURCES_MISSING", "No Swift files found in browser/Sources/.", "Keep the Aegis browser in browser/Sources/*.swift."))
        return
    texts = {p.name: read_text(p) for p in files}
    check_invariants(errors, _aegis_core_checks(texts), "Aegis invariant")
    for name, text in texts.items():
        if re.search(r"Intl\.DateTimeFormat\s*=|Date\.prototype\.getTimezoneOffset\s*=|Object\.defineProperty\(\s*navigator", text):
            errors.append(fail("NO_JS_IDENTITY_SHIM", f"browser/Sources/{name} overrides Date/Intl/navigator in JavaScript.", "Identity must be pinned in the engine; JS shims are detectable and leak through workers."))
    toolchain = read_text(TOOLCHAIN_SH)
    aegis_match = re.search(r"assemble_aegis_bundle\(\)\s*\{.*?\n\}", toolchain, re.S)
    aegis_block = aegis_match.group(0) if aegis_match else toolchain
    if has_any(aegis_block, "CFBundleURLTypes", "CFBundleURLSchemes"):
        errors.append(fail("AEGIS_NO_URL_HANDLER", "Aegis Info.plist template declares URL types.", "Aegis must never claim http(s): links from other apps must not land in the isolated Claude identity."))
    if "NSAllowsArbitraryLoadsInWebContent" not in aegis_block:
        errors.append(fail("AEGIS_ATS_WEBCONTENT", "Aegis Info.plist template is missing `NSAllowsArbitraryLoadsInWebContent`.", "Enable `NSAllowsArbitraryLoadsInWebContent` under `NSAppTransportSecurity` so WebKit can navigate/upgrade plain-HTTP search links (e.g. muse.ai) without ATS fatal errors."))


def _is_console_ui_file(path: pathlib.Path) -> bool:
    name = path.name
    return (name.startswith(("Dashboard", "Popover")) and name != "DashboardState.swift") or name == "StatusBarContextMenuView.swift" or name in CONSOLE_UI_FILES


def check_product_simplicity(errors: list[str]) -> None:
    """One browser, one identity, one switch — no engineering jargon or manual gate controls in the UI."""
    banned_engine = ("Camoufox", "fingerprint_chromium", "Fingerprint-Chromium", "regenerate_fingerprint", "external_clipboard")
    for p in [*swift_files(), *browser_swift_files(), *rust_files()]:
        text = read_text(p)
        for banned in banned_engine:
            if banned in text:
                errors.append(fail("NO_MULTI_ENGINE_BROWSER", f"Found legacy multi-engine token `{banned}` in {p.relative_to(ROOT)}.", "Aegis is the single engine; do not reintroduce engine tiers or fingerprint seeds."))
    banned_copy = ("Tier ", "三级", "指纹种子", "刷新指纹", "内核护盾", "内核锁死", "手动阻断闸门", "放行 / 启动闸门", "CDP", "Camoufox")
    for p in [f for f in swift_files() if _is_console_ui_file(f)]:
        text = read_text(p)
        for phrase in banned_copy:
            if phrase in text:
                errors.append(fail("NO_TECH_JARGON_IN_UI", f"Found engineering jargon `{phrase}` in app/Sources/{p.name}.", "Write plain-language copy; technical mechanisms stay automatic and invisible."))
        if re.search(r'controlGateDaemon\(\s*action:\s*"(pause|open)"', text):
            errors.append(fail("NO_USER_FACING_GATE_CONTROLS", f"app/Sources/{p.name} exposes a manual gate control.", "The 0ms gate is managed automatically by ShieldViewModel/autopilot; never surface pause/open buttons."))


def check_user_local_clock(errors: list[str]) -> None:
    """Shield's own UI shows the user's macOS clock, never a `TZ` inherited from a shell profile."""
    main_swift = read_text(app_file("main.swift"))
    unset = main_swift.find('unsetenv("TZ")')
    if unset == -1 or "resetSystemTimeZone" not in main_swift or unset > main_swift.find("NSApplication.shared"):
        errors.append(fail("UI_USER_LOCAL_CLOCK", "app/Sources/Shell/main.swift no longer drops an inherited `TZ` before startup.", "Call `unsetenv(\"TZ\")` + `NSTimeZone.resetSystemTimeZone()` before `NSApplication.shared` so 防护记录 and all timestamps use the Mac's own time zone."))


def _check_shared_exit_honesty(profiles_rs: str, errors: list[str]) -> None:
    upsert = profiles_rs[profiles_rs.find("pub fn upsert_profile"):profiles_rs.find("pub fn switch_active_profile")]
    if not has_all(upsert, "p.expected_ip == clean_ip", "共用出口"):
        errors.append(fail("PROFILE_SHARED_EXIT_HONEST", "upsert_profile no longer detects and discloses a shared exit IP.", "When two spaces share an exit IP, core/src/spaces/profiles.rs must surface an explicit 「共用出口」 notice."))
    mobile_rs = read_text(ROOT / "core" / "src" / "mobile" / "mod.rs")
    mobile_upsert = mobile_rs[mobile_rs.find("fn upsert_space"):mobile_rs.find("pub fn switch_space")]
    if not has_all(mobile_upsert, "s.expected_ip == clean_ip", "共用出口"):
        errors.append(fail("PROFILE_SHARED_EXIT_HONEST", "mobile upsert_space no longer detects and discloses a shared exit IP.", "Mirror core/src/spaces/profiles.rs in core/src/mobile/mod.rs: detect `s.expected_ip == clean_ip` and surface an explicit 「共用出口」 notice."))
    if not re.search(r'ShieldTitleBadge\(\s*text:\s*"共用出口"', read_text(app_file("DashboardProfilesSection.swift"))):
        errors.append(fail("PROFILE_SHARED_EXIT_HONEST", "DashboardProfilesSection no longer shows the shared-exit badge.", "Display a 「共用出口」 ShieldTitleBadge in app/Sources/Console/DashboardProfilesSection.swift so peers sharing one IP are disclosed."))
    if not has_all(read_text(app_file("SpaceEditorSheet.swift")), '_draftProfileIP = StateObject(wrappedValue: LocalState(""))', "共用出口"):
        errors.append(fail("PROFILE_SHARED_EXIT_HONEST", "SpaceEditorSheet either prefills an unmeasured IP or hides the shared-exit warning.", "Start with an empty IP in SpaceEditorSheet.swift (requiring live measurement) and display a shared-exit warning banner."))


def check_identity_spaces(errors: list[str]) -> None:
    """身份空间: measured exits, honest shared-exit disclosure, process isolation on switch, edited in ONE place."""
    profiles_rs = read_text(core_file("profiles.rs"))
    _check_shared_exit_honesty(profiles_rs, errors)
    space_switch_rs = read_text(core_file("space_switch.rs"))
    begin_fn = space_switch_rs[space_switch_rs.find("pub fn begin("):space_switch_rs.find("pub fn verify_active_exit(")]
    actions = read_text(app_file("ShieldViewModelActions.swift"))
    up = actions[actions.find("func upsertProfile("):actions.find("func switchProfile(")]
    settings, state = read_text(app_file("DashboardSettingsSection.swift")), read_text(app_file("DashboardState.swift"))
    checks = (
        ("PROFILE_SERIAL_ISOLATION", "close_space_apps(cfg)" in begin_fn, "Call `close_space_apps(cfg)` in core/src/spaces/space_switch.rs so shared-IP spaces never run concurrent Claude sessions."),
        ("PURIFY_AVOID_HEALTHY_NODES", "allowOccupiedSelection: true" not in read_text(app_file("SpacePurifySheet.swift")), "Keep occupied nodes locked in SpacePurifySheet.swift so a purified space does not land on another healthy space's node."),
        ("PROFILE_QUIET_EDIT", "if networkChanged { self.refresh(" in up and "&& network_changed" in profiles_rs, "Only re-apply + refresh when expected_ip / proxy_port / target_tz actually change (Swift `networkChanged`, Rust `network_changed`)."),
        ("PROFILE_SINGLE_EDITOR", bool(re.search(r"^\s*case spaces\b", state, re.M)) and not has_any(settings, "expectedIP", "targetTZ", "ShieldTimezonePicker", "proxyPortText"), "Keep identities and exit editing solely in the 「身份空间」 tab (`case spaces`), never duplicated inside 系统设置."),
        ("SPACE_UNINSTALL_CLEANUP", "Claude Shield 空间" in read_text(core_file("uninstall.rs")), "Remove generated space launcher bundles on uninstall (guarded by is_real_home)."),
        ("NO_SPACE_LAUNCHER_APPS", not has_any(read_text(app_file("SpaceLaunchers.swift")), "CFBundleExecutable", "iconutil", "addToDock", "writeBundleOffMain"), "Do not generate shell-script .app wrappers under ~/Applications/: they pollute Launchpad and do not execute on modern macOS LaunchServices."),
    )
    check_invariants(errors, checks, "Space invariant")


def check_space_transition(errors: list[str]) -> None:
    """身份空间 entry: ONE fail-closed transaction with auto-return, measured exits, own Desktop login."""
    actions = read_text(app_file("ShieldViewModelActions.swift"))
    switch = actions[actions.find("func switchProfile("):actions.find("func deleteProfile(")]
    if "SpaceTransition.shared.enter(" not in switch or "RustCoreBridge.switchProfile" in switch:
        errors.append(fail("SPACE_SINGLE_TRANSITION", "ShieldViewModel.switchProfile no longer goes through SpaceTransition.", "Every identity switch must run core/src/spaces/space_switch.rs (pause → node → verify → reopen, or auto-return)."))
    for p in browser_swift_files():
        if "claude_shield_profile_switch_json" in read_text(p):
            errors.append(fail("SPACE_SINGLE_TRANSITION", f"browser/Sources/{p.name} switches identities directly.", "Aegis asks Claude Shield (`--enter-space <id> --then aegis`) so the switch verifies and can return automatically."))
    vm = read_text(app_file("ShieldViewModel.swift"))
    apply = vm[vm.find("func applyTelemetryResult("):]
    quiet, breach = apply.find("if spaceTransitionActive { return }"), apply.find("self.handleUnsafeTelemetry(")
    if not (0 <= quiet < breach and "guard !spaceTransitionActive else { return }" in vm):
        errors.append(fail("SPACE_QUIET_TRANSITION", "Breach handling / toasts can fire while a space is being entered.", "Return before `handleUnsafeTelemetry` and drop toasts while `spaceTransitionActive` (the gate is paused on purpose)."))
    ffi = read_text(core_file("ffi.rs"))
    upsert = ffi[ffi.find("fn claude_shield_profile_upsert_json"):ffi.find("fn claude_shield_space_json")]
    if "space_exit::guard_upsert" not in upsert:
        errors.append(fail("SPACE_MEASURED_EXIT", "The profile upsert FFI accepts an exit IP Shield never measured.", "Call `crate::space_exit::guard_upsert` first: a typed-in IP that does not exist must never become a space."))
    if not has_all(read_text(core_file("guard.rs")), "desktop_user_data_dir", "--user-data-dir="):
        errors.append(fail("SPACE_OWN_DESKTOP_LOGIN", "Claude Desktop is launched without the space's own data folder.", "Pass `--user-data-dir` from `profiles::desktop_user_data_dir` so each space has its own Desktop login (primary keeps the default)."))


def check_process_and_gate_reopen(errors: list[str]) -> None:
    """`try? p.run()` + `p.waitUntilExit()` crashes the app when the launch fails (uncatchable
    Objective-C exception); automatic gate reopen must only trust probes that started after the cut."""
    pattern = re.compile(r"try\? (\w+)\.run\(\)\s*\n\s*\1\.(waitUntilExit|terminationStatus)")
    for src in [*swift_files(), *browser_swift_files()]:
        if pattern.search(read_text(src)):
            errors.append(fail("PROCESS_WAIT_AFTER_FAILED_LAUNCH", f"{src.relative_to(ROOT)} waits on a Process whose `try? run()` may have failed.", "Use `Process.runAndWait()` (returns nil when the launch fails)."))
    vm_text, ag_text, ad = read_text(app_file("ShieldViewModel.swift")), read_text(BROWSER_SOURCES_DIR / "AegisGuard.swift"), read_text(app_file("AppDelegate.swift"))
    term_idx = ad.find("func applicationWillTerminate")
    term_body = ad[term_idx:term_idx + 320] if term_idx != -1 else ""
    checks = (
        ("GATE_REOPEN_FRESH_PROBE", not vm_text or has_all(vm_text, "startedAt > gateClosedAt", "result.exitRegionKnown"), "Require `startedAt > gateClosedAt` and `result.exitRegionKnown` before sending `open`."),
        ("GATE_REOPEN_FRESH_PROBE", not ag_text or "!mayReopenCut" in ag_text, "Only reopen when the gate was already cut before the probe started (`mayReopenCut`)."),
        ("SINGLE_INSTANCE_CLEAN_EXIT", not ad or "guard hasCompletedInitialLaunch else { return }" in term_body, "Guard `applicationWillTerminate` with `guard hasCompletedInitialLaunch else { return }` so a second-instance exit never shuts down the running primary gate daemon."),
        ("NO_BLIND_GATE_OPEN", not re.search(r'controlGateDaemon\(\s*action:\s*"open"', read_text(app_file("SpacePurifyState.swift"))), "Transition `paused:space_purify` to `trip` (`space_purify_done`) and let `ShieldViewModel.refresh` reopen only after live verification succeeds."),
    )
    check_invariants(errors, checks, "Gate reopen invariant")


def check_aegis_download_quarantine_and_lost_switch_reply(errors: list[str]) -> None:
    """Aegis downloads must carry com.apple.quarantine (Gatekeeper), and a lost space-switch reply
    must roll back instead of leaving the gate paused until the next launch."""
    td = read_text(BROWSER_SOURCES_DIR / "AegisTabDelegates.swift")
    if td and ("quarantineProperties" not in td or "Self.quarantine(" not in td[td.find("func downloadDidFinish"):][:400]):
        errors.append(fail("AEGIS_DOWNLOAD_QUARANTINE", "Aegis downloads are written without the quarantine flag.", "Set `quarantineProperties` (kLSQuarantineTypeWebDownload) in `downloadDidFinish` so Gatekeeper checks downloaded apps."))
    st = read_text(app_file("SpaceTransition.swift"))
    if st and "rollbackSpaceSwitch()" not in st[st.find("private func afterBegin"):st.find("private func afterVerify")]:
        errors.append(fail("SPACE_SWITCH_LOST_REPLY_ROLLBACK", "A lost `begin` reply leaves the space switch (and the paused gate) dangling.", "In `afterBegin`, when the reply is nil and a marker exists, call `rollbackSpaceSwitch()`."))
