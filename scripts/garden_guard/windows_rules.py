"""Windows v1 deterministic L2/L3 guardrails (DTO 3-way parity, WFP zero-fake, Aegis WebView2, BoardUI tokens)."""

from __future__ import annotations

import pathlib
import re

from .common import *  # noqa: F401,F403

WIN_ROOT = ROOT / "windows"
WIN_FW_DIR = WIN_ROOT / "firewall-svc" / "src"
WIN_AEGIS_DIR = WIN_ROOT / "aegis" / "src"
WIN_APP_SRC = WIN_ROOT / "app" / "src"
WIN_INSTALLER_DIR = WIN_ROOT / "installer"

TS_DTO_NAMES: tuple[str, ...] = (
    "ChannelProbe",
    "ApiLatencyMetrics",
    "LocalDefenseAudit",
    "LaunchDesktopOutcome",
    "KillOutcome",
    "TelemetryJson",
    "RiskFactor",
    "DnsProbeInfo",
    "PurityReport",
    "PatrolReport",
    "DetectResult",
    "SetupReport",
    "UninstallReport",
    "GateJson",
    "GateAuditEntry",
    "ProxyGateStatus",
    "PfGuardStatus",
    "AegisIdentity",
    "AegisStatus",
    "AegisLaunchOutcome",
    "ProtectionReport",
    "IdentityProfile",
    "ProfileStoreSnapshot",
    "ProfileActionOutcome",
    "SpaceSwitchOutcome",
    "SpaceSwitchInflight",
    "SpaceExitMeasurement",
    "ShieldEvent",
    "ShieldEventsWeeklySummary",
    "PhoneCheckSession",
    "PhoneCheckResult",
    "PhoneCheckItem",
    "RiskLevel",
    "NodeSwitchPlan",
    "NodeSwitchOutcome",
    "NodeSwitchInflight",
    "MihomoResponse",
    "PurifyItem",
    "PurifyCategoryReport",
    "EnvSecretWarning",
    "PurifyScanReport",
    "PurifyStepResult",
    "PurifyResidual",
    "PurifyExecutionReport",
)


def _parse_ts_interface_fields(ts_src: str, name: str) -> list[str]:
    m = re.search(rf"export\s+interface\s+{re.escape(name)}\b[^{{]*\{{(.*?)\n\}}", ts_src, re.S)
    if not m:
        return []
    return re.findall(r"^\s*([a-zA-Z_][a-zA-Z0-9_]*)\??\s*:", m.group(1), re.M)


def _check_ts_dto_pairs(all_rust: str, ts_text: str, errors: list[str]) -> None:
    for name in TS_DTO_NAMES:
        r_fields = set(parse_rust_struct_fields(all_rust, name))
        t_fields = set(_parse_ts_interface_fields(ts_text, name))
        if not r_fields or not t_fields:
            errors.append(fail("RUST_TS_DTO_PARITY", f"Missing DTO pair Rust `{name}` ({len(r_fields)}) / TS `{name}` ({len(t_fields)}).", "Keep all 44 core DTO interfaces declared in windows/app/src/types/core.ts."))
            continue
        missing, extra = sorted(r_fields - t_fields), sorted(t_fields - r_fields)
        if missing or extra:
            errors.append(fail("RUST_TS_DTO_PARITY", f"DTO drift between Rust `{name}` and TS `{name}`: missing_in_ts={missing}, extra_in_ts={extra}.", "Sync Rust Serialize structs and windows/app/src/types/core.ts fields 1:1."))


