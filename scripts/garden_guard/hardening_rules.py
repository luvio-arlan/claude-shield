"""Hardening, concurrency, bounded-IO and comment-hygiene guardrails."""

from __future__ import annotations

import re
from pathlib import Path

from .common import *  # noqa: F401,F403

_MAX_ACTIVE_COMMENT_RATIO = 0.20
_MIN_COMMENT_CHECK_LINES = 40


def _check_gate_and_preempt_hardening(errors: list[str]) -> None:
    gate_rs = read_text(core_file("proxy_gate.rs"))
    vm_sw = read_text(app_file("ShieldViewModel.swift"))
    ag_sw = read_text(BROWSER_SOURCES_DIR / "AegisGuard.swift")

    if missing_tokens(gate_rs, ('"open_auto"', "fn try_open_auto_async(", "mode_seq")):
        errors.append(fail(
            "GATE_AUTO_REOPEN_GUARDED",
            "core/src/gate/proxy_gate.rs lacks `open_auto` / `try_open_auto_async` / `mode_seq` persistence ordering.",
            "Keep `open_auto` refusing `GateMode::Paused` and serialize `mode_seq` so delayed opens cannot override closes.",
        ))
    if missing_tokens(vm_sw, ('action: "open_auto"', "!self.isSystemAsleep && !self.spaceTransitionActive")):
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

    autopilot_rs = read_prod(core_file("autopilot.rs"))
    gate_ipc_rs = read_prod(core_file("gate_ipc.rs"))
    lifecycle_rs = read_text(core_file("gate_lifecycle.rs"))
    main_rs = read_text(core_file("main.rs"))
    updater_sw = read_text(app_file("Updater.swift"))
    sync_missing = (
        missing_tokens(gate_rs, ('core_version: Some(env!("CARGO_PKG_VERSION")',))
        + missing_tokens(autopilot_rs, ("sync_core_binary(", "is_stale_gate_daemon(", "restart_stale_gate_daemon(", '"upgrade_restart"'))
        + missing_tokens(gate_ipc_rs, ('"未知控制指令"', 'resp.status.mode != "paused"', "fn ensure_gate_open_after_verified_exit(", "bootout_gate_launch_agent(", "wait_until_gate_stopped("))
        + missing_tokens(lifecycle_rs, ("fn trim_gate_log_in_place(", "fn bind_gate_tcp_with_retry(", "fn install_term_signal_bridge(", "trim_gate_log_in_place(", "bind_gate_tcp_with_retry(", "install_term_signal_bridge("))
        + missing_tokens(main_rs, ('eprintln!("[{}] ❌ {}", claude_shield_core::local_time::local_timestamp(), err)',))
        + missing_tokens(lifecycle_rs, ("crate::local_time::local_timestamp()",))
        + missing_tokens(read_prod(core_file("local_time.rs")), ('stamp(&TimeZone::system(), Timestamp::now())', 'format!("{} {}", dt.date(), clock(dt))', 'format!("{:02}:{:02}:{:02}", dt.hour(), dt.minute(), dt.second())'))
        + missing_tokens(updater_sw, ('gate-control shutdown',))
    )
    if sync_missing:
        errors.append(fail(
            "GATE_CORE_DAEMON_SYNC",
            f"Stale gate-daemon sync / lifecycle collision / legacy `open_auto` guard is incomplete: {sync_missing}.",
            "Stamp `core_version` in `ProxyGateStatus`, sync `~/.local/bin/claude-shield-core` + restart stale daemons in `autopilot.rs`, serialize LaunchAgent bootout/shutdown/wait before bootstrap and bootout before fallback in `gate_ipc.rs`, wire `SIGTERM` exit-0 + handoff bind retry + bounded in-place `gate.log` trim + timestamped errors, and shut down fallback daemons before `launchctl kickstart -k`.",
        ))

    preempt_ok = (
        '\\"superseded\\":true' in read_text(core_file("ffi.rs"))
        and "SupersededProbeReply" in read_text(app_file("CoreWorkerClient.swift"))
        and "case .superseded:" in read_text(app_file("RustCoreBridge.swift"))
    )
    if not preempt_ok:
        errors.append(fail(
            "NO_PREEMPT_CLI_FALLBACK_STORM",
            "Superseded routine probes are not distinguished across FFI and Swift bridge.",
            "Emit `{\"superseded\":true}` in `core/src/sys/ffi.rs` and return `nil` without calling `runCore` on `.superseded`.",
        ))


