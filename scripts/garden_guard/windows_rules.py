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


def _read(path: pathlib.Path) -> str:
    return path.read_text(encoding="utf-8") if path.exists() else ""


def _parse_ts_interface_fields(ts_src: str, name: str) -> list[str]:
    m = re.search(rf"export\s+interface\s+{re.escape(name)}\b[^{{]*\{{(.*?)\n\}}", ts_src, re.S)
    if not m:
        return []
    return re.findall(r"^\s*([a-zA-Z_][a-zA-Z0-9_]*)\??\s*:", m.group(1), re.M)


def check_rust_ts_dto_and_scale_parity(errors: list[str]) -> None:
    core_ts = WIN_APP_SRC / "types" / "core.ts"
    if not core_ts.exists():
        return
    ts_text = _read(core_ts)
    all_rust = "\n".join(_read(p) for p in sorted((ROOT / "core" / "src").rglob("*.rs")))

    for name in TS_DTO_NAMES:
        r_fields = set(parse_rust_struct_fields(all_rust, name))
        t_fields = set(_parse_ts_interface_fields(ts_text, name))
        if not r_fields or not t_fields:
            errors.append(
                fail(
                    "RUST_TS_DTO_PARITY",
                    f"Missing DTO pair Rust `{name}` ({len(r_fields)}) / TS `{name}` ({len(t_fields)}).",
                    "Keep all 44 core DTO interfaces declared in windows/app/src/types/core.ts.",
                )
            )
            continue
        missing = sorted(r_fields - t_fields)
        extra = sorted(t_fields - r_fields)
        if missing or extra:
            errors.append(
                fail(
                    "RUST_TS_DTO_PARITY",
                    f"DTO drift between Rust `{name}` and TS `{name}`: missing_in_ts={missing}, extra_in_ts={extra}.",
                    "Sync Rust Serialize structs and windows/app/src/types/core.ts fields 1:1.",
                )
            )

    consts_ts = _read(WIN_APP_SRC / "types" / "constants.ts")
    helpers_ts = _read(WIN_APP_SRC / "types" / "helpers.ts")
    rust_regions_m = re.search(r"BLOCKED_CLAUDE_REGIONS\s*:\s*&\[&str\]\s*=\s*&\[([^\]]+)\]", all_rust, re.S)
    ts_regions_m = re.search(r"BLOCKED_CLAUDE_REGIONS\s*=\s*\[([^\]]+)\]", consts_ts, re.S)
    if rust_regions_m and ts_regions_m:
        r_regs = set(re.findall(r'"([A-Z]{2})"', rust_regions_m.group(1)))
        t_regs = set(re.findall(r'"([A-Z]{2})"', ts_regions_m.group(1)))
        if r_regs != t_regs:
            errors.append(
                fail(
                    "WIN_BLOCKED_REGIONS_PARITY",
                    f"Blocked regions drift: Rust={sorted(r_regs)} vs TS={sorted(t_regs)}.",
                    "Keep BLOCKED_CLAUDE_REGIONS identical in core/src/purity_score.rs and windows/app/src/types/constants.ts.",
                )
            )

    rl_rs = _read(ROOT / "core" / "src" / "risk_level.rs")
    for grade in ("S", "A", "B", "C"):
        r_m = re.search(rf"GRADE_{grade}_MIN:\s*u8\s*=\s*(\d+)", rl_rs)
        t_m = re.search(rf"\b{grade}\s*:\s*(\d+)", consts_ts)
        if not r_m or not t_m or r_m.group(1) != t_m.group(1):
            errors.append(
                fail(
                    "WIN_RISK_SCALE_PARITY",
                    f"Risk grade {grade} threshold differs between core/src/risk_level.rs and windows/app/src/types/constants.ts.",
                    "Match RISK_GRADE_THRESHOLDS in windows/app/src/types/constants.ts to Rust GRADE_*_MIN.",
                )
            )

    if "dns_proxy?.geo" not in helpers_ts or "dns_tun?.geo" not in helpers_ts:
        errors.append(
            fail(
                "WIN_DNS_VERIFIED_BOTH_CHANNELS",
                "windows/app/src/types/helpers.ts::isDnsVerified must require BOTH dns_proxy.geo and dns_tun.geo.",
                "Require both Proxy and TUN resolver geo before reporting DNS verified.",
            )
        )
    if "report.ip_timezone != null && report.timezone_aligned" not in helpers_ts:
        errors.append(
            fail(
                "WIN_TZ_UNKNOWN_NOT_GREEN",
                "windows/app/src/types/helpers.ts::isTimezoneVerified does not reject null ip_timezone.",
                "Require `report.ip_timezone != null && report.timezone_aligned` so unknown timezone is never green.",
            )
        )


