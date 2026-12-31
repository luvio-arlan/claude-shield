import Foundation

struct LiveExitState: Equatable {
    var verifying = false
    var manualCheckPending = false
    var adoptPending = false
    var verifyStartedAt: Date = .distantPast
    var heldGate = false
    var upstreamFailing = false
    var lastUpstreamKickAt: Date = .distantPast
}

final class GateControlQueue: @unchecked Sendable {
    static let shared = GateControlQueue()
    private let queue = DispatchQueue(label: "com.local.claude.shield.gate-control", qos: .userInitiated)
    private let opens = DispatchQueue(label: "com.local.claude.shield.gate-open", qos: .userInitiated)
    private let pendingCuts = DispatchGroup()
    private let lock = NSLock()
    private var generation: UInt64 = 0

    func enqueue(action: String, reason: String?, completion: (@Sendable (ProxyGateStatusModel?) -> Void)? = nil) {
        let isOpen = action == "open" || action == "open_auto" || action == "verify_now" || action == "resume_manual"
        let expectedGen: UInt64 = lock.withLock {
            if !isOpen {
                generation &+= 1
                pendingCuts.enter()
            }
            return generation
        }
        if !isOpen {
            queue.async {
                defer { self.pendingCuts.leave() }
                let updated = RustCoreBridge.controlGateDaemon(action: action, reason: reason)
                completion?(updated)
            }
            return
        }
        // A slow network verification never holds the cut queue. New cuts invalidate queued
        // opens here and active ones via the daemon's mode sequence.
        pendingCuts.notify(queue: opens) {
            guard self.lock.withLock({ self.generation == expectedGen }) else { completion?(nil); return }
            let updated = RustCoreBridge.controlGateDaemon(action: action, reason: reason)
            completion?(self.lock.withLock { self.generation == expectedGen } ? updated : nil)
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
            var connected = false
            while true {
                if let status = CoreWorkerClient.shared.nextGatePush() {
                    backoff = 0.25
                    connected = true
                    onStatus(status)
                } else {
                    if connected, let fallback = RustCoreBridge.fetchGateDaemonStatus() { onStatus(fallback) }
                    connected = false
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

    var gateUnavailable: Bool { gateStatus?.running != true }
    var needsLiveCheck: Bool {
        !hasLiveRoute || !RouteFreshness.isCurrent(lastRefreshAt) || gateStatus?.upstream_port != snapshot.proxy_port
            || gateStatus?.isUpstreamFailing == true
            || gateStatus?.core_version != AppReleaseConfig.currentVersion
    }
    var showsSafe: Bool { exitReady && pfStatus?.needsReactivation != true && !snapshot.hasSplitRoute }
    var hasCurrentRoute: Bool {
        !needsLiveCheck && isPathSatisfied && !isSystemAsleep && !liveExit.verifying
            && networkPhase == .steady && !spaceTransitionActive && gateStatus?.running == true
            && gateStatus?.mode != "paused"
    }
    var exitReady: Bool { snapshot.isSafe && hasCurrentRoute && gateStatus?.isOpen == true }

    var isCalmSettling: Bool { networkPhase == .settling || liveExit.verifying || isRetryingTransientProbe }

    var effectiveObservedDriftIP: String? {
        let exp = snapshot.expected_ip
        if hasCurrentRoute && snapshot.apiDrift { return snapshot.api_edge?.ip }
        if let obs = gateStatus?.displayObservedIP, obs != exp {
            return obs
        }
        return hasCurrentRoute ? snapshot.driftIP : nil
    }

    var canManualVerifyGate: Bool {
        !spaceTransitionActive && !isSystemAsleep && !isMutatingProfile
            && gateStatus?.recoveryRequest(version: AppReleaseConfig.currentVersion) != nil
    }

    var manualVerificationTitle: String {
        if liveExit.manualCheckPending { return "核验中…" }
        return gateStatus?.mode == "paused" ? "核验并恢复" : "重新核验出口"
    }

    var adoptableNewExitIP: String? {
        let mode = gateStatus?.mode ?? snapshot.defenses.gateModeValue
        guard !exitReady, !spaceTransitionActive, !isSystemAsleep,
              !MihomoNodeSwitcher.shared.isSwitching, mode != "paused" else { return nil }
        guard hasLiveRoute, isPathSatisfied, !needsLiveCheck, snapshot.canAdoptRoute else { return nil }
        return snapshot.proxy.ip
    }

    var measuredPurity: PurityReport? { purity.flatMap { $0.hasExitMeasurement ? $0 : nil } }

    var purityHistoryNote: String? {
        measuredPurity?.historyNote(revision: purityRevision, current: launchCheckRevision)
    }

    var freshPurity: PurityReport? {
        guard exitReady, let p = purity,
              p.exit_ip == snapshot.expected_ip,
              p.dual_channel_match, p.claude_edge_match, p.apiVerified, p.region_supported,
              purityRevision == launchCheckRevision, !snapshot.hasSplitRoute else { return nil }
        return p
    }

    func controlGateDaemon(action: String, reason: String? = nil, toast: String? = nil) {
        if action != "open" && action != "open_auto" { gateClosedAt = Date() }
        let epoch = gateEpoch
        GateControlQueue.shared.enqueue(action: action, reason: reason) { [weak self] updated in
            Task { @MainActor in
                guard let self else { return }
                self.applyGateReply(updated, startedAt: epoch)
                let opening = action == "open" || action == "open_auto"
                if let toast, let updated, updated.running, updated.isOpen == opening,
                   self.gateStatus?.mode == updated.mode { self.showToast(toast) }
            }
        }
    }

    func startGateWatch() {
        GateWatchPump.shared.start { [weak self] status in
            DispatchQueue.main.async { [weak self] in self?.handleGatePush(status) }
        }
    }

    func verifyAndReopenGateNow() {
        guard !liveExit.manualCheckPending, !liveExit.adoptPending, !isSystemAsleep, !spaceTransitionActive,
              canManualVerifyGate, let request = gateStatus?.recoveryRequest(version: AppReleaseConfig.currentVersion) else { return }
        liveExit.manualCheckPending = true
        let epoch = gateEpoch
        GateControlQueue.shared.enqueue(action: request.action, reason: request.reason) { [weak self] status in
            Task { @MainActor in
                guard let self else { return }
                self.liveExit.manualCheckPending = false
                self.applyGateReply(status, startedAt: epoch)
                if self.gateStatus?.isOpen != true && !self.spaceTransitionActive {
                    if let secs = self.gateStatus?.cooldown_remaining_secs, secs > 0 {
                        self.showToast("线路连续波动，防抖冷却中（剩余 \(secs) 秒）")
                    } else {
                        self.showToast("出口核验未通过，通道保持关闭")
                    }
                }
            }
        }
    }

    func adoptCurrentExitNow(exit: String? = nil, onAdopted: (@MainActor (_ ok: Bool, _ message: String?) -> Void)? = nil) {
        guard !liveExit.adoptPending, !liveExit.manualCheckPending, !isMutatingProfile, !isSystemAsleep, !spaceTransitionActive else {
            onAdopted?(false, nil)
            return
        }
        let profileID = profileStore?.active_profile_id
        let expectedExit = exit ?? adoptableNewExitIP
        guard let profileID, let expectedExit, let port = profileStore?.activeProfile?.proxy_port else {
            let message = "请先重新检测当前空间和出口。"
            if let onAdopted { onAdopted(false, message) } else { showToast(message) }
            return
        }
        liveExit.adoptPending = true
        isMutatingProfile = true
        SpaceTransition.shared.beginExternalQuietTransition()
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let outcome = RustCoreBridge.adoptCurrentExit(profileID: profileID, exit: expectedExit, port: port)
            let freshGate = RustCoreBridge.fetchGateDaemonStatus()
            Task { @MainActor in
                guard let self else {
                    SpaceTransition.shared.endExternalQuietTransition()
                    return
                }
                self.liveExit.adoptPending = false
                self.isMutatingProfile = false
                SpaceTransition.shared.endExternalQuietTransition()
                if let outcome, outcome.ok {
                    self.profileStore = outcome.store
                    self.purity = nil
                    if let active = outcome.store.activeProfile {
                        self.snapshot = self.snapshot.replacingIdentity(
                            expectedIP: active.expected_ip,
                            proxyPort: active.proxy_port,
                            targetTZ: active.target_tz
                        )
                    }
                    if let freshGate {
                        self.handleGatePush(freshGate)
                    }
                    self.showToast(outcome.message)
                    let needsBackgroundAudit = onAdopted == nil
                    self.mihomoMonitor.adoptCurrentRoute { [weak self] in
                        Task { @MainActor in
                            guard let self else { return }
                            self.refresh(force: true, mode: .full, resetPool: true)
                            if needsBackgroundAudit { self.refreshPurity(silent: true) }
                        }
                    }
                    onAdopted?(true, outcome.message)
                } else {
                    let msg = outcome?.message ?? "采用当前出口失败，请稍后重试"
                    self.showToast(msg)
                    onAdopted?(false, msg)
                }
            }
        }
    }

    func applyGateReply(_ status: ProxyGateStatusModel?, startedAt epoch: UInt64) {
        guard let status, epoch == gateEpoch else { return }
        handleGatePush(status)
    }

    func scheduleGateProbe(finishingCheck: Bool = false) {
        gateProbeTask?.cancel()
        gateProbeTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: finishingCheck ? 500_000_000 : 45_000_000)
            if finishingCheck && self?.showsSafe == true { return }
            guard !Task.isCancelled, let self, !self.isSystemAsleep, self.isPathSatisfied else { return }
            self.refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
        }
    }

    func beginExitVerification() {
        scheduleRouteAudit()
        guard !isSystemAsleep, isPathSatisfied, !spaceTransitionActive,
              !MihomoNodeSwitcher.shared.isSwitching else { return }
        let mode = gateStatus?.mode ?? snapshot.defenses.gateModeValue
        let gateOpen = mode == "open"
        gateEpoch &+= 1
        let token = Date()
        liveExit.verifying = true
        liveExit.verifyStartedAt = token
        liveExit.heldGate = liveExit.heldGate || gateOpen
        if gateOpen {
            controlGateDaemon(action: "freeze_if_open", reason: "exit_verifying")
        } else {
            gateClosedAt = token
        }
        onStatusChange?(snapshot, purity)
        scheduleGateProbe()
        verificationTimeout?.cancel()
        verificationTimeout = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 6_000_000_000)
            guard !Task.isCancelled, let self, self.liveExit.verifying, self.liveExit.verifyStartedAt == token else { return }
            self.liveExit.verifying = false
            self.liveExit.heldGate = false
            self.onStatusChange?(self.snapshot, self.purity)
            guard !self.isSystemAsleep, self.isPathSatisfied, !self.spaceTransitionActive else { return }
            self.refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
        }
    }

    func finishExitVerification(startedAt: Date) {
        guard liveExit.verifying, startedAt >= liveExit.verifyStartedAt else { return }
        verificationTimeout?.cancel()
        liveExit.verifying = false
        liveExit.heldGate = false
        onStatusChange?(snapshot, purity)
    }

    func ownsVerifyingHold(result: TelemetrySnapshot, startedAt: Date) -> Bool {
        liveExit.heldGate && startedAt >= liveExit.verifyStartedAt && !spaceTransitionActive
            && result.defenses.isGateRunning && result.defenses.gateModeValue != "paused"
    }

    func flushHiddenGateStatus() {
        guard let pending = latestHiddenGateStatus else { return }
        latestHiddenGateStatus = nil
        if gateStatus != pending { gateStatus = pending }
    }

    func handleGatePush(_ status: ProxyGateStatusModel) {
        let prev = latestHiddenGateStatus ?? gateStatus
        guard status.canFollow(prev) else { return }
        let modeChanged = prev?.mode != status.mode || prev?.running != status.running
            || prev?.daemon_pid != status.daemon_pid || prev?.upstream_port != status.upstream_port
            || prev?.reason != status.reason || prev?.cut_revision != status.cut_revision || prev?.gate_port != status.gate_port
        if modeChanged {
            gateEpoch &+= 1
            lastRefreshAt = nil
        }
        let observedChanged = prev?.observed_exit_ip != status.observed_exit_ip
        let cooldownChanged = prev?.cooldown_remaining_secs != status.cooldown_remaining_secs
        let upstreamFlagChanged = prev?.isUpstreamFailing != status.isUpstreamFailing
        if isUIVisible || modeChanged || observedChanged || cooldownChanged || upstreamFlagChanged || gateStatus == nil {
            latestHiddenGateStatus = nil
            if gateStatus != status { gateStatus = status }
        } else if status != prev {
            latestHiddenGateStatus = status
        }
        if (modeChanged && status.isOpen) || status.mode == "paused" || !status.running {
            if liveExit.verifying {
                verificationTimeout?.cancel()
                liveExit.verifying = false
                liveExit.heldGate = false
            }
        }
        if snapshot.defenses.isGateRunning != status.running || snapshot.defenses.gateModeValue != status.mode {
            snapshot = snapshot.replacingGate(running: status.running, mode: status.mode)
        }
        guard !isSystemAsleep else { return }
        if status.signalsRouteChange(after: prev, adopting: liveExit.adoptPending) { scheduleRouteAudit() }
        if modeChanged || observedChanged {
            if status.isClosedByGate {
                if prev?.isOpen == true { gateClosedAt = Date() }
                if isRetryingTransientProbe { isRetryingTransientProbe = false }
            }
            onStatusChange?(snapshot, purity)
            rescheduleTimer()
            if modeChanged {
                // Startup owns its first check. A recovery needs one fresh route
                // check, not a latency burst followed by a second reset.
                if !loadingInitialState {
                    if status.isOpen && prev?.isClosedByGate == true {
                        pathDebounceTask?.cancel()
                    }
                    let finishing = recoveryProbeEpoch == gateEpoch &- 1 && pendingRefresh == nil
                        && status.reopensSameCut(prev, version: AppReleaseConfig.currentVersion)
                    scheduleGateProbe(finishingCheck: finishing)
                }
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
