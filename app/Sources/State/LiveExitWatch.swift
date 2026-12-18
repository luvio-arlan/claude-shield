import Foundation

extension ProxyGateStatusModel {
    var displayObservedIP: String? {
        guard let ip = observed_exit_ip?.trimmingCharacters(in: .whitespacesAndNewlines),
              !ip.isEmpty, ip != "unreachable" else { return nil }
        return ip
    }
}

extension TelemetrySnapshot {
    func replacingGate(running: Bool, mode: String) -> TelemetrySnapshot {
        let d = defenses
        return replacingDefenses(LocalDefenseModel(
            oauth_locked: d.oauth_locked, original_hidden: d.original_hidden,
            original_app_exposed: d.original_app_exposed, hide_original_enabled: d.hide_original_enabled,
            sandbox_enabled: d.sandbox_enabled, telemetry_disabled: d.telemetry_disabled,
            desktop_pid: d.desktop_pid, desktop_pids: d.desktop_pids,
            desktop_proxy_bound: d.desktop_proxy_bound, desktop_bypass_locked: d.desktop_bypass_locked,
            desktop_quic_disabled: d.desktop_quic_disabled, desktop_webrtc_locked: d.desktop_webrtc_locked,
            active_cli_pids: d.active_cli_pids, unprotected_cli_pids: d.unprotected_cli_pids,
            unprotected_cli_details: d.unprotected_cli_details, cli_ready: d.cli_ready,
            login_item_enabled: d.login_item_enabled, daily_patrol_enabled: d.daily_patrol_enabled,
            gate_running: running, gate_mode: mode, pf_guard_configured: d.pf_guard_configured, usage: d.usage
        ))
    }
}

struct LiveExitState: Equatable {
    var verifying = false
    var verifyStartedAt: Date = .distantPast
    var heldGate = false
    var upstreamFailing = false
    var lastUpstreamKickAt: Date = .distantPast
}

final class GateControlQueue: @unchecked Sendable {
    static let shared = GateControlQueue()
    private let queue = DispatchQueue(label: "com.local.claude.shield.gate-control", qos: .userInitiated)
    private let lock = NSLock()
    private var generation: UInt64 = 0

    func enqueue(action: String, reason: String?, completion: (@Sendable (ProxyGateStatusModel?) -> Void)? = nil) {
        let isOpen = (action == "open" || action == "open_auto")
        let expectedGen: UInt64 = lock.withLock {
            if !isOpen { generation &+= 1 }
            return generation
        }
        queue.async {
            if isOpen {
                let current = self.lock.withLock { self.generation }
                if current != expectedGen {
                    completion?(nil)
                    return
                }
            }
            let updated = RustCoreBridge.controlGateDaemon(action: action, reason: reason)
            completion?(updated)
        }
    }
}

final class GateWatchPump: @unchecked Sendable {
    static let shared = GateWatchPump()
    private let lock = NSLock()
    private var started = false

    func start(onStatus: @escaping @Sendable (ProxyGateStatusModel) -> Void) {
        lock.lock()
        defer { lock.unlock() }
        guard !started else { return }
        started = true
        let thread = Thread {
            var backoff: TimeInterval = 0.25
            while true {
                if let status = CoreWorkerClient.shared.nextGatePush() {
                    backoff = 0.25
                    onStatus(status)
                } else {
                    // Gate not running yet / restarting: retry quietly, capped so recovery stays fast.
                    Thread.sleep(forTimeInterval: backoff)
                    backoff = min(backoff * 2, 8)
                }
            }
        }
        thread.name = "com.local.claude.shield.gate-watch"
        thread.qualityOfService = .utility
        thread.start()
    }
}

extension ShieldViewModel {
    var isGateClosedByStatus: Bool {
        if let gate = gateStatus { return gate.isClosedByGate }
        return snapshot.defenses.isGateRunning && snapshot.defenses.gateModeValue != "open"
    }

    var showsSafe: Bool { snapshot.isSafe && !liveExit.verifying && !isGateClosedByStatus }

