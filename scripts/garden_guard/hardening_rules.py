"""Hardening, concurrency, bounded-IO and comment-hygiene guardrails."""

from __future__ import annotations

import re
from pathlib import Path

from .common import *  # noqa: F401,F403

_MAX_ACTIVE_COMMENT_RATIO = 0.20
_MIN_COMMENT_CHECK_LINES = 40


def _read(path: Path) -> str:
    return path.read_text(encoding="utf-8") if path.exists() else ""


def _missing(text: str, tokens: tuple[str, ...]) -> list[str]:
    return [tok for tok in tokens if tok not in text]


def _check_gate_and_preempt_hardening(errors: list[str]) -> None:
    gate_rs = _read(ROOT / "core" / "src" / "proxy_gate.rs")
    vm_sw = _read(APP_SOURCES_DIR / "ShieldViewModel.swift")
    ag_sw = _read(BROWSER_SOURCES_DIR / "AegisGuard.swift")

    if _missing(gate_rs, ('"open_auto"', "fn try_open_auto_async(", "mode_seq")):
        errors.append(fail(
            "GATE_AUTO_REOPEN_GUARDED",
            "core/src/proxy_gate.rs lacks `open_auto` / `try_open_auto_async` / `mode_seq` persistence ordering.",
            "Keep `open_auto` refusing `GateMode::Paused` and serialize `mode_seq` so delayed opens cannot override closes.",
        ))
    if _missing(vm_sw, ('action: "open_auto"', "!self.isSystemAsleep && !self.spaceTransitionActive")):
        errors.append(fail(
            "GATE_AUTO_REOPEN_GUARDED",
            "ShieldViewModel.swift auto-reopens the gate without `open_auto` or sleep/transition guards.",
            "Send `action: \"open_auto\"` and guard `!isSystemAsleep && !spaceTransitionActive && !isSwitching`.",
        ))
    if 'controlGate("open_auto")' not in ag_sw or re.search(r"gateState\(\)\.map\s*\{[^}]*\}\s*\?\?\s*true", ag_sw):
        errors.append(fail(
            "GATE_AUTO_REOPEN_GUARDED",
            "AegisGuard.swift defaults missing gate state to reopenable (`?? true`) or skips `open_auto`.",
            "Default `cutBeforeProbe` to `false` and lift automatic cuts via `AegisCore.controlGate(\"open_auto\")`.",
        ))

    autopilot_rs = _read(ROOT / "core" / "src" / "autopilot.rs").split("#[cfg(test)]", 1)[0]
    gate_ipc_rs = _read(ROOT / "core" / "src" / "gate_ipc.rs").split("#[cfg(test)]", 1)[0]
    lifecycle_rs = _read(ROOT / "core" / "src" / "gate_lifecycle.rs")
    main_rs = _read(ROOT / "core" / "src" / "main.rs")
    updater_sw = _read(APP_SOURCES_DIR / "Updater.swift")
    sync_missing = (
        _missing(gate_rs, ('core_version: Some(env!("CARGO_PKG_VERSION")', "trim_gate_log_in_place(", "bind_gate_tcp_with_retry(", "install_term_signal_bridge("))
        + _missing(autopilot_rs, ("sync_core_binary(", "is_stale_gate_daemon(", "restart_stale_gate_daemon(", '"upgrade_restart"'))
        + _missing(gate_ipc_rs, ('"未知控制指令"', 'resp.status.mode != "paused"', "fn ensure_gate_open_after_verified_exit(", "bootout_gate_launch_agent(", "wait_until_gate_stopped("))
        + _missing(lifecycle_rs, ("fn trim_gate_log_in_place(", "fn bind_gate_tcp_with_retry(", "fn install_term_signal_bridge("))
        + _missing(main_rs, ('chrono::Local::now().format("%Y-%m-%d %H:%M:%S")',))
        + _missing(updater_sw, ('gate-control shutdown',))
    )
    if sync_missing:
        errors.append(fail(
            "GATE_CORE_DAEMON_SYNC",
            f"Stale gate-daemon sync / lifecycle collision / legacy `open_auto` guard is incomplete: {sync_missing}.",
            "Stamp `core_version` in `ProxyGateStatus`, sync `~/.local/bin/claude-shield-core` + restart stale daemons in `autopilot.rs`, serialize LaunchAgent bootout/shutdown/wait before bootstrap and bootout before fallback in `gate_ipc.rs`, wire `SIGTERM` exit-0 + handoff bind retry + bounded in-place `gate.log` trim + timestamped errors, and shut down fallback daemons before `launchctl kickstart -k`.",
        ))

    preempt_ok = (
        '\\"superseded\\":true' in _read(ROOT / "core" / "src" / "ffi.rs")
        and "SupersededProbeReply" in _read(APP_SOURCES_DIR / "CoreWorkerClient.swift")
        and "case .superseded:" in _read(APP_SOURCES_DIR / "RustCoreBridge.swift")
    )
    if not preempt_ok:
        errors.append(fail(
            "NO_PREEMPT_CLI_FALLBACK_STORM",
            "Superseded routine probes are not distinguished across FFI and Swift bridge.",
            "Emit `{\"superseded\":true}` in `core/src/ffi.rs` and return `nil` without calling `runCore` on `.superseded`.",
        ))


