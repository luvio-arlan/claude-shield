"""Rust core invariants (gate, pf, events, phone check)."""

from __future__ import annotations

import re
import subprocess

from .common import *  # noqa: F401,F403


def _check_rust_runtime_and_probes(errors: list[str]) -> None:
    main_text, probe_text = read_text(core_file("main.rs")), read_text(core_file("probe.rs"))
    pool_text, dns_text = read_text(core_file("probe_pool.rs")), read_text(core_file("dns_leak.rs"))
    cycle_body = pool_text.split("fn run_telemetry_cycle", 1)[-1]
    gate_idx, warmup_idx = cycle_body.find("is_safe_to_probe_anthropic_api("), cycle_body.find("warmup_anthropic_api(")
    probe_gate = pool_text.split("fn is_safe_to_probe_anthropic_api(")[-1].split("\n}", 1)[0]
    checks = (
        ("SINGLE_THREAD_TOKIO_CORE", not main_text or 'flavor = "current_thread"' in main_text, "Use `#[tokio::main(flavor = \"current_thread\")]` to avoid spawning idle multi-thread worker pools in a lightweight daemon."),
        ("HTTP2_KEEPALIVE_REQUIRED", not probe_text or has_all(probe_text, "http2_keep_alive_interval", "http2_keep_alive_while_idle(true)"), "Configure `.http2_keep_alive_interval(...)` and `.http2_keep_alive_while_idle(true)` so pooled sockets never silently drop and spike latency."),
        ("NO_UNBOUND_API_PROBE", not pool_text or "!cfg.is_ip_configured()" in probe_gate, "Reject unconfigured exits before comparing channel IPs."),
        ("NO_PRE_GATE_API_WARMUP", not pool_text or all((gate_idx != -1, not (0 <= warmup_idx < gate_idx))), "Never connect to api.anthropic.com until Phase 1 verifies whitelisted Proxy + TUN exit IP and compliant region."),
        ("EDNS_HEDGED_PROBE", not dns_text or has_all(dns_text, "hedged_first_some", "TOTAL_BUDGET"), "edns.ip-api.com answers in 1.6-6s; keep the first lookup alive and hedge a second nonce instead of timeout+retry."),
        ("EDNS_NONCE_MUST_BE_32_CHARS", not dns_text or not re.search(r"http://\{[a-zA-Z0-9_]+:016x\}\.edns\.ip-api\.com", dns_text), "Generate a 32-char lowercase hex nonce (`http://{hi:016x}{lo:016x}.edns.ip-api.com/json`) so EDNS resolves in 1 hop."),
    )
    check_invariants(errors, checks, "Rust probe invariant")


def _check_rust_proc_guard_and_ffi(errors: list[str]) -> None:
    proc_text = read_text(core_file("proc_audit.rs"))
    if proc_text:
        if has_all(proc_text, "thread_local!", "PROCARGS_SCRATCH"):
            errors.append(fail("NO_PER_THREAD_PROCARGS_SCRATCH", "core/src/runtime/proc_audit.rs stores large PROCARGS_SCRATCH buffers in `thread_local!`.", "Share a single `OnceLock<Mutex<Vec<u8>>>` scratch buffer so arbitrary Swift GCD threads do not pin N×512KB dirty pages."))
        win_proc_text = read_text(ROOT / "core" / "src" / "platform" / "windows" / "proc_win.rs")
        if not (has_all(proc_text, "fn is_non_anthropic_gateway_url(", "fn is_custom_gateway_cli_env(", "is_custom_gateway_cli_env(&envp)") and "is_custom_gateway_cli_env(&envp)" in win_proc_text):
            errors.append(fail("CUSTOM_GATEWAY_CLI_EXEMPT_FAIL_CLOSED", "macOS/Windows CLI process audit lost fail-closed custom non-Anthropic gateway exemption.", "Keep `is_non_anthropic_gateway_url` + `is_custom_gateway_cli_env(&envp)` wired in both `core/src/runtime/proc_audit.rs` and `core/src/platform/windows/proc_win.rs`."))
    guard_text = read_text(core_file("guard.rs"))
    if guard_text:
        if 'args_str.contains("@anthropic-ai/claude-code")' in guard_text:
            errors.append(fail("NO_SUBSTRING_NODE_CLI_MATCH", "core/src/runtime/guard.rs matches Node/Bun Claude Code CLI via raw substring scan across joined arguments.", "Inspect the parsed JS runtime entrypoint script path so npm/pnpm/MCP processes referencing claude-code are never falsely killed."))
        if "is_embedded_multicall_applet_argv0(" not in guard_text:
            errors.append(fail("NO_MULTICALL_APPLET_CLI_FALSE_POSITIVE", "core/src/runtime/guard.rs does not filter Claude Code embedded multicall ARGV0 utility applets (ugrep/bfs/rg).", "Check `is_embedded_multicall_applet_argv0(args)` inside `is_genuine_claude_cli_args` so sandboxed grep/find/rg invocations of the claude binary are never falsely killed."))
    if not ('panic = "unwind"' in read_text(CARGO_TOML) and has_all(read_text(core_file("ffi.rs")), "std::panic::catch_unwind", "c_str_opt_allow_empty")):
        errors.append(fail("FFI_PANIC_SAFE", "FFI boundary lost panic unwind protection or empty-string node unbind helper.", 'Keep `panic = "unwind"` in core/Cargo.toml, wrap every `extern "C"` entrypoint in `catch_unwind`, and use `c_str_opt_allow_empty` for `mihomo_group`/`mihomo_node`.'))


