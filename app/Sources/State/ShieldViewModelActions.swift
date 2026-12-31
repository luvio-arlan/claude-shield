import Cocoa
import SwiftUI

// MARK: - ShieldViewModel Secondary Actions (Navigation, Desktop Focus & Uninstall)

extension ShieldViewModel {
    func openDashboard(section: ShieldDashboardSection = .radar, isFirstRun: Bool = false) {
        onRequestClosePopover?()
        onShowDashboard?(section, isFirstRun)
    }

    func hideOriginalAppNow() {
        Task.detached(priority: .userInitiated) {
            let actions = RustCoreBridge.hideOriginalApp()
            await MainActor.run {
                self.showToast(actions.isEmpty ? "原版 Claude.app 已处于隐藏状态" : "已自动隐藏原版 Claude.app 图标")
                self.refresh(force: true)
            }
        }
    }

    func setLoginAutoStart(_ enabled: Bool) {
        loginAutoStart = enabled
        Task.detached(priority: .userInitiated) {
            let actual = RustCoreBridge.toggleLaunchAgent(enabled: enabled)
            await MainActor.run {
                self.loginAutoStart = actual
                if actual == enabled {
                    self.showToast(actual ? "已开启开机自启保护雷达" : "已关闭开机自启雷达")
                } else {
                    self.showToast(enabled ? "开启开机自启失败，请检查系统登录项权限" : "关闭开机自启失败，请检查系统权限")
                }
            }
            try? await Task.sleep(nanoseconds: 400_000_000)
            await MainActor.run {
                self.refresh(force: true)
            }
        }
    }

    func findRunningClaudeApp() -> NSRunningApplication? {
        let apps = NSRunningApplication.runningApplications(withBundleIdentifier: "com.anthropic.claudefordesktop")
            .filter { !$0.isTerminated }
        if let pid = snapshot.defenses.desktop_pid.flatMap(Int32.init),
           let current = apps.first(where: { $0.processIdentifier == pid }) { return current }
        return apps.first(where: { $0.activationPolicy == .regular }) ?? apps.first
    }

