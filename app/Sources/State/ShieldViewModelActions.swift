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
                self.showToast(actual ? "已开启开机自启保护雷达" : "已关闭开机自启雷达")
            }
            try? await Task.sleep(nanoseconds: 400_000_000)
            await MainActor.run {
                self.refresh(force: true)
            }
        }
    }

    func findRunningClaudeApp() -> NSRunningApplication? {
        if let pidStr = snapshot.defenses.desktop_pid, let pid = Int32(pidStr),
           let app = NSRunningApplication(processIdentifier: pid), !app.isTerminated {
            return app
        }
        let byBundle = NSRunningApplication.runningApplications(withBundleIdentifier: "com.anthropic.claudefordesktop")
            .filter { !$0.isTerminated }
        if let regular = byBundle.first(where: { $0.activationPolicy == .regular }) ?? byBundle.first {
            return regular
        }
        let all = NSWorkspace.shared.runningApplications.filter { !$0.isTerminated }
        let matches: (NSRunningApplication) -> Bool = { app in
            if app.bundleURL?.lastPathComponent == "Claude.app" { return true }
            if app.executableURL?.lastPathComponent == "Claude" { return true }
            return app.localizedName == "Claude"
        }
        return all.first(where: { $0.activationPolicy == .regular && matches($0) })
            ?? all.first(where: matches)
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
                  !app.isTerminated,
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

    func evaluateLaunchGuardContext() async -> LaunchGuardContext {
        let cachedPurity = self.purity ?? RustCoreBridge.loadCachedPurity()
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
            let gateOK = gate?.ok ?? false
            let gateError = gate?.error ?? (gate == nil ? "无法调用 Rust 安全内核进行门禁校验。" : nil)

            var purityReport = cachedPurity
            let needsFreshPurity = (purityReport == nil || purityReport?.exit_ip != currentIP) && currentIP != "无法连通"
            if needsFreshPurity {
                if let fresh = RustCoreBridge.fetchPurity() {
                    purityReport = fresh
                }
            }

            let threshold = LaunchGuardContext.safePurityThreshold
            let ipChanged: Bool = {
                guard let last = lastIP, !last.isEmpty else { return false }
                guard currentIP != "无法连通", !currentIP.isEmpty else { return true }
                return currentIP != last
            }()
            let purityLow: Bool = {
                if let p = purityReport {
                    return p.purity_score < threshold
                }
                return currentIP == "无法连通"
            }()

            return LaunchGuardContext(
                currentIP: currentIP,
                lastLaunchIP: lastIP,
                expectedIP: expectedIP,
                tunIP: tunIP,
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

    func launchClaudeSafe() {
        // Only short-circuit to focusing an existing Desktop window when telemetry is fresh (<10s) and safe.
        let telemetryFresh = lastRefreshAt.map { Date().timeIntervalSince($0) < 10.0 } ?? false
        if telemetryFresh,
           findRunningClaudeApp() != nil,
           snapshot.expected_ip != "检测中...",
           snapshot.isSafe,
           !snapshot.desktopUnprotected {
            if focusClaudeDesktop() {
                showToast("已将 Claude 桌面版拉至前台")
                return
            }
        }

        guard !isCheckingLaunch else { return }
        isCheckingLaunch = true
        showToast("正在检测出口与纯净度…")

        Task { @MainActor in
            let ctx = await evaluateLaunchGuardContext()
            self.isCheckingLaunch = false

            if let p = ctx.purity {
                self.purity = p
                self.onStatusChange?(self.snapshot, p)
            }

            let shouldIntercept = !ctx.gateOK || ctx.ipChangedFromLast || ctx.purityBelowThreshold || ctx.isCritical
            if shouldIntercept {
                self.onRequestClosePopover?()
                self.onShowLaunchGuard?(ctx)
            } else {
                // Gate just passed on warm pool -> skip redundant cold gate re-probe
                self.executeDesktopLaunch(force: false, recordIP: ctx.currentIP, gateAlreadyPassed: true)
            }
        }
    }

    func executeDesktopLaunch(force: Bool, recordIP: String?, gateAlreadyPassed: Bool = false) {
        let wasAlreadyRunning = findRunningClaudeApp() != nil
        if !wasAlreadyRunning {
            onRequestClosePopover?()
        }
        if let ip = recordIP {
            RustCoreBridge.saveLastLaunchIP(ip)
        }
        maybePromptSystemURLRouterBeforeDesktopLaunch()

        let skipGate = force || gateAlreadyPassed
        let canAutoOpen = gateAlreadyPassed && !force
            && !isSystemAsleep && !spaceTransitionActive && !MihomoNodeSwitcher.shared.isSwitching
        showToast(
            wasAlreadyRunning
                ? "检测通过，正在将 Claude 桌面版拉至前台…"
                : (force ? "已忽略告警并安全启动 Claude 桌面版" : "检测通过，正在启动 Claude 桌面版…")
        )

        Task.detached(priority: .userInitiated) {
            if canAutoOpen,
               let st = RustCoreBridge.fetchGateDaemonStatus(),
               st.running, st.mode == "frozen_sleep" || st.mode == "tripped_drift" {
                _ = RustCoreBridge.controlGateDaemon(action: "open_auto", reason: "launch_verified")
            }
            let outcome = RustCoreBridge.launchDesktop(skipGate: skipGate, verifiedIP: recordIP)
            let alreadyRunning = outcome?.already_running == true
            await MainActor.run {
                if let outcome = outcome {
                    if !outcome.ok {
                        self.onRequestClosePopover?()
                        self.showToast(outcome.message)
                    } else if outcome.already_running {
                        self.focusClaudeDesktop()
                        self.showToast("已将 Claude 桌面版拉至前台")
                    } else {
                        self.onRequestClosePopover?()
                    }
                } else {
                    self.onRequestClosePopover?()
                    // Fallback to CLI helper only if in-process FFI returned nil
                    let bin = RustCoreBridge.coreBinaryPath
                    let task = Process()
                    if FileManager.default.isExecutableFile(atPath: bin) {
                        task.executableURL = URL(fileURLWithPath: bin)
                        task.arguments = skipGate ? ["launch-desktop", "--force"] : ["launch-desktop"]
                    } else {
                        let script = FileManager.default.homeDirectoryForCurrentUser
                            .appendingPathComponent(".local/bin/claude-desktop-safe").path
                        task.executableURL = URL(fileURLWithPath: "/bin/bash")
                        task.arguments = [script]
                    }
                    try? task.run()
                }
            }
            try? await Task.sleep(nanoseconds: 1_000_000_000)
            await MainActor.run {
                if !alreadyRunning || self.findRunningClaudeApp()?.isActive != true {
                    self.focusClaudeDesktop()
                }
                self.refresh(force: true)
            }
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

    func killUnprotectedCLI(pids: [String], details: [String] = []) {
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

            let confirmedDetails = freshDefenses?.unprotectedCLIDetails.filter { detail in
                confirmedPIDs.contains { pid in detail.hasPrefix("#\(pid) ") }
            } ?? details
            let killed = RustCoreBridge.killPIDs(confirmedPIDs)

            if killed > 0 {
                let targetSummary = confirmedDetails.isEmpty
                    ? confirmedPIDs.map { "#\($0)" }.joined(separator: "、")
                    : confirmedDetails.joined(separator: "；")
                Self.postSystemNotificationAsync(
                    title: "Claude Shield 已紧急断开",
                    body: "发现未走安全门禁的 Claude Code 进程（\(targetSummary)），已自动终止防裸连！"
                )
                await MainActor.run {
                    self.showToast("已终止 \(killed) 个未受保护的 CLI 进程（\(targetSummary)）")
                }
            }

            try? await Task.sleep(nanoseconds: 600_000_000)
            await MainActor.run {
                self.inFlightKillCLIPIDs.subtract(candidatePIDs)
                self.auditDefensesImmediately()
            }
        }
    }

    func emergencyKillClaude(includeCLI: Bool = true, reason: String? = nil) {
        Task.detached(priority: .userInitiated) {
            let outcome = RustCoreBridge.killClaude(includeCLI: includeCLI)
            let totalKilled = (outcome?.killed_desktop ?? 0) + (outcome?.killed_cli ?? 0)
            if let reason = reason, totalKilled > 0 {
                Self.postSystemNotificationAsync(title: "Claude Shield 已紧急断开", body: reason)
            }
            await MainActor.run {
                if let out = outcome, out.killed_cli > 0 {
                    self.showToast("已执行紧急急停（已终止桌面版与 \(out.killed_cli) 个 CLI 进程）")
                } else {
                    self.showToast("已执行紧急急停（Claude 进程已终止）")
                }
            }
            try? await Task.sleep(nanoseconds: 600_000_000)
            await MainActor.run {
                self.refresh(force: true)
            }
        }
    }

    func confirmAndUninstall() {
        onRequestClosePopover?()
        NSApp.activate(ignoringOtherApps: true)

        let confirm = NSAlert()
        confirm.alertStyle = .warning
        confirm.messageText = "确认一键卸载并还原系统环境？"
        confirm.informativeText = """
        Claude Shield 将为您完整还原以下所有本地修改：

        • 将隐藏隔离仓中的原版 Claude.app 还原至 /Applications，并恢复启动台 / Spotlight 图标
        • 移除 Claude Code CLI 代理门禁与 Claude 登录接管
        • 移除 Aegis 浏览器及其独立身份数据（登录状态、Cookie、缓存）
        • 还原 ~/.claude/settings.json 中的时区 / 语言 / 遥测 / 沙盒注入项（保留您原有配置）
        • 关闭并清理开机自启雷达与每日自动巡检任务
        • 清理 ~/.config/claude-guard 本地配置与缓存，并将 Claude Shield.app 移至废纸篓
        """
        confirm.addButton(withTitle: "一键卸载并还原")
        confirm.addButton(withTitle: "取消")
        if let firstBtn = confirm.buttons.first {
            firstBtn.hasDestructiveAction = true
        }

        guard confirm.runModal() == .alertFirstButtonReturn else { return }

        Task.detached(priority: .userInitiated) {
            let livePf = RustCoreBridge.fetchPfStatus()
            let needsPfCleanup = livePf?.hasAnySystemArtifact ?? false
            var pfRestoredNote: String? = nil
            if needsPfCleanup {
                let pfRes = RustCoreBridge.togglePfGuardPrivileged(enable: false)
                guard pfRes.ok else {
                    await MainActor.run {
                        self.showToast("需管理员授权还原系统防火墙后才能完成卸载（\(pfRes.message)）")
                    }
                    return
                }
                pfRestoredNote = pfRes.message
            }
            await MainActor.run { SpaceLaunchers.removeAllDockTiles() }
            SystemURLRouter.restorePreviousDefaultBrowser()
            let report = RustCoreBridge.runUninstall()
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
                var items = report?.restored ?? ["已清理 Claude Shield 本地防护配置"]
                if let pfNote { items.append(pfNote) }
                if didTrashApp {
                    items.append("已将 Claude Shield.app 移至废纸篓")
                }
                let listText = items.map { "✅ \($0)" }.joined(separator: "\n")
                let warnText: String
                if let warns = report?.warnings, !warns.isEmpty {
                    warnText = "\n\n注意：\n" + warns.map { "⚠️ \($0)" }.joined(separator: "\n")
                } else {
                    warnText = ""
                }

                let done = NSAlert()
                done.alertStyle = .informational
                done.messageText = "Claude Shield 已卸载并完全还原"
                done.informativeText = "\(listText)\(warnText)\n\n您的原版 Claude 应用、终端命令与系统环境均已恢复至安装前状态。"
                done.addButton(withTitle: "知道了")
                NSApp.activate(ignoringOtherApps: true)
                done.runModal()
                NSApplication.shared.terminate(nil)
            }
        }
    }

    // MARK: - Automatic Protection (gate + Aegis) — no user-facing switches by design

    func runAutopilot() {
        ensureConfigWatchers()
        let rev = profileRevision
        Task.detached(priority: .utility) {
            let report = RustCoreBridge.ensureProtection()
            let gate = RustCoreBridge.fetchGateDaemonStatus()
            let aegis = RustCoreBridge.fetchAegisStatus()
            let profiles = RustCoreBridge.fetchProfiles()
            await MainActor.run {
                if let gate { self.gateStatus = gate }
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
        let rev = profileRevision
        Task.detached(priority: .utility) {
            let gate = RustCoreBridge.fetchGateDaemonStatus()
            let pf = RustCoreBridge.fetchPfStatus()
            let aegis = RustCoreBridge.fetchAegisStatus()
            let profiles = RustCoreBridge.fetchProfiles()
            await MainActor.run {
                if let gate, gate != self.gateStatus { self.gateStatus = gate }
                if let pf, pf != self.pfStatus { self.pfStatus = pf }
                guard rev == self.profileRevision, !self.isMutatingProfile else { return }
                if let aegis { self.applyAegisStatus(aegis) }
                if let profiles, profiles != self.profileStore { self.profileStore = profiles }
            }
        }
    }

    func controlGateDaemon(action: String, reason: String? = nil, toast: String? = nil) {
        if action != "open" && action != "open_auto" { gateClosedAt = Date() }
        GateControlQueue.shared.enqueue(action: action, reason: reason) { [weak self] updated in
            Task { @MainActor in
                guard let self else { return }
                if let updated { self.gateStatus = updated }
                if let toast { self.showToast(toast) }
                if updated != nil { self.auditDefensesImmediately() }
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
                if let freshPf = freshPf {
                    self.pfStatus = freshPf
                }
                if enable && result.ok {
                    self.dismissedPfReminder = false
                }
                self.showToast(result.message)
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
                if let gate { self.gateStatus = gate }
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
        guard (aegisStatus?.oauth_takeover ?? true) else { return }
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
        } else if SystemURLRouter.isDefaultForHTTPS() {
            Task.detached(priority: .userInitiated) {
                SystemURLRouter.restorePreviousDefaultBrowser()
                await MainActor.run { [weak self] in
                    self?.refreshSystemURLRouterStatus()
                }
            }
        }
        Task.detached(priority: .userInitiated) {
            let updated = RustCoreBridge.setOAuthTakeover(enabled)
            await MainActor.run {
                if let updated { self.applyAegisStatus(updated) }
                if !enabled {
                    self.showToast("Claude 登录链接将只复制到剪贴板，已恢复默认浏览器")
                } else if self.isSystemURLRouterActive {
                    self.showToast("Claude 登录与授权将自动在 Aegis 中打开")
                }
            }
        }
    }
}