def _check_ts_scale_and_helpers(all_rust: str, errors: list[str]) -> None:
    consts_ts = read_text(WIN_APP_SRC / "types" / "constants.ts")
    helpers_ts = read_text(WIN_APP_SRC / "types" / "helpers.ts")
    rust_regions_m = re.search(r"BLOCKED_CLAUDE_REGIONS\s*:\s*&\[&str\]\s*=\s*&\[([^\]]+)\]", all_rust, re.S)
    ts_regions_m = re.search(r"BLOCKED_CLAUDE_REGIONS\s*=\s*\[([^\]]+)\]", consts_ts, re.S)
    if rust_regions_m and ts_regions_m:
        r_regs = set(re.findall(r'"([A-Z]{2})"', rust_regions_m.group(1)))
        t_regs = set(re.findall(r'"([A-Z]{2})"', ts_regions_m.group(1)))
        if r_regs != t_regs:
            errors.append(fail("WIN_BLOCKED_REGIONS_PARITY", f"Blocked regions drift: Rust={sorted(r_regs)} vs TS={sorted(t_regs)}.", "Keep BLOCKED_CLAUDE_REGIONS identical in core/src/purity/purity_score.rs and windows/app/src/types/constants.ts."))

    rl_rs = read_text(core_file("risk_level.rs"))
    for grade in ("S", "A", "B", "C"):
        r_m = re.search(rf"GRADE_{grade}_MIN:\s*u8\s*=\s*(\d+)", rl_rs)
        t_m = re.search(rf"\b{grade}\s*:\s*(\d+)", consts_ts)
        if not r_m or not t_m or r_m.group(1) != t_m.group(1):
            errors.append(fail("WIN_RISK_SCALE_PARITY", f"Risk grade {grade} threshold differs between core/src/purity/risk_level.rs and windows/app/src/types/constants.ts.", "Match RISK_GRADE_THRESHOLDS in windows/app/src/types/constants.ts to Rust GRADE_*_MIN."))

    if not has_all(helpers_ts, "dns_proxy?.geo", "dns_tun?.geo"):
        errors.append(fail("WIN_DNS_VERIFIED_BOTH_CHANNELS", "windows/app/src/types/helpers.ts::isDnsVerified must require BOTH dns_proxy.geo and dns_tun.geo.", "Require both Proxy and TUN resolver geo before reporting DNS verified."))
    if "report.ip_timezone != null && report.timezone_aligned" not in helpers_ts:
        errors.append(fail("WIN_TZ_UNKNOWN_NOT_GREEN", "windows/app/src/types/helpers.ts::isTimezoneVerified does not reject null ip_timezone.", "Require `report.ip_timezone != null && report.timezone_aligned` so unknown timezone is never green."))


def check_rust_ts_dto_and_scale_parity(errors: list[str]) -> None:
    core_ts = WIN_APP_SRC / "types" / "core.ts"
    if not core_ts.exists():
        return
    all_rust = "\n".join(read_text(p) for p in sorted((ROOT / "core" / "src").rglob("*.rs")))
    _check_ts_dto_pairs(all_rust, read_text(core_ts), errors)
    _check_ts_scale_and_helpers(all_rust, errors)


def _check_windows_wfp_invariants(errors: list[str]) -> None:
    if not WIN_FW_DIR.exists():
        return
    proto, engine, rules = read_text(WIN_FW_DIR / "protocol.rs"), read_text(WIN_FW_DIR / "wfp_engine.rs"), read_text(WIN_FW_DIR / "wfp_rules.rs")
    proc_win = read_text(ROOT / "core" / "src" / "platform" / "windows" / "proc_win.rs")
    checks = (
        ("WIN_WFP_STRICT_PROTOCOL", has_all(proto, "deny_unknown_fields", "expected == matched && matched == enumerated"), "Keep #[serde(deny_unknown_fields)] and strict live-enumeration proof in windows/firewall-svc/src/protocol.rs."),
        ("WIN_WFP_TRANSACTIONAL_LIVE_ENUM", has_all(engine, "FwpmTransactionBegin0", "FwpmTransactionAbort0", "FwpmFilterEnum0", "layerKey: layer_key"), "Keep atomic WFP transactions, live BFE filter enumeration, and explicit layerKey on FWPM_FILTER_ENUM_TEMPLATE0 (avoid FWP_E_LAYER_NOT_FOUND 0x80320004)."),
        ("WIN_WFP_BLOCK_BEFORE_TUN", has_all(rules, "add(13, false, true", "add(10, false, false", "add(8, true, false", "DOH_RESOLVER_IPV4"), "Keep IPv6 (weight 13), QUIC/WebRTC (weight 10) above TUN (weight 8), and physical-NIC DoH blocks (DOH_RESOLVER_IPV4) in wfp_rules.rs."),
        ("WIN_PROC_REAL_ENV_AUDIT", "audit_proxy_env_entries_ports" in proc_win, "Verify Windows CLI/Desktop proxy env via PEB + shared `audit_proxy_env_entries_ports` in core/src/platform/windows/proc_win.rs."),
    )
    check_invariants(errors, checks, "Windows WFP invariant")