def _check_rust_prod_unwrap_and_tuning(errors: list[str]) -> None:
    for path in rust_files():
        rel = path.relative_to(ROOT).as_posix()
        for idx, line in enumerate(read_prod(path).splitlines(), start=1):
            if has_any(line, ".unwrap()", ".expect("):
                errors.append(fail("NO_RUST_UNWRAP_IN_PROD", f"Found `.unwrap()` / `.expect(` in production Rust code at {rel}:{idx}.", "Use `unwrap_or` / `unwrap_or_else` / `?` / explicit error handling outside #[cfg(test)]."))
    _check_voice_flags_and_gate_tuning(errors)


def _check_voice_flags_and_gate_tuning(errors: list[str]) -> None:
    for label, p in (
        ("core/src/gate/gate_policy.rs", core_file("gate_policy.rs")),
        ("core/src/mobile/rules.rs", ROOT / "core" / "src" / "mobile" / "rules.rs"),
        ("windows/aegis/src/rules.rs", ROOT / "windows" / "aegis" / "src" / "rules.rs"),
        ("browser/Sources/AegisEngine.swift", BROWSER_SOURCES_DIR / "AegisEngine.swift"),
    ):
        prod = read_prod(p)
        for host in ('"growthbook.io"', '"featureassets.org"'):
            if host in prod:
                errors.append(fail("VOICE_FLAGS_NOT_BLOCKED", f"{label} blocks feature-flag host {host}.", "Keep growthbook.io and featureassets.org unblocked so Claude dictation interim-typing (`forward_interims=typed`) stays intact."))
    tuning_ok = all((
        "COPY_BUF_SIZE: usize = 16 * 1024;" in read_text(core_file("proxy_gate.rs")),
        has_all(read_text(core_file("gate_ipc.rs")), "TCP_KEEPINTVL_OPT", "TCP_KEEPCNT_OPT"),
        "POSIX_SPAWN_SETPGROUP" in read_text(core_file("macos_spawn.rs")),
    ))
    if not tuning_ok:
        errors.append(fail("GATE_STREAMING_TUNING", "Gate streaming/keepalive/process-group tuning regressed.", "Keep 16 KiB TLS-aligned gate buffers in proxy_gate.rs, TCP_KEEPINTVL/TCP_KEEPCNT in gate_ipc.rs, and POSIX_SPAWN_SETPGROUP in macos_spawn.rs."))


def check_rust_guardrails(errors: list[str]) -> None:
    _check_rust_runtime_and_probes(errors)
    _check_rust_proc_guard_and_ffi(errors)
    _check_rust_prod_unwrap_and_tuning(errors)


def _pf_and_commercial_checks_a() -> list[tuple[str, bool, str]]:
    pf_rs, guard_rs, profiles_rs = (read_text(core_file(f)) for f in ("pf_guard.rs", "guard.rs", "profiles.rs"))
    palette_sw, emblem_sw, launch_sw, dash_state = (read_text(app_file(f)) for f in ("ShieldPalette.swift", "AegisEmblem.swift", "LaunchGuardView.swift", "SetupWizardState.swift"))
    return [
        ("PF_GUARD_ZERO_FAKE_STATUS", "|| permission_denied" not in pf_rs and has_all(pf_rs, "kern.bootsessionuuid", "meta.uid() != 0") and "is_pf_kernel_verified()" in guard_rs, "Never fake pf_guard active status on permission errors; require root-owned receipt bound to live kern.bootsessionuuid + anchor hash."),
        ("PF_GUARD_BOOT_AND_RESET", has_all(pf_rs, "boot_reload_pf_guard", "PF_DAEMON_PLIST", "remove_pf_launch_daemon()"), "Keep boot-persistent LaunchDaemon and full one-click reset/restore in core/src/gate/pf_guard.rs."),
        ("PROFILE_LEGACY_UUID_PRESERVED", 'DEFAULT_PRIMARY_STORE_UUID: &str = "6a3e615c-ae61-4c1d-9e3a-5a1d0000a361"' in profiles_rs, "Preserve the legacy v4.0 primary Aegis store UUID so upgrading users keep existing logins/cookies."),
        ("BOARDUI_TOKENS_AND_MOTION", has_all(palette_sw, "enum ShieldMotion", "enum ShieldType", "struct ShieldTonalPressStyle", "accessibilityReduceMotion"), "Keep BoardUI-aligned SwiftUI motion, typography, tonal press style, and reduced-motion guards in app/Sources/Design/ShieldPalette.swift."),
        ("AEGIS_BRAND_SINGLE_SOURCE", has_all(emblem_sw, "enum AegisBrand", "slogan"), "Keep Aegis brand slogan & emblem geometry in app/Sources/Design/AegisEmblem.swift as the single source of truth."),
        ("LAUNCH_GUARD_WIDE_LAYOUT", ".frame(width: 640)" in launch_sw and ".frame(width: 432)" not in launch_sw, "Keep LaunchGuardView at wide 640pt commercial layout with warm mineral amber/coral styling (never revert to cramped 432pt)."),
        ("COMMERCIAL_ONBOARDING_DEFAULT_PF", app_file("OnboardingWizardView.swift").exists() and "enableSystemPfGuard: Bool = true" in dash_state, "Keep the 5-step OnboardingWizardView with System-Level Anti-Leak defaulting to ON (with transparent disclosure & 1-click restore)."),
    ]