def check_windows_wfp_and_aegis_invariants(errors: list[str]) -> None:
    if WIN_FW_DIR.exists():
        proto = _read(WIN_FW_DIR / "protocol.rs")
        engine = _read(WIN_FW_DIR / "wfp_engine.rs")
        rules = _read(WIN_FW_DIR / "wfp_rules.rs")
        checks = [
            (
                "WIN_WFP_STRICT_PROTOCOL",
                "deny_unknown_fields" in proto and "expected == matched && matched == enumerated" in proto,
                "Keep #[serde(deny_unknown_fields)] and strict live-enumeration proof in windows/firewall-svc/src/protocol.rs.",
            ),
            (
                "WIN_WFP_TRANSACTIONAL_LIVE_ENUM",
                "FwpmTransactionBegin0" in engine
                and "FwpmTransactionAbort0" in engine
                and "FwpmFilterEnum0" in engine
                and "layerKey: layer_key" in engine,
                "Keep atomic WFP transactions, live BFE filter enumeration, and explicit layerKey on FWPM_FILTER_ENUM_TEMPLATE0 (avoid FWP_E_LAYER_NOT_FOUND 0x80320004).",
            ),
            (
                "WIN_WFP_BLOCK_BEFORE_TUN",
                "add(13, false, true" in rules and "add(10, false, false" in rules and "add(8, true, false" in rules and "DOH_RESOLVER_IPV4" in rules,
                "Keep IPv6 (weight 13), QUIC/WebRTC (weight 10) above TUN (weight 8), and physical-NIC DoH blocks (DOH_RESOLVER_IPV4) in wfp_rules.rs.",
            ),
            (
                "WIN_PROC_REAL_ENV_AUDIT",
                "audit_proxy_env_entries_ports" in _read(ROOT / "core" / "src" / "platform" / "windows" / "proc_win.rs"),
                "Verify Windows CLI/Desktop proxy env via PEB + shared `audit_proxy_env_entries_ports` in core/src/platform/windows/proc_win.rs.",
            ),
        ]
        for code, ok, fix in checks:
            if not ok:
                errors.append(fail(code, f"Windows WFP invariant `{code}` violated.", fix))

    if WIN_AEGIS_DIR.exists():
        eng = _read(WIN_AEGIS_DIR / "engine.rs")
        self_t = _read(WIN_AEGIS_DIR / "self_test.rs")
        store = _read(WIN_AEGIS_DIR / "store.rs")
        purge = _read(WIN_AEGIS_DIR / "purge.rs")
        prod_all = "\n".join(_read(p).split("#[cfg(test)]", 1)[0] for p in sorted(WIN_AEGIS_DIR.glob("*.rs")))

        for forbidden_shim in ("delete window.RTCPeerConnection", "Object.defineProperty(Date", "Intl.DateTimeFormat.prototype"):
            if forbidden_shim in prod_all:
                errors.append(
                    fail(
                        "WIN_AEGIS_NO_JS_SHIMS",
                        f"Found forbidden JS anti-detect shim `{forbidden_shim}` in windows/aegis/src/.",
                        "Use native WebView2 CDP Emulation.setTimezoneOverride and --force-webrtc-ip-handling-policy=disable_non_proxied_udp only.",
                    )
                )
        checks = [
            (
                "WIN_AEGIS_NATIVE_PINS",
                "Emulation.setTimezoneOverride" in eng
                and "Target.setAutoAttach" in eng
                and "disable_non_proxied_udp" in eng
                and "--disable-quic" in eng
                and "SetLanguage" in eng,
                "Keep native CDP timezone, auto-attach, language pin, disable-quic, and WebRTC policy in windows/aegis/src/engine.rs.",
            ),
            (
                "WIN_AEGIS_HONEST_SELF_TEST",
                "webrtc_verified_safe" in self_t and "timezone_verified" in self_t and "local_port_scan_verified" in self_t,
                "Derive active_shield_count strictly from completed observational self-test results in windows/aegis/src/self_test.rs.",
            ),
            (
                "WIN_AEGIS_LOAD_BEFORE_SAVE",
                "loaded_profile_id" in store,
                "Guard store persistence with loaded_profile_id == profile_id in windows/aegis/src/store.rs.",
            ),
            (
                "WIN_AEGIS_SAFE_PURGE",
                "is_canonical_uuid" in purge and "ParentDir" in purge and "REPARSE_POINT" in purge,
                "Enforce canonical UUID, ParentDir rejection, and NTFS reparse-point safety in windows/aegis/src/purge.rs.",
            ),
            (
                "WIN_AEGIS_PRIVATE_FAIL_CLOSED",
                "SetIsInPrivateModeEnabled(true)" in eng
                and "build_private(" in eng
                and "is_safe_ephemeral_tag" in purge
                and "set_read_only" in store
                and "共用出口 IP" in _read(WIN_AEGIS_DIR / "chrome_ui.rs"),
                "Keep Windows Aegis Private Window fail-closed (WebView2 InPrivate + jailed ephemeral UDF + read-only store + honest shared-IP notice).",
            ),
        ]
        for code, ok, fix in checks:
            if not ok:
                errors.append(fail(code, f"Windows Aegis invariant `{code}` violated.", fix))