def _check_windows_aegis_invariants(errors: list[str]) -> None:
    if not WIN_AEGIS_DIR.exists():
        return
    eng, self_t, store, purge = (read_text(WIN_AEGIS_DIR / f) for f in ("engine.rs", "self_test.rs", "store.rs", "purge.rs"))
    prod_all = "\n".join(read_prod(p) for p in sorted(WIN_AEGIS_DIR.glob("*.rs")))
    for forbidden_shim in ("delete window.RTCPeerConnection", "Object.defineProperty(Date", "Intl.DateTimeFormat.prototype"):
        if forbidden_shim in prod_all:
            errors.append(fail("WIN_AEGIS_NO_JS_SHIMS", f"Found forbidden JS anti-detect shim `{forbidden_shim}` in windows/aegis/src/.", "Use native WebView2 CDP Emulation.setTimezoneOverride and --force-webrtc-ip-handling-policy=disable_non_proxied_udp only."))
    checks = (
        ("WIN_AEGIS_NATIVE_PINS", has_all(eng, "Emulation.setTimezoneOverride", "Target.setAutoAttach", "disable_non_proxied_udp", "--disable-quic", "SetLanguage"), "Keep native CDP timezone, auto-attach, language pin, disable-quic, and WebRTC policy in windows/aegis/src/engine.rs."),
        ("WIN_AEGIS_HONEST_SELF_TEST", has_all(self_t, "webrtc_verified_safe", "timezone_verified", "local_port_scan_verified"), "Derive active_shield_count strictly from completed observational self-test results in windows/aegis/src/self_test.rs."),
        ("WIN_AEGIS_LOAD_BEFORE_SAVE", "loaded_profile_id" in store, "Guard store persistence with loaded_profile_id == profile_id in windows/aegis/src/store.rs."),
        ("WIN_AEGIS_SAFE_PURGE", has_all(purge, "is_canonical_uuid", "ParentDir", "REPARSE_POINT"), "Enforce canonical UUID, ParentDir rejection, and NTFS reparse-point safety in windows/aegis/src/purge.rs."),
        ("WIN_AEGIS_PRIVATE_FAIL_CLOSED", has_all(eng, "SetIsInPrivateModeEnabled(true)", "build_private(") and "is_safe_ephemeral_tag" in purge and "set_read_only" in store and "共用出口 IP" in read_text(WIN_AEGIS_DIR / "chrome_ui.rs"), "Keep Windows Aegis Private Window fail-closed (WebView2 InPrivate + jailed ephemeral UDF + read-only store + honest shared-IP notice)."),
    )
    check_invariants(errors, checks, "Windows Aegis invariant")


def check_windows_wfp_and_aegis_invariants(errors: list[str]) -> None:
    _check_windows_wfp_invariants(errors)
    _check_windows_aegis_invariants(errors)


_WIN_MARKERS_RE = re.compile(r"\b(TODO|FIXME|HACK|XXX)\b")
_WIN_ANY_RE = re.compile(r":\s*any\b|\bas\s+any\b|@ts-ignore|@ts-expect-error")
_WIN_RAW_COLOR_RE = re.compile(r"#[0-9a-fA-F]{3,8}\b|rgba?\s*\(")
_WIN_RAW_Z_RE = re.compile(r"\bz-index\s*:\s*\d+\b|\bz-\[\d+\]")
_WIN_BANNED_COPY = ("永不封号", "100% 防封", "保证不封", "彻底绕过风控", "不会封号", "绝不封号", "99% 安全", "100% 安全")