def _check_purify_and_updater_hardening(errors: list[str]) -> None:
    exec_rs = _read(ROOT / "core" / "src" / "space_purify_exec.rs").split("#[cfg(test)]", 1)[0]
    if _missing(exec_rs, ("try_resolve_target_profile(", "rotate_profile_store_uuid(", "stage_cli_assets(")):
        errors.append(fail(
            "PURIFY_EXPLICIT_TARGET_STRICT",
            "core/src/space_purify_exec.rs lost strict target resolution, staged CLI asset protection, or gated UUID rotation.",
            "Keep `try_resolve_target_profile`, `stage_cli_assets`, and gated `rotate_profile_store_uuid` before WebKit purge.",
        ))

    updater_sw = _read(APP_SOURCES_DIR / "Updater.swift")
    missing = _missing(updater_sw, (
        r"\A[0-9]+(\.[0-9]+){1,3}\z",
        "lastPathComponent",
        "private static func runTool(",
        'if kill -0 "$OLD_PID" 2>/dev/null; then exit 1; fi',
        'mv "$TARGET_APP" "$BACKUP_APP" || return 1',
        'open -n "$TARGET_APP" --args --radar-only || exit 1',
    ))
    if missing:
        errors.append(fail(
            "UPDATER_SAFE_REPLACEMENT",
            f"app/Sources/Updater.swift is missing safe-replacement guards: {missing}.",
            "Validate version/asset path, drain stderr with timeout in `runTool`, abort if OLD_PID survives, check `mv`, and verify relaunch before deleting backup.",
        ))


def _check_aegis_and_bounded_io_hardening(errors: list[str]) -> None:
    tab_sw = _read(BROWSER_SOURCES_DIR / "AegisTab.swift")
    del_sw = _read(BROWSER_SOURCES_DIR / "AegisTabDelegates.swift")
    if _missing(tab_sw, ("pendingIsUserInitiated", "guard canLoad || !isPrivateTarget else { return }")):
        errors.append(fail(
            "AEGIS_PENDING_URL_AND_PRIVATE_DOWNLOADS",
            "browser/Sources/AegisTab.swift allows private/loopback deferral or drops user-initiated intent on pendingURL replay.",
            "Reject private/loopback targets before deferring `pendingURL` and preserve `pendingIsUserInitiated`.",
        ))
    if _missing(del_sw, ("privateDownloadFlags", "isBodylessGET")):
        errors.append(fail(
            "AEGIS_PENDING_URL_AND_PRIVATE_DOWNLOADS",
            "browser/Sources/AegisTabDelegates.swift lost eager private-download tracking or bodyless-GET HTTPS upgrade guard.",
            "Capture `privateDownloadFlags` eagerly in `track(...)` and restrict HTTPS-First upgrades to `isBodylessGET`.",
        ))

    bounded_ok = (
        "checked_add(2)" in _read(ROOT / "core" / "src" / "mihomo_ctl.rs")
        and not _missing(_read(ROOT / "core" / "src" / "probe.rs"), ("fn read_bounded_bytes(", "fn split_primary_edge_probe("))
        and "fn read_bounded_line" in _read(ROOT / "core" / "src" / "worker.rs")
    )
    if not bounded_ok:
        errors.append(fail(
            "MIHOMO_AND_HTTP_BOUNDED_IO",
            "Bounded I/O or checked arithmetic guard missing across mihomo_ctl.rs / probe.rs / worker.rs.",
            "Keep `checked_add(2)` in chunked decoding, `read_bounded_bytes` + `split_primary_edge_probe` in probe.rs, and `read_bounded_line` in worker.rs.",
        ))


