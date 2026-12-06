"""Swift / SwiftUI app + Aegis invariants."""

from __future__ import annotations

import re
import subprocess

from .common import *  # noqa: F401,F403

# Single source of truth for non-Dashboard* Console UI files checked for typography,
# window-drag safety, plain commercial copy, and no manual gate controls.
CONSOLE_UI_FILES = {
    "ClawdGuardianCard.swift",
    "GuardianPromotionSheet.swift",
    "SpaceEditorSheet.swift",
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


def check_swift_guardrails(errors: list[str]) -> None:
    files = swift_files()
    if not files:
        errors.append(fail("SWIFT_SOURCES_MISSING", "No Swift files found in app/Sources/.", "Keep modular Swift sources in app/Sources/*.swift."))
        return

    all_swift = "\n".join(p.read_text(encoding="utf-8") for p in files)

    dashboard_texts = [
        (p.name, p.read_text(encoding="utf-8"))
        for p in files
        if (p.name.startswith("Dashboard") and p.name != "DashboardState.swift") or p.name in CONSOLE_UI_FILES
    ]
    for name, body in dashboard_texts:
        if ".onTapGesture" in body:
            errors.append(
                fail(
                    "NO_ROOT_TAP_GESTURE_ON_WINDOW",
                    f"Found .onTapGesture inside {name}.",
                    "Remove .onTapGesture so AppKit's isMovableByWindowBackground = true can drag the window smoothly.",
                )
            )
        micro_fonts = re.findall(r"\.font\(\.system\(size:\s*([0-9]+(?:\.[0-9]+)?)", body)
        too_small = [s for s in micro_fonts if float(s) < 10.0]
        if too_small:
            errors.append(
                fail(
                    "NO_MICRO_FONT_IN_CONSOLE",
                    f"Found sub-10pt micro-fonts in {name}: {sorted(set(too_small))}.",
                    "Keep all Console typography >= 10pt (>= 11pt for captions/metadata, >= 13.5pt for nav/values).",
                )
            )

    for pop_name in ("PopoverView.swift", "PopoverSections.swift", "StatusBarContextMenuView.swift"):
        pop_path = APP_SOURCES_DIR / pop_name
        if pop_path.exists():
            pop_fonts = re.findall(r"\.font\(\.system\(size:\s*([0-9]+(?:\.[0-9]+)?)", pop_path.read_text(encoding="utf-8"))
            too_small_pop = [s for s in pop_fonts if float(s) < 11.0]
            if too_small_pop:
                errors.append(
                    fail(
                        "NO_MICRO_FONT_POPOVER",
                        f"Found sub-11pt micro-fonts in app/Sources/{pop_name}: {sorted(set(too_small_pop))}.",
                        "Keep Popover typography >= 11pt so status text, badges, and purity scores remain crisp on Retina displays.",
                    )
                )

    if "cacheDisplay(in:" in all_swift:
        errors.append(
            fail(
                "NO_SYNC_BITMAP_CAPTURE",
                "Found synchronous NSView.cacheDisplay(in:to:) in app/Sources/.",
                "Animate the GPU-composited NSWindow directly instead of capturing Retina bitmaps on the main thread.",
            )
        )

    for p in [*files, *browser_swift_files()]:
        text = p.read_text(encoding="utf-8")
        rel = p.relative_to(ROOT).as_posix()
        if re.search(r"@State(?!Object)\b", text):
            errors.append(
                fail(
                    "NO_SWIFTUI_STATE_MACRO",
                    f"Found the `@State` macro in {rel}.",
                    "Plain `swiftc` builds cannot load the SwiftUI macro plugin; use `@StateObject private var x = LocalState(...)` (app) or `AegisLocal(...)` (browser).",
                )
            )
        if ".repeatForever(" in text and ("disablesAnimations = true" not in text or ".onDisappear" not in text):
            errors.append(
                fail(
                    "NO_UNGATED_REPEAT_FOREVER",
                    f"Found ungated `.repeatForever(` animation in {rel}.",
                    "Gate repeating SwiftUI animations on view visibility and cancel via `disablesAnimations = true` in `.onDisappear` so hidden windows consume 0% CPU.",
                )
            )
        if re.search(r"withAnimation\s*\([^)]*\.repeatForever\(", text):
            errors.append(
                fail(
                    "NO_EXPLICIT_WITH_ANIMATION_REPEAT_FOREVER",
                    f"Found `withAnimation(...repeatForever(` in {rel}.",
                    "Never pass `.repeatForever` to explicit `withAnimation` (it leaks infinite repeating transactions into sibling layout/position updates); use `PulsingOpacityView` or value-scoped `.animation(..., value:)` on an isolated leaf view.",
                )
            )
        for pat in ("fatalError(", "try!", " as! "):
            if pat in text:
                errors.append(
                    fail(
                        "NO_SWIFT_FORCE_UNWRAP_DANGEROUS",
                        f"Found unsafe `{pat.strip()}` in {rel}.",
                        "Handle errors explicitly or return a safe fallback instead of crashing the resident menu bar app.",
                    )
                )
        if re.search(r"static\s+let\s+decoder\s*=\s*JSONDecoder\(\)", text):
            errors.append(
                fail(
                    "NO_SHARED_JSON_DECODER",
                    f"Found shared `static let decoder = JSONDecoder()` in {rel}.",
                    "Instantiate `JSONDecoder()` per call since Foundation's JSONDecoder is not thread-safe across concurrent Swift tasks.",
                )
            )

    app_delegate_path = APP_SOURCES_DIR / "AppDelegate.swift"
    if app_delegate_path.exists():
        delegate_text = app_delegate_path.read_text(encoding="utf-8")
        if "hostingController = nil" not in delegate_text or "contextMenuHostingController = nil" not in delegate_text:
            errors.append(
                fail(
                    "POPOVER_TEARDOWN_ON_CLOSE",
                    "AppDelegate.swift does not release `hostingController = nil` and `contextMenuHostingController = nil` when popovers close.",
                    "Tear down both hidden SwiftUI NSHostingControllers in popoverDidClose to eliminate idle CPU and memory footprint.",
                )
            )
        launch_block = re.search(
            r"func applicationDidFinishLaunching\(.*?\n    \}",
            delegate_text,
            re.S,
        )
        if launch_block and ("ensurePopover()" in launch_block.group(0) or "ensureContextMenuPopover()" in launch_block.group(0)):
            errors.append(
                fail(
                    "NO_PREWARM_HIDDEN_POPOVER",
                    "Found `ensurePopover()` or `ensureContextMenuPopover()` pre-warming inside applicationDidFinishLaunching.",
                    "Lazily construct NSPopover on user click so `--radar-only` launches with zero hidden SwiftUI view trees.",
                )
            )

    hero_path = APP_SOURCES_DIR / "DashboardEventsHero.swift"
    if hero_path.exists():
        hero_text = hero_path.read_text(encoding="utf-8")
        if "gateState: LiveGateState" not in hero_text or "case .stopped:" not in hero_text or "case .unknown:" not in hero_text:
            errors.append(
                fail(
                    "EVENTS_ZERO_FAKE_GATE_STATE",
                    "DashboardEventsHero.swift does not distinguish stopped/unknown gate states via LiveGateState.",
                    "Pass 4-state `LiveGateState` (`.open`, `.paused`, `.stopped`, `.unknown`) so a stopped gate never displays green '静默守护中'.",
                )
            )

    vm_path = APP_SOURCES_DIR / "ShieldViewModel.swift"
    if vm_path.exists():
        vm_text = vm_path.read_text(encoding="utf-8")
        screen_sleep_match = re.search(r"screensDidSleepNotification.*?workspaceObservers\s*=", vm_text, re.S)
        if screen_sleep_match and "isSystemAsleep = true" in screen_sleep_match.group(0):
            errors.append(
                fail(
                    "NO_SCREEN_SLEEP_BLINDING",
                    "screensDidSleepNotification sets `isSystemAsleep = true` in ShieldViewModel.swift.",
                    "Track screen lock/dim via `isScreenOff` and reserve `isSystemAsleep` strictly for `willSleepNotification` so background Claude sessions stay guarded while the display is off.",
                )
            )
        if "pathDebounceTask?.cancel()" not in vm_text:
            errors.append(
                fail(
                    "DEBOUNCED_PATH_MONITOR_REFRESH",
                    "NWPathMonitor updates in ShieldViewModel.swift are not debounced via a cancellable `pathDebounceTask`.",
                    "Cancel and reschedule `pathDebounceTask` on pathUpdateHandler changes so Wi-Fi/TUN flaps never trigger redundant pool resets.",
                )
            )

    actions_path = APP_SOURCES_DIR / "ShieldViewModelActions.swift"
    if actions_path.exists():
        actions_text = actions_path.read_text(encoding="utf-8")
        if "_ = RustCoreBridge.killPIDs(" in actions_text:
            errors.append(
                fail(
                    "NO_BLIND_CLI_KILL_NOTIFICATION",
                    "app/Sources/ShieldViewModelActions.swift discards `RustCoreBridge.killPIDs(...)` return count before notifying.",
                    "Confirm the killed count (`killed > 0`) after re-verifying unprotected PIDs so already-exited transient processes never trigger false breach alerts.",
                )
            )

    browser_sec = (APP_SOURCES_DIR / "DashboardBrowserSection.swift").read_text(encoding="utf-8")
    radar_sec = (APP_SOURCES_DIR / "DashboardRadarSection.swift").read_text(encoding="utf-8")
    pop_sec = (APP_SOURCES_DIR / "PopoverSections.swift").read_text(encoding="utf-8")
    if (
        "isSystemURLRouterActive" not in browser_sec
        or "isDesktopLoginTakeoverVerified" not in radar_sec
        or "isDesktopLoginTakeoverVerified" not in pop_sec
    ):
        errors.append(
            fail(
                "SYSTEM_OAUTH_ROUTER_HONEST_UI",
                "Login takeover UI does not verify live macOS default http(s) routing (`isSystemURLRouterActive` / `isDesktopLoginTakeoverVerified`).",
                "Never display green '在 Aegis 中打开' unless `SystemURLRouter.isDefaultForHTTPS()` is confirmed; surface 1-click authorization when unconfirmed.",
            )
        )

    for ui_name in ("DashboardPuritySection.swift", "PopoverSections.swift"):
        ui_path = APP_SOURCES_DIR / ui_name
        if ui_path.exists():
            ui_text = ui_path.read_text(encoding="utf-8")
            if re.search(r"dns_leak\s*\?[^:\n]+:\s*\"零泄露\"", ui_text) or "p.dnsStatus" not in ui_text:
                errors.append(
                    fail(
                        "NO_BINARY_DNS_LEAK_UI",
                        f"app/Sources/{ui_name} uses a binary dns_leak check instead of 3-state `p.dnsStatus`.",
                        "Render DNS status via `p.dnsStatus` (`.clean` / `.unverified` / `.leaked`) so an incomplete EDNS probe never shows green \"零泄露\".",
                    )
                )
            if ui_name == "PopoverSections.swift" and "p.factors.prefix(" in ui_text:
                errors.append(
                    fail(
                        "NO_TRUNCATED_PURITY_FACTORS",
                        "app/Sources/PopoverSections.swift hard-truncates audit factors via `p.factors.prefix(...)`.",
                        "Render all `p.factors` inside a bounded `ScrollView` so warnings at index 6+ (e.g. timezone/WARP) are never silently hidden.",
                    )
                )

    required_patterns = [
        ("NSPopoverDelegate", "POPOVER_ANTI_FLICKER", "AppDelegate must conform to NSPopoverDelegate and track lastPopoverClosedAt."),
        ("lastPopoverClosedAt", "POPOVER_ANTI_FLICKER", "Track popoverDidClose timestamp and guard togglePopover."),
        ("sendAction(on: [.leftMouseDown, .rightMouseDown])", "STATUS_BUTTON_RESPONSIVENESS", "Trigger statusItem.button on .leftMouseDown and .rightMouseDown for zero-lag clicks and right-click context menu."),
        ("setDockVisible(true)", "CONSOLE_DOCK_INTEGRATION", "Show Claude Shield in the Dock (.regular) when the Console opens."),
        ("setDockVisible(false)", "MENUBAR_RESIDENT_ACCESSORY", "Return to .accessory when the Console hides to the menu bar."),
        ("sizingOptions = .preferredContentSize", "POPOVER_NATIVE_SIZING", "Use NSHostingController.sizingOptions = .preferredContentSize."),
        ("pop.behavior = .applicationDefined", "POPOVER_NO_TRANSIENT_RACE", "Use .applicationDefined with explicit event monitors instead of .transient."),
    ]
    for needle, code, fix in required_patterns:
        if needle not in all_swift:
            errors.append(fail(code, f"Missing required macOS invariant `{needle}` in app/Sources/.", fix))


    if not (APP_SOURCES_DIR / "ClaudeShieldCore.h").exists():
        errors.append(
            fail(
                "SINGLE_PROCESS_FFI_HEADER",
                "Missing app/Sources/ClaudeShieldCore.h C-ABI bridging header.",
                "Keep ClaudeShieldCore.h so ClaudeShield static-links libclaude_shield_core.a in a single process.",
            )
        )
    toolchain_text = TOOLCHAIN_SH.read_text(encoding="utf-8") if TOOLCHAIN_SH.exists() else ""
    if "libclaude_shield_core.a" not in toolchain_text or toolchain_text.count('link=("${CORE_STATICLIB}")') < 2:
        errors.append(
            fail(
                "SINGLE_PROCESS_FFI_LINK",
                "scripts/toolchain.sh does not static-link libclaude_shield_core.a into BOTH ClaudeShield and Aegis.",
                "Keep `shield_swiftc` and `aegis_swiftc` linking ${CORE_STATICLIB} so each app is a single process with the in-process Rust core.",
            )
        )


def check_aegis_invariants(errors: list[str]) -> None:
    files = browser_swift_files()
    if not files:
        errors.append(fail("AEGIS_SOURCES_MISSING", "No Swift files found in browser/Sources/.", "Keep the Aegis browser in browser/Sources/*.swift."))
        return
    texts = {p.name: p.read_text(encoding="utf-8") for p in files}
    engine = texts.get("AegisEngine.swift", "")
    tab = texts.get("AegisTab.swift", "")
    main = texts.get("main.swift", "")
    toolbar = texts.get("AegisToolbarView.swift", "")
    win_ctrl = texts.get("AegisWindowController.swift", "")
    store = texts.get("AegisStore.swift", "")
    checks = [
        ("AEGIS_ENGINE_TIMEZONE_PIN", "timeZoneOverride" in engine and 'responds(to: NSSelectorFromString("setTimeZoneOverride:"))' in engine,
         "Pin the timezone at the ENGINE level via a guarded `_WKProcessPoolConfiguration.timeZoneOverride` (pages + iframes + Web Workers)."),
        ("AEGIS_FAIL_CLOSED_PROXY", "allowFailover = false" in engine and "proxyConfigurations" in engine,
         "Route every request through the 0ms gate with `ProxyConfiguration(httpCONNECTProxy:)` and `allowFailover = false` (never fall back to direct)."),
        ("AEGIS_WEBRTC_DISABLED", '"peerConnectionEnabled"' in engine,
         "Disable RTCPeerConnection at the engine level (`peerConnectionEnabled = false`, guarded by responds(to:))."),
        ("AEGIS_PERSISTENT_ISOLATED_STORE", "WKWebsiteDataStore(forIdentifier:" in engine,
         "Use persistent per-identity `WKWebsiteDataStore(forIdentifier:)` containers, isolated from Safari/Chrome."),
        ("AEGIS_LOADS_WAIT_FOR_GUARD", "host?.guardReady == true" in tab,
         "AegisTab.load must hold the URL until AegisGuard has verified the exit (no network before verification)."),
        ("AEGIS_CONTENT_BLOCKER_HARDENING",
         "WKContentRuleListStore" in engine and "127\\\\." in engine and "third-party" in engine
         and "^(https?|wss?)" not in engine and not re.search(r'"\^[^"]*\{[0-9,]+\}', engine),
         "Compile native 0ms C++ WKContentRuleList blocking remote localhost/LAN port scans and third-party trackers (zero `|` disjunctions and zero `{n}` brace quantifiers)."),
        ("AEGIS_NO_INTERFERING_NSTOOLBAR", "window.toolbar =" not in win_ctrl and "safeAreaRegions = []" in win_ctrl,
         "Do not attach an empty NSToolbar on AegisWindowController (macOS 26+ clips the top tab strip); keep safeAreaRegions = []."),
        ("AEGIS_NO_GLOBAL_BG_WINDOW_DRAG", "isMovableByWindowBackground = true" not in win_ctrl,
         "Keep `isMovableByWindowBackground = false` on AegisWindowController and scope window dragging to the tab strip so start-page SwiftUI buttons (e.g. Recheck) never lose clicks."),
        ("AEGIS_ESSENTIAL_NAV_CONTROLS", '"house"' in toolbar and "goHomeSelected()" in toolbar and '"arrow.clockwise"' in toolbar,
         "Keep Back, Forward, Reload and Home controls visible and functional in AegisToolbarView."),
        ("AEGIS_LOCAL_ONLY_OMNIBOX", bool(store) and "URLSession" not in store,
         "Keep AegisStore omnibox suggestions 100% local (never call URLSession on keystrokes)."),
        ("AEGIS_PER_PROFILE_SESSION",
         "AegisSession.load(profileID:" in texts.get("AegisAppDelegate.swift", "")
         and "session.json" in texts.get("AegisWindowController.swift", ""),
         "Namespace AegisSession storage per profile ID (`profiles/<id>/session.json`) so switching identity spaces never leaks open tabs."),
        ("AEGIS_NO_CRYPTIC_BANG_UI",
         all("bangPrefix" not in t and not re.search(r'"!(g|d|p|b)"', t) for t in texts.values()),
         "Do not expose cryptic `!g`/`!d`/`!p`/`!b` bang symbols in Aegis UI; use clear plain-language search engine subtitles."),
        ("AEGIS_HARDENED_SECURITY",
         'case profileChanged(' in texts.get("AegisGuard.swift", "")
         and 'proxy.excludedDomains = ["localhost", "127.0.0.1", "::1"]' in engine
         and "localTopWhitelist" in engine
         and "saveTask?.cancel()" in store,
         "Keep Aegis `.profileChanged` terminal, exclude loopback from CONNECT proxy, anchor `localTopWhitelist`, and reset AegisStore synchronously on profile switch."),
        ("AEGIS_PRIVATE_WINDOW_FAIL_CLOSED",
         "func makePrivateDataStore()" in engine
         and "WKWebsiteDataStore.nonPersistent()" in engine
         and "ephemeral.proxyConfigurations = proxies" in engine
         and "host?.isPrivate != true" in texts.get("AegisTabDelegates.swift", "")
         and "controllers.filter { !$0.model.isPrivate }" in texts.get("AegisAppDelegate.swift", "")
         and "共用出口 IP" in texts.get("AegisStartPage.swift", ""),
         "Keep macOS Aegis Private Window fail-closed (proxy-bound nonPersistent store, zero history/session leakage, honest shared-IP notice)."),
    ]
    pin_idx = main.find("AegisIdentityPin.pinLanguage()")
    app_idx = main.find("NSApplication.shared")
    checks.append(("AEGIS_LANGUAGE_PINNED_FIRST", pin_idx != -1 and app_idx != -1 and pin_idx < app_idx,
                   "Call `AegisIdentityPin.pinLanguage()` in browser/Sources/main.swift BEFORE NSApplication/WebKit initialise."))
    for code, ok, fix in checks:
        if not ok:
            errors.append(fail(code, f"Aegis invariant `{code}` is violated.", fix))
    for name, text in texts.items():
        if re.search(r"Intl\.DateTimeFormat\s*=|Date\.prototype\.getTimezoneOffset\s*=|Object\.defineProperty\(\s*navigator", text):
            errors.append(fail("NO_JS_IDENTITY_SHIM", f"browser/Sources/{name} overrides Date/Intl/navigator in JavaScript.", "Identity must be pinned in the engine; JS shims are detectable and leak through workers."))
    toolchain = TOOLCHAIN_SH.read_text(encoding="utf-8") if TOOLCHAIN_SH.exists() else ""
    aegis_block_match = re.search(r"assemble_aegis_bundle\(\)\s*\{.*?\n\}", toolchain, re.S)
    aegis_block = aegis_block_match.group(0) if aegis_block_match else toolchain
    if "CFBundleURLTypes" in aegis_block or "CFBundleURLSchemes" in aegis_block:
        errors.append(fail("AEGIS_NO_URL_HANDLER", "Aegis Info.plist template declares URL types.", "Aegis must never claim http(s): links from other apps must not land in the isolated Claude identity."))
    if "NSAllowsArbitraryLoadsInWebContent" not in aegis_block:
        errors.append(fail("AEGIS_ATS_WEBCONTENT", "Aegis Info.plist template is missing `NSAllowsArbitraryLoadsInWebContent`.", "Enable `NSAllowsArbitraryLoadsInWebContent` under `NSAppTransportSecurity` so WebKit can navigate/upgrade plain-HTTP search links (e.g. muse.ai) without ATS fatal errors."))


def check_product_simplicity(errors: list[str]) -> None:
    """One browser, one identity, one switch — no engineering jargon or manual gate controls in the UI."""
    sources = [*swift_files(), *browser_swift_files(), *rust_files()]
    for p in sources:
        text = p.read_text(encoding="utf-8")
        for banned in ("Camoufox", "fingerprint_chromium", "Fingerprint-Chromium", "regenerate_fingerprint", "external_clipboard"):
            if banned in text:
                errors.append(fail("NO_MULTI_ENGINE_BROWSER", f"Found legacy multi-engine token `{banned}` in {p.relative_to(ROOT)}.", "Aegis is the single engine; do not reintroduce engine tiers or fingerprint seeds."))
    ui_files = [
        p for p in swift_files()
        if (p.name.startswith(("Dashboard", "Popover")) and p.name != "DashboardState.swift")
        or p.name == "StatusBarContextMenuView.swift"
        or p.name in CONSOLE_UI_FILES
    ]
    banned_copy = ("Tier ", "三级", "指纹种子", "刷新指纹", "内核护盾", "内核锁死", "手动阻断闸门", "放行 / 启动闸门", "CDP", "Camoufox")
    for p in ui_files:
        text = p.read_text(encoding="utf-8")
        for phrase in banned_copy:
            if phrase in text:
                errors.append(fail("NO_TECH_JARGON_IN_UI", f"Found engineering jargon `{phrase}` in app/Sources/{p.name}.", "Write plain-language copy; technical mechanisms stay automatic and invisible."))
        if re.search(r'controlGateDaemon\(\s*action:\s*"(pause|open)"', text):
            errors.append(fail("NO_USER_FACING_GATE_CONTROLS", f"app/Sources/{p.name} exposes a manual gate control.", "The 0ms gate is managed automatically by ShieldViewModel/autopilot; never surface pause/open buttons."))


def check_user_local_clock(errors: list[str]) -> None:
    """Shield's own UI shows the user's macOS clock, never a `TZ` inherited from a shell profile."""
    main_swift = (APP_SOURCES_DIR / "main.swift").read_text(encoding="utf-8")
    unset = main_swift.find('unsetenv("TZ")')
    if unset == -1 or "resetSystemTimeZone" not in main_swift or unset > main_swift.find("NSApplication.shared"):
        errors.append(fail("UI_USER_LOCAL_CLOCK", "app/Sources/main.swift no longer drops an inherited `TZ` before startup.", "Call `unsetenv(\"TZ\")` + `NSTimeZone.resetSystemTimeZone()` before `NSApplication.shared` so 防护记录 and all timestamps use the Mac's own time zone."))


def check_identity_spaces(errors: list[str]) -> None:
    """身份空间: measured exits, honest shared-exit disclosure, process isolation on switch, edited in ONE place."""
    profiles_rs = (ROOT / "core" / "src" / "profiles.rs").read_text(encoding="utf-8")
    space_switch_rs = (ROOT / "core" / "src" / "space_switch.rs").read_text(encoding="utf-8")
    editor_path = APP_SOURCES_DIR / "SpaceEditorSheet.swift"
    editor = editor_path.read_text(encoding="utf-8") if editor_path.exists() else ""
    purify_sheet = (APP_SOURCES_DIR / "SpacePurifySheet.swift").read_text(encoding="utf-8")
    settings = (APP_SOURCES_DIR / "DashboardSettingsSection.swift").read_text(encoding="utf-8")
    state = (APP_SOURCES_DIR / "DashboardState.swift").read_text(encoding="utf-8")
    upsert = profiles_rs[profiles_rs.find("pub fn upsert_profile"):profiles_rs.find("pub fn switch_active_profile")]
    if "p.expected_ip == clean_ip" not in upsert or "共用出口" not in upsert:
        errors.append(fail("PROFILE_SHARED_EXIT_HONEST", "upsert_profile no longer detects and discloses a shared exit IP.", "When two spaces share an exit IP, core/src/profiles.rs must surface an explicit 「共用出口」 notice."))
    mobile_rs = (ROOT / "core" / "src" / "mobile" / "mod.rs").read_text(encoding="utf-8")
    mobile_upsert = mobile_rs[mobile_rs.find("fn upsert_space"):mobile_rs.find("pub fn switch_space")]
    if "s.expected_ip == clean_ip" not in mobile_upsert or "共用出口" not in mobile_upsert:
        errors.append(fail("PROFILE_SHARED_EXIT_HONEST", "mobile upsert_space no longer detects and discloses a shared exit IP.", "Mirror core/src/profiles.rs in core/src/mobile/mod.rs: detect `s.expected_ip == clean_ip` and surface an explicit 「共用出口」 notice."))
    dashboard = (APP_SOURCES_DIR / "DashboardProfilesSection.swift").read_text(encoding="utf-8")
    if not re.search(r'ShieldTitleBadge\(\s*text:\s*"共用出口"', dashboard):
        errors.append(fail("PROFILE_SHARED_EXIT_HONEST", "DashboardProfilesSection no longer shows the shared-exit badge.", "Display a 「共用出口」 ShieldTitleBadge in app/Sources/DashboardProfilesSection.swift so peers sharing one IP are disclosed."))
    if '_draftProfileIP = StateObject(wrappedValue: LocalState(""))' not in editor or "共用出口" not in editor:
        errors.append(fail("PROFILE_SHARED_EXIT_HONEST", "SpaceEditorSheet either prefills an unmeasured IP or hides the shared-exit warning.", "Start with an empty IP in SpaceEditorSheet.swift (requiring live measurement) and display a shared-exit warning banner."))
    begin_fn = space_switch_rs[space_switch_rs.find("pub fn begin("):space_switch_rs.find("pub fn verify_active_exit(")]
    if "close_space_apps(cfg)" not in begin_fn:
        errors.append(fail("PROFILE_SERIAL_ISOLATION", "space_switch::begin no longer closes the previous space's apps before switching.", "Call `close_space_apps(cfg)` in core/src/space_switch.rs so shared-IP spaces never run concurrent Claude sessions."))
    if "allowOccupiedSelection: true" in purify_sheet:
        errors.append(fail("PURIFY_AVOID_HEALTHY_NODES", "SpacePurifySheet unlocks proxy nodes owned by other spaces.", "Keep occupied nodes locked in SpacePurifySheet.swift so a purified space does not land on another healthy space's node."))
    actions = (APP_SOURCES_DIR / "ShieldViewModelActions.swift").read_text(encoding="utf-8")
    up = actions[actions.find("func upsertProfile("):actions.find("func switchProfile(")]
    if "if networkChanged { self.refresh(" not in up or "&& network_changed" not in profiles_rs:
        errors.append(fail("PROFILE_QUIET_EDIT", "A name/color/node-binding edit re-probes the exit (radar flashes 异常).", "Only re-apply + refresh when expected_ip / proxy_port / target_tz actually change (Swift `networkChanged`, Rust `network_changed`)."))
    if not re.search(r"^\s*case spaces\b", state, re.M) or any(tok in settings for tok in ("expectedIP", "targetTZ", "ShieldTimezonePicker", "proxyPortText")):
        errors.append(fail("PROFILE_SINGLE_EDITOR", "Exit/IP editing is duplicated outside the dedicated 身份空间 tab.", "Keep identities and exit editing solely in the 「身份空间」 tab (`case spaces`), never duplicated inside 系统设置."))
    uninstall_rs = (ROOT / "core" / "src" / "uninstall.rs").read_text(encoding="utf-8")
    if "Claude Shield 空间" not in uninstall_rs:
        errors.append(fail("SPACE_UNINSTALL_CLEANUP", "core/src/uninstall.rs does not clean up ~/Applications/Claude Shield 空间.", "Remove generated space launcher bundles on uninstall (guarded by is_real_home)."))
    launchers_swift = (APP_SOURCES_DIR / "SpaceLaunchers.swift").read_text(encoding="utf-8")
    if any(tok in launchers_swift for tok in ("CFBundleExecutable", "iconutil", "addToDock", "writeBundleOffMain")):
        errors.append(fail("NO_SPACE_LAUNCHER_APPS", "app/Sources/SpaceLaunchers.swift re-introduces generated space launcher .app bundles.", "Do not generate shell-script .app wrappers under ~/Applications/: they pollute Launchpad and do not execute on modern macOS LaunchServices."))


def check_space_transition(errors: list[str]) -> None:
    """身份空间 entry: ONE fail-closed transaction with auto-return, measured exits, own Desktop login."""
    actions = (APP_SOURCES_DIR / "ShieldViewModelActions.swift").read_text(encoding="utf-8")
    switch = actions[actions.find("func switchProfile("):actions.find("func deleteProfile(")]
    if "SpaceTransition.shared.enter(" not in switch or "RustCoreBridge.switchProfile" in switch:
        errors.append(fail("SPACE_SINGLE_TRANSITION", "ShieldViewModel.switchProfile no longer goes through SpaceTransition.", "Every identity switch must run core/src/space_switch.rs (pause → node → verify → reopen, or auto-return)."))
    for p in browser_swift_files():
        if "claude_shield_profile_switch_json" in p.read_text(encoding="utf-8"):
            errors.append(fail("SPACE_SINGLE_TRANSITION", f"browser/Sources/{p.name} switches identities directly.", "Aegis asks Claude Shield (`--enter-space <id> --then aegis`) so the switch verifies and can return automatically."))
    vm = (APP_SOURCES_DIR / "ShieldViewModel.swift").read_text(encoding="utf-8")
    apply = vm[vm.find("func applyTelemetryResult("):]
    quiet, breach = apply.find("if spaceTransitionActive { return }"), apply.find("if self.autoKillOnBreach {")
    if quiet == -1 or breach == -1 or quiet > breach or "guard !spaceTransitionActive else { return }" not in vm:
        errors.append(fail("SPACE_QUIET_TRANSITION", "Breach handling / toasts can fire while a space is being entered.", "Return before `autoKillOnBreach` and drop toasts while `spaceTransitionActive` (the gate is paused on purpose)."))
    ffi = (ROOT / "core" / "src" / "ffi.rs").read_text(encoding="utf-8")
    upsert = ffi[ffi.find("fn claude_shield_profile_upsert_json"):ffi.find("fn claude_shield_space_json")]
    if "space_exit::guard_upsert" not in upsert:
        errors.append(fail("SPACE_MEASURED_EXIT", "The profile upsert FFI accepts an exit IP Shield never measured.", "Call `crate::space_exit::guard_upsert` first: a typed-in IP that does not exist must never become a space."))
    guard_rs = (ROOT / "core" / "src" / "guard.rs").read_text(encoding="utf-8")
    if "desktop_user_data_dir" not in guard_rs or "--user-data-dir=" not in guard_rs:
        errors.append(fail("SPACE_OWN_DESKTOP_LOGIN", "Claude Desktop is launched without the space's own data folder.", "Pass `--user-data-dir` from `profiles::desktop_user_data_dir` so each space has its own Desktop login (primary keeps the default)."))


def check_process_and_gate_reopen(errors: list[str]) -> None:
    """`try? p.run()` + `p.waitUntilExit()` crashes the app when the launch fails (uncatchable
    Objective-C exception); automatic gate reopen must only trust probes that started after the cut."""
    pattern = re.compile(r"try\? (\w+)\.run\(\)\s*\n\s*\1\.(waitUntilExit|terminationStatus)")
    for src in sorted((ROOT / "app" / "Sources").glob("*.swift")) + sorted((ROOT / "browser" / "Sources").glob("*.swift")):
        text = src.read_text(encoding="utf-8")
        if pattern.search(text):
            errors.append(fail("PROCESS_WAIT_AFTER_FAILED_LAUNCH", f"{src.relative_to(ROOT)} waits on a Process whose `try? run()` may have failed.", "Use `Process.runAndWait()` (returns nil when the launch fails)."))
    vm = ROOT / "app" / "Sources" / "ShieldViewModel.swift"
    if vm.exists():
        t = vm.read_text(encoding="utf-8")
        if "startedAt > gateClosedAt" not in t or "result.exitRegionKnown" not in t:
            errors.append(fail("GATE_REOPEN_FRESH_PROBE", "Radar auto-reopens the gate from a probe that may predate the cut, or with an unknown exit region.", "Require `startedAt > gateClosedAt` and `result.exitRegionKnown` before sending `open`."))
    ag = ROOT / "browser" / "Sources" / "AegisGuard.swift"
    if ag.exists() and "!mayReopenCut" not in ag.read_text(encoding="utf-8"):
        errors.append(fail("GATE_REOPEN_FRESH_PROBE", "Aegis reopens an auto-cut gate from a probe that started while the gate was still open.", "Only reopen when the gate was already cut before the probe started (`mayReopenCut`)."))
    app_del = APP_SOURCES_DIR / "AppDelegate.swift"
    if app_del.exists():
        ad = app_del.read_text(encoding="utf-8")
        term_idx = ad.find("func applicationWillTerminate")
        term_body = ad[term_idx:term_idx + 320] if term_idx != -1 else ""
        if "guard hasCompletedInitialLaunch else { return }" not in term_body:
            errors.append(fail("SINGLE_INSTANCE_CLEAN_EXIT", "AppDelegate.applicationWillTerminate does not guard on `hasCompletedInitialLaunch`.", "Guard `applicationWillTerminate` with `guard hasCompletedInitialLaunch else { return }` so a second-instance exit never shuts down the running primary gate daemon."))
    purify_st = APP_SOURCES_DIR / "SpacePurifyState.swift"
    if purify_st.exists() and re.search(r'controlGateDaemon\(\s*action:\s*"open"', purify_st.read_text(encoding="utf-8")):
        errors.append(fail("NO_BLIND_GATE_OPEN", "SpacePurifyState.swift calls `controlGateDaemon(action: \"open\")` without live exit verification.", "Transition `paused:space_purify` to `trip` (`space_purify_done`) and let `ShieldViewModel.refresh` reopen only after live verification succeeds."))


def check_aegis_download_quarantine_and_lost_switch_reply(errors: list[str]) -> None:
    """Aegis downloads must carry com.apple.quarantine (Gatekeeper), and a lost space-switch reply
    must roll back instead of leaving the gate paused until the next launch."""
    td = ROOT / "browser" / "Sources" / "AegisTabDelegates.swift"
    if td.exists():
        t = td.read_text(encoding="utf-8")
        body = t[t.find("func downloadDidFinish"):]
        if "quarantineProperties" not in t or "Self.quarantine(" not in body[:400]:
            errors.append(fail("AEGIS_DOWNLOAD_QUARANTINE", "Aegis downloads are written without the quarantine flag.", "Set `quarantineProperties` (kLSQuarantineTypeWebDownload) in `downloadDidFinish` so Gatekeeper checks downloaded apps."))
    st = APP_SOURCES_DIR / "SpaceTransition.swift"
    if st.exists():
        t = st.read_text(encoding="utf-8")
        ab = t[t.find("private func afterBegin"):t.find("private func afterVerify")]
        if "rollbackSpaceSwitch()" not in ab:
            errors.append(fail("SPACE_SWITCH_LOST_REPLY_ROLLBACK", "A lost `begin` reply leaves the space switch (and the paused gate) dangling.", "In `afterBegin`, when the reply is nil and a marker exists, call `rollbackSpaceSwitch()`."))