def _pf_and_commercial_checks_b() -> list[tuple[str, bool, str]]:
    pf_rs, pf_rules_rs, guard_rs, gate_ipc_rs, setup_rs, setup_scripts_rs, uninstall_rs, vault_rs = (
        read_text(core_file(f))
        for f in ("pf_guard.rs", "pf_rules.rs", "guard.rs", "gate_ipc.rs", "setup.rs", "setup_scripts.rs", "uninstall.rs", "app_vault.rs")
    )
    vm_sw, vm_act_sw, app_del_sw, bridge_sw = (
        read_text(app_file(f))
        for f in ("ShieldViewModel.swift", "ShieldViewModelActions.swift", "AppDelegate.swift", "RustCoreBridge.swift")
    )
    idx_inet6, idx_udp_quic, idx_utun = pf_rules_rs.find("block drop out quick inet6"), pf_rules_rs.find("block drop out quick inet proto udp"), pf_rules_rs.find("pass quick on utun")
    boot_body = pf_rs[pf_rs.find("pub fn boot_reload_pf_guard"):]
    return [
        ("PF_DAEMON_ROOT_OWNED_HELPER", has_all(pf_rs, 'PF_HELPER_PATH: &str = "/Library/PrivilegedHelperTools/com.local.claude.shield.pf"', "write_atomic_root_file(PF_HELPER_PATH"), "Copy the pf boot helper binary into root-owned /Library/PrivilegedHelperTools/com.local.claude.shield.pf (0:0 0755) and point LaunchDaemon exclusively to it."),
        ("PF_BLOCK_BEFORE_UTUN", all((0 <= idx_inet6 < idx_utun, 0 <= idx_udp_quic < idx_utun, "223.5.5.5" in pf_rules_rs, "fs::read_to_string(PF_ANCHOR_PATH)" in boot_body)), "Place IPv6 and QUIC/WebRTC blocks BEFORE `pass quick on utun`, keep physical-NIC DoH blocks in core/src/gate/pf_rules.rs, and preserve the root-owned anchor file in `boot_reload_pf_guard`."),
        ("MULTI_SHELL_SETUP_UNINSTALL_PARITY", all((has_all(setup_rs, '".zshenv"', "config.fish"), has_all(uninstall_rs, '".zshenv"', "config.fish"))), "Inject and remove Claude Shield PATH blocks across zsh (.zshrc/.zshenv/.zprofile), bash (.bash_profile/.bashrc), and fish (.config/fish/config.fish) symmetrically."),
        ("NO_SHELL_INJECTION_PRIVILEGED", all((has_all(bridge_sw, "on run argv", "quoted form of"), 'do shell script "\\(shellCmd)"' not in bridge_sw, "CommandLine.arguments" in uninstall_rs)), "Pass privileged pf-guard arguments via AppleScript `on run argv` + `quoted form of` (never shell string interpolation) and pass bundle IDs to Swift via `CommandLine.arguments`."),
        ("SETUP_PRESERVES_NATIVE_SYMLINK", all((has_all(read_text(core_file("setup_cli.rs")), "symlink_metadata", "orig_claude_symlink", "save_meta", "fs::hard_link"), "orig_claude_symlink" in uninstall_rs)), "Detect and preserve native `~/.local/bin/claude` symlinks in core/src/sys/setup_cli.rs and restore them in core/src/sys/uninstall.rs."),
        ("UPDATER_ABANDON_PROCESS_GROUP", all(("<key>AbandonProcessGroup</key><true/>" in setup_scripts_rs, "<key>AbandonProcessGroup</key><true/>" in bridge_sw)), "Set `<key>AbandonProcessGroup</key><true/>` on the radar LaunchAgent plist in both Rust and Swift so detached self-updaters survive app quit."),
        ("GATE_INTERACTIVE_QOS", all(("<string>Interactive</string>" in gate_ipc_rs, "<string>Background</string>" not in gate_ipc_rs)), "Run the 0ms proxy gate LaunchAgent with ProcessType=Interactive so Apple Silicon does not throttle traffic on E-cores."),
        ("GATE_NO_DIRECT_PORT_BYPASS", has_all(guard_rs, "let allowed_ports: Vec<u16> = if cfg.gate_enabled && gate_st.running {", "if gate_st.gate_port > 0 { gate_st.gate_port } else { cfg.gate_port }", "vec![live_gate_port]"), "When the 0ms proxy gate is active, require Claude processes to bind strictly to the live gate port (no direct proxy_port bypass)."),
        ("HERMETIC_IS_REAL_HOME_GUARD", all(("is_real_home" in read_text(core_file("setup_agents.rs")), "is_real_home" in vault_rs, "is_real_home" in gate_ipc_rs)), "Guard all launchctl, /Applications, and Dock mutations behind aegis_install::is_real_home so unit tests remain 100% hermetic."),
        ("AEGIS_LIVE_WORKSPACE_OBSERVER", has_all(vm_sw, "didLaunchApplicationNotification", "didTerminateApplicationNotification", "isAegisNotification", "handleAegisRunningChange"), "Observe NSWorkspace launch/terminate for Aegis (com.local.claude.shield.aegis) in ShieldViewModel.swift so live running dots/badges update immediately without waiting for tab switches."),
        ("SYSTEM_OAUTH_ROUTER_CONSISTENCY", all((app_file("SystemURLRouter.swift").exists(), "SystemURLRouter.handleIncomingURLs" in app_del_sw, "SystemURLRouter.restorePreviousDefaultBrowser()" in vm_act_sw)), "Route macOS http(s) Claude/Anthropic login URLs through Claude Shield's SystemURLRouter (never Aegis directly) and restore the user's previous browser on uninstall."),
        ("APP_VAULT_NO_MID_COPY_YANK", has_all(vault_rs, "is_app_bundle_ready_for_vault", "CodeResources", "631_152_000"), "Guard hide_original_claude_app behind is_app_bundle_ready_for_vault (birthtime sentinel, Info.plist/CodeResources, and mtime quiescence) so Finder DMG copies into /Applications are never moved mid-copy."),
    ]


