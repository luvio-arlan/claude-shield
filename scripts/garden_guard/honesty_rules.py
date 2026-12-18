"""Honesty & robustness rules from the v4.4 line-by-line review (zero-fake UI, no crash/hang paths)."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403


def _strip_comments(text: str) -> str:
    return "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("//"))


def _check_fraud_weights_and_swift_safety(errors: list[str]) -> None:
    intel = read_text(core_file("purity_intel.rs"))
    card = read_text(app_file("DashboardPuritySection.swift"))
    for key in ("scamalytics", "proxycheck", "ipquery", "ippure"):
        m = re.search(rf"Some\(s\) = {key} \{{\s*entries\.push\(\(s\.min\(100\) as f64, ([0-9.]+)", intel)
        if not m:
            errors.append(fail("FRAUD_WEIGHT_LABELS", f"Cannot find the {key} weight in purity_intel::fuse_fraud_scores.", "Keep `entries.push((s.min(100) as f64, <weight>, …))` per source."))
            continue
        pct = round(float(m.group(1)) * 100)
        if not re.search(rf'id: "{key}"[^\n]*weightLabel: "权重 {pct}%"', card):
            errors.append(fail("FRAUD_WEIGHT_LABELS", f"DashboardPuritySection shows a {key} weight other than the core's {pct}%.", "Label each source with the exact weight used by `fuse_fraud_scores`."))

    for f in swift_files():
        text = read_text(f)
        if re.search(r"Int32\(\s*port\b", text):
            errors.append(fail("NO_TRAPPING_PORT_CAST", f"{f.name} converts a user port with Int32(port…), which traps on huge input.", "Range-check 1...65535 before converting."))
        if "timezone_aligned ?? true" in text:
            errors.append(fail("TZ_UNKNOWN_NOT_GREEN", f"{f.name} treats a missing purity report as an aligned time zone.", "Use `ip_timezone != nil && timezone_aligned`, and show 待确认 otherwise."))


def _check_core_and_aegis_honesty(errors: list[str]) -> None:
    vault = read_text(core_file("app_vault.rs"))
    if "/usr/bin/python3" in vault and "developer_python_available()" not in vault:
        errors.append(fail("NO_PYTHON_SHIM_PROMPT", "app_vault.rs runs /usr/bin/python3 without checking the Command Line Tools exist.", "Gate it with `developer_python_available()` (xcode-select -p)."))
    if not has_all(read_text(app_file("RustCoreBridge.swift")), "timeout: TimeInterval", "terminationReason == .exit"):
        errors.append(fail("CORE_CLI_TIMEOUT", "RustCoreBridge.runCore has no watchdog timeout.", "Terminate the child after `timeout` and return nil unless it exited normally."))
    if "(None, _) => None" not in read_text(core_file("dns_leak.rs")):
        errors.append(fail("ECS_ONLY_NOT_VERIFIED", "dns_leak.rs reports resolver geography from an ECS-only answer.", "Leave `geo` empty unless the resolver itself was seen (a leaking ECS subnet is still a leak)."))
    engine = read_text(BROWSER_SOURCES_DIR / "AegisEngine.swift")
    count = engine[engine.find("var activeShieldCount"):engine.find("func isCoherent")]
    if "webrtcVerifiedOff" not in count or re.search(r"^\s*webrtcDisabled,", count, re.M):
        errors.append(fail("AEGIS_WEBRTC_VERIFIED", "Aegis counts WebRTC as off because a selector exists.", "Count `webrtcVerifiedOff` (self test saw no RTCPeerConnection)."))
    store = read_text(BROWSER_SOURCES_DIR / "AegisStore.swift")
    if "loadedProfileID == profileID" not in store[store.find("private func scheduleSave"):][:400]:
        errors.append(fail("AEGIS_STORE_LOAD_BEFORE_SAVE", "AegisStore can save before the profile's store.json finished loading.", "Hold saves until `finishLoad` merged the file (`loadedProfileID == profileID`)."))


def _check_purity_resilience_and_desktop_focus(errors: list[str]) -> None:
    intel, score_rs, purity_rs, patrol_rs, mobile_rs = (
        read_prod(core_file(f)) for f in ("purity_intel.rs", "purity_score.rs", "purity.rs", "patrol.rs", "mobile/probe_mobile.rs")
    )
    vm_sw, net_sw = read_text(app_file("ShieldViewModel.swift")), read_text(app_file("ShieldNetworkState.swift"))
    vm_act = read_text(app_file("ShieldViewModelActions.swift"))
    focus_body = _strip_comments(vm_act[vm_act.find("func focusClaudeDesktop()"):vm_act.find("func evaluateLaunchGuardContext()")])
    guard_rs = read_text(core_file("guard.rs"))
    spawn_body = _strip_comments(guard_rs[guard_rs.find("pub fn spawn_hardened_claude_desktop"):])
    no_ippure_exit_fallback = all(
        not re.search(r'\b\w*ippure\w*[^\n;]*\.get\(\s*"ip"\s*\)', body)
        for body in (_strip_comments(purity_rs), _strip_comments(mobile_rs))
    )
    checks = (
        ("PURITY_HALF_AWAKE_RESILIENCE", has_all(score_rs, "fn classify_exit_channels(", "系统全局通道暂未连通", "Claude 边缘通道暂未连通") and "classify_exit_channels(" in patrol_rs, "Route both purity_score.rs and patrol.rs through `classify_exit_channels` so single-channel `无法连通` timeouts score -12 warn (capped below S) instead of -40 critical drift."),
        ("PURITY_HALF_AWAKE_RESILIENCE", all((has_all(purity_rs, "needs_partial_recovery(", "is_phase2_cacheable(", "filter_ippure_for_exit("), "filter_ippure_for_exit(" in mobile_rs, no_ippure_exit_fallback, "fn is_phase2_cacheable(" in intel)), "Keep `needs_partial_recovery` retry, `is_phase2_cacheable`, and `filter_ippure_for_exit` in purity.rs & probe_mobile.rs; never fall back to `my.ippure.com` for `exit_ip` (split-egress transit IP poison)."),
        ("PURITY_WAKE_GRACE_AND_RECOVERY", has_all(vm_sw, "handleScheduledPurityTick()", "reconcileStalePurityIfNeeded(for:"), "Route `purityTimer` through `handleScheduledPurityTick()` and call `reconcileStalePurityIfNeeded(for:)` when live telemetry is safe."),
        ("PURITY_WAKE_GRACE_AND_RECOVERY", all((has_all(net_sw, "func handleScheduledPurityTick()", "needsRecoveryRefresh(against:"), "isInNetworkGrace" in net_sw[net_sw.find("func handleScheduledPurityTick()"):])), "Defer scheduled purity ticks while `!isPathSatisfied || isInNetworkGrace` and reconcile via `needsRecoveryRefresh(against:)` with rate limiting."),
        ("NO_LAUNCHSERVICES_VAULT_FOCUS", all(("openApplication(" not in focus_body, '"/usr/bin/open"' not in spawn_body, '"recent-apps"' in read_text(core_file("app_vault.rs")))), "Activate running Claude Desktop via NSRunningApplication PID only (never openApplication / /usr/bin/open -a) and clean both persistent-apps and recent-apps in app_vault.rs."),
        ("CLAUDE_FOCUS_REOPENS_FROM_DOCK", has_all(focus_body, "kAEReopenApplication", "typeKernelProcessID", ".activateAllWindows"), "Send kAEReopenApplication to typeKernelProcessID via AESendMessage and call activate(options: .activateAllWindows) after yieldActivation before closing popovers."),
    )
    check_invariants(errors, checks, "Honesty invariant")


def _check_aegis_four_shell_settings(errors: list[str]) -> None:
    settings_shells = (
        ("macOS", BROWSER_SOURCES_DIR / "AegisSettings.swift"),
        ("Windows", ROOT / "windows" / "aegis" / "src" / "settings_ui.rs"),
        ("Android", ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "aegis" / "AegisSettings.kt"),
        ("iOS", ROOT / "mobile" / "ios" / "ClaudeShieldMobile" / "Aegis" / "AegisSettings.swift"),
    )
    for platform, path in settings_shells:
        body = read_text(path)
        if not has_all(body, '"zh-CN"', '"en"', "English (US)"):
            errors.append(fail("AEGIS_FOUR_SHELL_SETTINGS_CONTRACT", f"{platform} Aegis settings ({path.relative_to(ROOT)}) missing unified zh-CN/en language contract or English (US) engine-lock notice.", "Keep all four Aegis shells aligned on zh-CN/en UI language with locked English (US) web engine notice."))
        if re.search(r'defaults\.set\([^)]*"Apple(Languages|Locale)"', body):
            errors.append(fail("AEGIS_SETTINGS_NEVER_UNLOCKS_ENGINE", f"{platform} Aegis settings mutates AppleLanguages/AppleLocale.", "Store UI language in a dedicated Aegis key; never touch engine locale pins."))


def check_review_honesty_and_robustness(errors: list[str]) -> None:
    _check_fraud_weights_and_swift_safety(errors)
    _check_core_and_aegis_honesty(errors)
    _check_purity_resilience_and_desktop_focus(errors)
    _check_aegis_four_shell_settings(errors)


def _check_purify_core_invariants(core_p: str, scan_p: str, exec_p: str, vis_sw: str, sheet_sw: str, errors: list[str]) -> None:
    checks = (
        ("PURIFY_HERMETIC_REAL_HOME", all(("is_real_home(cfg)" in scan_p, "is_real_home(cfg)" in exec_p)), "Gate Keychain, process kill, and Aegis --purge-store behind `aegis_install::is_real_home(cfg)` so tests stay hermetic."),
        ("PURIFY_BACKUP_AND_IDE_COVERAGE", all((has_all(scan_p, "claude_json_backup_paths", "primary_cli_aux_paths", "scoped_cli_cache_entries"), has_all(exec_p, "claude_json_backup_paths", "primary_cli_aux_paths", "scoped_cli_cache_entries"))), "Wire backup, IDE and per-space cache helpers into both scan and SafePurifyTarget execution."),
        ("PURIFY_DEEP_CACHE_AND_3P_COVERAGE", has_all(scan_p, "Claude-3p", "claude-hostloop-plugins", "WebsiteDataStore", "ant-did"), "Keep `Claude-3p`, `claude-hostloop-plugins`, `WebsiteDataStore` and `ant-did` in Space Purify scan & cleanup."),
        ("PURIFY_BURNED_IP_ANTI_EVASION", all(("record_purify_event(" in exec_p, "check_burned_exit(" in read_prod(core_file("space_exit.rs")), "!purify.isMeasuredExitBurnedExact" in sheet_sw)), "Record burned IPs in space_purify_exec.rs, check them in space_exit.rs, and disable binding in SpacePurifySheet.swift when `isMeasuredExitBurnedExact`."),
        ("PURIFY_WARMUP_GUARD", all(("warmup_elapsed_hours(" in read_prod(core_file("usage_guard.rs")), has_all(vis_sw, "72 小时", "设备信息"))), "Keep `warmup_elapsed_hours` in core/src/runtime/usage_guard.rs and the 72h warmup + device telemetry reminder in SpacePurifyVisuals.swift."),
    )
    check_invariants(errors, checks, "Space purify invariant")


def _check_purify_safety_and_honesty(core_p: str, scan_p: str, exec_p: str, vis_sw: str, sheet_sw: str, errors: list[str]) -> None:
    if not has_all(core_p, "symlink_metadata(", "Component::ParentDir"):
        errors.append(fail("PURIFY_SYMLINK_SAFE_CONTAINMENT", "SafePurifyTarget lost symlink_metadata or ParentDir containment check.", "Validate symlink_metadata() and reject Component::ParentDir in core/src/spaces/space_purify.rs."))
    for name, body in (("space_purify_scan.rs", scan_p), ("space_purify_exec.rs", exec_p), ("space_purify_recovery.rs", read_text(core_file("space_purify_recovery.rs")))):
        if re.search(r"fs::remove_(dir_all|file|dir)\(", body):
            errors.append(fail("PURIFY_SYMLINK_SAFE_CONTAINMENT", f"{name} calls raw `fs::remove_*` bypassing SafePurifyTarget.", "Route every deletion through `SafePurifyTarget::resolve(allowed_roots, path)?.remove_safely()` to prevent symlink escape."))
    if "post_scan.tier1_items == 0 && post_scan.tier2_items == 0 && residuals.is_empty()" not in exec_p:
        errors.append(fail("PURIFY_ZERO_FAKE_VERIFICATION", "space_purify_exec.rs does not derive `verified_clean` from post-wipe forensic scan + empty residuals.", "Compute `verified_clean = post_scan.tier1_items == 0 && post_scan.tier2_items == 0 && residuals.is_empty()`."))
    env_struct = re.search(r"struct\s+EnvSecretWarning\s*\{(.*?)\n\}", core_p, re.S)
    if not env_struct or re.search(r"\b(value|secret|token|raw_line)\s*:", env_struct.group(1)):
        errors.append(fail("PURIFY_NO_SECRET_VALUE_LEAK", "EnvSecretWarning missing or captures secret values.", "Keep EnvSecretWarning restricted to file_label, var_name, and line_number only."))
    ui_all = vis_sw + "\n" + sheet_sw
    for forbidden in ("永不封号", "100% 防封", "保证不封", "彻底绕过风控"):
        if forbidden in ui_all:
            errors.append(fail("PURIFY_HONEST_BOUNDARY", f"Space Purify UI contains over-promising claim `{forbidden}`.", "Keep copy honest: Shield cleans local traces and rotates containers, while IP/payment/phone/email remain user-owned."))


def check_space_purify_contract(errors: list[str]) -> None:
    """L2 deterministic guardrails for Space Purify (hermetic, symlink-safe, zero-fake, honest boundary)."""
    core_p = read_prod(core_file("space_purify.rs"))
    scan_p = read_prod(core_file("space_purify_scan.rs"))
    exec_p = read_prod(core_file("space_purify_exec.rs"))
    vis_sw = read_text(app_file("SpacePurifyVisuals.swift"))
    sheet_sw = read_text(app_file("SpacePurifySheet.swift"))

    _check_purify_core_invariants(core_p, scan_p, exec_p, vis_sw, sheet_sw, errors)
    _check_purify_safety_and_honesty(core_p, scan_p, exec_p, vis_sw, sheet_sw, errors)
    for must in ("付款卡", "手机号", "邮箱", "出口 IP"):
        if must not in vis_sw:
            errors.append(fail("PURIFY_HONEST_BOUNDARY", f"SpacePurifyVisuals.swift is missing external boundary reminder `{must}`.", "Keep all 4 external risk factors (出口 IP, 付款卡, 手机号, 邮箱) visible in PurifyHonestChecklist."))
    for sw in swift_files():
        body = read_text(sw)
        for m in re.finditer(r"\.executePurify\(", body):
            if "onConfirm:" not in body[max(0, m.start() - 240):m.start()]:
                errors.append(fail("PURIFY_CONFIRM_BEFORE_EXECUTE", f"{sw.name} calls executePurify without PurifyConfirmDialog confirmation.", "Present PurifyConfirmDialog first and call executePurify only from its onConfirm closure."))
    if "WKWebsiteDataStore.default()" not in read_text(BROWSER_SOURCES_DIR / "AegisPurge.swift"):
        errors.append(fail("AEGIS_PURGE_WEBKIT_INIT", "browser/Sources/AegisPurge.swift calls WKWebsiteDataStore.remove(forIdentifier:) without initializing WKWebsiteDataStore.default() first.", "Touch `_ = WKWebsiteDataStore.default()` on @MainActor before `remove(forIdentifier:)` so WebKit2 initializes WTF::RunLoop::main() and never SIGSEGVs in headless mode."))