def _scan_windows_frontend_line(rel: str, idx: int, line: str, is_test: bool, is_tokens: bool, errors: list[str]) -> None:
    if _WIN_MARKERS_RE.search(line):
        errors.append(fail("WIN_NO_STALE_MARKER", f"Stale marker at {rel}:{idx}: {line.strip()}", "Resolve and remove stale marker."))
    if is_test:
        return
    if _WIN_ANY_RE.search(line):
        errors.append(fail("WIN_STRICT_TS", f"Forbidden TS escape hatch at {rel}:{idx}: {line.strip()}", "Use strict TypeScript types without `any` or `@ts-ignore`."))
    if not is_tokens:
        if _WIN_RAW_COLOR_RE.search(line):
            errors.append(fail("WIN_SEMANTIC_COLORS", f"Raw color literal at {rel}:{idx}: {line.strip()}", "Use semantic CSS variables from windows/app/src/styles/tokens.css."))
        if _WIN_RAW_Z_RE.search(line):
            errors.append(fail("WIN_SEMANTIC_Z_INDEX", f"Raw z-index at {rel}:{idx}: {line.strip()}", "Use semantic --z-* variables from windows/app/src/styles/tokens.css."))
    hit = next((phrase for phrase in _WIN_BANNED_COPY if phrase in line), None)
    if hit:
        errors.append(fail("WIN_HONEST_COPY", f"Over-promising claim `{hit}` at {rel}:{idx}.", "Judge only the network/runtime layer; never promise ban immunity."))


def _check_windows_frontend_file(path: pathlib.Path, errors: list[str]) -> None:
    rel = path.relative_to(ROOT).as_posix()
    lines = read_text(path).splitlines()
    if len(lines) > DEFAULT_MAX_LINES:
        errors.append(fail("WIN_FILE_LINE_RATCHET", f"{rel} has {len(lines)} lines (ceiling: {DEFAULT_MAX_LINES}).", "Split into cohesive modules <= 800 lines."))
    is_test = "/test/" in rel or rel.endswith((".test.ts", ".test.tsx"))
    is_tokens = rel.endswith("src/styles/tokens.css")
    for idx, line in enumerate(lines, start=1):
        _scan_windows_frontend_line(rel, idx, line, is_test, is_tokens, errors)


def _check_windows_frontend(errors: list[str]) -> None:
    if not WIN_APP_SRC.exists():
        return
    dir_counts: dict[pathlib.Path, int] = {}
    for path in sorted(WIN_APP_SRC.rglob("*")):
        if not path.is_file() or path.suffix not in {".ts", ".tsx", ".css"}:
            continue
        dir_counts[path.parent] = dir_counts.get(path.parent, 0) + 1
        _check_windows_frontend_file(path, errors)
    for d, count in sorted(dir_counts.items()):
        if count > 20:
            errors.append(fail("WIN_DIR_BUDGET", f"{d.relative_to(ROOT)} has {count} files (ceiling: 20).", "Group modules into cohesive subdirectories (<= 20 files/dir)."))
    purify_vis = read_text(WIN_APP_SRC / "components" / "modals" / "SpacePurifyVisuals.tsx")
    for must in ("出口 IP", "付款卡", "手机号", "邮箱"):
        if must not in purify_vis:
            errors.append(fail("WIN_PURIFY_HONEST_BOUNDARY", f"SpacePurifyVisuals.tsx missing external risk reminder `{must}`.", "Keep all 4 user-owned risk factors visible."))


def _check_windows_installer(errors: list[str]) -> None:
    if not WIN_INSTALLER_DIR.exists():
        return
    nsi, ps1 = read_text(WIN_INSTALLER_DIR / "claude-shield.nsi"), read_text(WIN_INSTALLER_DIR / "build-release.ps1")
    checks = (
        ("WIN_INSTALLER_CLEAN_UNINSTALL", "--uninstall-service" in nsi, "Remove WFP filters and ClaudeShieldFirewall service before deleting binaries."),
        ("WIN_INSTALLER_BACKSLASH_PATHS", "${STAGING_DIR}/" not in nsi, "Use backslashes (`${STAGING_DIR}\\...`) in File and !if /FileExists directives."),
        ("WIN_INSTALLER_NO_HEX_STRCMP", not re.search(r"[!=]=\s*0x[0-9a-fA-F]+", nsi), "Use numeric `=` / `<>` against decimal constants (e.g. `${If} $0 <> 16`)."),
        ("WIN_INSTALLER_SIZE_BUDGET", has_all(ps1, "perf/budget.json", "windows_setup_max_mib"), "Fail build if Setup.exe exceeds perf/budget.json windows_setup_max_mib."),
        ("WIN_INSTALLER_SIGN_AND_CHECKSUM", "SHA256SUMS" in ps1 and "signtool" in ps1.lower(), "Keep fail-closed optional Authenticode signing and final SHA256SUMS output."),
    )
    check_invariants(errors, checks, "Windows installer invariant")