def check_kernel_pf_and_commercial_ux(errors: list[str]) -> None:
    """Zero-fake kernel pf verification, legacy profile UUID preservation & BoardUI commercial UX invariants."""
    check_invariants(errors, _pf_and_commercial_checks_a() + _pf_and_commercial_checks_b(), "Invariant")


def check_desktop_locale_pin(errors: list[str]) -> None:
    """Claude Desktop (Electron) takes its language list from Cocoa, not from `--lang`."""
    loc, guard, setup, auto, unin = (read_text(core_file(n)) for n in ("desktop_locale.rs", "guard.rs", "setup.rs", "autopilot.rs", "uninstall.rs"))
    checks = (
        ("DESKTOP_LOCALE_PER_APP_DOMAIN", has_all(loc, 'CLAUDE_DESKTOP_BUNDLE_ID: &str = "com.anthropic.claudefordesktop"', "AppleLanguages", "AppleLocale") and not has_any(loc, '"-g"', "NSGlobalDomain"), "Pin AppleLanguages/AppleLocale only in the com.anthropic.claudefordesktop domain (never -g/NSGlobalDomain)."),
        ("DESKTOP_LOCALE_HERMETIC", "is_real_home(cfg)" in loc, "Gate every defaults read/write in desktop_locale.rs on aegis_install::is_real_home so tests never touch real defaults."),
        ("DESKTOP_LOCALE_APPLIED_EVERYWHERE", "ensure_desktop_locale_pin" in guard and "ensure_desktop_locale_pin" in setup and "ensure_desktop_locale_pin" in auto, "Call ensure_desktop_locale_pin from spawn_hardened_claude_desktop, setup and autopilot."),
        ("DESKTOP_LOCALE_RESTORED_ON_UNINSTALL", "restore_desktop_locale" in unin and "desktop_locale" in setup, "Record the pristine values in BackupMeta.desktop_locale and restore them in run_uninstall."),
    )
    check_invariants(errors, checks, "Claude Desktop locale invariant")
    if re.search(r'"-AppleLanguages"|-AppleLanguages\s*\(', guard):
        errors.append(fail("NO_APPLELANGUAGES_ARGV", "guard.rs passes -AppleLanguages on Desktop's argv.", "Chromium treats `(en-US)` as a URL/file argument; use the per-app defaults pin."))


def check_gate_control_atomicity(errors: list[str]) -> None:
    """0ms gate: control word mutations must be CAS (no load+store race that can resurrect `Open`
    over a concurrent `trip`), the cut must fire before disk I/O, and mode persistence must be
    crash-atomic with unknown state failing CLOSED."""
    gate, policy = core_file("proxy_gate.rs"), core_file("gate_policy.rs")
    if not gate.exists() or not policy.exists():
        return
    g, pol, atomic = read_text(gate), read_text(policy), read_text(core_file("fs_atomic.rs"))
    body = g[g.find("pub fn set_mode"):g.find("pub fn reload_policy")]
    restore = g[g.index("pub fn new_for_config"):g.index("fn new_with_state")]
    loop_body = g[g.find("pub async fn run_gate_daemon_with_listeners"):g.find("pub async fn run_gate_daemon(")]
    ipc_start, ipc_end = g.find("async fn handle_ipc_client"), g.find("pub async fn run_gate_daemon_with_listeners")
    ipc_body = g[ipc_start:ipc_end] if 0 <= ipc_start < ipc_end else ""
    checks = (
        ("GATE_CTRL_CAS", "packed_ctrl.store(" not in g and "compare_exchange_weak" in g, "Route every mode/policy change through `update_ctrl` (compare_exchange_weak loop)."),
        ("GATE_CUT_BEFORE_PERSIST", "send_modify" in body and body.find("send_modify") <= body.find("persist_mode_atomic"), "Call `cut_tx.send_modify` before `persist_mode_atomic`."),
        ("GATE_STATE_ATOMIC", "fs::write(path" not in g and "crate::fs_atomic::write_atomic(path, bytes, 0o600)" in pol and has_all(atomic, "fs::rename(&tmp, path)", ".create_new(true)"), "Use `persist_mode_atomic` in core/src/gate/gate_policy.rs."),
        ("GATE_STATE_FAIL_CLOSED", '"state_corrupt"' in pol, "Map unrecognised `gate_mode.state` tokens to `TrippedDrift(\"state_corrupt\")`."),
        ("GATE_RESTORE_FAIL_CLOSED", "GateMode::Open" not in restore, "Only restore Open from verified, boot-bound state."),
        ("GATE_SET_MODE_SERIAL", "mode_write" in body, "Hold `mode_write` across CAS + reason + persist so disk order always equals memory order (a stale `open` on disk would reopen the gate after restart)."),
        ("GATE_ACCEPT_BACKOFF", loop_body.count(".accept() =>") == loop_body.count("accept_error_backoff().await"), "EMFILE/ENFILE make `accept()` fail instantly; back off or the single-threaded gate spins at 100% CPU."),
        ("ATOMIC_WRITE_FSYNC", 0 <= atomic.find("file.sync_all()?") < atomic.find("fs::rename(&tmp, path)"), "Sync the temporary file before publishing gate state or settings."),
        ("NO_SYNC_FS_IN_GATE_IPC", not ipc_body or ("rt.set_mode_async(" in ipc_body and "rt.set_mode(" not in ipc_body), "Route IPC mode switches through `rt.set_mode_async(` so APFS fsync runs off-reactor after the 0ms TCP RST."),
    )
    check_invariants(errors, checks, "Gate atomicity invariant")