    @discardableResult
    func focusClaudeDesktop() -> Bool {
        guard let runningApp = findRunningClaudeApp() else { return false }
        // Yield activation and send `aevt/rapp` BEFORE closing popovers while NSApp is
        // still frontmost, so macOS 14+ cooperative activation transfers cleanly and any
        // Dock-minimized or closed Claude window deminiaturizes / reopens to the front.
        activateRunningApplication(runningApp)
        _ = sendReopenAppleEvent(to: runningApp.processIdentifier)
        onRequestClosePopover?()

        // Re-assert activation once the Dock deminiaturize / Electron window restore settles
        // in case macOS kept Claude Shield in front while the window was still unminimizing.
        let targetPid = runningApp.processIdentifier
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.16) { [weak self] in
            guard let app = NSRunningApplication(processIdentifier: targetPid),
                  app.bundleIdentifier == "com.anthropic.claudefordesktop", !app.isTerminated,
                  !app.isActive else { return }
            self?.activateRunningApplication(app)
        }
        // Never call NSWorkspace.openApplication(at: ~/.local/apps/Claude.app):
        // LaunchServices rejects hidden/unregistered vault bundles with Finder's
        // "应用程序“Claude”已不能再打开。" alert and risks cold-launching without proxy flags.
        return true
    }

    private func activateRunningApplication(_ runningApp: NSRunningApplication) {
        runningApp.unhide()
        if #available(macOS 14.0, *) {
            NSApp.yieldActivation(to: runningApp)
            runningApp.activate(options: .activateAllWindows)
        } else {
            runningApp.activate(options: [.activateIgnoringOtherApps, .activateAllWindows])
        }
    }

    @discardableResult
    private func sendReopenAppleEvent(to pid: pid_t) -> OSStatus {
        var targetPid = pid
        let targetDesc = NSAppleEventDescriptor(
            descriptorType: DescType(typeKernelProcessID),
            bytes: &targetPid,
            length: MemoryLayout<pid_t>.size
        )
        let event = NSAppleEventDescriptor.appleEvent(
            withEventClass: AEEventClass(kCoreEventClass),
            eventID: AEEventID(kAEReopenApplication),
            targetDescriptor: targetDesc,
            returnID: AEReturnID(kAutoGenerateReturnID),
            transactionID: AETransactionID(kAnyTransactionID)
        )
        return AESendMessage(
            event.aeDesc,
            nil,
            AESendMode(kAENoReply | kAECanSwitchLayer),
            1000
        )
    }

    var launchCheckRevision: LaunchCheckRevision {
        let active = profileStore?.activeProfile
        return LaunchCheckRevision(profile: profileRevision, route: routeRevision,
                                   expectedIP: active?.expected_ip, proxyPort: active?.proxy_port, profileID: active?.id)
    }

    func evaluateLaunchGuardContext() async -> LaunchGuardContext {
        await evaluateLaunchGuardContext(ignoringWarnings: false, recheck: false)
    }

    func evaluateLaunchGuardContext(ignoringWarnings: Bool, recheck: Bool = true) async -> LaunchGuardContext {
        let cachedPurity = self.purity
        let needsFreshReport = recheck || purityRevision != launchCheckRevision
        let fallbackExpected = self.snapshot.expected_ip

        return await Task.detached(priority: .userInitiated) {
            let gate = RustCoreBridge.fetchGate(resetPool: true)
            let currentIP: String = {
                if let g = gate, !g.proxy_ip.isEmpty, g.proxy_ip != "无法连通" {
                    return g.proxy_ip
                }
                if let g = gate, !g.claude_edge_ip.isEmpty, g.claude_edge_ip != "无法连通" {
                    return g.claude_edge_ip
                }
                return "无法连通"
            }()

            let lastIP = RustCoreBridge.loadLastLaunchIP()
            let expectedIP = gate?.expected_ip ?? fallbackExpected
            let tunIP = gate?.tun_ip ?? "无法连通"
            let gateOK = gate?.ok == true && gate?.api_edge?.verified(for: expectedIP) == true
            let gateError = gate?.error ?? (gateOK ? nil : "未能核验当前 API 出口，请重新检测。")

            let purityReport = gateOK ? LaunchGuardContext.launchPurity(
                currentIP: currentIP, cached: cachedPurity?.exit_ip == currentIP ? cachedPurity : RustCoreBridge.loadCachedPurity(),
                ignoringWarnings: ignoringWarnings, recheck: needsFreshReport, fetch: { RustCoreBridge.fetchPurity() }
            ) : nil

            let threshold = LaunchGuardContext.safePurityThreshold
            let ipChanged: Bool = {
                guard let last = lastIP, !last.isEmpty else { return false }
                guard currentIP != "无法连通", !currentIP.isEmpty else { return true }
                return currentIP != last
            }()
            let purityLow = purityReport.map { $0.purity_score < threshold } ?? true

            return LaunchGuardContext(
                currentIP: currentIP,
                lastLaunchIP: lastIP,
                expectedIP: expectedIP,
                tunIP: tunIP, edgeIP: gate?.claude_edge_ip, apiProbe: gate?.api_edge,
                gateOK: gateOK,
                gateError: gateError,
                claudeLoc: gate?.claude_loc ?? purityReport?.country_code,
                purity: purityReport,
                ipChangedFromLast: ipChanged,
                purityBelowThreshold: purityLow,
                threshold: threshold
            )
        }.value
    }

    var desktopLaunchReady: Bool {
        !isMutatingProfile && !liveExit.adoptPending && !isSystemAsleep && !spaceTransitionActive && !MihomoNodeSwitcher.shared.isSwitching
    }

    func launchClaudeSafe() {
        guard !isCheckingLaunch else { return }
        guard desktopLaunchReady else { showToast("空间或网络正在变化，请稍后重新检测并启动"); return }
        isCheckingLaunch = true
        showToast("正在检测出口与纯净度…")

        Task { @MainActor in
            if self.profileStore == nil {
                let profiles = await Task.detached(priority: .userInitiated) { RustCoreBridge.fetchProfiles() }.value
                if self.profileStore == nil { self.profileStore = profiles }
            }
            let revision = self.launchCheckRevision
            let ctx = await evaluateLaunchGuardContext()
            self.isCheckingLaunch = false
            guard self.desktopLaunchReady, revision == self.launchCheckRevision else {
                self.showToast("当前空间或网络已变更，请重新检测并启动。")
                return
            }

            if let p = ctx.purity {
                self.purity = p
                self.onStatusChange?(self.snapshot, p)
            }

            if !ctx.allowsLaunch() {
                self.onRequestClosePopover?()
                self.onShowLaunchGuard?(ctx, nil)
            } else {
                self.executeDesktopLaunch(context: ctx)
            }
        }
    }

    func executeDesktopLaunch(context: LaunchGuardContext, completion: (@MainActor (String?) -> Void)? = nil) {
        func failed(_ message: String) {
            if let completion { completion(message) } else { onShowLaunchGuard?(context, message) }
        }
        let revision = launchCheckRevision
        guard !isCheckingLaunch, desktopLaunchReady, !context.isCritical,
              let id = revision.profileID, let port = revision.proxyPort,
              context.currentIP == revision.expectedIP else {
            failed("无法确认当前空间和出口，请重新检测。")
            return
        }
        isCheckingLaunch = true
        if findRunningClaudeApp() == nil { onRequestClosePopover?() }
        maybePromptSystemURLRouterBeforeDesktopLaunch()
        guard desktopLaunchReady, revision == launchCheckRevision else {
            isCheckingLaunch = false
            failed("空间或网络正在变化，请稍后重新检测并启动。")
            return
        }
        if completion == nil { showToast("正在准备 Claude 桌面版…") }
        Task { @MainActor in
            let outcome = await Task.detached(priority: .userInitiated) {
                RustCoreBridge.launchDesktop(verifiedIP: context.currentIP, profileID: id, proxyPort: port)
            }.value
            defer { self.isCheckingLaunch = false }
            guard let outcome, outcome.ok, let pid = outcome.pid.flatMap(Int32.init(exactly:)) else {
                failed(outcome?.message ?? "未收到启动结果，请检查桌面版状态后重试。")
                self.refresh(force: true)
                return
            }
            for _ in 0..<80 {
                guard revision == self.launchCheckRevision, self.desktopLaunchReady else {
                    failed("启动期间空间或网络已变化，请重新检测。")
                    return
                }
                if let app = NSRunningApplication(processIdentifier: pid), !app.isTerminated,
                   app.bundleIdentifier == "com.anthropic.claudefordesktop", app.isFinishedLaunching {
                    let confirmed = await Task.detached(priority: .userInitiated) {
                        RustCoreBridge.confirmDesktopReady(pid: pid, ip: context.currentIP, profileID: id, proxyPort: port)
                    }.value
                    guard confirmed, !app.isTerminated, revision == self.launchCheckRevision, self.desktopLaunchReady else {
                        failed("无法确认桌面版的空间或防护状态，请重新检测。")
                        return
                    }
                    completion?(nil)
                    self.onRequestClosePopover?()
                    if self.findRunningClaudeApp()?.processIdentifier == pid { self.focusClaudeDesktop() }
                    self.showToast(outcome.message)
                    self.refresh(force: true)
                    return
                }
                try? await Task.sleep(nanoseconds: 125_000_000)
            }
            failed("未能确认 Claude 桌面版已就绪，请检查应用状态后重试。")
            self.refresh(force: true)
        }
    }

    nonisolated static func postSystemNotificationAsync(title: String, body: String, sound: String? = "Sosumi") {
        PatrolPermissionMonitor.postNotification(title: title, body: body, sound: sound)
    }

    func refreshPatrolPermissionStatus() {
        guard !isCheckingPatrolPermission else { return }
        isCheckingPatrolPermission = true
        Task { @MainActor [weak self] in
            let status = await PatrolPermissionMonitor.inspect()
            guard let self else { return }
            self.patrolPermission = status
            self.isCheckingPatrolPermission = false
        }
    }

    func requestPatrolNotificationPermission() {
        guard !isRequestingPatrolNotification else { return }
        isRequestingPatrolNotification = true
        Task { @MainActor [weak self] in
            let notifState = await PatrolPermissionMonitor.requestNotificationAuthorization()
            let full = await PatrolPermissionMonitor.inspect()
            guard let self else { return }
            self.patrolPermission = full
            self.isRequestingPatrolNotification = false
            if notifState == .authorized {
                self.showToast("已开启系统通知权限，每日巡检异常将第一时间提醒")
            } else if notifState == .denied {
                self.showToast("通知权限被拒绝，可在「系统设置 → 通知 → Claude Shield」中开启")
            }
        }
    }

    func killUnprotectedCLI(pids: [String]) {
        let candidatePIDs = pids.filter { !inFlightKillCLIPIDs.contains($0) }
        guard !candidatePIDs.isEmpty else { return }
        inFlightKillCLIPIDs.formUnion(candidatePIDs)

        Task.detached(priority: .userInitiated) {
            // Brief 120ms re-verification eliminates fork/execve races and transient probes
            // before sending SIGKILL or surfacing a breach alert.
            try? await Task.sleep(nanoseconds: 120_000_000)
            let freshDefenses = RustCoreBridge.fetchLocalDefenses()
            let freshSet = Set(freshDefenses?.unprotected_cli_pids ?? [])
            let confirmedPIDs = candidatePIDs.filter { freshSet.contains($0) }
            guard !confirmedPIDs.isEmpty else {
                await MainActor.run {
                    self.inFlightKillCLIPIDs.subtract(candidatePIDs)
                }
                return
            }

            let killed = RustCoreBridge.killPIDs(confirmedPIDs)
            if killed > 0 {
                let message = "已终止 \(killed) 个未受保护的 Claude Code 进程。"
                Self.postSystemNotificationAsync(title: "Claude Shield 已紧急断开", body: message)
                await MainActor.run { self.showToast(message) }
            }
            try? await Task.sleep(nanoseconds: 600_000_000)
            await MainActor.run {
                self.inFlightKillCLIPIDs.subtract(candidatePIDs)
                self.auditDefensesImmediately()
            }
        }
    }

    func emergencyKillClaude(includeCLI: Bool = true, reason: String? = nil, auditedDesktop: String? = nil) {
        Task.detached(priority: .userInitiated) {
            if !includeCLI {
                guard let pid = auditedDesktop, let fresh = RustCoreBridge.fetchLocalDefenses(),
                      fresh.desktop_pid == pid, fresh.allDesktopPIDs.contains(pid),
                      !fresh.desktop_proxy_bound || !fresh.isDesktopBypassLocked || !fresh.desktop_quic_disabled || !fresh.desktop_webrtc_locked,
                      RustCoreBridge.killPIDs([pid]) > 0 else { return }
                if let reason { Self.postSystemNotificationAsync(title: "Claude Shield 已紧急断开", body: reason) }
                await MainActor.run { self.auditDefensesImmediately() }
                return
            }
            let outcome = RustCoreBridge.killClaude(includeCLI: includeCLI)
            let totalKilled = (outcome?.killed_desktop ?? 0) + (outcome?.killed_cli ?? 0)
            if let reason = reason, totalKilled > 0 {
                Self.postSystemNotificationAsync(title: "Claude Shield 已紧急断开", body: reason)
            }
            await MainActor.run {
                if totalKilled > 0 {
                    self.showToast("已终止 \(totalKilled) 个 Claude 进程")
                } else if outcome == nil {
                    self.showToast("未能确认急停结果，请检查运行中的进程")
                } else {
                    self.showToast("本次未终止进程，请核对运行状态")
                }
            }
            try? await Task.sleep(nanoseconds: 600_000_000)
            await MainActor.run {
                self.refresh(force: true)
            }
        }
    }

    func confirmAndUninstall() {
        guard !isUninstalling else { return }
        guard !spaceTransitionActive && !isMutatingProfile && !MihomoNodeSwitcher.shared.isSwitching else {
            showToast("正在更新空间或线路，请稍后再卸载")
            return
        }
        onRequestClosePopover?()
        NSApp.activate(ignoringOtherApps: true)

        let confirm = NSAlert()
        confirm.alertStyle = .warning
        confirm.messageText = "卸载 Claude Shield 并删除本机数据？"
        confirm.informativeText = """
        这会删除本机的空间配置、报告、Aegis 浏览器及其登录数据。删除后无法通过重装找回，请先保存工作并备份。

        将先检查备份，再尝试还原原版应用、命令行入口、浏览器和防火墙设置，并移除闸门及巡检任务。完成后会将 Claude Shield 移至废纸篓。
        """
        confirm.addButton(withTitle: "取消").keyEquivalent = "\r"
        confirm.addButton(withTitle: "卸载并删除数据").hasDestructiveAction = true
        guard confirm.runModal() == .alertSecondButtonReturn else { return }
        isUninstalling = true

        Task.detached(priority: .userInitiated) {
            let check = RustCoreBridge.checkUninstall()
            guard check?.ok == true, let livePf = RustCoreBridge.fetchPfStatus() else {
                await MainActor.run {
                    self.isUninstalling = false
                    let alert = NSAlert()
                    alert.alertStyle = .warning
                    alert.messageText = "未开始卸载"
                    alert.informativeText = check?.warnings.first ?? "无法确认本地备份或防火墙状态。请检查核心版本和系统权限后重试。"
                    alert.runModal()
                }
                return
            }
            var pfRestoredNote: String? = nil
            if livePf.hasAnySystemArtifact {
                let pfRes = RustCoreBridge.togglePfGuardPrivileged(enable: false)
                guard pfRes.ok else {
                    await MainActor.run {
                        self.isUninstalling = false
                        self.showToast("需管理员授权还原系统防火墙后才能完成卸载（\(pfRes.message)）")
                    }
                    return
                }
                pfRestoredNote = pfRes.message
            }
            await SystemURLRouter.restorePreviousDefaultBrowser()
            let report = RustCoreBridge.runUninstall()
            guard let report, report.ok else {
                await MainActor.run {
                    self.isUninstalling = false
                    self.refreshProtectionStatus()
                    let alert = NSAlert()
                    alert.alertStyle = .warning
                    alert.messageText = "还原未完成，已保留 Claude Shield"
                    alert.informativeText = (report?.warnings.joined(separator: "\n") ?? "未收到还原结果，请检查本地配置和备份后重试。") + "\n请重新核对防火墙和默认浏览器设置。"
                    NSApp.activate(ignoringOtherApps: true)
                    alert.runModal()
                }
                return
            }
            await MainActor.run { SpaceLaunchers.removeAllDockTiles() }
            var trashedApp = false
            let bundleURL = Bundle.main.bundleURL
            if bundleURL.pathExtension == "app" && FileManager.default.fileExists(atPath: bundleURL.path) {
                do {
                    try FileManager.default.trashItem(at: bundleURL, resultingItemURL: nil)
                    trashedApp = true
                } catch {
                    trashedApp = false
                }
            }

            let didTrashApp = trashedApp
            let pfNote = pfRestoredNote
            await MainActor.run {
                var items = report.restored
                if let pfNote { items.append(pfNote) }
                if didTrashApp { items.append("已将 Claude Shield.app 移至废纸篓") }
                let done = NSAlert()
                done.alertStyle = didTrashApp ? .informational : .warning
                done.messageText = didTrashApp ? "Claude Shield 已卸载" : "配置已还原，请手动移除 Claude Shield.app"
                done.informativeText = items.joined(separator: "\n")
                done.addButton(withTitle: "知道了")
                NSApp.activate(ignoringOtherApps: true)
                done.runModal()
                NSApplication.shared.terminate(nil)
            }
        }
    }

    // MARK: - Automatic Protection (gate + Aegis) — no user-facing switches by design

    func runAutopilot() {
        guard !isUninstalling else { return }
        ensureConfigWatchers()
        let rev = profileRevision, epoch = gateEpoch, pfRev = pfRevision
        Task.detached(priority: .utility) {
            let report = RustCoreBridge.ensureProtection()
            let batch = RustCoreBridge.fetchProtectionStatus()
            let gate = batch?.gate ?? RustCoreBridge.fetchGateDaemonStatus()
            let pf = batch?.pf ?? RustCoreBridge.fetchPfStatus()
            let aegis = batch?.aegis ?? RustCoreBridge.fetchAegisStatus()
            let profiles = batch?.profiles ?? RustCoreBridge.fetchProfiles()
            await MainActor.run {
                self.applyGateReply(gate, startedAt: epoch)
                if pfRev == self.pfRevision, !self.isTogglingPf, pf != self.pfStatus { self.pfStatus = pf }
                if rev == self.profileRevision, !self.isMutatingProfile {
                    if let aegis { self.applyAegisStatus(aegis) }
                    if let profiles, profiles != self.profileStore { self.profileStore = profiles }
                }
                self.refreshSystemURLRouterStatus()
                if let report, report.configured, report.gate_running, !report.actions.isEmpty, self.isUIVisible {
                    self.showToast(report.actions.joined(separator: " · "))
                }
                if let gate, gate.running,
                   gate.mode == "frozen_sleep" || gate.mode == "tripped_drift",
                   !self.isSystemAsleep, !self.spaceTransitionActive {
                    self.refresh(force: true, mode: .light, resetPool: false, userInitiated: false)
                }
            }
        }
    }

    func refreshProtectionStatus() {
        ensureConfigWatchers()
        refreshSystemURLRouterStatus()
        let rev = profileRevision, epoch = gateEpoch, pfRev = pfRevision
        Task.detached(priority: .utility) {
            let batch = RustCoreBridge.fetchProtectionStatus()
            let gate = batch?.gate ?? RustCoreBridge.fetchGateDaemonStatus()
            let pf = batch?.pf ?? RustCoreBridge.fetchPfStatus()
            let aegis = batch?.aegis ?? RustCoreBridge.fetchAegisStatus()
            let profiles = batch?.profiles ?? RustCoreBridge.fetchProfiles()
            await MainActor.run {
                self.applyGateReply(gate, startedAt: epoch)
                if pfRev == self.pfRevision, !self.isTogglingPf, pf != self.pfStatus { self.pfStatus = pf }
                guard rev == self.profileRevision, !self.isMutatingProfile else { return }
                if let aegis { self.applyAegisStatus(aegis) }
                if let profiles, profiles != self.profileStore { self.profileStore = profiles }
            }
        }
    }

    /// System-level pf anti-leak anchor: real kernel enable / one-click reset & restore.
    func togglePfGuard(enable: Bool) {
        guard !isTogglingPf else { return }
        isTogglingPf = true
        let port = snapshot.proxy_port
        Task.detached(priority: .userInitiated) {
            let result = RustCoreBridge.togglePfGuardPrivileged(enable: enable, proxyPort: port)
            let freshPf = RustCoreBridge.fetchPfStatus()
            await MainActor.run {
                self.isTogglingPf = false
                self.pfStatus = freshPf
                if enable { self.dismissedPfReminder = false }
                if enable && result.ok && freshPf?.isVerified != true {
                    self.showToast("尚未取得防火墙验证记录，请在设置中重新开启「系统级防泄露」")
                } else {
                    self.showToast(result.message)
                }
                self.auditDefensesImmediately()
            }
        }
    }

    // MARK: - Multi-Identity Spaces

    func upsertProfile(
        id: String?,
        name: String,
        color: String,
        expectedIP: String,
        proxyPort: Int,
        targetTZ: String,
        binding: (group: String, node: String)? = nil,
        completion: ((Bool, String) -> Void)? = nil
    ) {
        guard !isMutatingProfile else { return }
        isMutatingProfile = true
        // Only a changed exit / port / time zone needs a fresh probe; a name, color or node-binding
        // edit must not flash the radar through "检测中 / 异常".
        let before = profileStore?.profiles.first { $0.id == id }
        let networkChanged = before.map { $0.expected_ip != expectedIP || $0.proxy_port != proxyPort || $0.target_tz != targetTZ } ?? true
        let quietMessage: String? = {
            guard !networkChanged, let binding else { return nil }
            return binding.node.isEmpty ? "已取消节点绑定" : "已绑定节点「\(binding.node)」，切换到这个身份时会自动选中它"
        }()
        Task.detached(priority: .userInitiated) {
            let res = RustCoreBridge.upsertProfile(
                id: id,
                name: name,
                color: color,
                expectedIP: expectedIP,
                proxyPort: proxyPort,
                targetTZ: targetTZ,
                binding: binding
            )
            let freshAegis = RustCoreBridge.fetchAegisStatus()
            await MainActor.run {
                self.isMutatingProfile = false
                if let res {
                    self.profileStore = res.store
                    self.showToast(res.ok ? (quietMessage ?? res.message) : res.message)
                    if res.ok {
                        if let freshAegis { self.applyAegisStatus(freshAegis) }
                        if networkChanged { self.refresh(force: true, mode: .full, resetPool: true) }
                    }
                    completion?(res.ok, res.message)
                } else {
                    self.showToast("保存身份空间失败")
                    completion?(false, "保存身份空间失败")
                }
            }
        }
    }

    /// Every identity switch goes through the one fail-closed transaction with automatic return.
    func switchProfile(id: String, then: SpaceTransition.Then = .none) {
        SpaceTransition.shared.enter(id: id, then: then)
    }

    func deleteProfile(id: String, completion: ((Bool, String) -> Void)? = nil) {
        guard !isMutatingProfile else { completion?(false, "正在处理其他操作，请稍候"); return }
        isMutatingProfile = true
        Task.detached(priority: .userInitiated) {
            let res = RustCoreBridge.deleteProfile(id: id)
            let freshAegis = RustCoreBridge.fetchAegisStatus()
            await MainActor.run {
                self.isMutatingProfile = false
                guard let res else {
                    self.showToast("删除身份空间失败")
                    completion?(false, "删除身份空间失败")
                    return
                }
                self.profileStore = res.store
                self.showToast(res.message)
                if res.ok {
                    if let freshAegis { self.applyAegisStatus(freshAegis) }
                    self.refresh(force: true, mode: .full, resetPool: true)
                }
                completion?(res.ok, res.message)
            }
        }
    }

    // MARK: - Aegis

    func applyAegisStatus(_ fresh: AegisStatusModel, forceRunning: Bool? = nil) {
        let effectiveRunning = forceRunning ?? (fresh.running || Self.isAegisProcessRunning)
        let target: AegisStatusModel
        if effectiveRunning == fresh.running {
            target = fresh
        } else {
            target = AegisStatusModel(
                brand: fresh.brand, installed: fresh.installed, app_path: fresh.app_path,
                running: effectiveRunning, supported: fresh.supported, configured: fresh.configured,
                oauth_takeover: fresh.oauth_takeover, gate_ready: fresh.gate_ready, gate_port: fresh.gate_port,
                identity: fresh.identity, proxy_mode: fresh.proxy_mode
            )
        }
        if aegisStatus != target {
            aegisStatus = target
        }
    }

    func handleAegisRunningChange(running: Bool) {
        if let current = aegisStatus {
            applyAegisStatus(current, forceRunning: running)
        }
        refreshAegisStatus(forceRunning: running)
    }

    func refreshAegisStatus(forceRunning: Bool? = nil) {
        Task.detached(priority: .userInitiated) {
            let fresh = RustCoreBridge.fetchAegisStatus()
            await MainActor.run {
                if let fresh {
                    self.applyAegisStatus(fresh, forceRunning: forceRunning)
                }
            }
        }
    }

    func recheckAegisProxyMode() {
        guard !isCheckingProxyMode else { return }
        isCheckingProxyMode = true
        let startedAt = Date()
        Task.detached(priority: .userInitiated) {
            let fresh = RustCoreBridge.fetchAegisStatus()
            let remaining = max(0, 0.28 - Date().timeIntervalSince(startedAt))
            if remaining > 0 { try? await Task.sleep(nanoseconds: UInt64(remaining * 1_000_000_000)) }
            await MainActor.run {
                self.isCheckingProxyMode = false
                guard let fresh else { return self.showToast("检查失败，请确认代理软件运行正常") }
                withAnimation(ShieldMotion.decelEase) { self.applyAegisStatus(fresh) }
                self.showToast(fresh.proxyModeRecheckMessage)
            }
        }
    }

    func openAegis(url: String? = nil) {
        guard !isOpeningAegis else { return }
        let epoch = gateEpoch
        isOpeningAegis = true
        onRequestClosePopover?()
        Task.detached(priority: .userInitiated) {
            let out = RustCoreBridge.openAegis(url: url)
            let fresh = RustCoreBridge.fetchAegisStatus()
            let gate = RustCoreBridge.fetchGateDaemonStatus()
            await MainActor.run {
                self.isOpeningAegis = false
                if let fresh {
                    self.applyAegisStatus(fresh, forceRunning: (out?.ok == true) ? true : nil)
                }
                self.applyGateReply(gate, startedAt: epoch)
                if let out, !out.ok {
                    self.showToast(out.message)
                } else if out == nil {
                    self.showToast("无法启动 Aegis，请稍后重试")
                }
            }
            if out?.ok == true {
                try? await Task.sleep(nanoseconds: 650_000_000)
                let settled = RustCoreBridge.fetchAegisStatus()
                await MainActor.run {
                    if let settled { self.applyAegisStatus(settled) }
                }
            }
        }
    }

    @discardableResult
    func refreshSystemURLRouterStatusAsync() async -> Bool {
        let active = await Task.detached(priority: .utility) {
            let ok = SystemURLRouter.isDefaultForHTTPS()
            if !ok {
                SystemURLRouter.snapshotCurrentDailyBrowserIfNeeded()
            }
            return ok
        }.value
        if self.isSystemURLRouterActive != active {
            self.isSystemURLRouterActive = active
        }
        return active
    }

    func refreshSystemURLRouterStatus() {
        Task { @MainActor [weak self] in
            _ = await self?.refreshSystemURLRouterStatusAsync()
        }
    }

    func enableSystemURLRouter(showAlreadyActiveToast: Bool = true) {
        SystemURLRouter.snapshotCurrentDailyBrowserIfNeeded()
        if SystemURLRouter.isDefaultForHTTPS() {
            if !isSystemURLRouterActive { isSystemURLRouterActive = true }
            if showAlreadyActiveToast {
                showToast("桌面版登录接管已生效，其他网页照常在你的默认浏览器打开")
            }
            return
        }
        if isSystemURLRouterActive { isSystemURLRouterActive = false }
        showToast("弹窗点「使用 Claude Shield」即可，其他网页仍在你的默认浏览器打开")
        SystemURLRouter.registerAsDefaultRouterIfNeeded(activateApp: true) { [weak self] ok in
            guard let self else { return }
            self.refreshSystemURLRouterStatus()
            if ok {
                self.showToast("已开启 Claude 登录接管，其他网页仍在你的默认浏览器打开")
                return
            }
            // macOS may settle LaunchServices slightly after the user confirms the alert.
            self.routerRecheckTask?.cancel()
            self.routerRecheckTask = Task { @MainActor [weak self] in
                for delayNs in [1_200_000_000 as UInt64, 2_500_000_000 as UInt64] {
                    try? await Task.sleep(nanoseconds: delayNs)
                    guard !Task.isCancelled, let self else { return }
                    let wasActive = self.isSystemURLRouterActive
                    let nowActive = await self.refreshSystemURLRouterStatusAsync()
                    if !wasActive && nowActive {
                        self.showToast("已开启 Claude 登录接管，其他网页仍在你的默认浏览器打开")
                        return
                    }
                }
            }
        }
    }

    func maybePromptSystemURLRouterBeforeDesktopLaunch() {
        guard let aegisStatus, aegisStatus.supported, aegisStatus.configured, aegisStatus.installed, aegisStatus.oauth_takeover else { return }
        refreshSystemURLRouterStatus()
        guard !isSystemURLRouterActive else { return }
        guard Date().timeIntervalSince(lastAutoRouterPromptAt) >= 600 else { return }
        lastAutoRouterPromptAt = Date()
        enableSystemURLRouter(showAlreadyActiveToast: false)
    }

    func setOAuthTakeover(_ enabled: Bool) {
        if let current = aegisStatus {
            aegisStatus = AegisStatusModel(
                brand: current.brand, installed: current.installed, app_path: current.app_path,
                running: current.running, supported: current.supported, configured: current.configured,
                oauth_takeover: enabled, gate_ready: current.gate_ready, gate_port: current.gate_port,
                identity: current.identity, proxy_mode: current.proxy_mode
            )
        }
        if enabled {
            enableSystemURLRouter(showAlreadyActiveToast: false)
        }
        Task.detached(priority: .userInitiated) {
            let shouldRestore = !enabled && SystemURLRouter.isDefaultForHTTPS()
            if shouldRestore {
                await SystemURLRouter.restorePreviousDefaultBrowser()
            }
            let updated = RustCoreBridge.setOAuthTakeover(enabled)
            await MainActor.run {
                if shouldRestore {
                    self.refreshSystemURLRouterStatus()
                }
                if let updated { self.applyAegisStatus(updated) }
                if !enabled {
                    self.showToast("已恢复默认浏览器，CLI 登录拦截不再复制链接")
                } else if self.isSystemURLRouterActive {
                    self.showToast("Claude 登录与授权将自动在 Aegis 中打开")
                }
            }
        }
    }
}
