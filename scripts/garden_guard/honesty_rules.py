"""Honesty & robustness rules from the v4.4 line-by-line review (zero-fake UI, no crash/hang paths)."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403


def _read(path) -> str:
    return path.read_text(encoding="utf-8") if path.exists() else ""


def check_review_honesty_and_robustness(errors: list[str]) -> None:
    src = ROOT / "core" / "src"

    # 1. The fraud-breakdown card must show the weights the core really uses.
    intel = _read(src / "purity_intel.rs")
    weights = {
        "scamalytics": re.search(r"Some\(s\) = scamalytics \{\s*entries\.push\(\(s\.min\(100\) as f64, ([0-9.]+)", intel),
        "proxycheck": re.search(r"Some\(s\) = proxycheck \{\s*entries\.push\(\(s\.min\(100\) as f64, ([0-9.]+)", intel),
        "ipquery": re.search(r"Some\(s\) = ipquery \{\s*entries\.push\(\(s\.min\(100\) as f64, ([0-9.]+)", intel),
        "ippure": re.search(r"Some\(s\) = ippure \{\s*entries\.push\(\(s\.min\(100\) as f64, ([0-9.]+)", intel),
    }
    card = _read(APP_SOURCES_DIR / "DashboardPuritySection.swift")
    for key, m in weights.items():
        if not m:
            errors.append(fail("FRAUD_WEIGHT_LABELS", f"Cannot find the {key} weight in purity_intel::fuse_fraud_scores.", "Keep `entries.push((s.min(100) as f64, <weight>, …))` per source."))
            continue
        pct = round(float(m.group(1)) * 100)
        if not re.search(rf'id: "{key}"[^\n]*weightLabel: "权重 {pct}%"', card):
            errors.append(fail("FRAUD_WEIGHT_LABELS", f"DashboardPuritySection shows a {key} weight other than the core's {pct}%.", "Label each source with the exact weight used by `fuse_fraud_scores`."))

    # 2. `/usr/bin/python3` is a CLT install-prompt shim on many Macs.
    vault = _read(src / "app_vault.rs")
    if "/usr/bin/python3" in vault and "developer_python_available()" not in vault:
        errors.append(fail("NO_PYTHON_SHIM_PROMPT", "app_vault.rs runs /usr/bin/python3 without checking the Command Line Tools exist.", "Gate it with `developer_python_available()` (xcode-select -p)."))

    # 3. Text-field ports must never trap in an integer conversion.
    for f in swift_files():
        if re.search(r"Int32\(\s*port\b", f.read_text(encoding="utf-8")):
            errors.append(fail("NO_TRAPPING_PORT_CAST", f"{f.name} converts a user port with Int32(port…), which traps on huge input.", "Range-check 1...65535 before converting."))

    # 4. The CLI fallback may never block its caller forever, nor return a killed child's output.
    bridge = _read(APP_SOURCES_DIR / "RustCoreBridge.swift")
    if "timeout: TimeInterval" not in bridge or "terminationReason == .exit" not in bridge:
        errors.append(fail("CORE_CLI_TIMEOUT", "RustCoreBridge.runCore has no watchdog timeout.", "Terminate the child after `timeout` and return nil unless it exited normally."))

    # 5. Unknown exit time zone is never a green tick.
    for f in swift_files():
        if "timezone_aligned ?? true" in f.read_text(encoding="utf-8"):
            errors.append(fail("TZ_UNKNOWN_NOT_GREEN", f"{f.name} treats a missing purity report as an aligned time zone.", "Use `ip_timezone != nil && timezone_aligned`, and show 待确认 otherwise."))

    # 6. A clean ECS subnet alone never proves where the resolver is.
    if "(None, _) => None" not in _read(src / "dns_leak.rs"):
        errors.append(fail("ECS_ONLY_NOT_VERIFIED", "dns_leak.rs reports resolver geography from an ECS-only answer.", "Leave `geo` empty unless the resolver itself was seen (a leaking ECS subnet is still a leak)."))

    # 7. Aegis privacy count: WebRTC counts only after the in-engine self test.
    engine = _read(BROWSER_SOURCES_DIR / "AegisEngine.swift")
    count = engine[engine.find("var activeShieldCount"):engine.find("func isCoherent")]
    if "webrtcVerifiedOff" not in count or re.search(r"^\s*webrtcDisabled,", count, re.M):
        errors.append(fail("AEGIS_WEBRTC_VERIFIED", "Aegis counts WebRTC as off because a selector exists.", "Count `webrtcVerifiedOff` (self test saw no RTCPeerConnection)."))

    # 8. Aegis must not save a profile's store before its file was read (would wipe history).
    store = _read(BROWSER_SOURCES_DIR / "AegisStore.swift")
    save = store[store.find("private func scheduleSave"):]
    if "loadedProfileID == profileID" not in save[:400]:
        errors.append(fail("AEGIS_STORE_LOAD_BEFORE_SAVE", "AegisStore can save before the profile's store.json finished loading.", "Hold saves until `finishLoad` merged the file (`loadedProfileID == profileID`)."))

    # 10. Half-awake / partial-channel purity resilience: never conflate unreachable TUN with -40
    # IP drift, retry failed partial legs once in-audit, and never cache incomplete wake-blip intel.
    score_rs = _read(src / "purity_score.rs")
    purity_rs = _read(src / "purity.rs")
    if 's.tun_ip == "无法连通"' not in score_rs or "系统全局通道暂未连通" not in score_rs:
        errors.append(fail("PURITY_HALF_AWAKE_RESILIENCE", "purity_score.rs conflates an unreachable TUN probe with -40 IP drift.", "Score `claude_edge_match && !dual_channel_match && tun_ip == \"无法连通\"` as a warn capped below S, reserving -40 critical for confirmed IP mismatches."))
    if "needs_partial_recovery(" not in purity_rs or "is_phase2_cacheable(" not in purity_rs or "fn is_phase2_cacheable(" not in intel:
        errors.append(fail("PURITY_HALF_AWAKE_RESILIENCE", "purity.rs / purity_intel.rs lost partial-channel recovery retry or Phase-2 cache completeness gating.", "Keep `needs_partial_recovery` retry in core/src/purity.rs and `is_phase2_cacheable` (geo + multi-source fraud hits) in core/src/purity_intel.rs."))

    # 11. Background purity timer must respect wake-settling grace, and safe live telemetry must
    # reconcile stale degraded purity reports automatically.
    vm_sw = _read(APP_SOURCES_DIR / "ShieldViewModel.swift")
    net_sw = _read(APP_SOURCES_DIR / "ShieldNetworkState.swift")
    if "handleScheduledPurityTick()" not in vm_sw or "reconcileStalePurityIfNeeded(for:" not in vm_sw:
        errors.append(fail("PURITY_WAKE_GRACE_AND_RECOVERY", "ShieldViewModel.swift fires purityTimer ungated on wake or never reconciles stale degraded purity reports.", "Route `purityTimer` through `handleScheduledPurityTick()` and call `reconcileStalePurityIfNeeded(for:)` when live telemetry is safe."))
    if "func handleScheduledPurityTick()" not in net_sw or "isInNetworkGrace" not in net_sw[net_sw.find("func handleScheduledPurityTick()"):] or "needsRecoveryRefresh(against:" not in net_sw:
        errors.append(fail("PURITY_WAKE_GRACE_AND_RECOVERY", "ShieldNetworkState.swift lost wake-grace deferral or stale purity auto-recovery.", "Defer scheduled purity ticks while `!isPathSatisfied || isInNetworkGrace` and reconcile via `needsRecoveryRefresh(against:)` with rate limiting."))

    # 12. Never invoke LaunchServices (`openApplication` / `/usr/bin/open -a`) to focus hidden vault Claude.app
    # (triggers macOS Finder "应用程序“Claude”已不能再打开。" alert and risks cold-launching without proxy flags).
    vm_act = _read(APP_SOURCES_DIR / "ShieldViewModelActions.swift")
    focus_body = "\n".join(
        line for line in vm_act[vm_act.find("func focusClaudeDesktop()"):vm_act.find("func evaluateLaunchGuardContext()")].splitlines()
        if not line.lstrip().startswith("//")
    )
    guard_rs = _read(src / "guard.rs")
    spawn_body = "\n".join(
        line for line in guard_rs[guard_rs.find("pub fn spawn_hardened_claude_desktop"):].splitlines()
        if not line.lstrip().startswith("//")
    )
    if "openApplication(" in focus_body or '"/usr/bin/open"' in spawn_body or '"recent-apps"' not in vault:
        errors.append(fail("NO_LAUNCHSERVICES_VAULT_FOCUS", "Claude Desktop focus still calls LaunchServices on hidden vault Claude.app or app_vault.rs skips Dock recent-apps.", "Activate running Claude Desktop via NSRunningApplication PID only (never openApplication / /usr/bin/open -a) and clean both persistent-apps and recent-apps in app_vault.rs."))
    if (
        "kAEReopenApplication" not in focus_body
        or "typeKernelProcessID" not in focus_body
        or ".activateAllWindows" not in focus_body
    ):
        errors.append(fail("CLAUDE_FOCUS_REOPENS_FROM_DOCK", "focusClaudeDesktop() must send a PID-targeted kAEReopenApplication (aevt/rapp) event and activate with .activateAllWindows so Dock-minimized or closed Claude windows restore to the front.", "Send kAEReopenApplication to typeKernelProcessID via AESendMessage and call activate(options: .activateAllWindows) after yieldActivation before closing popovers."))

    # 13. Four-shell unified Aegis Settings contract (UI language independent from locked en-US web engine).
    settings_shells = (
        ("macOS", BROWSER_SOURCES_DIR / "AegisSettings.swift"),
        ("Windows", ROOT / "windows" / "aegis" / "src" / "settings_ui.rs"),
        ("Android", ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "aegis" / "AegisSettings.kt"),
        ("iOS", ROOT / "mobile" / "ios" / "ClaudeShieldMobile" / "Aegis" / "AegisSettings.swift"),
    )
    for platform, path in settings_shells:
        body = _read(path)
        if not body or '"zh-CN"' not in body or '"en"' not in body or "English (US)" not in body:
            errors.append(fail("AEGIS_FOUR_SHELL_SETTINGS_CONTRACT", f"{platform} Aegis settings ({path.relative_to(ROOT)}) missing unified zh-CN/en language contract or English (US) engine-lock notice.", "Keep all four Aegis shells aligned on zh-CN/en UI language with locked English (US) web engine notice."))
        if re.search(r'defaults\.set\([^)]*"Apple(Languages|Locale)"', body):
            errors.append(fail("AEGIS_SETTINGS_NEVER_UNLOCKS_ENGINE", f"{platform} Aegis settings mutates AppleLanguages/AppleLocale.", "Store UI language in a dedicated Aegis key; never touch engine locale pins."))


def check_space_purify_contract(errors: list[str]) -> None:
    """L2 deterministic guardrails for Space Purify (hermetic, symlink-safe, zero-fake, honest boundary)."""
    src = ROOT / "core" / "src"
    core_p = _read(src / "space_purify.rs").split("#[cfg(test)]", 1)[0]
    scan_p = _read(src / "space_purify_scan.rs").split("#[cfg(test)]", 1)[0]
    exec_p = _read(src / "space_purify_exec.rs").split("#[cfg(test)]", 1)[0]
    vis_sw = _read(APP_SOURCES_DIR / "SpacePurifyVisuals.swift")
    sheet_sw = _read(APP_SOURCES_DIR / "SpacePurifySheet.swift")

    # 1. Hermeticity: Keychain / process quiescence / headless Aegis purge MUST check is_real_home(cfg).
    if "is_real_home(cfg)" not in scan_p or "is_real_home(cfg)" not in exec_p:
        errors.append(fail("PURIFY_HERMETIC_REAL_HOME", "space_purify_scan.rs or space_purify_exec.rs lacks `is_real_home(cfg)` guards.", "Gate Keychain, process kill, and Aegis --purge-store behind `aegis_install::is_real_home(cfg)` so tests stay hermetic."))

    # 1b. Backup, IDE, Claude-3p, deep cache & WebKit coverage: Space Purify must scan and wipe all leaked surfaces.
    for helper in ("claude_json_backup_paths", "primary_cli_aux_paths", "scoped_cli_cache_entries"):
        if helper not in scan_p or helper not in exec_p:
            errors.append(fail("PURIFY_BACKUP_AND_IDE_COVERAGE", f"space_purify_scan.rs or space_purify_exec.rs lost `{helper}`.", f"Wire `{helper}` into both scan and SafePurifyTarget execution so auto-backups, IDE traces and per-space caches are never left behind."))
    for needle in ("Claude-3p", "claude-hostloop-plugins", "WebsiteDataStore", "ant-did"):
        if needle not in scan_p:
            errors.append(fail("PURIFY_DEEP_CACHE_AND_3P_COVERAGE", f"space_purify_scan.rs lost `{needle}` coverage.", f"Keep `{needle}` in Space Purify scan & cleanup so historical Desktop/WebKit/device traces are wiped."))

    # 1c. Anti-Ban-Evasion & 72h New-Account Warmup Guard (distilled from real re-ban post-mortems).
    exit_rs = _read(src / "space_exit.rs").split("#[cfg(test)]", 1)[0]
    usage_rs = _read(src / "usage_guard.rs").split("#[cfg(test)]", 1)[0]
    if "record_purify_event(" not in exec_p or "check_burned_exit(" not in exit_rs or "!purify.isMeasuredExitBurnedExact" not in sheet_sw:
        errors.append(fail("PURIFY_BURNED_IP_ANTI_EVASION", "Burned-IP /24 ledger or exact-reuse block is missing.", "Record burned IPs in space_purify_exec.rs, check them in space_exit.rs, and disable binding in SpacePurifySheet.swift when `isMeasuredExitBurnedExact`."))
    if "warmup_elapsed_hours(" not in usage_rs or "72 小时" not in vis_sw or "设备信息" not in vis_sw:
        errors.append(fail("PURIFY_WARMUP_GUARD", "72-hour new-account warmup guard or UI reminder is missing.", "Keep `warmup_elapsed_hours` in core/src/usage_guard.rs and the 72h warmup + device telemetry reminder in SpacePurifyVisuals.swift."))

    # 2. Symlink-safe path jail: business logic must ONLY delete via SafePurifyTarget (never raw remove_dir_all/remove_file).
    if "symlink_metadata(" not in core_p or "Component::ParentDir" not in core_p:
        errors.append(fail("PURIFY_SYMLINK_SAFE_CONTAINMENT", "SafePurifyTarget lost symlink_metadata or ParentDir containment check.", "Validate symlink_metadata() and reject Component::ParentDir in core/src/space_purify.rs."))
    for name, body in (("space_purify_scan.rs", scan_p), ("space_purify_exec.rs", exec_p)):
        if re.search(r"fs::remove_(dir_all|file|dir)\(", body):
            errors.append(fail("PURIFY_SYMLINK_SAFE_CONTAINMENT", f"{name} calls raw `fs::remove_*` bypassing SafePurifyTarget.", "Route every deletion through `SafePurifyTarget::resolve(allowed_roots, path)?.remove_safely()` to prevent symlink escape."))

    # 3. Zero-fake verification: verified_clean must be derived from post_scan + residuals.is_empty().
    if "post_scan.tier1_items == 0 && post_scan.tier2_items == 0 && residuals.is_empty()" not in exec_p:
        errors.append(fail("PURIFY_ZERO_FAKE_VERIFICATION", "space_purify_exec.rs does not derive `verified_clean` from post-wipe forensic scan + empty residuals.", "Compute `verified_clean = post_scan.tier1_items == 0 && post_scan.tier2_items == 0 && residuals.is_empty()`."))

    # 4. Privacy: EnvSecretWarning must NEVER store or serialize secret values.
    env_struct = re.search(r"struct\s+EnvSecretWarning\s*\{(.*?)\n\}", core_p, re.S)
    if not env_struct or re.search(r"\b(value|secret|token|raw_line)\s*:", env_struct.group(1)):
        errors.append(fail("PURIFY_NO_SECRET_VALUE_LEAK", "EnvSecretWarning missing or captures secret values.", "Keep EnvSecretWarning restricted to file_label, var_name, and line_number only."))

    # 5. Honesty: never promise ban immunity; keep external 4-item boundary reminders visible.
    ui_all = vis_sw + "\n" + sheet_sw
    for forbidden in ("永不封号", "100% 防封", "保证不封", "彻底绕过风控"):
        if forbidden in ui_all:
            errors.append(fail("PURIFY_HONEST_BOUNDARY", f"Space Purify UI contains over-promising claim `{forbidden}`.", "Keep copy honest: Shield cleans local traces and rotates containers, while IP/payment/phone/email remain user-owned."))
    for must in ("付款卡", "手机号", "邮箱", "出口 IP"):
        if must not in vis_sw:
            errors.append(fail("PURIFY_HONEST_BOUNDARY", f"SpacePurifyVisuals.swift is missing external boundary reminder `{must}`.", "Keep all 4 external risk factors (出口 IP, 付款卡, 手机号, 邮箱) visible in PurifyHonestChecklist."))

    # 5b. Purify wipes every sign-in of the space: each UI call must sit inside PurifyConfirmDialog's onConfirm.
    for sw in sorted(APP_SOURCES_DIR.glob("*.swift")):
        body = _read(sw)
        for m in re.finditer(r"\.executePurify\(", body):
            if "onConfirm:" not in body[max(0, m.start() - 240):m.start()]:
                errors.append(fail("PURIFY_CONFIRM_BEFORE_EXECUTE", f"{sw.name} calls executePurify without PurifyConfirmDialog confirmation.", "Present PurifyConfirmDialog first and call executePurify only from its onConfirm closure."))

    # 6. WebKit2 RunLoop initialization before headless `WKWebsiteDataStore.remove(forIdentifier:)`.
    purge_sw = _read(BROWSER_SOURCES_DIR / "AegisPurge.swift")
    if "WKWebsiteDataStore.default()" not in purge_sw:
        errors.append(fail("AEGIS_PURGE_WEBKIT_INIT", "browser/Sources/AegisPurge.swift calls WKWebsiteDataStore.remove(forIdentifier:) without initializing WKWebsiteDataStore.default() first.", "Touch `_ = WKWebsiteDataStore.default()` on @MainActor before `remove(forIdentifier:)` so WebKit2 initializes WTF::RunLoop::main() and never SIGSEGVs in headless mode."))
