import Cocoa
import SwiftUI

// MARK: - Calm Network Transition State & Deduplicated Breach Protection
//
// Switching Wi-Fi / hotspots / wakes triggers a flurry of NWPathMonitor & SCDynamicStore events
// while DHCP and Clash/Mihomo reconnect (typically 2-6s). The 0ms Proxy Gate STILL fails closed
// immediately (0 bytes can leak), while this state machine keeps the UI calm, avoids killing
// Claude mid-handoff when the gate is already shielding it, and eliminates repeated toast/alert
// storms while offline or on a non-bound network.

enum NetworkTransitionPhase: Equatable, Sendable {
    case steady
    case settling
    case offline
}

extension ShieldViewModel {
    /// True when the system has no network or just switched interfaces/routes and is settling.
    var isInNetworkGrace: Bool {
        !isPathSatisfied || Date() < networkSettlingUntil
    }

    /// True when the radar should display a calm network-transition state rather than an alarm.
    var isShowingCalmNetworkTransition: Bool {
        !showsSafe
            && !snapshot.desktopUnprotected
            && !snapshot.hasUnprotectedCLI
            && (networkPhase != .steady || liveExit.verifying || isRetryingTransientProbe)
    }

    /// Enter a calm settling grace window after a Wi-Fi/route change or wake so transient handshakes
    /// do not flash red "出口异常" or spam toasts. The 0ms gate stays fail-closed throughout.
    func beginNetworkSettling(probeDelayNs: UInt64 = 150_000_000, windowSeconds: TimeInterval = 7.0) {
        guard !isSystemAsleep else { return }
        gateEpoch &+= 1
        if gateStatus?.isOpen == true && !spaceTransitionActive {
            controlGateDaemon(action: "freeze_if_open", reason: "exit_verifying")
        }
        let deadline = Date().addingTimeInterval(windowSeconds)
        if deadline > networkSettlingUntil {
            networkSettlingUntil = deadline
        }
        scheduleRouteAudit()
        consecutiveUnreachableCount = 0
        isRetryingTransientProbe = false
        persistentUnsafeTicks = 0
        if networkPhase != .settling {
            networkPhase = .settling
            onStatusChange?(snapshot, purity)
        }
        rescheduleTimer()

        pathDebounceTask?.cancel()
        pathDebounceTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: probeDelayNs)
            guard !Task.isCancelled, let self, !self.isSystemAsleep, self.isPathSatisfied else { return }
            self.refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
        }

        networkSettleEndTask?.cancel()
        let remainNs = UInt64(max(1.0, networkSettlingUntil.timeIntervalSinceNow) * 1_000_000_000)
        networkSettleEndTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: remainNs)
            guard !Task.isCancelled, let self, !self.isSystemAsleep else { return }
            guard self.isPathSatisfied else {
                self.networkPhase = .offline
                self.onStatusChange?(self.snapshot, self.purity)
                return
            }
            if self.networkPhase == .settling {
                self.networkPhase = .steady
                self.onStatusChange?(self.snapshot, self.purity)
                if !self.snapshot.isSafe {
                    self.refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
                }
            }
        }
    }

    func handleNetworkOffline() {
        routeRevision &+= 1
        lastRefreshAt = nil
        routeAuditTask?.cancel()
        routeAuditTask = nil
        gateEpoch &+= 1
        isPathSatisfied = false
        consecutiveUnreachableCount = 0
        isRetryingTransientProbe = false
        pathDebounceTask?.cancel()
        pathDebounceTask = nil
        networkSettleEndTask?.cancel()
        networkSettleEndTask = nil
        if networkPhase != .offline {
            networkPhase = .offline
            onStatusChange?(snapshot, purity)
        }
        rescheduleTimer()
    }

    func clearNetworkTransitionOnSafe() {
        if liveExit.upstreamFailing { liveExit.upstreamFailing = false }
        consecutiveUnreachableCount = 0
        if isRetryingTransientProbe { isRetryingTransientProbe = false }
        persistentUnsafeTicks = 0
        lastBreachNotificationKey = nil
        networkSettlingUntil = .distantPast
        networkSettleEndTask?.cancel()
        networkSettleEndTask = nil
        graceRecheckTask?.cancel()
        graceRecheckTask = nil
        if networkPhase != .steady {
            networkPhase = .steady
        }
    }

    func handleUnsafeTelemetry(_ result: TelemetrySnapshot) {
        if isRetryingTransientProbe { isRetryingTransientProbe = false }
        let inGrace = isInNetworkGrace
        let prevPhase = networkPhase
        if !isPathSatisfied {
            if networkPhase != .offline { networkPhase = .offline }
        } else if Date() < networkSettlingUntil {
            if networkPhase != .settling { networkPhase = .settling }
        } else if networkPhase != .steady {
            networkPhase = .steady
        }
        if networkPhase != prevPhase {
            onStatusChange?(result, purity)
        }

        // Always neutralize unprotected processes immediately when auto-kill is enabled.
        if autoKillOnBreach {
            if result.desktopUnprotected {
                emergencyKillClaude(
                    includeCLI: false,
                    reason: "已关闭未通过代理或网络保护核验的 Claude 桌面版进程。",
                    auditedDesktop: result.defenses.desktop_pid
                )
            }
            if result.hasUnprotectedCLI {
                killUnprotectedCLI(
                    pids: result.defenses.unprotected_cli_pids,
                    details: result.defenses.unprotectedCLIDetails
                )
            }
        }

        let gateActive = result.defenses.isGateRunning
        // Our own `exit_verifying` hold is not a verdict: confirmed drift must still trip on top of it.
        let gateAlreadyClosed = gateActive && (result.defenses.gateModeValue != "open" || gateStatus?.isClosedByGate == true) && !liveExit.heldGate

        if result.isConfirmedNetworkBreach {
            let reason: String
            if result.regionBanned {
                let loc = result.bannedRegionCode ?? result.claude_edge.loc ?? result.tun.loc ?? "高危地区"
                reason = "检测到封禁出口地区（\(loc)）"
            } else if result.apiDrift, let api = result.api_edge {
                reason = "Claude API 出口 \(api.ip) 与绑定地址 \(result.expected_ip) 不一致"
            } else {
                reason = "检测到出口 IP 变化（网页 \(result.claude_edge.ip) / 系统核验 \(result.tun.ip)）"
            }

            if gateActive && !gateAlreadyClosed {
                let baseReason = result.regionBanned ? "region_banned" : (result.apiDrift ? "api_drift" : "ip_drift")
                let driftedIP = result.driftIP
                let reasonWithObserved = driftedIP.map { "\(baseReason)|\($0)" } ?? baseReason
                controlGateDaemon(
                    action: "trip_if_open",
                    reason: reasonWithObserved,
                    toast: nil
                )
            }

            // During the brief Wi-Fi/route settling window or Shield-owned space/node transition,
            // the 0ms gate already blocks 100% of Claude traffic — avoid killing running sessions mid-handoff.
            if (inGrace || spaceTransitionActive || MihomoNodeSwitcher.shared.isSwitching) && gateActive {
                if inGrace { scheduleQuietGraceRecheck() }
                return
            }

            if autoKillOnBreach && result.anyClaudeRunning {
                let key = "breach:\(result.regionBanned ? "region" : "drift"):\(result.driftIP ?? "")"
                let notifyReason = shouldEmitBreachNotification(key: key)
                    ? (gateActive
                        ? "\(reason)，已瞬间断网并关闭所有 Claude 桌面版与终端进程。出口恢复后重新打开即可。"
                        : "\(reason)，已自动急停所有 Claude 桌面版与终端进程！")
                    : nil
                emergencyKillClaude(includeCLI: true, reason: notifyReason)
                return
            }
            persistentUnsafeTicks = min(persistentUnsafeTicks + 1, 20)
            rescheduleTimer()
            return
        }

        // API trace failure is not drift. Hold the gate and retry without treating
        // missing evidence like a proven address change (or terminating sessions).
        if gateActive && result.edgeOK && result.tunOK && result.exitRegionKnown && !result.apiOK {
            if !gateAlreadyClosed { controlGateDaemon(action: "trip_if_open", reason: "api_unverified") }
            persistentUnsafeTicks = min(persistentUnsafeTicks + 1, 20)
            if persistentUnsafeTicks == 1 { scheduleQuietGraceRecheck() }
            rescheduleTimer()
            return
        }

        // Unreachable proxy or TUN channel (offline / proxy reconnecting / captive portal).
        if !result.proxyOK || !result.tunOK || !result.edgeOK || !result.apiOK || !result.exitRegionKnown {
            if !isPathSatisfied {
                // Ensure the 0ms gate is closed even if offline began before NWPathMonitor fired.
                if gateActive && !gateAlreadyClosed {
                    controlGateDaemon(action: "trip_if_open", reason: "upstream_down", toast: nil)
                }
                rescheduleTimer()
                return
            }
            if inGrace {
                if gateActive && !gateAlreadyClosed {
                    controlGateDaemon(action: "trip_if_open", reason: "upstream_down", toast: nil)
                }
                scheduleQuietGraceRecheck()
                return
            }

            consecutiveUnreachableCount += 1
            // Real Claude connections already failed at the gate: one failed probe is certain, not a blip.
            if consecutiveUnreachableCount >= 2 || liveExit.upstreamFailing {
                if gateActive {
                    if !gateAlreadyClosed {
                        let toastText: String? = (!hasNotifiedCurrentOutageToast && isUIVisible)
                            ? "当前网络暂无法连接绑定出口，已静默暂停 Claude 访问，恢复后自动放行"
                            : nil
                        hasNotifiedCurrentOutageToast = true
                        controlGateDaemon(action: "trip_if_open", reason: "upstream_down", toast: toastText)
                    }
                } else if autoKillOnBreach && result.anyClaudeRunning {
                    let key = "offline:nogate"
                    let notifyReason = shouldEmitBreachNotification(key: key)
                        ? "代理或全局通道连续中断，已自动关闭所有 Claude 桌面版与终端进程，防止真实 IP 泄露"
                        : nil
                    emergencyKillClaude(includeCLI: true, reason: notifyReason)
                }
                persistentUnsafeTicks = min(persistentUnsafeTicks + 1, 20)
                rescheduleTimer()
            } else {
                // Single unreachable blip with gate still open: keep UI calm during 2s fresh-pool recheck.
                if !gateAlreadyClosed {
                    isRetryingTransientProbe = true
                }
                scheduleQuietGraceRecheck()
            }
        }
    }

    private func scheduleQuietGraceRecheck() {
        graceRecheckTask?.cancel()
        graceRecheckTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 2_000_000_000)
            guard !Task.isCancelled, let self, !self.isSystemAsleep, self.isPathSatisfied else { return }
            self.refresh(force: true, mode: .light, resetPool: true)
        }
    }

    func shouldEmitBreachNotification(key: String) -> Bool {
        let now = Date()
        if lastBreachNotificationKey == key && now.timeIntervalSince(lastBreachNotificationAt) < 45 {
            return false
        }
        lastBreachNotificationKey = key
        lastBreachNotificationAt = now
        return true
    }

    // Coalesce path, controller and gate notifications independently of fast exit verification.
    func scheduleRouteAudit() {
        guard !isSystemAsleep, isPathSatisfied else { return }
        routeRevision &+= 1
        lastRefreshAt = nil
        routeAuditTask?.cancel()
        let delay = max(1.5, networkSettlingUntil.timeIntervalSinceNow + 0.25)
        routeAuditTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(delay))
            guard !Task.isCancelled, let self else { return }
            self.routeAuditTask = nil
            guard !self.isSystemAsleep, self.isPathSatisfied, !self.spaceTransitionActive,
                  !MihomoNodeSwitcher.shared.isSwitching else { return }
            self.purity = nil
            self.refreshPurity(silent: true)
        }
    }

    /// Guard the 4-hour background checkup against wake/settling windows so overdue macOS timers
    /// never audit a half-awake TUN interface right after sleep.
    func handleScheduledPurityTick() {
        guard !isSystemAsleep, !spaceTransitionActive, !MihomoNodeSwitcher.shared.isSwitching else { return }
        if !isPathSatisfied || isInNetworkGrace {
            deferredPurityCheckTask?.cancel()
            let waitSec = max(3.0, networkSettlingUntil.timeIntervalSinceNow + 1.5)
            deferredPurityCheckTask = Task { @MainActor [weak self] in
                try? await Task.sleep(nanoseconds: UInt64(waitSec * 1_000_000_000))
                guard !Task.isCancelled, let self, !self.isSystemAsleep, self.isPathSatisfied, !self.isInNetworkGrace else { return }
                self.runFullCheckup(silent: true)
            }
            return
        }
        runFullCheckup(silent: true)
    }

    /// Reconcile a stale/degraded cached purity report once live telemetry confirms the network is
    /// healthy (`isSafe`), rate-limited so transient wake blips self-heal without polling loops.
    func reconcileStalePurityIfNeeded(for snap: TelemetrySnapshot) {
        guard routeAuditTask == nil, !isSystemAsleep, !isAuditing, !spaceTransitionActive, !isInNetworkGrace else { return }
        guard let current = purity, current.needsRecoveryRefresh(against: snap) else { return }
        guard Date().timeIntervalSince(lastAutoPurityRecoveryAt) >= 90 else { return }
        lastAutoPurityRecoveryAt = Date()
        refreshPurity(silent: true)
    }

    /// Adaptive local IPC monitor cadence: 1.5s only while paused and actively waiting to recover
    /// (near-0% CPU local Unix socket digest check), immediately dropping back to 6s / 20s once safe or idle.
    func syncMihomoMonitorCadence() {
        let isVPNMode = snapshot.proxy_port == 0
        mihomoMonitor.setRouteContext(
            boundGroup: isVPNMode ? nil : profileStore?.activeProfile?.mihomo_group,
            activeTraffic: !isVPNMode && (snapshot.anyClaudeRunning || isUIVisible)
        )
        let idle = isVPNMode || (!isUIVisible && !snapshot.anyClaudeRunning && snapshot.isSafe)
        let lowPower = isLowPowerMode || isScreenOff || idle
        let waitingRecovery = !isVPNMode && !snapshot.isSafe && isPathSatisfied && !isSystemAsleep && !lowPower && (isUIVisible || persistentUnsafeTicks < 3)
        mihomoMonitor.setLowPowerMode(lowPower)
        mihomoMonitor.setWaitingForRecovery(waitingRecovery)
    }

    func updateMihomoProxyState(_ state: MihomoProxyState) {
        if mihomoProxyState != state {
            mihomoProxyState = state
        }
    }

    /// Triggered by kqueue VNODE (0% idle CPU, ~150ms) or local controller fingerprint change.
    /// Uses single-RTT fast exit verification (`skipApiOverride: true`) so returning to the bound
    /// node snaps green and reopens the 0ms gate immediately without a multi-second API re-benchmark.
    func handleMihomoProxyChange() {
        guard !isSystemAsleep else { return }
        refresh(force: true, mode: .light, resetPool: true, skipApiOverride: true)
        refreshAegisStatus()
    }

    var boundNodeRecoveryHint: String {
        if mihomoProxyState.mode == "direct" {
            return "代理当前为直连模式，请先在代理软件切回规则或全局模式"
        }
        if mihomoProxyState.isGlobalDirect {
            return "代理处于全局模式且指向直连，点右侧即可切回绑定节点"
        }
        if mihomoProxyState.mode == "global" {
            return "代理当前处于全局模式，切回绑定节点后会自动恢复放行"
        }
        return "切回绑定节点后会自动恢复放行"
    }

    private nonisolated static func queryMihomoMode() -> String {
        guard let r = CoreWorkerClient.shared.mihomoRequest(method: "GET", path: "/configs", body: nil),
              r.ok,
              let obj = try? JSONSerialization.jsonObject(with: Data(r.body.utf8)) as? [String: Any],
              let mode = obj["mode"] as? String else {
            return ""
        }
        return mode.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }

    private nonisolated static func putMihomoSelector(group: String, node: String) -> Bool {
        let allowed = CharacterSet.urlPathAllowed.subtracting(CharacterSet(charactersIn: "/?#"))
        let encoded = group.addingPercentEncoding(withAllowedCharacters: allowed) ?? group
        guard let body = (try? JSONSerialization.data(withJSONObject: ["name": node]))
            .flatMap({ String(data: $0, encoding: .utf8) }) else {
            return false
        }
        return CoreWorkerClient.shared.mihomoRequest(method: "PUT", path: "/proxies/\(encoded)", body: body)?.ok == true
    }

    /// One-click recovery when the active space has a bound mihomo node and network drift occurred.
    /// Supports both Rule mode (switches bound selector group) and Global mode (switches `GLOBAL`
    /// plus syncs the rule group), then verifies exit IP in a single RTT without re-benchmarking.
    func reconnectBoundNode() {
        guard let active = profileStore?.activeProfile,
              let group = active.mihomo_group, !group.isEmpty,
              let node = active.mihomo_node, !node.isEmpty else {
            refresh(force: true, mode: .light, resetPool: true, userInitiated: false, skipApiOverride: true)
            return
        }
        guard !isReconnectingNode else { return }
        isReconnectingNode = true
        Task.detached(priority: .userInitiated) {
            let mode = Self.queryMihomoMode()
            if mode == "direct" {
                await MainActor.run {
                    self.isReconnectingNode = false
                    self.mihomoProxyState = MihomoProxyState(mode: "direct", globalNode: self.mihomoProxyState.globalNode)
                    self.showToast("代理软件当前为「直连」模式，请先切回「规则」或「全局」模式")
                }
                return
            }

            let ok: Bool
            if mode == "global" {
                let globalOk = Self.putMihomoSelector(group: "GLOBAL", node: node)
                    || Self.putMihomoSelector(group: "GLOBAL", node: group)
                _ = Self.putMihomoSelector(group: group, node: node)
                ok = globalOk
            } else {
                ok = Self.putMihomoSelector(group: group, node: node)
            }

            if ok {
                let cleanName = ShieldNodeRegion.displayNameStrippingLeadingFlag(node)
                await MainActor.run {
                    if mode == "global" {
                        self.mihomoProxyState = MihomoProxyState(mode: "global", globalNode: node)
                        self.showToast("已将全局出口切回「\(cleanName)」，正在核验…")
                    } else {
                        self.showToast("已切回绑定节点「\(cleanName)」，正在核验…")
                    }
                }
            }
            // Mihomo applies selector changes synchronously before HTTP 204: verify on fresh sockets now.
            await MainActor.run {
                self.isReconnectingNode = false
                self.pathDebounceTask?.cancel()
                self.pathDebounceTask = nil
                if !ok {
                    self.showToast("未能自动切换节点，请确认代理软件运行正常")
                    return
                }
                // Adopt our own switch as the watcher baseline (no duplicate re-verify), then show
                // "核验中" at once and reopen the moment the fresh exit checks out.
                self.mihomoMonitor.adoptCurrentRoute {
                    Task { @MainActor in
                        self.beginExitVerification()
                        if !self.liveExit.verifying {
                            self.refresh(force: true, mode: .light, resetPool: true, userInitiated: false, skipApiOverride: true)
                        }
                        self.scheduleFastReconnectFollowUp()
                    }
                }
            }
        }
    }

    private func scheduleFastReconnectFollowUp() {
        graceRecheckTask?.cancel()
        graceRecheckTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 700_000_000)
            guard !Task.isCancelled, let self, !self.isSystemAsleep, !self.isProbeInFlight, !self.snapshot.isSafe else { return }
            self.refresh(force: true, mode: .light, resetPool: true, userInitiated: false, skipApiOverride: true)
        }
    }

    private func finishAudit(profile: UInt64, route: UInt64) -> Bool {
        isAuditing = false
        let followUp = pendingPurityRefreshAfterAudit || profile != profileRevision
        pendingPurityRefreshAfterAudit = false
        if followUp, routeAuditTask == nil, !isSystemAsleep, isPathSatisfied, !spaceTransitionActive {
            refreshPurity(silent: true)
        }
        return profile == profileRevision && route == routeRevision
    }

    func alignActiveProfileTimezone(to newTZ: String) {
        guard let active = profileStore?.activeProfile, !isMutatingProfile else { return }
        let trimmed = newTZ.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed != active.target_tz else { return }
        let hasLiveSession = snapshot.anyClaudeRunning || aegisStatus?.running == true
        upsertProfile(
            id: active.id,
            name: active.name,
            color: active.color,
            expectedIP: active.expected_ip,
            proxyPort: active.proxy_port,
            targetTZ: trimmed,
            binding: nil
        ) { [weak self] ok, _ in
            guard let self, ok else { return }
            let note = hasLiveSession ? "（运行中的会话重启后生效）" : ""
            self.showToast("已将当前空间时区对齐为 \(trimmed)\(note)")
            self.refreshPurity(silent: true)
        }
    }

    func refreshPurity(silent: Bool = false) {
        if silent && routeAuditTask != nil { return }
        if isAuditing {
            if silent { pendingPurityRefreshAfterAudit = true }
            return
        }
        isAuditing = true
        pendingPurityRefreshAfterAudit = false
        let rev = profileRevision
        let route = routeRevision
        Task.detached(priority: silent ? .utility : .userInitiated) {
            let report = RustCoreBridge.fetchPurity()
            await MainActor.run {
                guard self.finishAudit(profile: rev, route: route) else { return }
                if let report = report {
                    self.purity = report
                    self.onStatusChange?(self.snapshot, report)
                    if !silent {
                        self.showToast("全面体检完成：\(report.purity_score) 分（\(report.grade) 级）")
                    }
                } else if !silent {
                    self.purityRevision = nil
                    self.showToast("体检未完成，请检查网络连接")
                }
            }
        }
    }

    func runFullCheckup(silent: Bool = false) {
        guard !isAuditing else { return }
        isAuditing = true
        let autoKill = autoKillOnBreach
        let rev = profileRevision
        let route = routeRevision
        Task.detached(priority: silent ? .utility : .userInitiated) {
            let report = RustCoreBridge.runPatrol(notify: silent, autoKill: autoKill)
            await MainActor.run {
                guard self.finishAudit(profile: rev, route: route) else { return }
                if let report = report {
                    let updatedSnap = self.snapshot.replacingDefenses(report.defenses).withLiveGate(self.gateStatus)
                    self.snapshot = updatedSnap
                    self.loginAutoStart = report.defenses.login_item_enabled
                    if report.status == "offline" {
                        self.purityRevision = nil
                    } else {
                        self.purity = report.purity
                    }
                    self.onStatusChange?(updatedSnap, self.purity)
                    self.rescheduleTimer()
                    self.refresh(force: true)
                    if !silent, report.status == "offline" {
                        self.showToast("这次连不上网络，没有完成体检，请确认代理已开启后再试")
                    } else if !silent {
                        if report.passed {
                            if !report.auto_healed.isEmpty {
                                self.showToast("全面体检通过（已自动修复 \(report.auto_healed.count) 项）· \(report.purity_score) 分")
                            } else {
                                self.showToast("全面体检通过 · 纯净度 \(report.purity_score) 分（\(report.grade) 级）")
                            }
                        } else {
                            self.showToast("体检发现 \(report.alerts.count) 项异常，请查看纯净度详情")
                        }
                    }
                } else if !silent {
                    self.purityRevision = nil
                    self.showToast("体检未完成，请检查网络连接")
                }
            }
        }
    }

    func triggerAutoHideOriginalAppIfNeeded() {
        guard !isHidingOriginalApp, hideOriginalRetryCount < 12 else { return }
        isHidingOriginalApp = true
        Task.detached(priority: .utility) { [weak self] in
            let actions = RustCoreBridge.hideOriginalApp()
            let userAppsClaude = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Applications/Claude.app").path
            let stillExposed = FileManager.default.fileExists(atPath: "/Applications/Claude.app")
                || FileManager.default.fileExists(atPath: userAppsClaude)
            await MainActor.run { [weak self] in
                guard let self else { return }
                self.isHidingOriginalApp = false
                if !actions.isEmpty {
                    self.hideOriginalRetryCount = 0
                    self.hideOriginalRetryTask?.cancel()
                    self.hideOriginalRetryTask = nil
                    if self.isUIVisible {
                        self.showToast("已将新安装的 Claude.app 移入安全隔离仓")
                    }
                    self.auditDefensesImmediately()
                } else if stillExposed && self.hideOriginalRetryCount < 12 {
                    self.hideOriginalRetryCount += 1
                    self.hideOriginalRetryTask?.cancel()
                    self.hideOriginalRetryTask = Task { @MainActor [weak self] in
                        try? await Task.sleep(nanoseconds: 3_000_000_000)
                        guard !Task.isCancelled, let self, !self.isSystemAsleep else { return }
                        self.triggerAutoHideOriginalAppIfNeeded()
                    }
                }
            }
        }
    }
}