def _check_purify_and_updater_hardening(errors: list[str]) -> None:
    exec_rs = read_prod(core_file("space_purify_exec.rs"))
    if missing_tokens(exec_rs, ("try_resolve_target_profile(", "rotate_profile_store_uuid(", "stage_cli_assets(")):
        errors.append(fail(
            "PURIFY_EXPLICIT_TARGET_STRICT",
            "core/src/spaces/space_purify_exec.rs lost strict target resolution, staged CLI asset protection, or gated UUID rotation.",
            "Keep `try_resolve_target_profile`, `stage_cli_assets`, and gated `rotate_profile_store_uuid` before WebKit purge.",
        ))

    updater_sw = read_text(app_file("Updater.swift"))
    missing = missing_tokens(updater_sw, (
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
            f"app/Sources/State/Updater.swift is missing safe-replacement guards: {missing}.",
            "Validate version/asset path, drain stderr with timeout in `runTool`, abort if OLD_PID survives, check `mv`, and verify relaunch before deleting backup.",
        ))


def _check_aegis_and_bounded_io_hardening(errors: list[str]) -> None:
    tab_sw = read_text(BROWSER_SOURCES_DIR / "AegisTab.swift")
    del_sw = read_text(BROWSER_SOURCES_DIR / "AegisTabDelegates.swift")
    if missing_tokens(tab_sw, ("pendingIsUserInitiated", "guard canLoad || !isPrivateTarget else { return }")):
        errors.append(fail(
            "AEGIS_PENDING_URL_AND_PRIVATE_DOWNLOADS",
            "browser/Sources/AegisTab.swift allows private/loopback deferral or drops user-initiated intent on pendingURL replay.",
            "Reject private/loopback targets before deferring `pendingURL` and preserve `pendingIsUserInitiated`.",
        ))
    if missing_tokens(del_sw, ("privateDownloadFlags", "isBodylessGET")):
        errors.append(fail(
            "AEGIS_PENDING_URL_AND_PRIVATE_DOWNLOADS",
            "browser/Sources/AegisTabDelegates.swift lost eager private-download tracking or bodyless-GET HTTPS upgrade guard.",
            "Capture `privateDownloadFlags` eagerly in `track(...)` and restrict HTTPS-First upgrades to `isBodylessGET`.",
        ))

    bounded_ok = (
        "checked_add(2)" in read_text(core_file("mihomo_ctl.rs"))
        and not missing_tokens(read_text(core_file("probe.rs")), ("fn read_bounded_bytes(", "fn split_primary_edge_probe("))
        and "fn read_bounded_line" in read_text(core_file("worker.rs"))
    )
    if not bounded_ok:
        errors.append(fail(
            "MIHOMO_AND_HTTP_BOUNDED_IO",
            "Bounded I/O or checked arithmetic guard missing across mihomo_ctl.rs / probe.rs / worker.rs.",
            "Keep `checked_add(2)` in chunked decoding, `read_bounded_bytes` + `split_primary_edge_probe` in probe.rs, and `read_bounded_line` in worker.rs.",
        ))


def _comment_ratio_violation(path: Path) -> str | None:
    lines = [ln.strip() for ln in read_text(path).splitlines() if ln.strip()]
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


def _strip_line_comments(text: str) -> str:
    return "\n".join(ln for ln in text.splitlines() if not ln.lstrip().startswith("//"))


def _check_probe_budgets_and_split_egress(errors: list[str]) -> None:
    probe_rs = read_prod(core_file("probe.rs"))
    ka_ms = _duration_ms(probe_rs, "HTTP2_KEEPALIVE_TIMEOUT")
    att_ms = _duration_ms(probe_rs, "LIVE_TRACE_ATTEMPT_BUDGET")
    tot_ms = _duration_ms(probe_rs, "LIVE_TRACE_TOTAL_BUDGET")
    budgets_ok = all((
        ka_ms is not None,
        att_ms is not None,
        tot_ms is not None,
        (ka_ms or 0) < (att_ms or 0),
        (att_ms or 0) * 2 <= (tot_ms or 0),
        has_all(probe_rs, "live_trace_attempt_timeout(", "fn fetch_trace_body("),
    ))
    if not budgets_ok:
        errors.append(fail(
            "PROBE_BUDGET_AND_TRANSIENT_UI_RESILIENCE",
            f"core/src/purity/probe.rs trace timeouts risk starving fallback URLs (keepalive={ka_ms}ms, attempt={att_ms}ms, total={tot_ms}ms).",
            "Keep HTTP2_KEEPALIVE_TIMEOUT < LIVE_TRACE_ATTEMPT_BUDGET and 2 * LIVE_TRACE_ATTEMPT_BUDGET <= LIVE_TRACE_TOTAL_BUDGET, enforced via `fetch_trace_body` + `live_trace_attempt_timeout`.",
        ))
    _check_split_egress_and_backend_errors(probe_rs, errors)


