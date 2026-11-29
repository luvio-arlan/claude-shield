#!/usr/bin/env python3
"""AI-Native Garden Guardrails for Claude Shield (L2/L3 Deterministic Checks).

Every recurring macOS/SwiftUI/Rust regression and cross-language contract is encoded
here as an error-driven check so agents catch violations locally and in CI.
"""

from __future__ import annotations

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP_SOURCES_DIR = ROOT / "app" / "Sources"
BROWSER_SOURCES_DIR = ROOT / "browser" / "Sources"
MODELS_SWIFT = APP_SOURCES_DIR / "Models.swift"
UPDATER_SWIFT = APP_SOURCES_DIR / "Updater.swift"
CARGO_TOML = ROOT / "core" / "Cargo.toml"
BUILD_SH = ROOT / "scripts" / "build-release.sh"
CHECK_SH = ROOT / "scripts" / "check.sh"
INSTALL_SH = ROOT / "scripts" / "install.sh"
DEV_RELOAD_SH = ROOT / "scripts" / "dev-reload.sh"
TOOLCHAIN_SH = ROOT / "scripts" / "toolchain.sh"
FFI_HEADER = APP_SOURCES_DIR / "ClaudeShieldCore.h"

# Zero ratchet debt: every source file in app/Sources, browser/Sources and core/src must stay <= 800 lines.
LINE_RATCHET: dict[str, int] = {}
DEFAULT_MAX_LINES = 800


def fail(code: str, message: str, fix: str) -> str:
    return f"[{code}] {message}\n  -> Fix: {fix}"


def swift_files() -> list[pathlib.Path]:
    return sorted(APP_SOURCES_DIR.glob("*.swift"))


def browser_swift_files() -> list[pathlib.Path]:
    return sorted(BROWSER_SOURCES_DIR.glob("*.swift"))


def rust_files() -> list[pathlib.Path]:
    return sorted((ROOT / "core" / "src").glob("*.rs"))


