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
    updater_sw = _read(APP_SOURCES_DIR / "Updater.swift")
    sync_missing = (
        _missing(gate_rs, ('core_version: Some(env!("CARGO_PKG_VERSION")',))
        + _missing(autopilot_rs, ("sync_core_binary(", "is_stale_gate_daemon(", "restart_stale_gate_daemon(", '"upgrade_restart"'))
        + _missing(gate_ipc_rs, ('"未知控制指令"', 'resp.status.mode != "paused"', "fn ensure_gate_open_after_verified_exit("))
        + _missing(updater_sw, ('gate-control shutdown',))
    )
    if sync_missing:
        errors.append(fail(
            "GATE_CORE_DAEMON_SYNC",
            f"Stale gate-daemon sync / legacy `open_auto` recovery guard is incomplete: {sync_missing}.",
            "Stamp `core_version` in `ProxyGateStatus`, sync `~/.local/bin/claude-shield-core` + restart stale daemons in `autopilot.rs`, guard legacy `open_auto` fallback with `mode != \"paused\"`, and shut down fallback daemons before `launchctl kickstart -k`.",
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


def check_hardening_and_hygiene(errors: list[str]) -> None:
    _check_gate_and_preempt_hardening(errors)
    _check_purify_and_updater_hardening(errors)
    _check_aegis_and_bounded_io_hardening(errors)
    _check_active_comment_hygiene(errors)