def _check_split_egress_and_backend_errors(probe_rs: str, errors: list[str]) -> None:
    sup_code = _strip_line_comments(read_prod(core_file("gate_supervisor.rs")))
    probe_code = _strip_line_comments(probe_rs)
    combined = probe_code + "\n" + sup_code
    split_bad = [b for b in ("www.cloudflare.com", "api.ipify.org", "ifconfig.me") if b in combined]
    if split_bad or missing_tokens(probe_code, ('"https://claude.ai/cdn-cgi/trace"', '"https://claude.com/cdn-cgi/trace"')):
        errors.append(fail(
            "SPLIT_EGRESS_SAFE_LIVE_TRACE",
            f"core/src/purity/probe.rs or gate_supervisor.rs falls back to non-Claude third-party IP echo hosts ({split_bad}), causing false `ip_drift` kills on split-egress nodes.",
            "Keep trace fallbacks strictly on Claude-aligned endpoints (`claude.ai`, `claude.com`, `1.1.1.1`) and never fall back to `www.cloudflare.com` / `api.ipify.org` / `ifconfig.me`.",
        ))

    err_fn = sup_code.split("fn is_local_backend_connect_error(", 1)[-1].split("\n}", 1)[0]
    gate_rs = read_prod(core_file("proxy_gate.rs"))
    if "上游代理提前关闭连接" in err_fn or "supervisor_wake().notify_one()" not in gate_rs:
        errors.append(fail(
            "BACKEND_CONNECT_ERROR_LOCAL_ONLY",
            "is_local_backend_connect_error treats post-connect remote EOF (`上游代理提前关闭连接`) as a local proxy crash, or proxy_gate.rs fails to wake the supervisor on EOF.",
            "Match only local loopback connect failures (`无法连接上游代理` / `上游代理连接超时`) in `is_local_backend_connect_error` and wake `supervisor_wake().notify_one()` on CONNECT EOF.",
        ))

    pcb_rs = read_prod(core_file("pcb_watch.rs"))
    sen_rs = read_prod(core_file("gate_sentinel.rs"))
    v8_ok = (
        has_all(pcb_rs, "net.inet.tcp.pcblist_n", "fn snapshot_network_topology_ipv4(")
        and has_all(sen_rs, "struct UpstreamAnomalyTracker", "struct FlapGuard", "struct SentinelProbePool", "DIRECT_SAFE_TRACE_URL")
        and has_all(sup_code, "snapshot_interfaces()", "SentinelVerdict::Trip", "auto_reopen_cooldown_remaining()", "DIRECT_SAFE_TRACE_URL")
    )
    if not v8_ok:
        errors.append(fail(
            "V8_PROXY_AGNOSTIC_SENTINEL",
            "v8.0 proxy-agnostic kernel PCB/topology watch, autonomous exit sentinel, or anti-flap guard regressed.",
            "Keep `pcb_watch.rs` (`net.inet.tcp.pcblist_n` + `snapshot_network_topology_ipv4`), `gate_sentinel.rs` (`UpstreamAnomalyTracker`, `FlapGuard`, `SentinelProbePool`, `DIRECT_SAFE_TRACE_URL`), and their wiring in `gate_supervisor.rs`.",
        ))