    var isCalmSettling: Bool { networkPhase == .settling || liveExit.verifying || isRetryingTransientProbe }

    func startGateWatch() {
        GateWatchPump.shared.start { [weak self] status in
            Task { @MainActor in self?.handleGatePush(status) }
        }
    }

    /// Explicit user click: verify live exit via `"open"` (bypasses & clears FlapGuard cooldown on success).
    func verifyAndReopenGateNow() {
        controlGateDaemon(action: "open", reason: nil)
        refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
    }

    func beginExitVerification() {
        guard autoKillOnBreach, !isSystemAsleep, isPathSatisfied, !spaceTransitionActive,
              !MihomoNodeSwitcher.shared.isSwitching else { return }
        let mode = gateStatus?.mode ?? snapshot.defenses.gateModeValue
        let gateOpen = snapshot.defenses.isGateRunning && mode == "open"
        let token = Date()
        liveExit.verifying = true
        liveExit.verifyStartedAt = token
        liveExit.heldGate = liveExit.heldGate || gateOpen
        if gateOpen {
            controlGateDaemon(action: "freeze", reason: "exit_verifying")
        } else {
            gateClosedAt = token
        }
        onStatusChange?(snapshot, purity)
        refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
        Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 6_000_000_000)
            guard let self, self.liveExit.verifying, self.liveExit.verifyStartedAt == token else { return }
            self.liveExit.verifying = false
            self.liveExit.heldGate = false
            self.onStatusChange?(self.snapshot, self.purity)
            guard !self.isSystemAsleep, self.isPathSatisfied, !self.spaceTransitionActive else { return }
            self.refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
        }
    }

    func finishExitVerification(startedAt: Date) {
        guard liveExit.verifying, startedAt >= liveExit.verifyStartedAt else { return }
        liveExit.verifying = false
        liveExit.heldGate = false
        onStatusChange?(snapshot, purity)
    }

    func ownsVerifyingHold(result: TelemetrySnapshot, startedAt: Date) -> Bool {
        liveExit.heldGate && startedAt >= liveExit.verifyStartedAt && !spaceTransitionActive
            && result.defenses.isGateRunning && result.defenses.gateModeValue != "paused"
    }

    func handleGatePush(_ status: ProxyGateStatusModel) {
        let prev = gateStatus
        let modeChanged = prev?.mode != status.mode || prev?.running != status.running
        let observedChanged = prev?.observed_exit_ip != status.observed_exit_ip || prev?.reason != status.reason
        if status != prev { gateStatus = status }
        // Sync defenses immediately on the same frame so menu bar / popover never stay green after a 0ms cut.
        if snapshot.defenses.isGateRunning != status.running || snapshot.defenses.gateModeValue != status.mode {
            snapshot = snapshot.replacingGate(running: status.running, mode: status.mode)
        }
        guard !isSystemAsleep else { return }
        if modeChanged || observedChanged {
            if status.isClosedByGate {
                if prev?.isOpen == true { gateClosedAt = Date() }
                if isRetryingTransientProbe { isRetryingTransientProbe = false }
            } else if prev?.isOpen != true && status.isOpen {
                gateOpenedAt = Date()
            }
            onStatusChange?(snapshot, purity)
            rescheduleTimer()
            if modeChanged {
                refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
                return
            }
        }
        let newErrors = (status.upstream_errors ?? 0) > (prev?.upstream_errors ?? 0)
        let recovered = (prev?.isUpstreamFailing ?? false) && !status.isUpstreamFailing
        if status.isUpstreamFailing && newErrors && !liveExit.upstreamFailing { liveExit.upstreamFailing = true }
        if recovered && liveExit.upstreamFailing { liveExit.upstreamFailing = false }
        guard (newErrors && status.isOpen) || recovered else { return }
        // Claude bursts many sockets at once: re-verify at most once per second.
        guard Date().timeIntervalSince(liveExit.lastUpstreamKickAt) >= 1.0 else { return }
        liveExit.lastUpstreamKickAt = Date()
        refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
    }
}