def check_shield_events_privacy(errors: list[str]) -> None:
    """防护记录 stores categories + counts only (never what the user visited) and never adds disk I/O
    to the 0ms gate path: proxy_gate.rs only enqueues; batching happens in shield_events.rs."""
    events = core_file("shield_events.rs")
    if not events.exists():
        errors.append(fail("EVENTS_NO_URL_FIELDS", "core/src/sys/shield_events.rs is missing.", "Keep the protection timeline in core/src/sys/shield_events.rs."))
        return
    ev = read_text(events)
    field_re = re.compile(r"^\s*(?:pub\s+)?([a-z_]*(?:url|host|path|domain)[a-z_]*)\s*:\s*(?:String|Option|Vec|&|u\d|i\d)", re.M)
    for m in field_re.finditer(ev):
        errors.append(fail("EVENTS_NO_URL_FIELDS", f"shield_events.rs declares field `{m.group(1)}`.", "Events carry only kind/detail/count — never URLs, hosts, paths or domains the user accessed."))
    dash = read_text(app_file("DashboardView.swift"))
    speed = dash.find('"重新测速"')
    sec = read_text(app_file("DashboardEventsSection.swift"))
    checks = (
        ("EVENTS_OFF_HOT_PATH", not re.search(r"append_jsonl|shield_events::(flush|record_now)|OpenOptions", read_text(core_file("proxy_gate.rs"))), "Only call `shield_events::record_gate_transition` (in-memory ring); the 5s flusher writes to disk."),
        ("EVENTS_TAB_NO_SPEEDTEST", speed != -1 and "nav.selectedSection == .radar" in dash[max(0, speed - 400):speed], "Wrap the speed-test button in `if nav.selectedSection == .radar` — every other page has its own action (重新体检, live timeline…)."),
        ("EVENTS_LIVE_REFRESH_CANCELLABLE", not re.search(r"static\s+let\s+\w+\s*=\s*Timer\.publish", sec) and ".task(id: isVisible)" in sec, "A static Timer or ungated task keeps waking minimized windows; use `.task(id: isVisible) { guard isVisible else { return }; while !Task.isCancelled { ... } }`."),
        ("EVENTS_OFF_HOT_PATH", has_all(ev, "fn record(", "RING_CAPACITY", "MAX_EVENTS: usize = 2000"), "Keep `record()` I/O-free (ring buffer) and the 2000-line rotation cap."),
    )
    check_invariants(errors, checks, "Events privacy invariant")


def check_phone_check_contract(errors: list[str]) -> None:
    """扫码给手机体检: short-lived (<= 300s), CSPRNG one-time token, and never a fake green."""
    pc, page, verdict = core_file("phone_check.rs"), ROOT / "core" / "assets" / "phone-check.html", core_file("phone_check_verdict.rs")
    if not all((pc.exists(), page.exists(), verdict.exists())):
        errors.append(fail("PHONE_CHECK_TTL", "phone_check.rs / phone_check_verdict.rs / core/assets/phone-check.html missing.", "Keep the phone check server, verdicts and page together."))
        return
    src, html, v = read_text(pc), read_text(page), read_text(verdict)
    ttl = re.search(r"PHONE_CHECK_TTL_SECS:\s*u64\s*=\s*(\d+)", src)
    checks = (
        ("PHONE_CHECK_TTL", all((bool(ttl), int(ttl.group(1)) <= 300 if ttl else False, '"/dev/urandom"' in src, not has_any(src, "SplitMix", "nanos"))), "Keep `PHONE_CHECK_TTL_SECS <= 300` and `csprng_token()` reading /dev/urandom."),
        ("PHONE_CHECK_TTL", all((not re.search(r"TcpStream::connect|copy_bidirectional|reqwest", read_prod(pc)), has_all(src, '"GET" =>', '"POST" =>'))), "No outbound connections from the page server; everything except the two token endpoints is 404."),
        ("PHONE_CHECK_NO_FAKE_GREEN", all(('status: "unknown"' in html, not re.search(r"unknown[\"']?\s*[:=?]\s*[\"']pass", html), "<script src" not in html)), "Undetectable results must stay `status: \"unknown\"`; inline vanilla JS only."),
        ("PHONE_CHECK_DNS_PROBE", all(('"https://" + randomHex32() + ".edns.ip-api.com/json"' in html, not re.search(r"http://(?!www\.w3\.org/)", html))), "Probe `https://<32-hex>.edns.ip-api.com/json` via randomHex32() so mobile HTTPS pages avoid mixed-content blocks."),
        ("PHONE_CHECK_NO_FAKE_GREEN", has_all(v, "classify_edns(", '"dns", "DNS 泄露", STATUS_FAIL', '"dns", "DNS 泄露", STATUS_UNKNOWN', '("dns", STATUS_FAIL)'), "Never fake green when DNS resolver geography is missing; keep classify_edns, STATUS_FAIL red-line cap, and STATUS_UNKNOWN fallback."),
        ("PHONE_CHECK_DNS_CSP", "https://*.edns.ip-api.com" in src, "Allow `https://*.edns.ip-api.com` in connect-src so LAN-mode mobile DNS probes are not blocked by CSP."),
    )
    check_invariants(errors, checks, "Phone check invariant")