def _check_windows_tauri_core(tauri_src: pathlib.Path, errors: list[str]) -> None:
    tauri_ts = read_text(WIN_APP_SRC / "bridge" / "tauri.ts")
    invoked = set(re.findall(r'invoke(?:<[^>]+>)?\(\s*"([a-z0-9_]+)"', tauri_ts))
    m_handlers = re.search(r"tauri::generate_handler!\[(.*?)\]", read_text(tauri_src / "main.rs"), re.S)
    registered = {tok.strip().split("::")[-1] for tok in m_handlers.group(1).split(",") if tok.strip()} if m_handlers else set()
    missing_cmds = sorted(invoked - registered)
    if missing_cmds:
        errors.append(fail("WIN_TAURI_COMMAND_PARITY", f"Tauri frontend invokes unregistered commands: {missing_cmds}.", "Register every command from windows/app/src/bridge/tauri.ts in windows/app/src-tauri/src/main.rs."))
    if not has_all(read_text(tauri_src / "updater.rs"), "Sha256", "https_only(true)"):
        errors.append(fail("WIN_UPDATER_SHA256_HTTPS", "windows/app/src-tauri/src/updater.rs lost HTTPS-only or SHA-256 verification.", "Keep strict HTTPS-only GitHub host allowlist and fail-closed SHA-256 digest verification."))
    if "window.destroy()" not in read_text(tauri_src / "windows_mgr.rs"):
        errors.append(fail("WIN_IDLE_MEMORY_RECLAIM", "windows/app/src-tauri/src/windows_mgr.rs no longer destroys hidden WebViews to keep idle RAM <= 30 MB.", "Destroy closed/hidden WebView windows so tray idle memory stays minimal."))