def _comment_ratio_violation(path: Path) -> str | None:
    lines = [ln.strip() for ln in _read(path).splitlines() if ln.strip()]
    if len(lines) < _MIN_COMMENT_CHECK_LINES:
        return None
    comment_lines = sum(1 for ln in lines if ln.startswith("//"))
    ratio = comment_lines / len(lines)
    if ratio <= _MAX_ACTIVE_COMMENT_RATIO:
        return None
    rel = path.relative_to(ROOT).as_posix()
    return fail(
        "ACTIVE_COMMENT_HYGIENE",
        f"{rel} has {ratio * 100:.1f}% comment lines ({comment_lines}/{len(lines)} > {_MAX_ACTIVE_COMMENT_RATIO * 100:.0f}%).",
        "Trim obvious/narrating comments and keep only brief non-obvious invariants or `# Safety` contracts.",
    )


def _check_active_comment_hygiene(errors: list[str]) -> None:
    active_rust = [
        p for p in (ROOT / "core" / "src").rglob("*.rs")
        if "mobile/" not in p.as_posix() and "platform/windows/" not in p.as_posix()
    ]
    for path in [*active_rust, *swift_files(), *browser_swift_files()]:
        err = _comment_ratio_violation(path)
        if err:
            errors.append(err)


def _duration_ms(src: str, name: str) -> int | None:
    m = re.search(rf"const\s+{name}\s*:\s*Duration\s*=\s*Duration::from_(secs|millis)\((\d+)\)", src)
    if not m:
        return None
    val = int(m.group(2))
    return val * 1000 if m.group(1) == "secs" else val