def check_node_switch_contract(errors: list[str]) -> None:
    """同地区自动换节点: same country only, fail-closed gate, rate limited, loopback only, opt-in."""
    ns, ex, sw = core_file("node_switch.rs"), core_file("node_switch_exec.rs"), app_file("MihomoNodeSwitcher.swift")
    if not all((ns.exists(), ex.exists(), sw.exists())):
        errors.append(fail("NODE_SWITCH_SAME_REGION", "node_switch.rs / node_switch_exec.rs / MihomoNodeSwitcher.swift missing.", "Keep policy in Rust, execution split as designed."))
        return
    policy, exec_, swift = read_text(ns), read_text(ex), read_text(sw)
    decide = policy[policy.find("pub fn decide"):policy.find("pub fn plan")]
    begin = exec_[exec_.find("pub fn begin"):exec_.find("async fn probe_three")]
    complete = exec_[exec_.find("pub fn complete"):exec_.find("pub fn restore")]
    calls = re.findall(r"await\s+performSwitch\(group:[^)]*?to:\s*([a-zA-Z_.]+)", swift)
    ctl = read_text(core_file("mihomo_ctl.rs"))
    kw = read_text(app_file("KernelWatchers.swift"))
    monitor = kw[kw.find("final class MihomoEventMonitor"):kw.find("final class SystemRouteWatcher")]
    checks = (
        ("NODE_SWITCH_SAME_REGION", all(("same_region_candidates(" in decide, "region != country" in policy)), "`decide` must rank only `same_region_candidates` (country must match; unknown country ⇒ excluded)."),
        ("NODE_SWITCH_SAME_REGION", has_all(exec_, "不跨国", "expected_country"), "`verify_new_exit` must reject a different country before rebinding."),
        ("NODE_SWITCH_SAME_REGION", all((bool(calls), all(c == "target" for c in calls), "decision.target" in swift)), "Only call performSwitch with `decision.target` from `planNodeSwitch`."),
        ("NODE_SWITCH_RATE_LIMIT", all((bool(re.search(r"MIN_SWITCH_INTERVAL_SECS:\s*i64\s*=\s*30\s*\*\s*60", policy)), bool(re.search(r"MAX_SWITCHES_PER_DAY:\s*usize\s*=\s*3\b", policy)))), "Keep MIN_SWITCH_INTERVAL_SECS = 30 * 60 and MAX_SWITCHES_PER_DAY = 3 in core/src/spaces/node_switch.rs."),
        ("NODE_SWITCH_FAIL_CLOSED", has_all(begin, 'send_gate_control(cfg, "pause_switch", Some(PAUSE_REASON))', "invalidate_verified_exit_lease", "rate_limit("), "Keep the begin() order in node_switch_exec.rs."),
        ("NODE_SWITCH_FAIL_CLOSED", 0 <= complete.find("verify_new_exit") <= complete.find('send_gate_control(cfg, "open_switch", Some(PAUSE_REASON))'), "Open only after verify_new_exit succeeds."),
        ("BOUNDED_RADAR_PAYLOAD", all(("mihomoSelections()" in monitor, '"/proxies"' not in monitor)), "Keep full node lists and latency histories off the polling FFI path."),
        ("MIHOMO_LOOPBACK_ONLY", all((not re.search(r"URLSession|URLRequest", monitor), has_all(monitor, "mihomoRequest(", "mihomoAvailable()"))), "Poll /configs + /proxies via CoreWorkerClient.mihomoRequest and discover via mihomoAvailable()."),
        ("MIHOMO_LOOPBACK_ONLY", all((not re.search(r"URLSession|URLRequest", swift), "mihomoRequest(" in swift)), "Route every controller call through CoreWorkerClient.mihomoRequest (core/src/spaces/mihomo_ctl.rs)."),
        ("MIHOMO_LOOPBACK_ONLY", has_all(ctl, "is_loopback()", "owned_socket", "fn allowed(", 'send(c, "GET", "/version"', "if !allowed(method, path)"), "Only dial user-owned Unix sockets or loopback TCP, and only whitelisted GET/PUT paths."),
        ("NODE_SWITCH_OPT_IN", bool(re.search(r"autoKey\)\s*as\?\s*Bool\s*\?\?\s*false", swift)), "Default `sameRegionAutoSwitch` to false."),
    )
    check_invariants(errors, checks, "Node switch invariant")


def check_sleep_is_not_an_incident(errors: list[str]) -> None:
    """A Mac going to sleep closes the gate on purpose. That pause (and the DarkWake reconnects it
    refuses) must never be sold as 断流 / 拦停 / recovery time, in Rust or in the app."""
    ev = read_text(core_file("shield_events.rs"))
    summ = ev[ev.find("pub fn summarize"):ev.find("pub fn weekly_summary")]
    if not has_all(summ, "tag_sleep_episodes(", "is_sleep_related("):
        errors.append(fail("SLEEP_NOT_AN_INCIDENT", "`summarize` counts sleep pauses / sleep-time reconnects as protections.", "Tag episodes with `tag_sleep_episodes` and skip `is_sleep_related` events."))
    if 'record(kind::LEAK_BLOCKED, ""' in ev:
        errors.append(fail("SLEEP_NOT_AN_INCIDENT", "leak_blocked samples are recorded without their pause cause.", "Record `leak_cause(reason)` so sleep-time blocks are tagged `wake`."))
    store, ana = read_text(app_file("ShieldEventsStore.swift")), read_text(app_file("ShieldEventsAnalytics.swift"))
    if "唤醒时自动暂停" in store or not has_all(ana, "tagSleepEpisodes(rawEvents)", "isSleepRelated"):
        errors.append(fail("SLEEP_NOT_AN_INCIDENT", "The app labels the sleep pause as a wake pause or counts it as 断流/拦停/复原.", "Pause happens when the Mac SLEEPS; tag episodes in `GuardianBoardSnapshot.build` and exclude `isSleepRelated` from metrics."))