def _check_windows_parity_matrix(tauri_src: pathlib.Path, errors: list[str]) -> None:
    win_plat = ROOT / "core" / "src" / "platform" / "windows"
    updater_rs, watchers_rs = read_text(tauri_src / "updater.rs"), read_text(tauri_src / "watchers.rs")
    win_updater_ts = read_text(WIN_APP_SRC / "state" / "useAppUpdater.ts")
    win_guard_rs, win_aegis_tabs = read_text(win_plat / "guard_win.rs"), read_text(WIN_AEGIS_DIR / "win_tabs.rs")
    smoke_rs, eng_rs = read_text(WIN_AEGIS_DIR / "win_smoke.rs"), read_text(WIN_AEGIS_DIR / "engine.rs")
    console_tsx = read_text(WIN_APP_SRC / "components" / "console" / "DashboardConsoleView.tsx")
    radar_tsx = read_text(WIN_APP_SRC / "components" / "console" / "DashboardRadarSection.tsx")

    parity_checks = (
        ("WIN_UPDATER_PARITY", all((has_all(updater_rs, "fn parse_release_notes(", "fn checksum_candidates(", "fn safe_version(", "Duration::from_secs(180)"), has_all(win_updater_ts, "checkForUpdatesIfStale", "lastUpdateCheckAt", "system-woke", "UP_TO_DATE_RESET_MS"))), "Keep structured release highlights, canonical checksum fallback, 180s download timeout, and 6h/wake/reconnect auto-check cadence in Windows updater."),
        ("WIN_GATE_AND_USAGE_PARITY", all((has_all(watchers_rs, '"open_auto"', '"system-woke"'), has_all(win_guard_rs, "crate::usage_guard::evaluate", "restore_desktop_window"))), "Keep `open_auto` reopen guard, wake/reconnect events, Usage Guard audit, and protected desktop window restore on Windows."),
        ("WIN_AEGIS_PENDING_URL_HARDENING", has_all(win_aegis_tabs, "should_defer_pending_url", "pending_is_user_initiated", "private_downloads"), "Reject private/loopback deferred pending URLs and track private downloads eagerly in windows/aegis/src/win_tabs.rs."),
        ("WIN_GATE_SPAWN_NO_INHERIT", all(("CreateProcessW" in read_text(win_plat / "ipc_win.rs"), "spawn_gate_daemon_detached" in read_text(core_file("gate_ipc.rs")))), "Spawn Windows gate-daemon via CreateProcessW with bInheritHandles=0 so piped callers (Aegis.exe / PowerShell) never deadlock waiting for EOF."),
        ("WIN_GATE_AND_AEGIS_AUTO_RECOVERY", all(('matches!(status.mode.as_str(), "tripped_drift" | "frozen_sleep")' in watchers_rs, 'Some("ip_drift" |' not in watchers_rs, "watchers::kick" in read_text(tauri_src / "commands" / "spaces.rs"), "ensure_gate_open_after_verified_exit" in read_text(tauri_src / "commands" / "telemetry.rs"), has_all(win_aegis_tabs, 'control_gate("open_auto"', "can_auto_reopen_gate", "tick_recovery"))), "Lift all automatic `tripped_drift`/`frozen_sleep` cuts (incl. `space_purify_done`) via `open_auto` in Windows radar (no narrow reason allowlist), wake radar after space purify/upsert, reopen on desktop launch, and auto-recover in Aegis without reopening `paused`."),
        ("WIN_AEGIS_SELF_TEST_HTTPS_ORIGIN", all(("https://aegis.invalid/__aegis_self_test" in smoke_rs, "NavigateToString" not in smoke_rs, has_all(eng_rs, "Target.attachedToTarget", "CallDevToolsProtocolMethodForSession", "ICoreWebView2DevToolsProtocolEventReceiver"), "_cdp_target_receiver" in win_aegis_tabs, "is_mdns_obfuscated_ice_host" in read_text(WIN_AEGIS_DIR / "self_test.rs"), "failure_summary" in read_text(WIN_AEGIS_DIR / "guard.rs"), "--self-test" in read_text(WIN_INSTALLER_DIR / "e2e-smoke.ps1"), "--self-test" in read_text(ROOT / ".github" / "workflows" / "ci.yml"))), "Serve Windows Aegis self-test on synthetic https://aegis.invalid/ origin, retain CDP event receiver COM handle, allow only canonical <uuid>.local W3C mDNS tokens, report exact failure_summary, and enforce live 6/6 `--self-test` in both e2e-smoke.ps1 and ci.yml."),
        ("WIN_DESKTOP_MSIX_AND_STATUS_PARITY", all((has_all(read_text(win_plat / "detect_win.rs"), "GetPackagesByPackageFamily", r"AppModel\Repository\Packages", "exe_exists", "is_windows_desktop_process_path"), has_all(read_text(win_plat / "proc_win.rs"), "is_windows_desktop_process_path", "has_electron_desktop_siblings", "is_electron_desktop_args"), "resolveShieldStatusPresentation" in radar_tsx, has_all(console_tsx, "resolveShieldStatusPresentation", "resolveToastTone"))), "Resolve MSIX Claude Desktop via AppModel API + HKCU repository registry (never relying solely on TrustedInstaller-locked WindowsApps read_dir), classify custom/Electron desktop processes accurately, and drive Windows console/radar/tray status from resolveShieldStatusPresentation."),
        ("WIN_V52_AEGIS_WFP_PARITY", all(('"aegis_self_test"' not in win_aegis_tabs, "smoke.is_some()" in win_aegis_tabs, has_all(read_text(WIN_AEGIS_DIR / "win_guards.rs"), "add_FrameNavigationStarting", "add_NewWindowRequested", "add_PermissionRequested", "COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED", "purge_private_downloads"), "SystemBootEnvironmentInfo" in read_text(WIN_FW_DIR / "win.rs"), "SystemBootEnvironmentInfo" in read_text(win_plat / "mod.rs"), "authorize_mutation" in read_text(WIN_FW_DIR / "pipe_server.rs"), has_all(read_text(WIN_FW_DIR / "service.rs"), "NotifyIpInterfaceChange", "SERVICE_CONFIG_FAILURE_ACTIONS"), "stripWfpWeight" in read_text(WIN_APP_SRC / "state" / "firewallFormatter.ts"), "复测中" in read_text(WIN_APP_SRC / "types" / "helpers.ts"))), "Keep Windows Aegis content-tab self-test isolated, guard iframes/popups/permissions/completed-MoTW/private-download-purge, match immutable WFP BootIdentifier, authorize WFP pipe mutations, reconcile TUN adapters live, parse WFP [weight] rules, and render calm `复测中` on transient blips."),
    )
    check_invariants(errors, parity_checks, "Windows parity invariant")