def _check_probe_budget_and_transient_ui_resilience(errors: list[str]) -> None:
    probe_rs = _read(ROOT / "core" / "src" / "probe.rs").split("#[cfg(test)]", 1)[0]
    pool_rs = _read(ROOT / "core" / "src" / "probe_pool.rs").split("#[cfg(test)]", 1)[0]
    ka_ms = _duration_ms(probe_rs, "HTTP2_KEEPALIVE_TIMEOUT")
    att_ms = _duration_ms(probe_rs, "LIVE_TRACE_ATTEMPT_BUDGET")
    tot_ms = _duration_ms(probe_rs, "LIVE_TRACE_TOTAL_BUDGET")
    budgets_ok = (
        ka_ms is not None and att_ms is not None and tot_ms is not None
        and ka_ms < att_ms and att_ms * 2 <= tot_ms
        and "live_trace_attempt_timeout(" in probe_rs
        and "fn fetch_trace_body(" in probe_rs
    )
    if not budgets_ok:
        errors.append(fail(
            "PROBE_BUDGET_AND_TRANSIENT_UI_RESILIENCE",
            f"core/src/probe.rs trace timeouts risk starving fallback URLs (keepalive={ka_ms}ms, attempt={att_ms}ms, total={tot_ms}ms).",
            "Keep HTTP2_KEEPALIVE_TIMEOUT < LIVE_TRACE_ATTEMPT_BUDGET and 2 * LIVE_TRACE_ATTEMPT_BUDGET <= LIVE_TRACE_TOTAL_BUDGET, enforced via `fetch_trace_body` + `live_trace_attempt_timeout`.",
        ))

    sup_rs = _read(ROOT / "core" / "src" / "gate_supervisor.rs").split("#[cfg(test)]", 1)[0]
    gate_rs = _read(ROOT / "core" / "src" / "proxy_gate.rs").split("#[cfg(test)]", 1)[0]
    probe_code = "\n".join(ln for ln in probe_rs.splitlines() if not ln.lstrip().startswith("//"))
    sup_code = "\n".join(ln for ln in sup_rs.splitlines() if not ln.lstrip().startswith("//"))
    split_bad = [
        bad for bad in ("www.cloudflare.com", "api.ipify.org", "ifconfig.me")
        if bad in probe_code or bad in sup_code
    ]
    if split_bad or _missing(probe_code, ('"https://claude.ai/cdn-cgi/trace"', '"https://claude.com/cdn-cgi/trace"')):
        errors.append(fail(
            "SPLIT_EGRESS_SAFE_LIVE_TRACE",
            f"core/src/probe.rs or gate_supervisor.rs falls back to non-Claude third-party IP echo hosts ({split_bad}), causing false `ip_drift` kills on split-egress nodes.",
            "Keep trace fallbacks strictly on Claude-aligned endpoints (`claude.ai`, `claude.com`, `1.1.1.1`) and never fall back to `www.cloudflare.com` / `api.ipify.org` / `ifconfig.me`.",
        ))

    err_fn = sup_code.split("fn is_local_backend_connect_error(", 1)[-1].split("\n}", 1)[0]
    if "上游代理提前关闭连接" in err_fn or "supervisor_wake().notify_one()" not in gate_rs:
        errors.append(fail(
            "BACKEND_CONNECT_ERROR_LOCAL_ONLY",
            "is_local_backend_connect_error treats post-connect remote EOF (`上游代理提前关闭连接`) as a local proxy crash, or proxy_gate.rs fails to wake the supervisor on EOF.",
            "Match only local loopback connect failures (`无法连接上游代理` / `上游代理连接超时`) in `is_local_backend_connect_error` and wake `supervisor_wake().notify_one()` on CONNECT EOF.",
        ))

    cycle_body = pool_rs.split("fn run_telemetry_cycle", 1)[-1]
    if _missing(cycle_body, ("self.rebuild_proxy_client(", "self.rebuild_direct_client(")) or cycle_body.count("LiveTraceBudget::FRESH_RETRY") < 2:
        errors.append(fail(
            "PROBE_BUDGET_AND_TRANSIENT_UI_RESILIENCE",
            "core/src/probe_pool.rs no longer evicts failed channel clients or self-heals warm sockets via `LiveTraceBudget::FRESH_RETRY`.",
            "Rebuild failed proxy/direct clients immediately in `run_telemetry_cycle` and run one bounded fresh-socket retry on warm channels before returning `unreachable`.",
        ))

    vm_sw = _read(APP_SOURCES_DIR / "ShieldViewModel.swift")
    net_sw = _read(APP_SOURCES_DIR / "ShieldNetworkState.swift")
    app_sw = _read(APP_SOURCES_DIR / "AppDelegate.swift")
    theme_sw = _read(APP_SOURCES_DIR / "ThemeAndComponents.swift")
    apply_body = vm_sw.split("private func applyTelemetryResult(", 1)[-1]
    unsafe_tail = apply_body.split("if result.isSafe {", 1)[-1]
    unsafe_tail = unsafe_tail.split("\n            return\n        }", 1)[-1]
    handle_idx = unsafe_tail.find("self.handleUnsafeTelemetry(result)")
    status_idx = unsafe_tail.rfind("self.onStatusChange?(result, self.purity)")
    ui_ok = (
        handle_idx != -1 and status_idx != -1 and handle_idx < status_idx
        and not _missing(net_sw, ("if !gateAlreadyClosed {", "isRetryingTransientProbe = true"))
        and "viewModel.isRetryingTransientProbe" in app_sw
        and "isRetryingTransientProbe" in theme_sw
    )
    if not ui_ok:
        errors.append(fail(
            "PROBE_BUDGET_AND_TRANSIENT_UI_RESILIENCE",
            "macOS status UI can flash red `出口异常` on Strike #1 transient probe timeout before `handleUnsafeTelemetry` runs.",
            "Run `handleUnsafeTelemetry(result)` before `onStatusChange?` in `applyTelemetryResult`, gate `isRetryingTransientProbe = true` behind `!gateAlreadyClosed`, and render calm `复测中` in `AppDelegate.swift` + `ThemeAndComponents.swift`.",
        ))