def _collect_switch_pause_reasons(auto: str) -> set[str]:
    sw_block_m = re.search(r"const\s+SWITCH_PAUSE_REASONS\s*:\s*&\[&str\]\s*=\s*&\[([^\]]+)\]", auto, re.S)
    sw_body = sw_block_m.group(1) if sw_block_m else ""
    covered = set(re.findall(r'"([^"]+)"', sw_body))
    for mod, ident in re.findall(r"crate::([a-z0-9_]+)::([A-Z0-9_]+)", sw_body):
        cm = re.search(rf'const\s+{re.escape(ident)}\s*:\s*&str\s*=\s*"([^"]+)"', read_text(core_file(f"{mod}.rs")))
        if cm:
            covered.add(cm.group(1))
    return covered


def _resolve_pause_reason(arg: str, prod: str) -> str | None:
    if arg.startswith('"') and arg.endswith('"'):
        return arg[1:-1]
    ident = arg.split("::")[-1]
    origin = read_text(core_file(arg.split("::")[0] + ".rs")) if re.fullmatch(r"[a-z0-9_]+::[A-Z0-9_]+", arg) else prod
    cm = re.search(rf'const\s+{re.escape(ident)}\s*:\s*&str\s*=\s*"([^"]+)"', origin)
    return cm.group(1) if cm else None


def _scan_rust_file_pause_and_kills(rs_path: pathlib.Path, covered_reasons: set[str], errors: list[str]) -> None:
    prod, rel = read_prod(rs_path), rs_path.relative_to(ROOT).as_posix()
    for pm in re.finditer(r'send_gate_control\([^)]*,\s*"pause(?:_switch)?",\s*Some\(([^)]+)\)', prod):
        arg = pm.group(1).strip()
        reason_val = _resolve_pause_reason(arg, prod)
        if not reason_val or reason_val not in covered_reasons:
            errors.append(fail("PAUSE_REASON_RECOVERY_PARITY", f"{rel} pauses gate with `{arg}` (resolved: {reason_val!r}), which is missing from `SWITCH_PAUSE_REASONS` in core/src/runtime/autopilot.rs.", "Register every workflow pause reason in `SWITCH_PAUSE_REASONS` + inflight check so crashes never wedge the 0ms gate."))
    if rs_path.name not in {"guard.rs", "proc_audit.rs"} and re.search(r"(?<!_)kill_pids\(&", prod):
        errors.append(fail("KILL_ONLY_LIVE_CLAUDE_PIDS", f"{rel} SIGKILLs PIDs from an earlier snapshot.", "Use `proc_audit::kill_live_claude_pids` so a reused PID is never killed."))
    if 'Command::new("/usr/bin/pkill")' in prod:
        errors.append(fail("KILL_ONLY_LIVE_CLAUDE_PIDS", f"{rel} shells out to `/usr/bin/pkill`.", "Use `proc_audit` bundle-verified PID scans + `kill_live_claude_pids` instead of pkill."))
    if 'Command::new("/usr/bin/swift")' in prod:
        errors.append(fail("NO_SWIFT_SHIM_PROMPT", f"{rel} invokes `/usr/bin/swift` directly (triggers macOS CLT install popup on non-dev Macs).", "Check real Xcode/CLT swift paths before spawning Swift."))


def check_switch_pause_recovery_and_live_kill(errors: list[str]) -> None:
    """Nothing reopens a `paused` gate automatically, so every switch-owned pause needs a live marker
    and launch/wake recovery; kills from an old snapshot must re-verify the PID is still Claude."""
    auto, sx = read_text(core_file("autopilot.rs")), read_text(core_file("space_exit.rs"))
    if not has_all(auto, "recover_orphaned_switch_pause(cfg)", "probe_in_progress(cfg)"):
        errors.append(fail("ORPHANED_SWITCH_PAUSE_RECOVERY", "ensure_protection no longer recovers a pause orphaned by a crashed switch/probe.", "Keep `recover_orphaned_switch_pause` (pause -> trip, reopened only after a verified exit)."))
    if 'send_gate_control(cfg, "pause_switch", Some(PROBE_REASON))' in sx and "PROBE_MARKER" not in sx:
        errors.append(fail("ORPHANED_SWITCH_PAUSE_RECOVERY", "space_exit pauses the gate without a live-probe marker.", "Write `space-probe-inflight` before pausing and remove it after `restore_after_probe`."))
    covered_reasons = _collect_switch_pause_reasons(auto)
    for rs_path in rust_files():
        _scan_rust_file_pause_and_kills(rs_path, covered_reasons, errors)


def check_patrol_offline_is_not_a_finding(errors: list[str]) -> None:
    """A patrol that could not reach the network (Mac asleep) judged nothing: never report it as
    banned region / drift / 0 points / time-zone mismatch, never notify, never kill on it, and never
    kill while the gate already cut Claude's traffic or when only TUN timed out half-awake."""
    p = read_text(core_file("patrol.rs"))
    breach = p[p.find("let critical_network_breach"):p.find("if auto_kill && critical_network_breach")]
    if not (has_all(p, "network_unmeasured(", "patrol_gate_was_closed(", "is_half_awake_patrol(") and has_all(breach, "!offline", "!gate_closed", "has_confirmed_exit_mismatch(&purity)")):
        errors.append(fail("PATROL_OFFLINE_IS_NOT_A_FINDING", "Patrol can kill Claude or raise false drift alerts on an unmeasured/half-awake network or pre-closed gate.", "Gate `critical_network_breach` with `!offline && !gate_closed && (has_confirmed_exit_mismatch(&purity) || …)`, check `patrol_gate_was_closed` across pre+post defenses, and retry `is_half_awake_patrol` in `run_scheduled_patrol`."))
    if "run_scheduled_patrol" not in read_text(core_file("main.rs")):
        errors.append(fail("PATROL_OFFLINE_IS_NOT_A_FINDING", "The LaunchAgent patrol no longer retries an unmeasurable network.", "Use `patrol::run_scheduled_patrol` for `patrol --notify`."))
    if not has_all(read_text(app_file("ShieldEventsStore.swift")), "PatrolDigest.normalize(", '"offline"'):
        errors.append(fail("PATROL_OFFLINE_IS_NOT_A_FINDING", "The timeline shows an unmeasured patrol as N 项需要注意.", "Normalize offline runs to `offline` and show their details in the row."))