def check_windows_frontend_and_installer_guardrails(errors: list[str]) -> None:
    if WIN_APP_SRC.exists():
        markers = re.compile(r"\b(TODO|FIXME|HACK|XXX)\b")
        any_re = re.compile(r":\s*any\b|\bas\s+any\b|@ts-ignore|@ts-expect-error")
        raw_color_re = re.compile(r"#[0-9a-fA-F]{3,8}\b|rgba?\s*\(")
        raw_z_re = re.compile(r"\bz-index\s*:\s*\d+\b|\bz-\[\d+\]")
        banned_copy = ("永不封号", "100% 防封", "保证不封", "彻底绕过风控", "不会封号", "绝不封号", "99% 安全", "100% 安全")

        dir_counts: dict[pathlib.Path, int] = {}
        for path in sorted(WIN_APP_SRC.rglob("*")):
            if not path.is_file() or path.suffix not in {".ts", ".tsx", ".css"}:
                continue
            dir_counts[path.parent] = dir_counts.get(path.parent, 0) + 1
            rel = path.relative_to(ROOT).as_posix()
            text = _read(path)
            lines = text.splitlines()
            if len(lines) > DEFAULT_MAX_LINES:
                errors.append(fail("WIN_FILE_LINE_RATCHET", f"{rel} has {len(lines)} lines (ceiling: {DEFAULT_MAX_LINES}).", "Split into cohesive modules <= 800 lines."))
            is_test = "/test/" in rel or rel.endswith((".test.ts", ".test.tsx"))
            is_tokens = rel.endswith("src/styles/tokens.css")
            for idx, line in enumerate(lines, start=1):
                if markers.search(line):
                    errors.append(fail("WIN_NO_STALE_MARKER", f"Stale marker at {rel}:{idx}: {line.strip()}", "Resolve and remove stale marker."))
                if not is_test and any_re.search(line):
                    errors.append(fail("WIN_STRICT_TS", f"Forbidden TS escape hatch at {rel}:{idx}: {line.strip()}", "Use strict TypeScript types without `any` or `@ts-ignore`."))
                if not is_test and not is_tokens and raw_color_re.search(line):
                    errors.append(fail("WIN_SEMANTIC_COLORS", f"Raw color literal at {rel}:{idx}: {line.strip()}", "Use semantic CSS variables from windows/app/src/styles/tokens.css."))
                if not is_test and not is_tokens and raw_z_re.search(line):
                    errors.append(fail("WIN_SEMANTIC_Z_INDEX", f"Raw z-index at {rel}:{idx}: {line.strip()}", "Use semantic --z-* variables from windows/app/src/styles/tokens.css."))
                if not is_test:
                    for phrase in banned_copy:
                        if phrase in line:
                            errors.append(fail("WIN_HONEST_COPY", f"Over-promising claim `{phrase}` at {rel}:{idx}.", "Judge only the network/runtime layer; never promise ban immunity."))

        for d, count in sorted(dir_counts.items()):
            if count > 20:
                errors.append(fail("WIN_DIR_BUDGET", f"{d.relative_to(ROOT)} has {count} files (ceiling: 20).", "Group modules into cohesive subdirectories (<= 20 files/dir)."))

        purify_vis = _read(WIN_APP_SRC / "components" / "modals" / "SpacePurifyVisuals.tsx")
        for must in ("出口 IP", "付款卡", "手机号", "邮箱"):
            if must not in purify_vis:
                errors.append(fail("WIN_PURIFY_HONEST_BOUNDARY", f"SpacePurifyVisuals.tsx missing external risk reminder `{must}`.", "Keep all 4 user-owned risk factors visible."))

    if WIN_INSTALLER_DIR.exists():
        nsi = _read(WIN_INSTALLER_DIR / "claude-shield.nsi")
        ps1 = _read(WIN_INSTALLER_DIR / "build-release.ps1")
        if "--uninstall-service" not in nsi:
            errors.append(fail("WIN_INSTALLER_CLEAN_UNINSTALL", "claude-shield.nsi missing `--uninstall-service` cleanup.", "Remove WFP filters and ClaudeShieldFirewall service before deleting binaries."))
        if "${STAGING_DIR}/" in nsi:
            errors.append(fail("WIN_INSTALLER_BACKSLASH_PATHS", "claude-shield.nsi uses POSIX forward slashes under ${STAGING_DIR}/ which fails makensis.exe on Windows.", "Use backslashes (`${STAGING_DIR}\\...`) in File and !if /FileExists directives."))
        if re.search(r"[!=]=\s*0x[0-9a-fA-F]+", nsi):
            errors.append(fail("WIN_INSTALLER_NO_HEX_STRCMP", "claude-shield.nsi uses LogicLib string `==`/`!=` against a hex literal (IntOp produces decimal strings, breaking upgrade & uninstall).", "Use numeric `=` / `<>` against decimal constants (e.g. `${If} $0 <> 16`)."))
        if "26214400" not in ps1 and "25" not in ps1:
            errors.append(fail("WIN_INSTALLER_SIZE_BUDGET", "build-release.ps1 missing 25 MiB installer size budget guard.", "Fail build if Setup.exe exceeds 25 MiB."))
        if "SHA256SUMS" not in ps1 or "signtool" not in ps1.lower():
            errors.append(fail("WIN_INSTALLER_SIGN_AND_CHECKSUM", "build-release.ps1 missing opt-in signtool hook or SHA256SUMS generation.", "Keep fail-closed optional Authenticode signing and final SHA256SUMS output."))

    tauri_src = WIN_ROOT / "app" / "src-tauri" / "src"
    if tauri_src.exists():
        tauri_ts = _read(WIN_APP_SRC / "bridge" / "tauri.ts")
        invoked = set(re.findall(r'invoke(?:<[^>]+>)?\(\s*"([a-z0-9_]+)"', tauri_ts))
        main_rs = _read(tauri_src / "main.rs")
        m_handlers = re.search(r"tauri::generate_handler!\[(.*?)\]", main_rs, re.S)
        registered = (
            {tok.strip().split("::")[-1] for tok in m_handlers.group(1).split(",") if tok.strip()}
            if m_handlers
            else set()
        )
        missing_cmds = sorted(invoked - registered)
        if missing_cmds:
            errors.append(fail("WIN_TAURI_COMMAND_PARITY", f"Tauri frontend invokes unregistered commands: {missing_cmds}.", "Register every command from windows/app/src/bridge/tauri.ts in windows/app/src-tauri/src/main.rs."))
        updater_rs = _read(tauri_src / "updater.rs")
        if "Sha256" not in updater_rs or "https_only(true)" not in updater_rs:
            errors.append(fail("WIN_UPDATER_SHA256_HTTPS", "windows/app/src-tauri/src/updater.rs lost HTTPS-only or SHA-256 verification.", "Keep strict HTTPS-only GitHub host allowlist and fail-closed SHA-256 digest verification."))
        win_mgr = _read(tauri_src / "windows_mgr.rs")
        if "window.destroy()" not in win_mgr:
            errors.append(fail("WIN_IDLE_MEMORY_RECLAIM", "windows/app/src-tauri/src/windows_mgr.rs no longer destroys hidden WebViews to keep idle RAM <= 30 MB.", "Destroy closed/hidden WebView windows so tray idle memory stays minimal."))
        watchers_rs = _read(tauri_src / "watchers.rs")
        win_updater_ts = _read(WIN_APP_SRC / "state" / "useAppUpdater.ts")
        win_guard_rs = _read(ROOT / "core" / "src" / "platform" / "windows" / "guard_win.rs")
        win_aegis_tabs = _read(WIN_AEGIS_DIR / "win_tabs.rs")
        parity_checks = [
            (
                "WIN_UPDATER_PARITY",
                all(tok in updater_rs for tok in ("fn parse_release_notes(", "fn checksum_candidates(", "fn safe_version(", "Duration::from_secs(180)"))
                and all(tok in win_updater_ts for tok in ("checkForUpdatesIfStale", "lastUpdateCheckAt", "system-woke", "UP_TO_DATE_RESET_MS")),
                "Keep structured release highlights, canonical checksum fallback, 180s download timeout, and 6h/wake/reconnect auto-check cadence in Windows updater.",
            ),
            (
                "WIN_GATE_AND_USAGE_PARITY",
                '"open_auto"' in watchers_rs
                and '"system-woke"' in watchers_rs
                and "crate::usage_guard::evaluate" in win_guard_rs
                and "restore_desktop_window" in win_guard_rs,
                "Keep `open_auto` reopen guard, wake/reconnect events, Usage Guard audit, and protected desktop window restore on Windows.",
            ),
            (
                "WIN_AEGIS_PENDING_URL_HARDENING",
                "should_defer_pending_url" in win_aegis_tabs
                and "pending_is_user_initiated" in win_aegis_tabs
                and "private_downloads" in win_aegis_tabs,
                "Reject private/loopback deferred pending URLs and track private downloads eagerly in windows/aegis/src/win_tabs.rs.",
            ),
            (
                "WIN_GATE_SPAWN_NO_INHERIT",
                "CreateProcessW" in _read(ROOT / "core" / "src" / "platform" / "windows" / "ipc_win.rs")
                and "spawn_gate_daemon_detached" in _read(ROOT / "core" / "src" / "gate_ipc.rs"),
                "Spawn Windows gate-daemon via CreateProcessW with bInheritHandles=0 so piped callers (Aegis.exe / PowerShell) never deadlock waiting for EOF.",
            ),
            (
                "WIN_GATE_AND_AEGIS_AUTO_RECOVERY",
                'matches!(status.mode.as_str(), "tripped_drift" | "frozen_sleep")' in watchers_rs
                and 'Some("ip_drift" |' not in watchers_rs
                and "watchers::kick" in _read(tauri_src / "commands" / "spaces.rs")
                and "ensure_gate_open_after_verified_exit" in _read(tauri_src / "commands" / "telemetry.rs")
                and 'control_gate("open_auto"' in win_aegis_tabs
                and "can_auto_reopen_gate" in win_aegis_tabs
                and "tick_recovery" in win_aegis_tabs,
                "Lift all automatic `tripped_drift`/`frozen_sleep` cuts (incl. `space_purify_done`) via `open_auto` in Windows radar (no narrow reason allowlist), wake radar after space purify/upsert, reopen on desktop launch, and auto-recover in Aegis without reopening `paused`.",
            ),
            (
                "WIN_AEGIS_SELF_TEST_HTTPS_ORIGIN",
                "https://aegis.invalid/__aegis_self_test" in _read(WIN_AEGIS_DIR / "win_smoke.rs")
                and "NavigateToString" not in _read(WIN_AEGIS_DIR / "win_smoke.rs")
                and "Target.attachedToTarget" in _read(WIN_AEGIS_DIR / "engine.rs")
                and "CallDevToolsProtocolMethodForSession" in _read(WIN_AEGIS_DIR / "engine.rs")
                and "ICoreWebView2DevToolsProtocolEventReceiver" in _read(WIN_AEGIS_DIR / "engine.rs")
                and "_cdp_target_receiver" in win_aegis_tabs
                and "is_mdns_obfuscated_ice_host" in _read(WIN_AEGIS_DIR / "self_test.rs")
                and "failure_summary" in _read(WIN_AEGIS_DIR / "guard.rs")
                and "--self-test" in _read(WIN_INSTALLER_DIR / "e2e-smoke.ps1")
                and "--self-test" in _read(ROOT / ".github" / "workflows" / "ci.yml"),
                "Serve Windows Aegis self-test on synthetic https://aegis.invalid/ origin, retain CDP event receiver COM handle, allow only canonical <uuid>.local W3C mDNS tokens, report exact failure_summary, and enforce live 6/6 `--self-test` in both e2e-smoke.ps1 and ci.yml.",
            ),
            (
                "WIN_DESKTOP_MSIX_AND_STATUS_PARITY",
                all(
                    tok in _read(ROOT / "core" / "src" / "platform" / "windows" / "detect_win.rs")
                    for tok in ("GetPackagesByPackageFamily", r"AppModel\Repository\Packages", "exe_exists", "is_windows_desktop_process_path")
                )
                and all(
                    tok in _read(ROOT / "core" / "src" / "platform" / "windows" / "proc_win.rs")
                    for tok in ("is_windows_desktop_process_path", "has_electron_desktop_siblings", "is_electron_desktop_args")
                )
                and "resolveShieldStatusPresentation" in _read(WIN_APP_SRC / "components" / "console" / "DashboardRadarSection.tsx")
                and "resolveShieldStatusPresentation" in _read(WIN_APP_SRC / "components" / "console" / "DashboardConsoleView.tsx")
                and "resolveToastTone" in _read(WIN_APP_SRC / "components" / "console" / "DashboardConsoleView.tsx"),
                "Resolve MSIX Claude Desktop via AppModel API + HKCU repository registry (never relying solely on TrustedInstaller-locked WindowsApps read_dir), classify custom/Electron desktop processes accurately, and drive Windows console/radar/tray status from resolveShieldStatusPresentation.",
            ),
            (
                "WIN_V52_AEGIS_WFP_PARITY",
                '"aegis_self_test"' not in win_aegis_tabs
                and "smoke.is_some()" in win_aegis_tabs
                and all(
                    tok in _read(WIN_AEGIS_DIR / "win_guards.rs")
                    for tok in (
                        "add_FrameNavigationStarting",
                        "add_NewWindowRequested",
                        "add_PermissionRequested",
                        "COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED",
                        "purge_private_downloads",
                    )
                )
                and "SystemBootEnvironmentInfo" in _read(WIN_FW_DIR / "win.rs")
                and "SystemBootEnvironmentInfo" in _read(ROOT / "core" / "src" / "platform" / "windows" / "mod.rs")
                and "authorize_mutation" in _read(WIN_FW_DIR / "pipe_server.rs")
                and "NotifyIpInterfaceChange" in _read(WIN_FW_DIR / "service.rs")
                and "SERVICE_CONFIG_FAILURE_ACTIONS" in _read(WIN_FW_DIR / "service.rs")
                and "stripWfpWeight" in _read(WIN_APP_SRC / "state" / "firewallFormatter.ts")
                and "复测中" in _read(WIN_APP_SRC / "types" / "helpers.ts"),
                "Keep Windows Aegis content-tab self-test isolated, guard iframes/popups/permissions/completed-MoTW/private-download-purge, match immutable WFP BootIdentifier, authorize WFP pipe mutations, reconcile TUN adapters live, parse WFP [weight] rules, and render calm `复测中` on transient blips.",
            ),
        ]
        for code, ok, fix in parity_checks:
            if not ok:
                errors.append(fail(code, f"Windows parity invariant `{code}` violated.", fix))