def _check_v52_security_invariants(errors: list[str]) -> None:
    purify_rs = _read(ROOT / "core" / "src" / "space_purify.rs").split("#[cfg(test)]", 1)[0]
    if "roots.push(cfg.home_dir.clone())" in purify_rs or "canon_parent" not in purify_rs:
        errors.append(fail(
            "PURIFY_PRIMARY_ROOTS_TIGHT",
            "core/src/space_purify.rs exposes broad home_dir root or lacks parent-only symlink resolution.",
            "Keep explicit leaf roots for primary space and resolve via `canon_parent.join(file_name)` without following leaf symlinks.",
        ))
    live_watch = _read(APP_SOURCES_DIR / "LiveExitWatch.swift")
    if "class GateControlQueue" not in live_watch or "generation" not in live_watch:
        errors.append(fail(
            "GATE_CONTROL_QUEUE_SERIAL",
            "app/Sources/LiveExitWatch.swift lost serialized `GateControlQueue` with monotonic generation.",
            "Keep FIFO `GateControlQueue` so `open`/`open_auto` cannot race ahead of newer `trip`/`freeze`/`pause` commands.",
        ))
    http_single = _read(ROOT / "core" / "src" / "http_single.rs").rsplit("#[cfg(test)]", 1)[0]
    gate_policy = _read(ROOT / "core" / "src" / "gate_policy.rs").rsplit("#[cfg(test)]", 1)[0]
    if "is_ascii_digit" not in http_single or "host_header.is_some()" not in gate_policy or "!h_host.eq_ignore_ascii_case(&u_host)" not in gate_policy:
        errors.append(fail(
            "HTTP_HEADER_SMUGGLING_BLOCKED",
            "core/src/http_single.rs or gate_policy.rs lost strict ASCII-digit Content-Length or duplicate/conflicting Host rejection.",
            "Reject bare CR/LF, signed Content-Length, and duplicate/conflicting Host headers in core/src/http_single.rs & gate_policy.rs.",
        ))
    router_sw = _read(APP_SOURCES_DIR / "SystemURLRouter.swift")
    app_del_sw = _read(APP_SOURCES_DIR / "AppDelegate.swift")
    toolchain_sh = _read(TOOLCHAIN_SH)
    shield_plist = toolchain_sh.split("write_shield_info_plist()", 1)[-1].split("assemble_aegis_bundle()", 1)[0]
    if (
        "static func routeTarget(" not in router_sw
        or "isClaudeDesktop(" not in router_sw
        or "openInAegisExplicitly(" not in router_sw
        or "extractHTTPURLs(from pasteboard:" not in router_sw
        or "NSApp.servicesProvider = self" not in app_del_sw
        or "@objc func openURLInAegis(" not in app_del_sw
        or "<key>NSServices</key>" not in shield_plist
        or "<string>openURLInAegis</string>" not in shield_plist
    ):
        errors.append(fail(
            "EXPLICIT_AEGIS_URL_ROUTING_AND_SERVICES",
            "macOS URL router lost explicit Aegis routing (`!isDefaultBrowser` / browser / Claude Desktop handoff / Option-click) or `NSServices` `openURLInAegis` wiring.",
            "Keep `SystemURLRouter.routeTarget` + `isClaudeDesktop` + `openInAegisExplicitly` + `AppDelegate.openURLInAegis` + `NSServices` in `write_shield_info_plist` (never in Aegis.app).",
        ))


def check_hardening_and_hygiene(errors: list[str]) -> None:
    _check_gate_and_preempt_hardening(errors)
    _check_purify_and_updater_hardening(errors)
    _check_aegis_and_bounded_io_hardening(errors)
    _check_probe_budget_and_transient_ui_resilience(errors)
    _check_v52_security_invariants(errors)
    _check_active_comment_hygiene(errors)