def check_windows_frontend_and_installer_guardrails(errors: list[str]) -> None:
    _check_windows_frontend(errors)
    _check_windows_installer(errors)
    tauri_src = WIN_ROOT / "app" / "src-tauri" / "src"
    if tauri_src.exists():
        _check_windows_tauri_core(tauri_src, errors)
        _check_windows_parity_matrix(tauri_src, errors)


def check_aegis_timezone_alias_parity(errors: list[str]) -> None:
    """Both Aegis engines compare self-test timezones through one strict IANA synonym table.

    Chromium/WebKit may report ICU legacy names (Asia/Saigon) for the zone geolocation stored
    (Asia/Ho_Chi_Minh); a raw `==` fails closed and pauses the user (v5.0.8 Hanoi regression)."""
    rust_src = ROOT / "windows" / "aegis" / "src" / "tz_alias.rs"
    swift_src = BROWSER_SOURCES_DIR / "AegisEngine.swift"
    pair = re.compile(r'\(\s*"([^"]+)"\s*,\s*"([^"]+)"\s*\)')
    rust_pairs = set(pair.findall(read_text(rust_src).split("TZ_ALIASES", 1)[-1].split("];", 1)[0])) if rust_src.exists() else set()
    swift_text = read_text(swift_src)
    swift_pairs = set(pair.findall(swift_text.split("enum AegisTimezone", 1)[-1].split("static func canonical", 1)[0])) if "enum AegisTimezone" in swift_text else set()
    if not rust_pairs or rust_pairs != swift_pairs:
        errors.append(fail("AEGIS_TZ_ALIAS_PARITY", f"Aegis timezone synonym tables differ (only Windows: {sorted(rust_pairs - swift_pairs)}, only macOS: {sorted(swift_pairs - rust_pairs)}).", "Keep windows/aegis/src/tz_alias.rs TZ_ALIASES and AegisTimezone.aliases in browser/Sources/AegisEngine.swift identical."))
    norm = read_text(core_file("purity_score.rs")).split("fn normalize_timezone", 1)[-1].split("\n}", 1)[0]
    missing = [a for a, c in sorted(rust_pairs) if c != "UTC" and not re.search(rf'"{re.escape(a)}"[^\n]*=>\s*"{re.escape(c)}"', norm)]
    if missing:
        errors.append(fail("AEGIS_TZ_ALIAS_PARITY", f"core normalize_timezone lacks Aegis synonyms {missing}; purity check and Aegis would disagree.", "Add each Aegis synonym to core/src/purity/purity_score.rs::normalize_timezone."))
    _check_tz_no_raw_eq(swift_src, errors)


def _check_tz_no_raw_eq(swift_src: pathlib.Path, errors: list[str]) -> None:
    raw_eq = re.compile(r'\b(?:worker_?[tT]imezone|timezone)\s*==\s*expected', re.IGNORECASE)
    for path in (ROOT / "windows" / "aegis" / "src" / "self_test.rs", swift_src):
        if raw_eq.search(read_prod(path)):
            errors.append(fail("AEGIS_TZ_NO_RAW_EQ", f"{path.relative_to(ROOT)} compares a self-test timezone with raw `==`.", "Use tz_alias::same_tz (Windows) / AegisTimezone.same (macOS) so legacy ICU names never fail closed."))