def _usage_guard_checks(ug: str) -> tuple[tuple[bool, str, str], ...]:
    guard, procs, main, patrol = (read_text(core_file(f)) for f in ("guard.rs", "proc_audit.rs", "main.rs", "patrol.rs"))
    exec_body = main.split("async fn cmd_exec_guarded", 1)[-1]
    verdict_idx, probe_idx = exec_body.find("usage_guard::enforce_at_launch("), exec_body.find("query_gate_status_brief(")
    launch = ug.split("pub fn launch_verdict", 1)[-1].split("\npub fn ", 1)[0]
    eval_body = ug.split("pub fn evaluate", 1)[-1].split("\npub fn ", 1)[0]
    block_body = ug.split("pub fn block_orchestrated", 1)[-1].split("\n}\n", 1)[0]
    return (
        (has_all(ug, "fn is_api_billed(", "!is_api_billed(envp)"), "API-key / cloud billed calls must never be flagged.", "Keep `is_subscription_headless = is_headless_invocation && !is_api_billed`."),
        (has_all(procs, "crate::usage_guard::is_subscription_headless(", "headless_cli_pids"), "proc_audit no longer reports subscription headless CLI processes.", "Push matching PIDs into `headless_cli_pids` inside the single process sweep (no second sweep)."),
        ("usage_guard::evaluate(cfg, &procs)" in guard, "audit_local_defenses no longer evaluates the usage guard.", "Call `crate::usage_guard::evaluate(cfg, &procs)` on the sweep already taken."),
        (verdict_idx != -1 and (probe_idx == -1 or verdict_idx < probe_idx) and "match launch_verdict(cfg, pass_args)" in ug, "exec-cli does not check 用法守则 before probing the exit.", "Call `usage_guard::enforce_at_launch(` at the top of `cmd_exec_guarded` (it matches `launch_verdict`) so strict mode refuses before any network work."),
        ("inspect_claude_processes(" in block_body, "block_orchestrated kills without re-verifying PIDs.", "Re-sweep and keep only PIDs still in `headless_cli_pids` with an AI driver (PID reuse safe)."),
        (ug.count("is_api_billed_in_config_dir(") >= 2, "Settings-file API billing (Company API / CC Switch) is not honored.", "Detect `apiKeyHelper` / API-key / cloud env in `settings.json` via `is_api_billed_in_config_dir(` and skip those processes and launch checks."),
        (has_all(ug, "BURST_EVAL_EVERY", "FIRST_READ_TAIL_BYTES", "cursors"), "Hourly usage must stay throttled and incremental.", "Re-read session logs at most once a minute from a per-file cursor; never re-read whole transcripts."),
        ("is_api_billed_in_config_dir(" in launch and "pid_is_api_billed_by_settings(" in eval_body and "pid_is_api_billed_by_settings(" in block_body, "An API-billed process or project config can be flagged or killed.", "Honor `is_api_billed_in_config_dir(` in `launch_verdict` (incl. project-local `.claude`) and skip `pid_is_api_billed_by_settings(` in both `evaluate` and `block_orchestrated`."),
        ("auto_kill && defenses.usage.strict" in patrol, "patrol --no-kill can still end processes through strict mode.", "Gate the 用法守则 kill on `auto_kill && defenses.usage.strict` in patrol.rs so `--no-kill` always reports without killing."),
    )


def check_usage_guard_wired(errors: list[str]) -> None:
    """用法守则: AI-driven headless calls on the consumer subscription are caught at launch (exec-cli,
    before any probe) and by the process sweep; API-key/cloud billing is never flagged; strict-mode
    kills re-verify each PID; notifications are throttled; copy never promises an account is safe."""
    ug_path = core_file("usage_guard.rs")
    if not ug_path.exists():
        errors.append(fail("USAGE_GUARD_WIRED", "core/src/runtime/usage_guard.rs is missing.", "Keep the usage guard (用法守则) in core/src/runtime/usage_guard.rs."))
        return
    ug = read_text(ug_path)
    for ok, what, how in _usage_guard_checks(ug):
        if not ok:
            errors.append(fail("USAGE_GUARD_WIRED", what, how))
    for phrase in ("不会被封", "保证不封", "绝对安全", "永不封号"):
        if phrase in ug:
            errors.append(fail("USAGE_GUARD_WIRED", f"usage_guard.rs promises safety (`{phrase}`).", "Network-layer honesty: rules lower risk, never guarantee an account (principle 5)."))
    if not (
        "usageNotifyWindow" in read_text(app_file("ShieldUsageGuard.swift"))
        and "UsageGuardAlertCard(" in read_text(app_file("PopoverView.swift"))
        and "UsageGuardSettingsCard(" in read_text(app_file("DashboardSettingsSection.swift"))
    ):
        errors.append(fail("USAGE_GUARD_WIRED", "The app lost the 用法守则 card, settings switch or notification throttle.", "Show `UsageGuardAlertCard` in the popover, `UsageGuardSettingsCard` in 系统设置, and throttle alerts per driver (`usageNotifyWindow`)."))
