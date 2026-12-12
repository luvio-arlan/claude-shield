"""Rust core invariants (gate, pf, events, phone check)."""

from __future__ import annotations

import re
import subprocess

from .common import *  # noqa: F401,F403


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
        probe_gate = pool_text.split("fn is_safe_to_probe_anthropic_api(")[-1].split("\n}", 1)[0]
        if "!cfg.is_ip_configured()" not in probe_gate:
            errors.append(fail("NO_UNBOUND_API_PROBE", "API latency probes need a configured exit IP.", "Reject unconfigured exits before comparing channel IPs."))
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
        if re.search(r"http://\{[a-zA-Z0-9_]+:016x\}\.edns\.ip-api\.com", dns_text):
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
        win_proc_rs = ROOT / "core" / "src" / "platform" / "windows" / "proc_win.rs"
        win_proc_text = win_proc_rs.read_text(encoding="utf-8") if win_proc_rs.exists() else ""
        if (
            "fn is_non_anthropic_gateway_url(" not in proc_text
            or "fn is_custom_gateway_cli_env(" not in proc_text
            or "is_custom_gateway_cli_env(&envp)" not in proc_text
            or "is_custom_gateway_cli_env(&envp)" not in win_proc_text
        ):
            errors.append(
                fail(
                    "CUSTOM_GATEWAY_CLI_EXEMPT_FAIL_CLOSED",
                    "macOS/Windows CLI process audit lost fail-closed custom non-Anthropic gateway exemption.",
                    "Keep `is_non_anthropic_gateway_url` + `is_custom_gateway_cli_env(&envp)` wired in both `core/src/proc_audit.rs` and `core/src/platform/windows/proc_win.rs`.",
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
    cargo_text = CARGO_TOML.read_text(encoding="utf-8") if CARGO_TOML.exists() else ""
    ffi_rs = ROOT / "core" / "src" / "ffi.rs"
    ffi_text = ffi_rs.read_text(encoding="utf-8") if ffi_rs.exists() else ""
    if 'panic = "unwind"' not in cargo_text or "std::panic::catch_unwind" not in ffi_text or "c_str_opt_allow_empty" not in ffi_text:
        errors.append(
            fail(
                "FFI_PANIC_SAFE",
                "FFI boundary lost panic unwind protection or empty-string node unbind helper.",
                'Keep `panic = "unwind"` in core/Cargo.toml, wrap every `extern "C"` entrypoint in `catch_unwind`, and use `c_str_opt_allow_empty` for `mihomo_group`/`mihomo_node`.',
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

    for label, p in (
        ("core/src/gate_policy.rs", ROOT / "core" / "src" / "gate_policy.rs"),
        ("core/src/mobile/rules.rs", ROOT / "core" / "src" / "mobile" / "rules.rs"),
        ("windows/aegis/src/rules.rs", ROOT / "windows" / "aegis" / "src" / "rules.rs"),
        ("browser/Sources/AegisEngine.swift", BROWSER_SOURCES_DIR / "AegisEngine.swift"),
    ):
        if p.exists():
            prod = p.read_text(encoding="utf-8").split("#[cfg(test)]", 1)[0]
            for host in ('"growthbook.io"', '"featureassets.org"'):
                if host in prod:
                    errors.append(fail("VOICE_FLAGS_NOT_BLOCKED", f"{label} blocks feature-flag host {host}.", "Keep growthbook.io and featureassets.org unblocked so Claude dictation interim-typing (`forward_interims=typed`) stays intact."))

    gate_rs = (ROOT / "core" / "src" / "proxy_gate.rs").read_text(encoding="utf-8")
    ipc_rs = (ROOT / "core" / "src" / "gate_ipc.rs").read_text(encoding="utf-8")
    spawn_rs = (ROOT / "core" / "src" / "macos_spawn.rs").read_text(encoding="utf-8")
    if "COPY_BUF_SIZE: usize = 16 * 1024;" not in gate_rs or "TCP_KEEPINTVL_OPT" not in ipc_rs or "TCP_KEEPCNT_OPT" not in ipc_rs or "POSIX_SPAWN_SETPGROUP" not in spawn_rs:
        errors.append(fail("GATE_STREAMING_TUNING", "Gate streaming/keepalive/process-group tuning regressed.", "Keep 16 KiB TLS-aligned gate buffers in proxy_gate.rs, TCP_KEEPINTVL/TCP_KEEPCNT in gate_ipc.rs, and POSIX_SPAWN_SETPGROUP in macos_spawn.rs."))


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
         "Keep the 5-step OnboardingWizardView with System-Level Anti-Leak defaulting to ON (with transparent disclosure & 1-click restore)."),
    ]
    vm_sw = (APP_SOURCES_DIR / "ShieldViewModel.swift").read_text(encoding="utf-8")
    vm_act_sw = (APP_SOURCES_DIR / "ShieldViewModelActions.swift").read_text(encoding="utf-8")
    app_del_sw = (APP_SOURCES_DIR / "AppDelegate.swift").read_text(encoding="utf-8")
    router_path = APP_SOURCES_DIR / "SystemURLRouter.swift"
    gate_ipc_rs = (ROOT / "core" / "src" / "gate_ipc.rs").read_text(encoding="utf-8")
    setup_rs = (ROOT / "core" / "src" / "setup.rs").read_text(encoding="utf-8")
    vault_rs = (ROOT / "core" / "src" / "app_vault.rs").read_text(encoding="utf-8")

    pf_rules_rs = (ROOT / "core" / "src" / "pf_rules.rs").read_text(encoding="utf-8")
    bridge_sw = (APP_SOURCES_DIR / "RustCoreBridge.swift").read_text(encoding="utf-8")
    setup_scripts_rs = (ROOT / "core" / "src" / "setup_scripts.rs").read_text(encoding="utf-8")
    uninstall_rs = (ROOT / "core" / "src" / "uninstall.rs").read_text(encoding="utf-8")
    idx_inet6 = pf_rules_rs.find("block drop out quick inet6")
    idx_udp_quic = pf_rules_rs.find("block drop out quick inet proto udp")
    idx_utun = pf_rules_rs.find("pass quick on utun")
    boot_body = pf_rs[pf_rs.find("pub fn boot_reload_pf_guard"):]

    checks.extend([
        ("PF_DAEMON_ROOT_OWNED_HELPER",
         'PF_HELPER_PATH: &str = "/Library/PrivilegedHelperTools/com.local.claude.shield.pf"' in pf_rs
         and "write_atomic_root_file(PF_HELPER_PATH" in pf_rs,
         "Copy the pf boot helper binary into root-owned /Library/PrivilegedHelperTools/com.local.claude.shield.pf (0:0 0755) and point LaunchDaemon exclusively to it."),
        ("PF_BLOCK_BEFORE_UTUN",
         idx_inet6 != -1 and idx_udp_quic != -1 and idx_utun != -1 and idx_inet6 < idx_utun and idx_udp_quic < idx_utun
         and "223.5.5.5" in pf_rules_rs and "fs::read_to_string(PF_ANCHOR_PATH)" in boot_body,
         "Place IPv6 and QUIC/WebRTC blocks BEFORE `pass quick on utun`, keep physical-NIC DoH blocks in core/src/pf_rules.rs, and preserve the root-owned anchor file in `boot_reload_pf_guard`."),
        ("MULTI_SHELL_SETUP_UNINSTALL_PARITY",
         '".zshenv"' in setup_rs and "config.fish" in setup_rs and '".zshenv"' in uninstall_rs and "config.fish" in uninstall_rs,
         "Inject and remove Claude Shield PATH blocks across zsh (.zshrc/.zshenv/.zprofile), bash (.bash_profile/.bashrc), and fish (.config/fish/config.fish) symmetrically."),
        ("NO_SHELL_INJECTION_PRIVILEGED",
         "on run argv" in bridge_sw and "quoted form of" in bridge_sw and 'do shell script "\\(shellCmd)"' not in bridge_sw
         and "CommandLine.arguments" in uninstall_rs,
         "Pass privileged pf-guard arguments via AppleScript `on run argv` + `quoted form of` (never shell string interpolation) and pass bundle IDs to Swift via `CommandLine.arguments`."),
        ("SETUP_PRESERVES_NATIVE_SYMLINK",
         "symlink_metadata" in setup_rs and "orig_claude_symlink" in setup_rs and "orig_claude_symlink" in uninstall_rs,
         "Detect and preserve native `~/.local/bin/claude` symlinks in core/src/setup.rs and restore them in core/src/uninstall.rs."),
        ("UPDATER_ABANDON_PROCESS_GROUP",
         "<key>AbandonProcessGroup</key><true/>" in setup_scripts_rs and "<key>AbandonProcessGroup</key><true/>" in bridge_sw,
         "Set `<key>AbandonProcessGroup</key><true/>` on the radar LaunchAgent plist in both Rust and Swift so detached self-updaters survive app quit."),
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
        ("APP_VAULT_NO_MID_COPY_YANK",
         "is_app_bundle_ready_for_vault" in vault_rs
         and "CodeResources" in vault_rs
         and "631_152_000" in vault_rs,
         "Guard hide_original_claude_app behind is_app_bundle_ready_for_vault (birthtime sentinel, Info.plist/CodeResources, and mtime quiescence) so Finder DMG copies into /Applications are never moved mid-copy."),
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
    atomic = (ROOT / "core/src/fs_atomic.rs").read_text(encoding="utf-8")
    if ("fs::write(path" in g or "crate::fs_atomic::write_atomic(path, bytes, 0o600)" not in pol
            or "fs::rename(&tmp, path)" not in atomic or ".create_new(true)" not in atomic):
        errors.append(fail("GATE_STATE_ATOMIC", "gate_mode.state is not persisted via tmp + rename.", "Use `persist_mode_atomic` in core/src/gate_policy.rs."))
    if '"state_corrupt"' not in pol:
        errors.append(fail("GATE_STATE_FAIL_CLOSED", "Unknown persisted gate state does not fail closed.", "Map unrecognised `gate_mode.state` tokens to `TrippedDrift(\"state_corrupt\")`."))
    restore = g[g.index("pub fn new_for_config"):g.index("fn new_with_state")]
    if "GateMode::Open" in restore:
        errors.append(fail("GATE_RESTORE_FAIL_CLOSED", "Gate startup defaults to Open.", "Only restore Open from verified, boot-bound state."))
    if "mode_write" not in body:
        errors.append(fail("GATE_SET_MODE_SERIAL", "`GateRuntime::set_mode` is not serialised by `mode_write`.", "Hold `mode_write` across CAS + reason + persist so disk order always equals memory order (a stale `open` on disk would reopen the gate after restart)."))
    loop_body = g[g.find("pub async fn run_gate_daemon_with_listeners"):g.find("pub async fn run_gate_daemon(")]
    if loop_body.count(".accept() =>") != loop_body.count("accept_error_backoff().await"):
        errors.append(fail("GATE_ACCEPT_BACKOFF", "A gate accept branch has no `accept_error_backoff()` on error.", "EMFILE/ENFILE make `accept()` fail instantly; back off or the single-threaded gate spins at 100% CPU."))
    if not 0 <= atomic.find("file.sync_all()?") < atomic.find("fs::rename(&tmp, path)"):
        errors.append(fail("ATOMIC_WRITE_FSYNC", "Shared atomic writer must sync before rename.", "Sync the temporary file before publishing gate state or settings."))
    ipc_start = g.find("async fn handle_ipc_client")
    ipc_end = g.find("pub async fn run_gate_daemon_with_listeners")
    if ipc_start != -1 and ipc_end > ipc_start:
        ipc_body = g[ipc_start:ipc_end]
        if "rt.set_mode_async(" not in ipc_body or "rt.set_mode(" in ipc_body:
            errors.append(fail("NO_SYNC_FS_IN_GATE_IPC", "handle_ipc_client calls blocking `rt.set_mode(` on the single-threaded Tokio reactor.", "Route IPC mode switches through `rt.set_mode_async(` so APFS fsync runs off-reactor after the 0ms TCP RST."))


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
    if speed == -1 or "nav.selectedSection == .radar" not in dash[max(0, speed - 400):speed]:
        errors.append(fail("EVENTS_TAB_NO_SPEEDTEST", "The Console header shows 重新测速 outside the radar page.", "Wrap the speed-test button in `if nav.selectedSection == .radar` — every other page has its own action (重新体检, live timeline…)."))
    sec = (APP_SOURCES_DIR / "DashboardEventsSection.swift").read_text(encoding="utf-8")
    if re.search(r"static\s+let\s+\w+\s*=\s*Timer\.publish", sec) or ".task(id: isVisible)" not in sec:
        errors.append(fail("EVENTS_LIVE_REFRESH_CANCELLABLE", "防护记录 live refresh must be a visibility-gated `.task(id: isVisible)` loop.", "A static Timer or ungated task keeps waking minimized windows; use `.task(id: isVisible) { guard isVisible else { return }; while !Task.isCancelled { ... } }`."))
    if "fn record(" not in ev or "RING_CAPACITY" not in ev or "MAX_EVENTS: usize = 2000" not in ev:
        errors.append(fail("EVENTS_OFF_HOT_PATH", "shield_events.rs lost its ring buffer / 2000-line cap.", "Keep `record()` I/O-free (ring buffer) and the 2000-line rotation cap."))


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
    if '"https://" + randomHex32() + ".edns.ip-api.com/json"' not in html or re.search(r"http://(?!www\.w3\.org/)", html):
        errors.append(fail("PHONE_CHECK_DNS_PROBE", "phone-check.html lost its HTTPS 32-char nonce EDNS DNS leak probe.", "Probe `https://<32-hex>.edns.ip-api.com/json` via randomHex32() so mobile HTTPS pages avoid mixed-content blocks."))
    if (
        "classify_edns(" not in v
        or '"dns", "DNS 泄露", STATUS_FAIL' not in v
        or '"dns", "DNS 泄露", STATUS_UNKNOWN' not in v
        or '("dns", STATUS_FAIL)' not in v
    ):
        errors.append(fail("PHONE_CHECK_NO_FAKE_GREEN", "Phone DNS leak verdict must use shared classify_edns with explicit FAIL and UNKNOWN branches.", "Never fake green when DNS resolver geography is missing; keep classify_edns, STATUS_FAIL red-line cap, and STATUS_UNKNOWN fallback."))
    if "https://*.edns.ip-api.com" not in src:
        errors.append(fail("PHONE_CHECK_DNS_CSP", "core/src/phone_check.rs CSP connect-src does not allow https://*.edns.ip-api.com.", "Allow `https://*.edns.ip-api.com` in connect-src so LAN-mode mobile DNS probes are not blocked by CSP."))


def check_node_switch_contract(errors: list[str]) -> None:
    """同地区自动换节点: same country only, fail-closed gate, rate limited, loopback only, opt-in."""
    ns = ROOT / "core" / "src" / "node_switch.rs"
    ex = ROOT / "core" / "src" / "node_switch_exec.rs"
    sw = APP_SOURCES_DIR / "MihomoNodeSwitcher.swift"
    if not (ns.exists() and ex.exists() and sw.exists()):
        errors.append(fail("NODE_SWITCH_SAME_REGION", "node_switch.rs / node_switch_exec.rs / MihomoNodeSwitcher.swift missing.", "Keep policy in Rust, execution split as designed."))
        return
    policy = ns.read_text(encoding="utf-8")
    exec_ = ex.read_text(encoding="utf-8")
    swift = sw.read_text(encoding="utf-8")
    decide = policy[policy.find("pub fn decide"):policy.find("pub fn plan")]
    if "same_region_candidates(" not in decide or "region != country" not in policy:
        errors.append(fail("NODE_SWITCH_SAME_REGION", "The switch decision no longer goes through the same-region filter.", "`decide` must rank only `same_region_candidates` (country must match; unknown country ⇒ excluded)."))
    if "不跨国" not in exec_ or "expected_country" not in exec_:
        errors.append(fail("NODE_SWITCH_SAME_REGION", "New exit is not re-verified to be in the same country.", "`verify_new_exit` must reject a different country before rebinding."))
    calls = re.findall(r"await\s+performSwitch\(group:[^)]*?to:\s*([a-zA-Z_.]+)", swift)
    if not calls or any(c != "target" for c in calls) or "decision.target" not in swift:
        errors.append(fail("NODE_SWITCH_SAME_REGION", "MihomoNodeSwitcher switches to a node not chosen by the Rust plan.", "Only call performSwitch with `decision.target` from `planNodeSwitch`."))
    if not re.search(r"MIN_SWITCH_INTERVAL_SECS:\s*i64\s*=\s*30\s*\*\s*60", policy) or not re.search(r"MAX_SWITCHES_PER_DAY:\s*usize\s*=\s*3\b", policy):
        errors.append(fail("NODE_SWITCH_RATE_LIMIT", "Node switch rate limit constants changed (must be 30 min / 3 per day).", "Keep MIN_SWITCH_INTERVAL_SECS = 30 * 60 and MAX_SWITCHES_PER_DAY = 3 in core/src/node_switch.rs."))
    begin = exec_[exec_.find("pub fn begin"):exec_.find("async fn probe_three")]
    complete = exec_[exec_.find("pub fn complete"):exec_.find("pub fn restore")]
    if 'send_gate_control(cfg, "pause_switch", Some(PAUSE_REASON))' not in begin or "invalidate_verified_exit_lease" not in begin or "rate_limit(" not in begin:
        errors.append(fail("NODE_SWITCH_FAIL_CLOSED", "begin() must rate-limit, pause the gate and invalidate the exit lease before any switch.", "Keep the begin() order in node_switch_exec.rs."))
    if complete.find("verify_new_exit") == -1 or complete.find('send_gate_control(cfg, "open_switch", Some(PAUSE_REASON))') < complete.find("verify_new_exit"):
        errors.append(fail("NODE_SWITCH_FAIL_CLOSED", "complete() reopens the gate before the new exit is verified.", "Open only after verify_new_exit succeeds."))
    ctl_path = ROOT / "core" / "src" / "mihomo_ctl.rs"
    ctl = ctl_path.read_text(encoding="utf-8") if ctl_path.exists() else ""
    kw = (APP_SOURCES_DIR / "KernelWatchers.swift").read_text(encoding="utf-8")
    monitor = kw[kw.find("final class MihomoEventMonitor"):kw.find("final class SystemRouteWatcher")]
    if "mihomoSelections()" not in monitor or '"/proxies"' in monitor:
        errors.append(fail("BOUNDED_RADAR_PAYLOAD", "The radar must only import selected group names.", "Keep full node lists and latency histories off the polling FFI path."))
    if re.search(r"URLSession|URLRequest", monitor) or "mihomoRequest(" not in monitor or "mihomoAvailable()" not in monitor:
        errors.append(fail("MIHOMO_LOOPBACK_ONLY", "MihomoEventMonitor talks to mihomo on its own (misses Clash Verge service-mode Unix sockets).", "Poll /configs + /proxies via CoreWorkerClient.mihomoRequest and discover via mihomoAvailable()."))
    if re.search(r"URLSession|URLRequest", swift) or "mihomoRequest(" not in swift:
        errors.append(fail("MIHOMO_LOOPBACK_ONLY", "MihomoNodeSwitcher opens its own network connections.", "Route every controller call through CoreWorkerClient.mihomoRequest (core/src/mihomo_ctl.rs)."))
    if "is_loopback()" not in ctl or "owned_socket" not in ctl or "fn allowed(" not in ctl or 'send(c, "GET", "/version"' not in ctl or "if !allowed(method, path)" not in ctl:
        errors.append(fail("MIHOMO_LOOPBACK_ONLY", "mihomo_ctl.rs lost its loopback / owned-socket / GET-PUT whitelist checks.", "Only dial user-owned Unix sockets or loopback TCP, and only whitelisted GET/PUT paths."))
    if not re.search(r"autoKey\)\s*as\?\s*Bool\s*\?\?\s*false", swift):
        errors.append(fail("NODE_SWITCH_OPT_IN", "Same-region auto switch must default to OFF (notify only).", "Default `sameRegionAutoSwitch` to false."))


def check_sleep_is_not_an_incident(errors: list[str]) -> None:
    """A Mac going to sleep closes the gate on purpose. That pause (and the DarkWake reconnects it
    refuses) must never be sold as 断流 / 拦停 / recovery time, in Rust or in the app."""
    ev = (ROOT / "core" / "src" / "shield_events.rs").read_text(encoding="utf-8")
    summ = ev[ev.find("pub fn summarize"):ev.find("pub fn weekly_summary")]
    if "tag_sleep_episodes(" not in summ or "is_sleep_related(" not in summ:
        errors.append(fail("SLEEP_NOT_AN_INCIDENT", "`summarize` counts sleep pauses / sleep-time reconnects as protections.", "Tag episodes with `tag_sleep_episodes` and skip `is_sleep_related` events."))
    if "record(kind::LEAK_BLOCKED, \"\"" in ev:
        errors.append(fail("SLEEP_NOT_AN_INCIDENT", "leak_blocked samples are recorded without their pause cause.", "Record `leak_cause(reason)` so sleep-time blocks are tagged `wake`."))
    store = (APP_SOURCES_DIR / "ShieldEventsStore.swift").read_text(encoding="utf-8")
    ana = (APP_SOURCES_DIR / "ShieldEventsAnalytics.swift").read_text(encoding="utf-8")
    if "唤醒时自动暂停" in store or "tagSleepEpisodes(rawEvents)" not in ana or "isSleepRelated" not in ana:
        errors.append(fail("SLEEP_NOT_AN_INCIDENT", "The app labels the sleep pause as a wake pause or counts it as 断流/拦停/复原.", "Pause happens when the Mac SLEEPS; tag episodes in `GuardianBoardSnapshot.build` and exclude `isSleepRelated` from metrics."))


def check_switch_pause_recovery_and_live_kill(errors: list[str]) -> None:
    """Nothing reopens a `paused` gate automatically, so every switch-owned pause needs a live marker
    and launch/wake recovery; kills from an old snapshot must re-verify the PID is still Claude."""
    src = ROOT / "core" / "src"
    auto = (src / "autopilot.rs").read_text(encoding="utf-8")
    sx = (src / "space_exit.rs").read_text(encoding="utf-8")
    if "recover_orphaned_switch_pause(cfg)" not in auto or "probe_in_progress(cfg)" not in auto:
        errors.append(fail("ORPHANED_SWITCH_PAUSE_RECOVERY", "ensure_protection no longer recovers a pause orphaned by a crashed switch/probe.", "Keep `recover_orphaned_switch_pause` (pause -> trip, reopened only after a verified exit)."))
    if 'send_gate_control(cfg, "pause_switch", Some(PROBE_REASON))' in sx and "PROBE_MARKER" not in sx:
        errors.append(fail("ORPHANED_SWITCH_PAUSE_RECOVERY", "space_exit pauses the gate without a live-probe marker.", "Write `space-probe-inflight` before pausing and remove it after `restore_after_probe`."))
    sw_block_m = re.search(r"const\s+SWITCH_PAUSE_REASONS\s*:\s*&\[&str\]\s*=\s*&\[([^\]]+)\]", auto, re.S)
    sw_body = sw_block_m.group(1) if sw_block_m else ""
    covered_reasons = set(re.findall(r'"([^"]+)"', sw_body))
    for mod, ident in re.findall(r"crate::([a-z0-9_]+)::([A-Z0-9_]+)", sw_body):
        mod_path = src / f"{mod}.rs"
        if mod_path.exists():
            cm = re.search(rf'const\s+{re.escape(ident)}\s*:\s*&str\s*=\s*"([^"]+)"', mod_path.read_text(encoding="utf-8"))
            if cm:
                covered_reasons.add(cm.group(1))
    for rs_path in rust_files():
        prod = rs_path.read_text(encoding="utf-8").split("#[cfg(test)]")[0]
        rel = rs_path.relative_to(ROOT).as_posix()
        for pm in re.finditer(r'send_gate_control\([^)]*,\s*"pause(?:_switch)?",\s*Some\(([^)]+)\)', prod):
            arg = pm.group(1).strip()
            if arg.startswith('"') and arg.endswith('"'):
                reason_val = arg[1:-1]
            else:
                ident = arg.split("::")[-1]
                origin = prod
                if re.fullmatch(r"[a-z0-9_]+::[A-Z0-9_]+", arg):
                    path = src / (arg.split("::")[0] + ".rs")
                    origin = path.read_text(encoding="utf-8") if path.exists() else ""
                cm = re.search(rf'const\s+{re.escape(ident)}\s*:\s*&str\s*=\s*"([^"]+)"', origin)
                reason_val = cm.group(1) if cm else None
            if not reason_val or reason_val not in covered_reasons:
                errors.append(fail("PAUSE_REASON_RECOVERY_PARITY", f"{rel} pauses gate with `{arg}` (resolved: {reason_val!r}), which is missing from `SWITCH_PAUSE_REASONS` in core/src/autopilot.rs.", "Register every workflow pause reason in `SWITCH_PAUSE_REASONS` + inflight check so crashes never wedge the 0ms gate."))
        if rs_path.name not in {"guard.rs", "proc_audit.rs"} and re.search(r"(?<!_)kill_pids\(&", prod):
            errors.append(fail("KILL_ONLY_LIVE_CLAUDE_PIDS", f"{rel} SIGKILLs PIDs from an earlier snapshot.", "Use `proc_audit::kill_live_claude_pids` so a reused PID is never killed."))
        if 'Command::new("/usr/bin/pkill")' in prod:
            errors.append(fail("KILL_ONLY_LIVE_CLAUDE_PIDS", f"{rel} shells out to `/usr/bin/pkill`.", "Use `proc_audit` bundle-verified PID scans + `kill_live_claude_pids` instead of pkill."))
        if 'Command::new("/usr/bin/swift")' in prod:
            errors.append(fail("NO_SWIFT_SHIM_PROMPT", f"{rel} invokes `/usr/bin/swift` directly (triggers macOS CLT install popup on non-dev Macs).", "Check real Xcode/CLT swift paths before spawning Swift."))


def check_patrol_offline_is_not_a_finding(errors: list[str]) -> None:
    """A patrol that could not reach the network (Mac asleep) judged nothing: never report it as
    banned region / drift / 0 points / time-zone mismatch, never notify, never kill on it, and never
    kill while the gate already cut Claude's traffic or when only TUN timed out half-awake."""
    src = ROOT / "core" / "src"
    p = (src / "patrol.rs").read_text(encoding="utf-8")
    breach = p[p.find("let critical_network_breach"):p.find("if auto_kill && critical_network_breach")]
    if (
        "network_unmeasured(" not in p
        or "!offline" not in breach
        or "!gate_closed" not in breach
        or "has_confirmed_exit_mismatch(&purity)" not in breach
        or "patrol_gate_was_closed(" not in p
        or "is_half_awake_patrol(" not in p
    ):
        errors.append(fail("PATROL_OFFLINE_IS_NOT_A_FINDING", "Patrol can kill Claude or raise false drift alerts on an unmeasured/half-awake network or pre-closed gate.", "Gate `critical_network_breach` with `!offline && !gate_closed && (has_confirmed_exit_mismatch(&purity) || …)`, check `patrol_gate_was_closed` across pre+post defenses, and retry `is_half_awake_patrol` in `run_scheduled_patrol`."))
    if "run_scheduled_patrol" not in (src / "main.rs").read_text(encoding="utf-8"):
        errors.append(fail("PATROL_OFFLINE_IS_NOT_A_FINDING", "The LaunchAgent patrol no longer retries an unmeasurable network.", "Use `patrol::run_scheduled_patrol` for `patrol --notify`."))
    store = (APP_SOURCES_DIR / "ShieldEventsStore.swift").read_text(encoding="utf-8")
    if "PatrolDigest.normalize(" not in store or '"offline"' not in store:
        errors.append(fail("PATROL_OFFLINE_IS_NOT_A_FINDING", "The timeline shows an unmeasured patrol as N 项需要注意.", "Normalize offline runs to `offline` and show their details in the row."))


def check_usage_guard_wired(errors: list[str]) -> None:
    """用法守则: AI-driven headless calls on the consumer subscription are caught at launch (exec-cli,
    before any probe) and by the process sweep; API-key/cloud billing is never flagged; strict-mode
    kills re-verify each PID; notifications are throttled; copy never promises an account is safe."""
    src = ROOT / "core" / "src"
    ug_path = src / "usage_guard.rs"
    if not ug_path.exists():
        errors.append(fail("USAGE_GUARD_WIRED", "core/src/usage_guard.rs is missing.", "Keep the usage guard (用法守则) in core/src/usage_guard.rs."))
        return
    ug = ug_path.read_text(encoding="utf-8")
    guard = (src / "guard.rs").read_text(encoding="utf-8")
    procs = (src / "proc_audit.rs").read_text(encoding="utf-8")
    main = (src / "main.rs").read_text(encoding="utf-8")
    exec_body = main.split("async fn cmd_exec_guarded", 1)[-1]
    verdict_idx = exec_body.find("usage_guard::enforce_at_launch(")
    probe_idx = exec_body.find("query_gate_status_brief(")
    launch = ug.split("pub fn launch_verdict", 1)[-1].split("\npub fn ", 1)[0]
    eval_body = ug.split("pub fn evaluate", 1)[-1].split("\npub fn ", 1)[0]
    block_body = ug.split("pub fn block_orchestrated", 1)[-1].split("\n}\n", 1)[0]
    patrol = (src / "patrol.rs").read_text(encoding="utf-8")
    checks = [
        ("fn is_api_billed(" in ug and "!is_api_billed(envp)" in ug, "API-key / cloud billed calls must never be flagged.", "Keep `is_subscription_headless = is_headless_invocation && !is_api_billed`."),
        ("crate::usage_guard::is_subscription_headless(" in procs and "headless_cli_pids" in procs, "proc_audit no longer reports subscription headless CLI processes.", "Push matching PIDs into `headless_cli_pids` inside the single process sweep (no second sweep)."),
        ("usage_guard::evaluate(cfg, &procs)" in guard, "audit_local_defenses no longer evaluates the usage guard.", "Call `crate::usage_guard::evaluate(cfg, &procs)` on the sweep already taken."),
        (verdict_idx != -1 and (probe_idx == -1 or verdict_idx < probe_idx) and "match launch_verdict(cfg, pass_args)" in ug, "exec-cli does not check 用法守则 before probing the exit.", "Call `usage_guard::enforce_at_launch(` at the top of `cmd_exec_guarded` (it matches `launch_verdict`) so strict mode refuses before any network work."),
        ("inspect_claude_processes(" in ug.split("pub fn block_orchestrated", 1)[-1].split("\n}\n", 1)[0], "block_orchestrated kills without re-verifying PIDs.", "Re-sweep and keep only PIDs still in `headless_cli_pids` with an AI driver (PID reuse safe)."),
        ("is_api_billed_in_config_dir(" in ug and ug.count("is_api_billed_in_config_dir(") >= 2, "Settings-file API billing (Company API / CC Switch) is not honored.", "Detect `apiKeyHelper` / API-key / cloud env in `settings.json` via `is_api_billed_in_config_dir(` and skip those processes and launch checks."),
        ("BURST_EVAL_EVERY" in ug and "FIRST_READ_TAIL_BYTES" in ug and "cursors" in ug, "Hourly usage must stay throttled and incremental.", "Re-read session logs at most once a minute from a per-file cursor; never re-read whole transcripts."),
        ("is_api_billed_in_config_dir(" in launch and "pid_is_api_billed_by_settings(" in eval_body and "pid_is_api_billed_by_settings(" in block_body, "An API-billed process or project config can be flagged or killed.", "Honor `is_api_billed_in_config_dir(` in `launch_verdict` (incl. project-local `.claude`) and skip `pid_is_api_billed_by_settings(` in both `evaluate` and `block_orchestrated`."),
        ("auto_kill && defenses.usage.strict" in patrol, "patrol --no-kill can still end processes through strict mode.", "Gate the 用法守则 kill on `auto_kill && defenses.usage.strict` in patrol.rs so `--no-kill` always reports without killing."),
    ]
    for ok, what, how in checks:
        if not ok:
            errors.append(fail("USAGE_GUARD_WIRED", what, how))
    for phrase in ("不会被封", "保证不封", "绝对安全", "永不封号"):
        if phrase in ug:
            errors.append(fail("USAGE_GUARD_WIRED", f"usage_guard.rs promises safety (`{phrase}`).", "Network-layer honesty: rules lower risk, never guarantee an account (principle 5)."))
    swift = APP_SOURCES_DIR / "ShieldUsageGuard.swift"
    sw = swift.read_text(encoding="utf-8") if swift.exists() else ""
    pop = (APP_SOURCES_DIR / "PopoverView.swift").read_text(encoding="utf-8")
    settings = (APP_SOURCES_DIR / "DashboardSettingsSection.swift").read_text(encoding="utf-8")
    if "usageNotifyWindow" not in sw or "UsageGuardAlertCard(" not in pop or "UsageGuardSettingsCard(" not in settings:
        errors.append(fail("USAGE_GUARD_WIRED", "The app lost the 用法守则 card, settings switch or notification throttle.", "Show `UsageGuardAlertCard` in the popover, `UsageGuardSettingsCard` in 系统设置, and throttle alerts per driver (`usageNotifyWindow`)."))