def check_swift_guardrails(errors: list[str]) -> None:
    files = swift_files()
    if not files:
        errors.append(fail("SWIFT_SOURCES_MISSING", "No Swift files found in app/Sources/.", "Keep modular Swift sources in app/Sources/*.swift."))
        return

    all_swift = "\n".join(p.read_text(encoding="utf-8") for p in files)

    dashboard_texts = [
        (p.name, p.read_text(encoding="utf-8"))
        for p in files
        if p.name.startswith("Dashboard") and p.name != "DashboardState.swift"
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

    for pop_name in ("PopoverView.swift", "PopoverSections.swift"):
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
        if "hostingController = nil" not in delegate_text:
            errors.append(
                fail(
                    "POPOVER_TEARDOWN_ON_CLOSE",
                    "AppDelegate.swift does not release `hostingController = nil` when the popover closes.",
                    "Tear down the hidden SwiftUI NSHostingController in popoverDidClose to eliminate idle CPU and memory footprint.",
                )
            )
        launch_block = re.search(
            r"func applicationDidFinishLaunching\(.*?\n    \}",
            delegate_text,
            re.S,
        )
        if launch_block and "ensurePopover()" in launch_block.group(0):
            errors.append(
                fail(
                    "NO_PREWARM_HIDDEN_POPOVER",
                    "Found `ensurePopover()` pre-warming inside applicationDidFinishLaunching.",
                    "Lazily construct NSPopover on user click so `--radar-only` launches with zero hidden SwiftUI view trees.",
                )
            )

    if UPDATER_SWIFT.exists():
        updater_text = UPDATER_SWIFT.read_text(encoding="utf-8")
        if re.search(r"try\?\s*await\s+fetchDataWithFallback\(\s*url:\s*sumURL", updater_text):
            errors.append(
                fail(
                    "UPDATER_FAIL_CLOSED_CHECKSUM",
                    "Found `try? await fetchDataWithFallback(url: sumURL ...)` in app/Sources/Updater.swift.",
                    "Fail closed (`try await` + throw UpdateError.checksumVerificationFailed) when SHA256SUMS.txt cannot be verified.",
                )
            )
        if re.search(r"\bif\s+let\s+sumURL\s*=\s*info\.checksumURL\b", updater_text) or "missingChecksumAsset" not in updater_text:
            errors.append(
                fail(
                    "UPDATER_REQUIRE_CHECKSUM",
                    "app/Sources/Updater.swift allows skipping SHA-256 verification when checksumURL is absent.",
                    "Use `guard let sumURL = info.checksumURL else { throw UpdateError.missingChecksumAsset }` so updates always fail closed.",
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
        ("sendAction(on: [.leftMouseDown])", "STATUS_BUTTON_RESPONSIVENESS", "Trigger statusItem.button on .leftMouseDown for zero-lag clicks."),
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


def check_rust_guardrails(errors: list[str]) -> None:
    main_rs = ROOT / "core" / "src" / "main.rs"
    if main_rs.exists() and 'flavor = "current_thread"' not in main_rs.read_text(encoding="utf-8"):
        errors.append(
            fail(
                "SINGLE_THREAD_TOKIO_CORE",
                "core/src/main.rs does not configure single-threaded Tokio (`flavor = \"current_thread\"`).",
                "Use `#[tokio::main(flavor = \"current_thread\")]` to avoid spawning idle multi-thread worker pools in a lightweight daemon.",
            )
        )
    probe_rs = ROOT / "core" / "src" / "probe.rs"
    if probe_rs.exists():
        probe_text = probe_rs.read_text(encoding="utf-8")
        if "http2_keep_alive_interval" not in probe_text or "http2_keep_alive_while_idle(true)" not in probe_text:
            errors.append(
                fail(
                    "HTTP2_KEEPALIVE_REQUIRED",
                    "core/src/probe.rs does not enable HTTP/2 keep-alive PING frames while idle.",
                    "Configure `.http2_keep_alive_interval(...)` and `.http2_keep_alive_while_idle(true)` so pooled sockets never silently drop and spike latency.",
                )
            )
    probe_pool_rs = ROOT / "core" / "src" / "probe_pool.rs"
    if probe_pool_rs.exists():
        pool_text = probe_pool_rs.read_text(encoding="utf-8")
        cycle_parts = pool_text.split("fn run_telemetry_cycle", 1)
        cycle_body = cycle_parts[1] if len(cycle_parts) == 2 else pool_text
        gate_idx = cycle_body.find("is_safe_to_probe_anthropic_api(")
        warmup_idx = cycle_body.find("warmup_anthropic_api(")
        if gate_idx == -1 or (warmup_idx != -1 and warmup_idx < gate_idx):
            errors.append(
                fail(
                    "NO_PRE_GATE_API_WARMUP",
                    "core/src/probe_pool.rs calls `warmup_anthropic_api` before verifying `is_safe_to_probe_anthropic_api` in `run_telemetry_cycle`.",
                    "Never connect to api.anthropic.com until Phase 1 verifies whitelisted Proxy + TUN exit IP and compliant region.",
                )
            )
    dns_leak_rs = ROOT / "core" / "src" / "dns_leak.rs"
    if dns_leak_rs.exists():
        dns_text = dns_leak_rs.read_text(encoding="utf-8")
        if "hedged_first_some" not in dns_text or "TOTAL_BUDGET" not in dns_text:
            errors.append(
                fail(
                    "EDNS_HEDGED_PROBE",
                    "core/src/dns_leak.rs no longer runs the hedged EDNS probe.",
                    "edns.ip-api.com answers in 1.6-6s; keep the first lookup alive and hedge a second nonce instead of timeout+retry.",
                )
            )
    purity_rs = dns_leak_rs
    if purity_rs.exists():
        purity_text = purity_rs.read_text(encoding="utf-8")
        if re.search(r"http://\{[a-zA-Z0-9_]+:016x\}\.edns\.ip-api\.com", purity_text):
            errors.append(
                fail(
                    "EDNS_NONCE_MUST_BE_32_CHARS",
                    "core/src/dns_leak.rs formats a 16-char `:016x` subdomain for `edns.ip-api.com` (which always returns HTTP 404).",
                    "Generate a 32-char lowercase hex nonce (`http://{hi:016x}{lo:016x}.edns.ip-api.com/json`) so EDNS resolves in 1 hop.",
                )
            )
    proc_audit_rs = ROOT / "core" / "src" / "proc_audit.rs"
    if proc_audit_rs.exists():
        proc_text = proc_audit_rs.read_text(encoding="utf-8")
        if "thread_local!" in proc_text and "PROCARGS_SCRATCH" in proc_text:
            errors.append(
                fail(
                    "NO_PER_THREAD_PROCARGS_SCRATCH",
                    "core/src/proc_audit.rs stores large PROCARGS_SCRATCH buffers in `thread_local!`.",
                    "Share a single `OnceLock<Mutex<Vec<u8>>>` scratch buffer so arbitrary Swift GCD threads do not pin N×512KB dirty pages.",
                )
            )
    guard_rs = ROOT / "core" / "src" / "guard.rs"
    if guard_rs.exists():
        guard_text = guard_rs.read_text(encoding="utf-8")
        if 'args_str.contains("@anthropic-ai/claude-code")' in guard_text:
            errors.append(
                fail(
                    "NO_SUBSTRING_NODE_CLI_MATCH",
                    "core/src/guard.rs matches Node/Bun Claude Code CLI via raw substring scan across joined arguments.",
                    "Inspect the parsed JS runtime entrypoint script path so npm/pnpm/MCP processes referencing claude-code are never falsely killed.",
                )
            )
        if "is_embedded_multicall_applet_argv0(" not in guard_text:
            errors.append(
                fail(
                    "NO_MULTICALL_APPLET_CLI_FALSE_POSITIVE",
                    "core/src/guard.rs does not filter Claude Code embedded multicall ARGV0 utility applets (ugrep/bfs/rg).",
                    "Check `is_embedded_multicall_applet_argv0(args)` inside `is_genuine_claude_cli_args` so sandboxed grep/find/rg invocations of the claude binary are never falsely killed.",
                )
            )
    for path in rust_files():
        rel = path.relative_to(ROOT).as_posix()
        text = path.read_text(encoding="utf-8")
        prod_text = text.split("#[cfg(test)]", 1)[0]
        for idx, line in enumerate(prod_text.splitlines(), start=1):
            if ".unwrap()" in line or ".expect(" in line:
                errors.append(
                    fail(
                        "NO_RUST_UNWRAP_IN_PROD",
                        f"Found `.unwrap()` / `.expect(` in production Rust code at {rel}:{idx}.",
                        "Use `unwrap_or` / `unwrap_or_else` / `?` / explicit error handling outside #[cfg(test)].",
                    )
                )


def parse_rust_struct_fields(rust_src: str, struct_name: str) -> list[str]:
    m = re.search(rf"(?:pub\s+)?struct\s+{re.escape(struct_name)}\b[^{{]*\{{(.*?)\n\}}", rust_src, re.S)
    if not m:
        return []
    return re.findall(r"^\s*(?:pub(?:\([^)]*\))?\s+)?([a-zA-Z_][a-zA-Z0-9_]*)\s*:", m.group(1), re.M)


def parse_swift_struct_fields(swift_src: str, struct_name: str) -> list[str]:
    m = re.search(rf"(?:public\s+|private\s+|internal\s+)?struct\s+{re.escape(struct_name)}\b[^{{]*\{{(.*?)\n\}}", swift_src, re.S)
    if not m:
        return []
    return re.findall(r"^\s*(?:let|var)\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*:[^\n{=]+$", m.group(1), re.M)


def check_rust_swift_dto_parity(errors: list[str]) -> None:
    if not MODELS_SWIFT.exists():
        errors.append(fail("SWIFT_MODELS_MISSING", "Missing app/Sources/Models.swift.", "Define all Swift DTO models in app/Sources/Models.swift."))
        return
    swift_models = MODELS_SWIFT.read_text(encoding="utf-8")
    all_rust = "\n".join(p.read_text(encoding="utf-8") for p in rust_files())

    dto_pairs = [
        ("ChannelProbe", "ChannelProbeModel"),
        ("ApiLatencyMetrics", "ApiLatencyModel"),
        ("LocalDefenseAudit", "LocalDefenseModel"),
        ("LaunchDesktopOutcome", "LaunchDesktopOutcomeModel"),
        ("KillOutcome", "KillOutcomeModel"),
        ("TelemetryJson", "TelemetrySnapshot"),
        ("RiskFactor", "RiskFactorModel"),
        ("DnsProbeInfo", "DnsProbeModel"),
        ("PurityReport", "PurityReport"),
        ("PatrolReport", "PatrolReportModel"),
        ("DetectResult", "DetectResultModel"),
        ("SetupReport", "SetupReportModel"),
        ("UninstallReport", "UninstallReportModel"),
        ("GateJson", "GateResultModel"),
        ("GateAuditEntry", "GateAuditEntryModel"),
        ("ProxyGateStatus", "ProxyGateStatusModel"),
        ("PfGuardStatus", "PfGuardStatusModel"),
        ("AegisIdentity", "AegisIdentityModel"),
        ("AegisStatus", "AegisStatusModel"),
        ("AegisLaunchOutcome", "AegisLaunchOutcomeModel"),
        ("ProtectionReport", "ProtectionReportModel"),
        ("IdentityProfile", "IdentityProfileModel"),
        ("ProfileStoreSnapshot", "ProfileStoreModel"),
        ("ProfileActionOutcome", "ProfileActionOutcomeModel"),
        ("ShieldEvent", "ShieldEventModel"),
        ("ShieldEventsWeeklySummary", "ShieldEventsWeeklySummaryModel"),
        ("PhoneCheckSession", "PhoneCheckSessionModel"),
        ("PhoneCheckResult", "PhoneCheckResultModel"),
        ("PhoneCheckItem", "PhoneCheckItemModel"),
    ]
    for rust_name, swift_name in dto_pairs:
        r_fields = set(parse_rust_struct_fields(all_rust, rust_name))
        s_fields = set(parse_swift_struct_fields(swift_models, swift_name))
        if not r_fields or not s_fields:
            errors.append(
                fail(
                    "RUST_SWIFT_DTO_PARITY",
                    f"Could not locate DTO pair Rust `{rust_name}` ({len(r_fields)} fields) / Swift `{swift_name}` ({len(s_fields)} fields).",
                    "Keep Rust Serialize structs and Swift Codable structs cleanly declared for contract verification.",
                )
            )
            continue
        missing_in_swift = sorted(r_fields - s_fields)
        extra_in_swift = sorted(s_fields - r_fields)
        if missing_in_swift or extra_in_swift:
            errors.append(
                fail(
                    "RUST_SWIFT_DTO_PARITY",
                    f"DTO drift between Rust `{rust_name}` and Swift `{swift_name}`: missing_in_swift={missing_in_swift}, extra_in_swift={extra_in_swift}.",
                    "Update both Rust struct fields and app/Sources/Models.swift together to maintain 1:1 JSON contract parity.",
                )
            )

    # Aegis (browser/Sources/AegisCore.swift) decodes strict SUBSETS of Rust structs.
    aegis_core = BROWSER_SOURCES_DIR / "AegisCore.swift"
    aegis_text = aegis_core.read_text(encoding="utf-8") if aegis_core.exists() else ""
    for rust_name, swift_name, exact in (
        ("AegisIdentity", "AegisIdentityModel", True),
        ("AegisRuntime", "AegisRuntimeModel", True),
        ("GateJson", "AegisExitCheckModel", False),
        ("ProxyGateStatus", "AegisGateStateModel", False),
        ("IdentityProfile", "AegisProfileSummaryModel", False),
        ("ProfileStoreSnapshot", "AegisProfileStoreModel", False),
    ):
        r_fields = set(parse_rust_struct_fields(all_rust, rust_name))
        s_fields = set(parse_swift_struct_fields(aegis_text, swift_name))
        if not r_fields or not s_fields:
            errors.append(fail("AEGIS_DTO_PARITY", f"Could not locate Rust `{rust_name}` / Aegis `{swift_name}`.", "Keep Aegis DTOs declared in browser/Sources/AegisCore.swift."))
            continue
        unknown = sorted(s_fields - r_fields)
        missing = sorted(r_fields - s_fields) if exact else []
        if unknown or missing:
            errors.append(
                fail(
                    "AEGIS_DTO_PARITY",
                    f"Aegis `{swift_name}` drifted from Rust `{rust_name}`: unknown_in_swift={unknown}, missing_in_swift={missing}.",
                    "Aegis DTO fields must exist on the Rust struct (exact match for identity/runtime contracts).",
                )
            )

    rust_regions_match = re.search(r"BLOCKED_CLAUDE_REGIONS\s*:\s*&\[&str\]\s*=\s*&\[([^\]]+)\]", all_rust, re.S)
    swift_regions_match = re.search(r"blockedRegions\s*:\s*Set<String>\s*=\s*\[([^\]]+)\]", swift_models, re.S)
    if rust_regions_match and swift_regions_match:
        r_regs = set(re.findall(r'"([A-Z]{2})"', rust_regions_match.group(1)))
        s_regs = set(re.findall(r'"([A-Z]{2})"', swift_regions_match.group(1)))
        if r_regs != s_regs:
            errors.append(
                fail(
                    "BLOCKED_REGIONS_PARITY",
                    f"Blocked Claude regions drift: Rust={sorted(r_regs)} vs Swift={sorted(s_regs)}.",
                    "Keep BLOCKED_CLAUDE_REGIONS in core/src/purity_score.rs and TelemetrySnapshot.blockedRegions in app/Sources/Models.swift identical.",
                )
            )


def check_version_parity(errors: list[str]) -> None:
    cargo_match = re.search(r'^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"', CARGO_TOML.read_text(encoding="utf-8"), re.M)
    if not cargo_match:
        errors.append(fail("VERSION_PARITY", "Could not parse version from core/Cargo.toml.", "Set `version = \"x.y.z\"` in core/Cargo.toml."))
        return
    ver = cargo_match.group(1)
    major_minor = ".".join(ver.split(".")[:2])

    if UPDATER_SWIFT.exists():
        u_text = UPDATER_SWIFT.read_text(encoding="utf-8")
        if f'return "{ver}"' not in u_text:
            errors.append(
                fail(
                    "VERSION_PARITY",
                    f"Fallback version in app/Sources/Updater.swift does not match core/Cargo.toml (`{ver}`).",
                    f'Update `AppReleaseConfig.currentVersion` fallback in app/Sources/Updater.swift to `return "{ver}"`.',
                )
            )

    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    if f"Claude-Shield-v{ver}-macOS-arm64.dmg" not in readme:
        errors.append(
            fail(
                "VERSION_PARITY",
                f"README.md download filename does not reference `Claude-Shield-v{ver}-macOS-arm64.dmg`.",
                f"Update README.md release references to v{ver} / v{major_minor}.",
            )
        )

    skill = (ROOT / "SKILL.md").read_text(encoding="utf-8")
    if f"v{major_minor}" not in skill:
        errors.append(
            fail(
                "VERSION_PARITY",
                f"SKILL.md does not reference `v{major_minor}`.",
                f"Update SKILL.md version header/description to v{major_minor}.",
            )
        )


def check_toolchain_single_source(errors: list[str]) -> None:
    if not TOOLCHAIN_SH.exists():
        errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", "Missing scripts/toolchain.sh.", "Keep all swiftc flags, frameworks and Info.plist templates in scripts/toolchain.sh."))
        return
    toolchain = TOOLCHAIN_SH.read_text(encoding="utf-8")
    for sh_path in (BUILD_SH, CHECK_SH, INSTALL_SH, DEV_RELOAD_SH):
        if not sh_path.exists():
            errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", f"Missing {sh_path.relative_to(ROOT)}.", "Restore the script; it must source scripts/toolchain.sh."))
            continue
        text = sh_path.read_text(encoding="utf-8")
        rel = sh_path.relative_to(ROOT)
        if 'source "${SCRIPT_DIR}/toolchain.sh"' not in text:
            errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", f"{rel} does not source scripts/toolchain.sh.", 'Add `source "${SCRIPT_DIR}/toolchain.sh"` and use shield_swiftc / aegis_swiftc.'))
        if re.search(r"-framework\s+\w+", text) or re.search(r"^\s*swiftc\s", text, re.M):
            errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", f"{rel} hardcodes swiftc/-framework flags.", "Compile only through shield_swiftc / aegis_swiftc from scripts/toolchain.sh."))
    if "-framework WebKit" not in toolchain.split("AEGIS_FRAMEWORKS=", 1)[-1].split("\n", 1)[0]:
        errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", "AEGIS_FRAMEWORKS does not include WebKit.", "Aegis is a WebKit app: keep `-framework WebKit` in AEGIS_FRAMEWORKS."))
    for ci_needle in ("aegis_swiftc -typecheck", "shield_swiftc -typecheck"):
        if ci_needle not in CHECK_SH.read_text(encoding="utf-8"):
            errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", f"scripts/check.sh is missing `{ci_needle}`.", "Typecheck BOTH apps in the single quality gate."))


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


def check_kernel_pf_and_commercial_ux(errors: list[str]) -> None:
    """Zero-fake kernel pf verification, legacy profile UUID preservation & BoardUI commercial UX invariants."""
    pf_rs = (ROOT / "core" / "src" / "pf_guard.rs").read_text(encoding="utf-8")
    guard_rs = (ROOT / "core" / "src" / "guard.rs").read_text(encoding="utf-8")
    profiles_rs = (ROOT / "core" / "src" / "profiles.rs").read_text(encoding="utf-8")
    palette_sw = (APP_SOURCES_DIR / "ShieldPalette.swift").read_text(encoding="utf-8")
    emblem_sw = (APP_SOURCES_DIR / "AegisEmblem.swift").read_text(encoding="utf-8")
    launch_sw = (APP_SOURCES_DIR / "LaunchGuardView.swift").read_text(encoding="utf-8")
    dash_state = (APP_SOURCES_DIR / "DashboardState.swift").read_text(encoding="utf-8")
    onboard_path = APP_SOURCES_DIR / "OnboardingWizardView.swift"

    checks = [
        ("PF_GUARD_ZERO_FAKE_STATUS",
         "|| permission_denied" not in pf_rs and "kern.bootsessionuuid" in pf_rs and "meta.uid() != 0" in pf_rs and "is_pf_kernel_verified()" in guard_rs,
         "Never fake pf_guard active status on permission errors; require root-owned receipt bound to live kern.bootsessionuuid + anchor hash."),
        ("PF_GUARD_BOOT_AND_RESET",
         "boot_reload_pf_guard" in pf_rs and "PF_DAEMON_PLIST" in pf_rs and "remove_pf_launch_daemon()" in pf_rs,
         "Keep boot-persistent LaunchDaemon and full one-click reset/restore in core/src/pf_guard.rs."),
        ("PROFILE_LEGACY_UUID_PRESERVED",
         'DEFAULT_PRIMARY_STORE_UUID: &str = "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361"' in profiles_rs,
         "Preserve the legacy v4.0 primary Aegis store UUID so upgrading users keep existing logins/cookies."),
        ("BOARDUI_TOKENS_AND_MOTION",
         "enum ShieldMotion" in palette_sw and "enum ShieldType" in palette_sw and "struct ShieldTonalPressStyle" in palette_sw and "accessibilityReduceMotion" in palette_sw,
         "Keep BoardUI-aligned SwiftUI motion, typography, tonal press style, and reduced-motion guards in app/Sources/ShieldPalette.swift."),
        ("AEGIS_BRAND_SINGLE_SOURCE",
         "enum AegisBrand" in emblem_sw and "slogan" in emblem_sw,
         "Keep Aegis brand slogan & emblem geometry in app/Sources/AegisEmblem.swift as the single source of truth."),
        ("LAUNCH_GUARD_WIDE_LAYOUT",
         ".frame(width: 640)" in launch_sw and ".frame(width: 432)" not in launch_sw,
         "Keep LaunchGuardView at wide 640pt commercial layout with warm mineral amber/coral styling (never revert to cramped 432pt)."),
        ("COMMERCIAL_ONBOARDING_DEFAULT_PF",
         onboard_path.exists() and "enableSystemPfGuard: Bool = true" in dash_state,
         "Keep the 4-step OnboardingWizardView with System-Level Anti-Leak defaulting to ON (with transparent disclosure & 1-click restore)."),
    ]
    vm_sw = (APP_SOURCES_DIR / "ShieldViewModel.swift").read_text(encoding="utf-8")
    vm_act_sw = (APP_SOURCES_DIR / "ShieldViewModelActions.swift").read_text(encoding="utf-8")
    app_del_sw = (APP_SOURCES_DIR / "AppDelegate.swift").read_text(encoding="utf-8")
    router_path = APP_SOURCES_DIR / "SystemURLRouter.swift"
    gate_ipc_rs = (ROOT / "core" / "src" / "gate_ipc.rs").read_text(encoding="utf-8")
    setup_rs = (ROOT / "core" / "src" / "setup.rs").read_text(encoding="utf-8")
    vault_rs = (ROOT / "core" / "src" / "app_vault.rs").read_text(encoding="utf-8")

    checks.extend([
        ("PF_DAEMON_ROOT_OWNED_HELPER",
         'PF_HELPER_PATH: &str = "/Library/PrivilegedHelperTools/com.local.claude.shield.pf"' in pf_rs
         and "write_atomic_root_file(PF_HELPER_PATH" in pf_rs,
         "Copy the pf boot helper binary into root-owned /Library/PrivilegedHelperTools/com.local.claude.shield.pf (0:0 0755) and point LaunchDaemon exclusively to it."),
        ("GATE_INTERACTIVE_QOS",
         "<string>Interactive</string>" in gate_ipc_rs and "<string>Background</string>" not in gate_ipc_rs,
         "Run the 0ms proxy gate LaunchAgent with ProcessType=Interactive so Apple Silicon does not throttle traffic on E-cores."),
        ("GATE_NO_DIRECT_PORT_BYPASS",
         "let allowed_ports: Vec<u16> = if cfg.gate_enabled && gate_st.running {" in guard_rs and "vec![cfg.gate_port]" in guard_rs,
         "When the 0ms proxy gate is active, require Claude processes to bind strictly to cfg.gate_port (no direct proxy_port bypass)."),
        ("HERMETIC_IS_REAL_HOME_GUARD",
         "is_real_home" in setup_rs and "is_real_home" in vault_rs and "is_real_home" in gate_ipc_rs,
         "Guard all launchctl, /Applications, and Dock mutations behind aegis_install::is_real_home so unit tests remain 100% hermetic."),
        ("AEGIS_LIVE_WORKSPACE_OBSERVER",
         "didLaunchApplicationNotification" in vm_sw and "didTerminateApplicationNotification" in vm_sw
         and "isAegisNotification" in vm_sw and "handleAegisRunningChange" in vm_sw,
         "Observe NSWorkspace launch/terminate for Aegis (com.local.claude.shield.aegis) in ShieldViewModel.swift so live running dots/badges update immediately without waiting for tab switches."),
        ("SYSTEM_OAUTH_ROUTER_CONSISTENCY",
         router_path.exists() and "SystemURLRouter.handleIncomingURLs" in app_del_sw
         and "SystemURLRouter.restorePreviousDefaultBrowser()" in vm_act_sw,
         "Route macOS http(s) Claude/Anthropic login URLs through Claude Shield's SystemURLRouter (never Aegis directly) and restore the user's previous browser on uninstall."),
    ])
    for code, ok, fix in checks:
        if not ok:
            errors.append(fail(code, f"Invariant `{code}` is violated.", fix))


def check_desktop_locale_pin(errors: list[str]) -> None:
    """Claude Desktop (Electron) takes its language list from Cocoa, not from `--lang`."""
    src = ROOT / "core" / "src"
    read = lambda n: (src / n).read_text(encoding="utf-8") if (src / n).exists() else ""
    loc, guard, setup, auto, unin = (read(n) for n in ("desktop_locale.rs", "guard.rs", "setup.rs", "autopilot.rs", "uninstall.rs"))
    checks = [
        ("DESKTOP_LOCALE_PER_APP_DOMAIN",
         'CLAUDE_DESKTOP_BUNDLE_ID: &str = "com.anthropic.claudefordesktop"' in loc and "AppleLanguages" in loc and "AppleLocale" in loc
         and '"-g"' not in loc and "NSGlobalDomain" not in loc,
         "Pin AppleLanguages/AppleLocale only in the com.anthropic.claudefordesktop domain (never -g/NSGlobalDomain)."),
        ("DESKTOP_LOCALE_HERMETIC", "is_real_home(cfg)" in loc,
         "Gate every defaults read/write in desktop_locale.rs on aegis_install::is_real_home so tests never touch real defaults."),
        ("DESKTOP_LOCALE_APPLIED_EVERYWHERE",
         "ensure_desktop_locale_pin" in guard and "ensure_desktop_locale_pin" in setup and "ensure_desktop_locale_pin" in auto,
         "Call ensure_desktop_locale_pin from spawn_hardened_claude_desktop, setup and autopilot."),
        ("DESKTOP_LOCALE_RESTORED_ON_UNINSTALL", "restore_desktop_locale" in unin and "desktop_locale" in setup,
         "Record the pristine values in BackupMeta.desktop_locale and restore them in run_uninstall."),
    ]
    for code, ok, fix in checks:
        if not ok:
            errors.append(fail(code, f"Claude Desktop locale invariant `{code}` is violated.", fix))
    if re.search(r'"-AppleLanguages"|-AppleLanguages\s*\(', guard):
        errors.append(fail("NO_APPLELANGUAGES_ARGV", "guard.rs passes -AppleLanguages on Desktop's argv.",
                           "Chromium treats `(en-US)` as a URL/file argument; use the per-app defaults pin."))


def check_product_simplicity(errors: list[str]) -> None:
    """One browser, one identity, one switch — no engineering jargon or manual gate controls in the UI."""
    sources = [*swift_files(), *browser_swift_files(), *rust_files()]
    for p in sources:
        text = p.read_text(encoding="utf-8")
        for banned in ("Camoufox", "fingerprint_chromium", "Fingerprint-Chromium", "regenerate_fingerprint", "external_clipboard"):
            if banned in text:
                errors.append(fail("NO_MULTI_ENGINE_BROWSER", f"Found legacy multi-engine token `{banned}` in {p.relative_to(ROOT)}.", "Aegis is the single engine; do not reintroduce engine tiers or fingerprint seeds."))
    ui_files = [p for p in swift_files() if p.name.startswith(("Dashboard", "Popover"))]
    banned_copy = ("Tier ", "三级", "指纹种子", "刷新指纹", "内核护盾", "内核锁死", "手动阻断闸门", "放行 / 启动闸门", "CDP", "Camoufox")
    for p in ui_files:
        text = p.read_text(encoding="utf-8")
        for phrase in banned_copy:
            if phrase in text:
                errors.append(fail("NO_TECH_JARGON_IN_UI", f"Found engineering jargon `{phrase}` in app/Sources/{p.name}.", "Write plain-language copy; technical mechanisms stay automatic and invisible."))
        if re.search(r'controlGateDaemon\(\s*action:\s*"(pause|open)"', text):
            errors.append(fail("NO_USER_FACING_GATE_CONTROLS", f"app/Sources/{p.name} exposes a manual gate control.", "The 0ms gate is managed automatically by ShieldViewModel/autopilot; never surface pause/open buttons."))


def check_ffi_header_parity(errors: list[str]) -> None:
    header = FFI_HEADER.read_text(encoding="utf-8") if FFI_HEADER.exists() else ""
    declared = set(re.findall(r"\b(claude_shield_[a-z0-9_]+)\s*\(", header))
    ffi_rs = (ROOT / "core" / "src" / "ffi.rs").read_text(encoding="utf-8")
    exported = set(re.findall(r'#\[no_mangle\]\s*pub\s+(?:unsafe\s+)?extern\s+"C"\s+fn\s+(claude_shield_[a-z0-9_]+)', ffi_rs))
    if declared != exported:
        errors.append(
            fail(
                "FFI_HEADER_PARITY",
                f"ClaudeShieldCore.h vs core/src/ffi.rs drift: header_only={sorted(declared - exported)}, rust_only={sorted(exported - declared)}.",
                "Declare every #[no_mangle] export in app/Sources/ClaudeShieldCore.h (and remove stale declarations) so both apps link cleanly.",
            )
        )


def check_shell_and_single_rule_entry(errors: list[str]) -> None:
    for sh in sorted((ROOT / "scripts").glob("*.sh")):
        proc = subprocess.run(["bash", "-n", str(sh)], capture_output=True, text=True)
        if proc.returncode != 0:
            errors.append(fail("SHELL_SYNTAX", f"Syntax error in {sh.relative_to(ROOT)}: {proc.stderr.strip()}", "Fix bash syntax errors before committing."))
        if re.search(r"\b(pkill|pgrep)\b", sh.read_text(encoding="utf-8")):
            errors.append(fail("NO_PKILL_PGREP", f"{sh.relative_to(ROOT)} uses pkill/pgrep.", "Use `quit_process` from scripts/toolchain.sh or `killall`."))

    if not (ROOT / "AGENTS.md").exists():
        errors.append(fail("SINGLE_AI_RULE_ENTRY", "Missing AGENTS.md at repo root.", "Maintain AGENTS.md as the single AI rule entry."))
    for forbidden in (ROOT / "CLAUDE.md", ROOT / ".cursorrules", ROOT / ".cursor" / "rules"):
        if forbidden.exists():
            errors.append(fail("SINGLE_AI_RULE_ENTRY", f"Found duplicate rule file/dir `{forbidden.relative_to(ROOT)}`.", "Keep AGENTS.md as the sole AI rule entry."))


def check_line_ratchet_and_markers(errors: list[str]) -> None:
    markers = "|".join(m.upper() for m in ("todo", "fixme", "hack", "xxx"))
    todo_re = re.compile(rf"\b({markers})\b")
    for path in [*swift_files(), *browser_swift_files(), *rust_files()]:
        rel = path.relative_to(ROOT).as_posix()
        lines = path.read_text(encoding="utf-8").splitlines()
        limit = LINE_RATCHET.get(rel, DEFAULT_MAX_LINES)
        if len(lines) > limit:
            errors.append(fail("FILE_LINE_RATCHET", f"{rel} has {len(lines)} lines (ceiling: {limit}).", "Split cohesive modules instead of growing monolithic files."))
        for idx, line in enumerate(lines, start=1):
            if todo_re.search(line):
                errors.append(fail("NO_STALE_MARKER", f"Found stale marker at {rel}:{idx}: {line.strip()}", "Resolve the item instead of leaving stale markers in source."))


def check_gate_control_atomicity(errors: list[str]) -> None:
    """0ms gate: control word mutations must be CAS (no load+store race that can resurrect `Open`
    over a concurrent `trip`), the cut must fire before disk I/O, and mode persistence must be
    crash-atomic with unknown state failing CLOSED."""
    gate = ROOT / "core" / "src" / "proxy_gate.rs"
    policy = ROOT / "core" / "src" / "gate_policy.rs"
    if not gate.exists() or not policy.exists():
        return
    g = gate.read_text(encoding="utf-8")
    pol = policy.read_text(encoding="utf-8")
    if "packed_ctrl.store(" in g or "compare_exchange_weak" not in g:
        errors.append(fail("GATE_CTRL_CAS", "core/src/proxy_gate.rs mutates `packed_ctrl` with a plain store.", "Route every mode/policy change through `update_ctrl` (compare_exchange_weak loop)."))
    body = g[g.find("pub fn set_mode"):g.find("pub fn reload_policy")]
    if "send_modify" not in body or body.find("send_modify") > body.find("persist_mode_atomic"):
        errors.append(fail("GATE_CUT_BEFORE_PERSIST", "`GateRuntime::set_mode` must broadcast the tunnel cut before persisting the mode.", "Call `cut_tx.send_modify` before `persist_mode_atomic`."))
    if "fs::write(path" in g or "fs::rename(&tmp, path)" not in pol:
        errors.append(fail("GATE_STATE_ATOMIC", "gate_mode.state is not persisted via tmp + rename.", "Use `persist_mode_atomic` in core/src/gate_policy.rs."))
    if '"state_corrupt"' not in pol:
        errors.append(fail("GATE_STATE_FAIL_CLOSED", "Unknown persisted gate state does not fail closed.", "Map unrecognised `gate_mode.state` tokens to `TrippedDrift(\"state_corrupt\")`."))


def check_readme_boundary(errors: list[str]) -> None:
    """Marketing copy must not promise effects beyond the network/runtime layer: README and SKILL.md
    have to keep the honest capability-boundary section (payment, phone, behaviour are the user's)."""
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    skill = (ROOT / "SKILL.md").read_text(encoding="utf-8")
    if "## 能力边界" not in readme or "只做一件事" not in readme:
        errors.append(fail("README_BOUNDARY", "README.md lost the `## 能力边界` section / `只做一件事` statement.", "Restore the capability-boundary section from docs/ROADMAP-v4.3.md Phase 1; never promise effects outside the network layer."))
    for must in ("付款卡", "手机号", "使用政策"):
        if must not in readme or must not in skill:
            errors.append(fail("README_BOUNDARY", f"README.md / SKILL.md capability boundary no longer mentions `{must}`.", "Keep the user-owned risk factors (payment card, phone number, usage policy) listed in both files."))


def check_release_signing(errors: list[str]) -> None:
    """Developer ID + notarization stay opt-in and fail closed; signing secrets never enter the repo."""
    build = BUILD_SH.read_text(encoding="utf-8")
    if "set -euo pipefail" not in build:
        errors.append(fail("RELEASE_NOTARIZE_FAIL_CLOSED", "scripts/build-release.sh lost `set -euo pipefail`.", "Keep strict mode so any notarization step failure aborts the release."))
    submit = build.find("notarytool submit")
    if submit == -1 or build.find("stapler validate", submit) == -1:
        errors.append(fail("RELEASE_NOTARIZE_FAIL_CLOSED", "scripts/build-release.sh must run `stapler validate` after `notarytool submit`.", "Use `notarize_and_staple` (submit --wait → staple → validate)."))
    if build.find("shasum") < build.rfind("stapler"):
        errors.append(fail("RELEASE_NOTARIZE_FAIL_CLOSED", "SHA256SUMS is computed before notarization/stapling finished.", "Compute SHA256SUMS last, after every artifact is stapled."))
    tool = TOOLCHAIN_SH.read_text(encoding="utf-8")
    sign_body = tool[tool.find("sign_shield_bundle() {"):tool.find("signing_team_id() {")]
    dev_branch = sign_body[sign_body.find("return 0"):]
    if "SHIELD_SIGN_IDENTITY" not in sign_body or "--deep --sign -" not in sign_body:
        errors.append(fail("RELEASE_SIGN_OPT_IN", "toolchain.sh signing must default to ad-hoc and only use Developer ID when SHIELD_SIGN_IDENTITY is set.", "Keep `sign_shield_bundle` with the ad-hoc fallback."))
    if "--options runtime" not in dev_branch or "--timestamp" not in dev_branch or any("--deep" in ln and "--verify" not in ln for ln in dev_branch.splitlines()):
        errors.append(fail("RELEASE_SIGN_INSIDE_OUT", "Developer ID signing must be inside-out with hardened runtime + timestamp and no `--deep`.", "Sign Aegis.app → claude-shield-core → main app individually with `--options runtime --timestamp`."))
    pf = (ROOT / "core" / "src" / "pf_guard.rs").read_text(encoding="utf-8")
    if "pf_sign_verify::enforce_installed_helper" not in pf:
        errors.append(fail("PF_HELPER_SIGNATURE", "pf_guard.rs no longer verifies the installed root helper signature.", "Call `crate::pf_sign_verify::enforce_installed_helper(PF_HELPER_PATH)` after the permission check."))

    secret_re = re.compile(r"(--password\b|\.p12\b|AC_PASSWORD|-p 密码)")
    exempt = {"docs/ROADMAP-v4.3.md", "scripts/garden-guard.py"}
    tracked = subprocess.run(["git", "ls-files"], cwd=ROOT, capture_output=True, text=True, check=False).stdout.split()
    for rel in tracked:
        path = ROOT / rel
        if rel in exempt or not path.is_file() or path.suffix in {".png", ".icns", ".jpg", ".mp4", ".lock"}:
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        m = secret_re.search(text)
        if m:
            errors.append(fail("NO_SIGNING_SECRETS", f"{rel} contains signing-secret pattern `{m.group(0)}`.", "Use `notarytool store-credentials` keychain profiles via SHIELD_NOTARY_PROFILE; never commit passwords or .p12 files."))


def check_shield_events_privacy(errors: list[str]) -> None:
    """防护记录 stores categories + counts only (never what the user visited) and never adds disk I/O
    to the 0ms gate path: proxy_gate.rs only enqueues; batching happens in shield_events.rs."""
    events = ROOT / "core" / "src" / "shield_events.rs"
    gate = ROOT / "core" / "src" / "proxy_gate.rs"
    if not events.exists():
        errors.append(fail("EVENTS_NO_URL_FIELDS", "core/src/shield_events.rs is missing.", "Keep the protection timeline in core/src/shield_events.rs."))
        return
    ev = events.read_text(encoding="utf-8")
    field_re = re.compile(r"^\s*(?:pub\s+)?([a-z_]*(?:url|host|path|domain)[a-z_]*)\s*:\s*(?:String|Option|Vec|&|u\d|i\d)", re.M)
    for m in field_re.finditer(ev):
        errors.append(fail("EVENTS_NO_URL_FIELDS", f"shield_events.rs declares field `{m.group(1)}`.", "Events carry only kind/detail/count — never URLs, hosts, paths or domains the user accessed."))
    g = gate.read_text(encoding="utf-8")
    if re.search(r"append_jsonl|shield_events::(flush|record_now)|OpenOptions", g):
        errors.append(fail("EVENTS_OFF_HOT_PATH", "proxy_gate.rs performs event disk I/O.", "Only call `shield_events::record_gate_transition` (in-memory ring); the 5s flusher writes to disk."))
    dash = (APP_SOURCES_DIR / "DashboardView.swift").read_text(encoding="utf-8")
    speed = dash.find('"重新测速"')
    if speed == -1 or "nav.selectedSection != .events" not in dash[max(0, speed - 400):speed]:
        errors.append(fail("EVENTS_TAB_NO_SPEEDTEST", "The Console header shows 重新测速 on the 防护记录 tab.", "Wrap the speed-test button in `if nav.selectedSection != .events` — the timeline refreshes itself."))
    sec = (APP_SOURCES_DIR / "DashboardEventsSection.swift").read_text(encoding="utf-8")
    if re.search(r"static\s+let\s+\w+\s*=\s*Timer\.publish", sec) or ".task {" not in sec:
        errors.append(fail("EVENTS_LIVE_REFRESH_CANCELLABLE", "防护记录 live refresh must be a cancellable `.task` loop.", "A static `Timer.publish(...).autoconnect()` never stops and breaks 0% idle CPU; use `.task { while !Task.isCancelled { ... } }`."))
    if "fn record(" not in ev or "RING_CAPACITY" not in ev or "MAX_EVENTS: usize = 2000" not in ev:
        errors.append(fail("EVENTS_OFF_HOT_PATH", "shield_events.rs lost its ring buffer / 2000-line cap.", "Keep `record()` I/O-free (ring buffer) and the 2000-line rotation cap."))


def check_user_local_clock(errors: list[str]) -> None:
    """Shield's own UI shows the user's macOS clock, never a `TZ` inherited from a shell profile."""
    main_swift = (APP_SOURCES_DIR / "main.swift").read_text(encoding="utf-8")
    unset = main_swift.find('unsetenv("TZ")')
    if unset == -1 or "resetSystemTimeZone" not in main_swift or unset > main_swift.find("NSApplication.shared"):
        errors.append(fail("UI_USER_LOCAL_CLOCK", "app/Sources/main.swift no longer drops an inherited `TZ` before startup.", "Call `unsetenv(\"TZ\")` + `NSTimeZone.resetSystemTimeZone()` before `NSApplication.shared` so 防护记录 and all timestamps use the Mac's own time zone."))


def check_phone_check_contract(errors: list[str]) -> None:
    """扫码给手机体检: short-lived (<= 300s), CSPRNG one-time token, and never a fake green."""
    pc = ROOT / "core" / "src" / "phone_check.rs"
    page = ROOT / "core" / "assets" / "phone-check.html"
    verdict = ROOT / "core" / "src" / "phone_check_verdict.rs"
    if not pc.exists() or not page.exists() or not verdict.exists():
        errors.append(fail("PHONE_CHECK_TTL", "phone_check.rs / phone_check_verdict.rs / core/assets/phone-check.html missing.", "Keep the phone check server, verdicts and page together."))
        return
    src = pc.read_text(encoding="utf-8")
    ttl = re.search(r"PHONE_CHECK_TTL_SECS:\s*u64\s*=\s*(\d+)", src)
    if not ttl or int(ttl.group(1)) > 300 or '"/dev/urandom"' not in src or "SplitMix" in src or "nanos" in src:
        errors.append(fail("PHONE_CHECK_TTL", "Phone check must expire within 300s and mint tokens only from /dev/urandom (no time-seeded fallback).", "Keep `PHONE_CHECK_TTL_SECS <= 300` and `csprng_token()` reading /dev/urandom."))
    if re.search(r"TcpStream::connect|copy_bidirectional|reqwest", src.split("#[cfg(test)]")[0]) or '"GET" =>' not in src or '"POST" =>' not in src:
        errors.append(fail("PHONE_CHECK_TTL", "phone_check.rs must only serve GET/POST /c/<token> and never forward traffic.", "No outbound connections from the page server; everything except the two token endpoints is 404."))
    html = page.read_text(encoding="utf-8")
    v = verdict.read_text(encoding="utf-8")
    if 'status: "unknown"' not in html or re.search(r"unknown[\"']?\s*[:=?]\s*[\"']pass", html) or "<script src" in html:
        errors.append(fail("PHONE_CHECK_NO_FAKE_GREEN", "phone-check.html maps an undetectable branch to pass (or loads external scripts).", "Undetectable results must stay `status: \"unknown\"`; inline vanilla JS only."))
    if '"dns", "DNS 泄露", STATUS_UNKNOWN' not in v:
        errors.append(fail("PHONE_CHECK_NO_FAKE_GREEN", "Phone DNS leak must always be reported as unknown (a browser cannot observe its resolver).", "Keep the DNS item fixed to STATUS_UNKNOWN with the remote-DNS advice."))


def main() -> int:
    errors: list[str] = []
    check_swift_guardrails(errors)
    check_rust_guardrails(errors)
    check_rust_swift_dto_parity(errors)
    check_version_parity(errors)
    check_toolchain_single_source(errors)
    check_aegis_invariants(errors)
    check_kernel_pf_and_commercial_ux(errors)
    check_desktop_locale_pin(errors)
    check_product_simplicity(errors)
    check_ffi_header_parity(errors)
    check_shell_and_single_rule_entry(errors)
    check_line_ratchet_and_markers(errors)
    check_gate_control_atomicity(errors)
    check_readme_boundary(errors)
    check_release_signing(errors)
    check_shield_events_privacy(errors)
    check_user_local_clock(errors)
    check_phone_check_contract(errors)

    if errors:
        print("❌ Garden Guardrails failed:\n", file=sys.stderr)
        for err in errors:
            print(err, file=sys.stderr)
        return 1

    print("✅ Garden Guardrails passed (Swift/Rust invariants, Aegis engine pins, product simplicity, DTO + FFI parity, version parity, gate CAS atomicity, README capability boundary, opt-in fail-closed notarization, private off-hot-path events, one-time phone check, single toolchain, shell syntax, <=800L, clean markers).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