def _check_probe_budget_and_transient_ui_resilience(errors: list[str]) -> None:
    _check_probe_budgets_and_split_egress(errors)
    pool_rs = read_prod(core_file("probe_pool.rs"))
    cycle_body = pool_rs.split("fn run_telemetry_cycle", 1)[-1]
    if missing_tokens(cycle_body, ("self.rebuild_proxy_client(", "self.rebuild_direct_client(")) or cycle_body.count("LiveTraceBudget::FRESH_RETRY") < 2:
        errors.append(fail(
            "PROBE_BUDGET_AND_TRANSIENT_UI_RESILIENCE",
            "core/src/purity/probe_pool.rs no longer evicts failed channel clients or self-heals warm sockets via `LiveTraceBudget::FRESH_RETRY`.",
            "Rebuild failed proxy/direct clients immediately in `run_telemetry_cycle` and run one bounded fresh-socket retry on warm channels before returning `unreachable`.",
        ))

    vm_sw = read_text(app_file("ShieldViewModel.swift"))
    net_sw = read_text(app_file("ShieldNetworkState.swift"))
    app_sw = read_text(app_file("AppDelegate.swift"))
    theme_sw = read_text(app_file("ThemeAndComponents.swift"))
    unsafe_tail = vm_sw.split("private func applyTelemetryResult(", 1)[-1].split("if result.isSafe {", 1)[-1].split("\n            return\n        }", 1)[-1]
    handle_idx = unsafe_tail.find("self.handleUnsafeTelemetry(result)")
    status_idx = unsafe_tail.rfind("self.onStatusChange?(result, self.purity)")
    ui_ok = (
        0 <= handle_idx < status_idx
        and has_all(net_sw, "if !gateAlreadyClosed {", "isRetryingTransientProbe = true")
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
    purify_rs = read_prod(core_file("space_purify.rs"))
    if "roots.push(cfg.home_dir.clone())" in purify_rs or "canon_parent" not in purify_rs:
        errors.append(fail(
            "PURIFY_PRIMARY_ROOTS_TIGHT",
            "core/src/spaces/space_purify.rs exposes broad home_dir root or lacks parent-only symlink resolution.",
            "Keep explicit leaf roots for primary space and resolve via `canon_parent.join(file_name)` without following leaf symlinks.",
        ))
    live_watch = read_text(app_file("LiveExitWatch.swift"))
    if not has_all(live_watch, "class GateControlQueue", "generation"):
        errors.append(fail(
            "GATE_CONTROL_QUEUE_SERIAL",
            "app/Sources/State/LiveExitWatch.swift lost serialized `GateControlQueue` with monotonic generation.",
            "Keep FIFO `GateControlQueue` so `open`/`open_auto` cannot race ahead of newer `trip`/`freeze`/`pause` commands.",
        ))
    http_single = read_text(core_file("http_single.rs")).rsplit("#[cfg(test)]", 1)[0]
    gate_policy = read_text(core_file("gate_policy.rs")).rsplit("#[cfg(test)]", 1)[0]
    if "is_ascii_digit" not in http_single or not has_all(gate_policy, "host_header.is_some()", "!h_host.eq_ignore_ascii_case(&u_host)"):
        errors.append(fail(
            "HTTP_HEADER_SMUGGLING_BLOCKED",
            "core/src/purity/http_single.rs or gate_policy.rs lost strict ASCII-digit Content-Length or duplicate/conflicting Host rejection.",
            "Reject bare CR/LF, signed Content-Length, and duplicate/conflicting Host headers in core/src/purity/http_single.rs & gate_policy.rs.",
        ))
    _check_explicit_aegis_routing(errors)


def _check_explicit_aegis_routing(errors: list[str]) -> None:
    router_sw = read_text(app_file("SystemURLRouter.swift"))
    app_del_sw = read_text(app_file("AppDelegate.swift"))
    shield_plist = read_text(TOOLCHAIN_SH).split("write_shield_info_plist()", 1)[-1].split("assemble_aegis_bundle()", 1)[0]
    ok = (
        has_all(router_sw, "static func routeTarget(", "isClaudeDesktop(", "openInAegisExplicitly(", "extractHTTPURLs(from pasteboard:")
        and has_all(app_del_sw, "NSApp.servicesProvider = self", "@objc func openURLInAegis(")
        and has_all(shield_plist, "<key>NSServices</key>", "<string>openURLInAegis</string>")
    )
    if not ok:
        errors.append(fail(
            "EXPLICIT_AEGIS_URL_ROUTING_AND_SERVICES",
            "macOS URL router lost explicit Aegis routing (`!isDefaultBrowser` / browser / Claude Desktop handoff / Option-click) or `NSServices` `openURLInAegis` wiring.",
            "Keep `SystemURLRouter.routeTarget` + `isClaudeDesktop` + `openInAegisExplicitly` + `AppDelegate.openURLInAegis` + `NSServices` in `write_shield_info_plist` (never in Aegis.app).",
        ))


def _check_v11_security_invariants(errors: list[str]) -> None:
    gate_policy = read_text(core_file("gate_policy.rs")).rsplit("#[cfg(test)]", 1)[0]
    pf_rules = read_prod(core_file("pf_rules.rs"))
    models_sw = read_text(app_file("Models.swift"))
    updater_sw = read_text(app_file("Updater.swift"))
    patrol_sw = read_text(app_file("PatrolPermissionMonitor.swift"))
    bridge_sw = read_text(app_file("RustCoreBridge.swift"))
    aegis_eng = read_text(BROWSER_SOURCES_DIR / "AegisEngine.swift")
    aegis_plist = read_text(TOOLCHAIN_SH).split("assemble_aegis_bundle()", 1)[-1].split("assemble_shield_bundle()", 1)[0]
    missing = (
        missing_tokens(gate_policy, ("pub fn is_forbidden_local_target(", "fn is_anthropic_ipv4("))
        + missing_tokens(pf_rules, ("160.79.104.0/23", "8853"))
        + missing_tokens(models_sw, ("gateOK && !isCritical && (ignoringWarnings",))
        + missing_tokens(updater_sw, ("currentAppTeamID(", "hasEscapingSymlink(", "verifyBundleSignature("))
        + missing_tokens(patrol_sw, ("on run argv",))
        + missing_tokens(bridge_sw, ("/var/run/claude-shield-pf.",))
        + missing_tokens(aegis_eng, ("makePrivateProcessPool()", "makeClosedFallbackStore()", "_setDNSPrefetchingEnabled:"))
        + missing_tokens(aegis_plist, ("<key>LSFileQuarantineEnabled</key><true/>",))
    )
    if missing:
        errors.append(fail(
            "V11_SECURITY_INVARIANTS",
            f"v11.0 security hardening invariants regressed: {missing}.",
            "Keep gate SSRF/Anthropic ASN guards, PF DoQ+Anthropic kill-switch, non-bypassable critical LaunchGuard, Team ID updater pinning, argv-only osascript, root-staged pf install, Aegis process/DNS/quarantine isolation.",
        ))


def _check_v12_security_invariants(errors: list[str]) -> None:
    bridge_sw = read_text(app_file("RustCoreBridge.swift"))
    vm_act_sw = read_text(app_file("ShieldViewModelActions.swift"))
    purity_rs = read_prod(core_file("purity.rs"))
    mihomo_rs = read_prod(core_file("mihomo_ctl.rs"))
    aegis_eng = read_text(BROWSER_SOURCES_DIR / "AegisEngine.swift")
    aegis_grd = read_text(BROWSER_SOURCES_DIR / "AegisGuard.swift")
    check_sh = read_text(ROOT / "scripts/check.sh")
    missing = (
        missing_tokens(bridge_sw, ("GitHubUpdater.currentAppTeamID()", "com.local.claude.shield.core"))
        + missing_tokens(vm_act_sw, ("purityReport.map { $0.purity_score < threshold } ?? true",))
        + missing_tokens(purity_rs, ("blocked_edge_loc",))
        + missing_tokens(mihomo_rs, ("reqwest::Url::parse", "is_public_global_ip"))
        + missing_tokens(aegis_eng, ("func retrySelfTestIfNeeded()", "func setNetworkCut("))
        + missing_tokens(aegis_grd, ("retrySelfTestIfNeeded()",))
        + missing_tokens(check_sh, ("test-aegis-security.sh",))
    )
    if missing:
        errors.append(fail(
            "V12_SECURITY_INVARIANTS",
            f"v12.0 security hardening invariants regressed: {missing}.",
            "Keep privileged PF Team ID verification, fail-closed LaunchGuard on nil purity, Cloudflare loc redline, SSRF-safe Mihomo delay URL parsing, Aegis self-test recovery & cut, and test-aegis-security.sh in check.sh.",
        ))


def check_hardening_and_hygiene(errors: list[str]) -> None:
    _check_gate_and_preempt_hardening(errors)
    _check_purify_and_updater_hardening(errors)
    _check_aegis_and_bounded_io_hardening(errors)
    _check_probe_budget_and_transient_ui_resilience(errors)
    _check_v52_security_invariants(errors)
    _check_v11_security_invariants(errors)
    _check_v12_security_invariants(errors)
    _check_active_comment_hygiene(errors)
