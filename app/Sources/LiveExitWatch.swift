import Foundation

// MARK: - Live Exit Watch (trip first, verify after · gate push channel)
//
// Two latency holes closed without any extra polling:
// 1. The bound route changes (node / mode / TUN) → the 0ms gate closes BEFORE the new exit is
//    measured, the UI says "核验中" at once, and a fresh single-RTT probe decides (reopen or drift).
// 2. The gate daemon pushes its state: a mode change from anywhere, or real Claude connections
//    failing upstream, reaches the radar in ~25ms instead of on the next 3–15s tick.

/// Radar-side state for trip-first verification and gate-reported upstream health.
struct LiveExitState: Equatable {
    /// A just-changed route is being re-verified; the exit shown last is no longer known current.
    var verifying = false
    var verifyStartedAt: Date = .distantPast
    /// This verification closed the gate itself (`exit_verifying`): reopen it when the probe
    /// passes, or escalate to a real trip when it confirms drift.
    var heldGate = false
    /// The gate saw real Claude dials fail upstream since the last verified exit.
    var upstreamFailing = false
    var lastUpstreamKickAt: Date = .distantPast
}

/// Dedicated thread blocked in the gate's push channel (zero wakeups while nothing changes).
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
    /// What the UI may call "safe": a verified exit that no route change has invalidated since.
    var showsSafe: Bool { snapshot.isSafe && !liveExit.verifying }

    /// Calm (info-tone) transition: settling after a network change or verifying a new route.
    var isCalmSettling: Bool { networkPhase == .settling || liveExit.verifying }

    func startGateWatch() {
        GateWatchPump.shared.start { [weak self] status in
            Task { @MainActor in self?.handleGatePush(status) }
        }
    }

    /// Trip first, verify after: the bound route may have changed, so no Claude byte may ride it
    /// until a probe that STARTED after the cut confirms the exit (fail closed, 0ms TCP RST).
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
        // Safety valve: an unanswered probe must never leave the UI stuck on "核验中".
        Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 6_000_000_000)
            guard let self, self.liveExit.verifying, self.liveExit.verifyStartedAt == token else { return }
            self.liveExit.verifying = false
            self.onStatusChange?(self.snapshot, self.purity)
            self.refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
        }
    }

    /// A probe that started after the verification began has answered (safe or not).
    func finishExitVerification(startedAt: Date) {
        guard liveExit.verifying, startedAt >= liveExit.verifyStartedAt else { return }
        liveExit.verifying = false
        liveExit.heldGate = false
        onStatusChange?(snapshot, purity)
    }

    /// Our own `exit_verifying` hold must be reopened by the verifying probe even if that probe's
    /// defense audit raced the freeze and still reported the gate as open.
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
        if status.isUpstreamFailing && newErrors { liveExit.upstreamFailing = true }
        guard (newErrors && status.isOpen) || recovered else { return }
        // Claude bursts many sockets at once: re-verify at most once per second.
        guard Date().timeIntervalSince(liveExit.lastUpstreamKickAt) >= 1.0 else { return }
        liveExit.lastUpstreamKickAt = Date()
        refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
    }
}
