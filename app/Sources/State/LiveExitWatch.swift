import Foundation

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
    var showsSafe: Bool { snapshot.isSafe && !liveExit.verifying }

    var isCalmSettling: Bool { networkPhase == .settling || liveExit.verifying || isRetryingTransientProbe }

    func startGateWatch() {
        GateWatchPump.shared.start { [weak self] status in
            Task { @MainActor in self?.handleGatePush(status) }
        }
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
        if status != prev { gateStatus = status }
        guard !isSystemAsleep else { return }
        if prev?.mode != status.mode || prev?.running != status.running {
            auditDefensesImmediately() // ~1ms: the radar shows the real gate state right now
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