def check_aegis_timezone_alias_parity(errors: list[str]) -> None:
    """Both Aegis engines compare self-test timezones through one strict IANA synonym table.

    Chromium/WebKit may report ICU legacy names (Asia/Saigon) for the zone geolocation stored
    (Asia/Ho_Chi_Minh); a raw `==` fails closed and pauses the user (v5.0.8 Hanoi regression)."""
    rust_src = ROOT / "windows" / "aegis" / "src" / "tz_alias.rs"
    swift_src = BROWSER_SOURCES_DIR / "AegisEngine.swift"
    core_src = ROOT / "core" / "src" / "purity_score.rs"
    pair = re.compile(r'\(\s*"([^"]+)"\s*,\s*"([^"]+)"\s*\)')
    rust_block = _read(rust_src).split("TZ_ALIASES", 1)[-1].split("];", 1)[0]
    rust_pairs = set(pair.findall(rust_block)) if rust_src.exists() else set()
    swift_text = _read(swift_src)
    swift_block = swift_text.split("enum AegisTimezone", 1)[-1].split("static func canonical", 1)[0]
    swift_pairs = set(pair.findall(swift_block)) if "enum AegisTimezone" in swift_text else set()
    if not rust_pairs or rust_pairs != swift_pairs:
        errors.append(fail(
            "AEGIS_TZ_ALIAS_PARITY",
            f"Aegis timezone synonym tables differ (only Windows: {sorted(rust_pairs - swift_pairs)}, only macOS: {sorted(swift_pairs - rust_pairs)}).",
            "Keep windows/aegis/src/tz_alias.rs TZ_ALIASES and AegisTimezone.aliases in browser/Sources/AegisEngine.swift identical.",
        ))
    norm = _read(core_src).split("fn normalize_timezone", 1)[-1].split("\n}", 1)[0]
    missing = sorted(a for a, c in rust_pairs if c != "UTC" and not re.search(rf'"{re.escape(a)}"[^\n]*=>\s*"{re.escape(c)}"', norm))
    if missing:
        errors.append(fail(
            "AEGIS_TZ_ALIAS_PARITY",
            f"core normalize_timezone lacks Aegis synonyms {missing}; purity check and Aegis would disagree.",
            "Add each Aegis synonym to core/src/purity_score.rs::normalize_timezone.",
        ))
    raw_eq = re.compile(r'\b(?:worker_?[tT]imezone|timezone)\s*==\s*expected', re.IGNORECASE)
    for path in (ROOT / "windows" / "aegis" / "src" / "self_test.rs", swift_src):
        body = _read(path).split("#[cfg(test)]", 1)[0]
        if raw_eq.search(body):
            errors.append(fail(
                "AEGIS_TZ_NO_RAW_EQ",
                f"{path.relative_to(ROOT)} compares a self-test timezone with raw `==`.",
                "Use tz_alias::same_tz (Windows) / AegisTimezone.same (macOS) so legacy ICU names never fail closed.",
            ))
