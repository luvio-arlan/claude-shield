import Foundation
import SwiftUI
import UserNotifications

public enum MobileTab: Hashable {
    case radar
    case purity
    case rules
    case spaces
    case events
}

public struct FullAuditAdmissionDecision: Sendable, Equatable {
    public let allowed: Bool
    public let freezeReason: String?
    public let userMessage: String?

    public init(allowed: Bool, freezeReason: String?, userMessage: String?) {
        self.allowed = allowed
        self.freezeReason = freezeReason
        self.userMessage = userMessage
    }
}

/// Central `@MainActor` ViewModel coordinating Rust FFI (`MobileCoreBridge`), Keychain vault,
/// `NWPathMonitor`, Aegis session, 5-client anti-leak rules, events, and desktop LAN co-op.
@MainActor
public final class ShieldMobileViewModel: ObservableObject {
    public static let missingSystemVPNReason =
        "未检测到活跃系统 VPN 通道（请先开启小火箭/Clash/Surge），已拒绝通过普通 Wi-Fi/蜂窝放行"

    @Published public var selectedTab: MobileTab = .radar
    @Published public var coreVersion: String = "5.0.8"
    @Published public var spacesSnapshot: MobileSpaceStoreSnapshot = MobileSpaceStoreSnapshot(
        active_space_id: "primary",
        spaces: []
    )
    @Published public var gateStatus: MobileGateStatus = .stopped
    @Published public var auditReport: MobileAuditReport?
    @Published public var quickCheck: MobileQuickGateCheck?
    @Published public var networkPath: NetworkPathSnapshot = .unknown
    @Published public var ruleClients: [MobileRuleSummary] = []
    @Published public var installedProxyApps: [InstalledIOSProxyApp] = []
    @Published public var selectedRuleClientId: String = "shadowrocket"
    @Published public var ruleProxyGroup: String = "Claude"
    @Published public var ruleBlockTelemetry = true
    @Published public var ruleBlockIPv6 = true
    @Published public var ruleBlockQuic = true
    @Published public var currentRuleBundle: MobileRuleBundle?
    @Published public var airportSubscription: String?
    @Published public var oneTap: OneTapSetupState?
    var oneTapTask: Task<Void, Never>?
    var lastOneTapTarget: InstalledIOSProxyApp?
    @Published public var events: [ShieldEventModel] = []
    @Published public var eventsSummary: ShieldEventsWeeklySummaryModel = .empty
    @Published public var guardianSerial: String = MobileGuardianSerialStore.placeholderSerial
    @Published public var guardianSerialSyncing = false
    @Published public var equippedGuardianLevel: Int? = nil

    @Published public var isAuditing = false
    @Published public var isCheckingGate = false
    @Published public var isPresentingAegis = false
    @Published public var isPresentingQRScanner = false
    @Published public var pendingUntrustedPhoneCheck: DesktopPhoneCheckQrModel?
    @Published public var phoneCheckLive: MobilePhoneCheckLiveState?
    @Published public var notificationsEnabled = false
    @Published public var bannerMessage: String?
    @Published public var bannerTone: MobileRiskTone = .good

    public let aegisSession: AegisSpaceSession
    let bridge: MobileCoreBridge
    let keychain: KeychainVaultProtocol
    private let networkWatcher: NetworkPathWatcher
    private var activeAuditTask: Task<Void, Never>?
    private var activeAegisVerifyTask: Task<MobileQuickGateCheck?, Never>?
    var lastAuditedSpaceId: String?
    private var hasBootstrapped = false

    public init(
        bridge: MobileCoreBridge = .shared,
        keychain: KeychainVaultProtocol = KeychainVault.shared
    ) {
        self.bridge = bridge
        self.keychain = keychain
        self.aegisSession = AegisSpaceSession(bridge: bridge)
        self.networkWatcher = NetworkPathWatcher(bridge: bridge)
        self.guardianSerial = MobileGuardianSerialStore.shared.loadCachedFormattedSerial()
        self.equippedGuardianLevel = MobileGuardianSerialStore.shared.loadEquippedLevel()
        self.airportSubscription = (try? keychain.load(forAlias: Self.airportSubscriptionAlias))?.secret
    }

    static let airportSubscriptionAlias = "airport_subscription"

    public var resolvedGuardianRank: (rank: MobileGuardianRank, power: Int, next: MobileGuardianRank?) {
        MobileGuardianRank.resolve(
            guardedDays: eventsSummary.guarded_days,
            protections: eventsSummary.protections,
            telemetryBlocked: eventsSummary.telemetry_blocked,
            totalEvents: events.count
        )
    }

    public var displayedGuardianEdition: MobileGuardianRank {
        let current = resolvedGuardianRank.rank
        if let eq = equippedGuardianLevel, eq <= current.level,
           let ed = MobileGuardianRank.all.first(where: { $0.level == eq }) {
            return ed
        }
        return current
    }

    public var activeSpace: MobileSpaceConfig? {
        spacesSnapshot.activeSpace
    }

    /// Always read live VPN state from `NetworkPathWatcher` (never OR with a potentially stale UI snapshot).
    public var hasActiveSystemVPN: Bool {
        networkWatcher.hasActiveVPN
    }

    /// True iff `auditReport` is a qualifying full audit for the currently active space, exit IP, and live VPN state.
    public var hasQualifyingFullAuditForActiveSpace: Bool {
        Self.hasQualifyingFullAudit(
            report: auditReport,
            auditedSpaceId: lastAuditedSpaceId,
            space: activeSpace,
            currentExitIP: quickCheck?.reachable == true ? quickCheck?.exit_ip : nil,
            hasActiveVPN: hasActiveSystemVPN
        )
    }

    public static func hasQualifyingFullAudit(
        report: MobileAuditReport?,
        auditedSpaceId: String?,
        space: MobileSpaceConfig?,
        currentExitIP: String?,
        hasActiveVPN: Bool
    ) -> Bool {
        guard let report else { return false }
        let targetSpaceId = space?.id ?? "primary"
        guard auditedSpaceId == targetSpaceId else { return false }
        if let exitIP = currentExitIP, !exitIP.isEmpty, report.exit_ip != exitIP {
            return false
        }
        return evaluateFullAuditAdmission(
            report: report,
            space: space,
            hasActiveVPN: hasActiveVPN
        ).allowed
    }

    public func bootstrapIfNeeded() async {
        guard !hasBootstrapped else { return }
        hasBootstrapped = true

        _ = bridge.ensureInitialized()
        coreVersion = bridge.coreVersion()
        startNetworkWatcher()
        networkPath = await NetworkPathWatcher.sampleCurrentPath(timeoutNanoseconds: 250_000_000)
        await aegisSession.ensureContentBlockerCompiled()
        await refreshSpaces()
        refreshInstalledProxyApps()
        if let firstInstalled = installedProxyApps.first {
            selectedRuleClientId = firstInstalled.ruleClientId
        }
        await refreshRuleClients()
        await regenerateRules()
        await refreshEvents()
        await refreshGuardianSerial()
        await ensureGateStarted()
        await runFullAudit()
    }

    public func handleDeepLink(_ url: URL) async {
        let scheme = url.scheme?.lowercased() ?? ""
        if scheme == "claudeshield-mobile" {
            let host = url.host?.lowercased() ?? ""
            switch host {
            case "audit":
                selectedTab = .purity
                await runFullAudit()
            case "aegis":
                selectedTab = .radar
                await openAegisBrowser()
            case "rules":
                selectedTab = .rules
            case "spaces":
                selectedTab = .spaces
            default:
                selectedTab = .radar
            }
            return
        }
        if url.absoluteString.hasPrefix("claudeshield://space-import/") {
            await handleScannedQRCode(url.absoluteString)
        }
    }

    // MARK: - Network Watcher & Notifications

    private func startNetworkWatcher() {
        networkWatcher.start { [weak self] snapshot, didTrip in
            Task { @MainActor [weak self] in
                guard let self else { return }
                let previousVPN = self.networkPath.hasVPNInterface
                let vpnDropped = !snapshot.hasVPNInterface && (previousVPN || didTrip)
                self.networkPath = snapshot
                if vpnDropped || didTrip {
                    self.activeAuditTask?.cancel()
                    self.activeAuditTask = nil
                    self.activeAegisVerifyTask?.cancel()
                    self.activeAegisVerifyTask = nil
                    self.lastAuditedSpaceId = nil
                }
                self.gateStatus = self.bridge.gateStatus()
                if didTrip {
                    self.showBanner("检测到网络/VPN 变动，0ms 安全闸门已自动熔断拦截。", tone: .danger)
                    self.syncWidgetSnapshot()
                    await self.refreshEvents()
                }
            }
        }
    }

    public func requestNotificationPermission() async {
        let center = UNUserNotificationCenter.current()
        let granted = (try? await center.requestAuthorization(options: [.alert, .sound])) ?? false
        notificationsEnabled = granted
        networkWatcher.setNotificationsEnabled(granted)
        showBanner(
            granted ? "已开启断网/切网本地预警通知。" : "未获得系统通知权限，可在系统设置中开启。",
            tone: granted ? .good : .warn
        )
    }

    // MARK: - Upstream Resolution (Keychain-backed + Transport Protection)

    public func resolveUpstream(for space: MobileSpaceConfig?) -> MobileUpstreamSpec {
        guard let space else { return .systemTunDirect }
        let transportProtected = hasActiveSystemVPN
        switch space.upstream_kind {
        case "remote_http_connect":
            guard let host = space.upstream_host, let port = space.upstream_port else { return .systemTunDirect }
            let cred = space.credential_ref.flatMap { try? keychain.load(forAlias: $0) }
            return .remoteHttpConnect(
                host: host,
                port: port,
                username: cred?.username,
                secret: cred?.secret,
                transportProtected: transportProtected
            )
        case "remote_socks5":
            guard let host = space.upstream_host, let port = space.upstream_port else { return .systemTunDirect }
            let cred = space.credential_ref.flatMap { try? keychain.load(forAlias: $0) }
            return .remoteSocks5(
                host: host,
                port: port,
                username: cred?.username,
                secret: cred?.secret,
                transportProtected: transportProtected
            )
        default:
            return .systemTunDirect
        }
    }

    // MARK: - Shared Admission Helper

    /// Pure deterministic admission decision shared by full-audit verification and contract tests.
    public static func evaluateFullAuditAdmission(
        report: MobileAuditReport,
        space: MobileSpaceConfig?,
        hasActiveVPN: Bool
    ) -> FullAuditAdmissionDecision {
        let upstreamKind = space?.upstream_kind ?? "system_tun_direct"
        if upstreamKind == "system_tun_direct" && !hasActiveVPN {
            return FullAuditAdmissionDecision(
                allowed: false,
                freezeReason: "system_vpn_inactive",
                userMessage: missingSystemVPNReason
            )
        }
        if report.grade == "?" {
            return FullAuditAdmissionDecision(
                allowed: false,
                freezeReason: "audit_unverified",
                userMessage: "关键体检项未完成或网络不可达，闸门保持冻结。"
            )
        }
        if !report.region_supported {
            return FullAuditAdmissionDecision(
                allowed: false,
                freezeReason: "region_banned",
                userMessage: "当前出口地区 \(report.country_code) 不在 Claude 合规范围内，已拒绝放行。"
            )
        }
        if !report.ip_matched {
            return FullAuditAdmissionDecision(
                allowed: false,
                freezeReason: "ip_drift",
                userMessage: "当前出口 IP \(report.exit_ip) 与空间锚点不一致，已拒绝放行。"
            )
        }
        if report.grade == "F" {
            return FullAuditAdmissionDecision(
                allowed: false,
                freezeReason: "purity_grade_f",
                userMessage: "当前出口风险过高（F 级），已拒绝放行。"
            )
        }
        let minScore = space?.min_purity_score ?? 78
        if report.purity_score < minScore {
            return FullAuditAdmissionDecision(
                allowed: false,
                freezeReason: "purity_below_threshold",
                userMessage: "当前纯净度 \(report.purity_score) 分低于空间准入门槛（\(minScore) 分），闸门保持冻结。"
            )
        }
        return FullAuditAdmissionDecision(allowed: true, freezeReason: nil, userMessage: nil)
    }

    // MARK: - Gate & Audit

    public func ensureGateStarted() async {
        let current = bridge.gateStatus()
        if current.running && current.port > 0 {
            gateStatus = current
            return
        }
        let sp = activeSpace
        let upstream = resolveUpstream(for: sp)
        do {
            gateStatus = try await bridge.startGate(spaceId: sp?.id ?? "primary", upstream: upstream)
        } catch {
            showBanner(error.localizedDescription, tone: .danger)
        }
        syncWidgetSnapshot()
    }

    public func runFullAudit() async {
        guard !isAuditing else { return }
        let task = Task<Void, Never> { @MainActor [weak self] in
            guard let self else { return }
            await self.performFullAuditBody()
        }
        activeAuditTask = task
        await task.value
        if activeAuditTask == task {
            activeAuditTask = nil
        }
    }

    private func performFullAuditBody() async {
        isAuditing = true
        defer { isAuditing = false }

        await ensureGateStarted()
        if Task.isCancelled { return }
        let sp = activeSpace
        let spaceId = sp?.id ?? "primary"
        let expectedIP = sp?.expected_ip.isEmpty == false ? sp?.expected_ip : nil
        let upstream = resolveUpstream(for: sp)

        // Capture generation BEFORE awaiting the network probe so any mid-flight network/space
        // change invalidates this verification atomically in Rust.
        let capturedGen = bridge.gateStatus().generation

        do {
            let report = try await bridge.runAudit(
                expectedIP: expectedIP,
                deviceTimezone: TimeZone.current.identifier,
                upstream: upstream
            )
            if Task.isCancelled { return }
            auditReport = report
            lastAuditedSpaceId = spaceId

            let decision = Self.evaluateFullAuditAdmission(
                report: report,
                space: sp,
                hasActiveVPN: hasActiveSystemVPN
            )
            if decision.allowed {
                do {
                    gateStatus = try await bridge.openGateVerified(
                        spaceId: spaceId,
                        expectedGeneration: capturedGen,
                        reason: "full_audit_verified"
                    )
                } catch {
                    gateStatus = bridge.gateStatus()
                    showBanner(error.localizedDescription, tone: .warn)
                }
            } else {
                gateStatus = (try? await bridge.setGateMode("frozen_sleep", reason: decision.freezeReason)) ?? bridge.gateStatus()
                if let msg = decision.userMessage {
                    showBanner(msg, tone: decision.freezeReason == "region_banned" || decision.freezeReason == "system_vpn_inactive" ? .danger : .warn)
                }
            }
            syncWidgetSnapshot()
            await refreshEvents()
        } catch {
            if Task.isCancelled { return }
            lastAuditedSpaceId = nil
            gateStatus = (try? await bridge.setGateMode("frozen_sleep", reason: "audit_error")) ?? bridge.gateStatus()
            showBanner(error.localizedDescription, tone: .danger)
            syncWidgetSnapshot()
        }
    }

    @discardableResult
    public func verifyAndOpenGateForAegis() async -> MobileQuickGateCheck? {
        activeAegisVerifyTask?.cancel()
        let task = Task<MobileQuickGateCheck?, Never> { @MainActor [weak self] in
            guard let self else { return nil }
            return await self.performVerifyAndOpenGateForAegis()
        }
        activeAegisVerifyTask = task
        let result = await task.value
        if activeAegisVerifyTask == task {
            activeAegisVerifyTask = nil
        }
        return result
    }

    private func performVerifyAndOpenGateForAegis() async -> MobileQuickGateCheck? {
        isCheckingGate = true
        defer { isCheckingGate = false }

        await ensureGateStarted()
        if Task.isCancelled { return nil }
        let sp = activeSpace
        let spaceId = sp?.id ?? "primary"
        let upstreamKind = sp?.upstream_kind ?? "system_tun_direct"
        let expectedIP = sp?.expected_ip.isEmpty == false ? sp?.expected_ip : nil

        if upstreamKind == "system_tun_direct" && !hasActiveSystemVPN {
            let blocked = makeBlockedQuickCheck(
                exitIP: "未开启系统 VPN",
                expectedIP: expectedIP,
                reason: Self.missingSystemVPNReason
            )
            quickCheck = blocked
            gateStatus = (try? await bridge.setGateMode("frozen_sleep", reason: "system_vpn_inactive")) ?? bridge.gateStatus()
            showBanner(Self.missingSystemVPNReason, tone: .danger)
            syncWidgetSnapshot()
            return blocked
        }

        let upstream = resolveUpstream(for: sp)
        // Capture generation BEFORE awaiting the probe to prevent TOCTOU reopen.
        let capturedGen = bridge.gateStatus().generation

        do {
            let check = try await bridge.quickGateCheck(expectedIP: expectedIP, upstream: upstream)
            if Task.isCancelled { return nil }
            quickCheck = check
            guard check.ok else {
                let reason: String
                if !check.reachable {
                    reason = "exit_unreachable"
                } else if check.isConfirmedBannedRegion {
                    reason = "region_banned"
                } else if !check.ip_matched {
                    reason = "ip_drift"
                } else {
                    reason = "exit_unverified"
                }
                gateStatus = (try? await bridge.setGateMode("frozen_sleep", reason: reason)) ?? bridge.gateStatus()
                syncWidgetSnapshot()
                return check
            }

            // #022: Enforce min_purity_score & full-audit admission on EVERY gate-opening path.
            // Never open on quick-check alone unless a qualifying full audit exists for this exact space & exit IP.
            let qualifyingReport: MobileAuditReport
            if let existing = auditReport,
               Self.hasQualifyingFullAudit(
                   report: existing,
                   auditedSpaceId: lastAuditedSpaceId,
                   space: sp,
                   currentExitIP: check.exit_ip,
                   hasActiveVPN: hasActiveSystemVPN
               ) {
                qualifyingReport = existing
            } else {
                let freshReport = try await bridge.runAudit(
                    expectedIP: expectedIP,
                    deviceTimezone: TimeZone.current.identifier,
                    upstream: upstream
                )
                if Task.isCancelled { return nil }
                auditReport = freshReport
                lastAuditedSpaceId = spaceId
                qualifyingReport = freshReport
            }

            let decision = Self.evaluateFullAuditAdmission(
                report: qualifyingReport,
                space: sp,
                hasActiveVPN: hasActiveSystemVPN
            )
            if decision.allowed && qualifyingReport.exit_ip == check.exit_ip {
                do {
                    gateStatus = try await bridge.openGateVerified(
                        spaceId: spaceId,
                        expectedGeneration: capturedGen,
                        reason: "aegis_full_audit_verified"
                    )
                } catch {
                    gateStatus = bridge.gateStatus()
                    showBanner(error.localizedDescription, tone: .warn)
                }
                syncWidgetSnapshot()
                return check
            } else {
                let reason = decision.freezeReason ?? "ip_drift"
                let message = decision.userMessage ?? "当前出口 IP 发生变动，需重新完整体检后放行。"
                gateStatus = (try? await bridge.setGateMode("frozen_sleep", reason: reason)) ?? bridge.gateStatus()
                let deniedCheck = MobileQuickGateCheck(
                    ok: false,
                    reachable: check.reachable,
                    exit_ip: check.exit_ip,
                    expected_ip: check.expected_ip,
                    country_code: check.country_code,
                    region_supported: check.region_supported,
                    ip_matched: check.ip_matched,
                    latency_ms: check.latency_ms,
                    reason: message,
                    checked_at: check.checked_at
                )
                quickCheck = deniedCheck
                showBanner(message, tone: reason == "region_banned" || reason == "system_vpn_inactive" ? .danger : .warn)
                syncWidgetSnapshot()
                return deniedCheck
            }
        } catch {
            if Task.isCancelled { return nil }
            gateStatus = (try? await bridge.setGateMode("frozen_sleep", reason: "quick_check_error")) ?? bridge.gateStatus()
            showBanner(error.localizedDescription, tone: .danger)
            syncWidgetSnapshot()
            return nil
        }
    }

    private func makeBlockedQuickCheck(exitIP: String, expectedIP: String?, reason: String) -> MobileQuickGateCheck {
        MobileQuickGateCheck(
            ok: false,
            reachable: false,
            exit_ip: exitIP,
            expected_ip: expectedIP,
            country_code: nil,
            region_supported: false,
            ip_matched: false,
            latency_ms: nil,
            reason: reason,
            checked_at: Self.shortTimeString()
        )
    }

    public func openAegisBrowser() async {
        await aegisSession.ensureContentBlockerCompiled()
        _ = await verifyAndOpenGateForAegis()
        isPresentingAegis = true
    }

    public func freezeGateManually() async {
        do {
            gateStatus = try await bridge.setGateMode("frozen_sleep", reason: "manual_freeze")
            syncWidgetSnapshot()
            showBanner("已立即冻结本地 0ms 闸门并切断活跃连接。", tone: .warn)
        } catch {
            showBanner(error.localizedDescription, tone: .danger)
        }
    }

    // MARK: - 5-Client Rules

    public func refreshRuleClients() async {
        if let list = try? await bridge.listRuleClients(), !list.isEmpty {
            ruleClients = list
            if !list.contains(where: { $0.client_id == selectedRuleClientId }) {
                selectedRuleClientId = list[0].client_id
            }
        }
    }

    public func regenerateRules() async {
        do {
            currentRuleBundle = try await bridge.generateRules(
                clientId: selectedRuleClientId,
                proxyGroup: ruleProxyGroup,
                blockTelemetry: ruleBlockTelemetry,
                blockIPv6: ruleBlockIPv6,
                blockQuic: ruleBlockQuic
            )
        } catch {
            showBanner(error.localizedDescription, tone: .danger)
        }
    }

    // MARK: - Widget Sync & Banners

    public func syncWidgetSnapshot() {
        let prev = SharedWidgetSnapshotStore.load()
        let observedMode = SharedWidgetSnapshot.observedGateMode(running: gateStatus.running, mode: gateStatus.mode)
        let snap = SharedWidgetSnapshot(
            exitIP: auditReport?.exit_ip ?? prev.exitIP,
            countryCode: auditReport?.country_code ?? (quickCheck?.reachable == true ? quickCheck?.country_code : nil) ?? prev.countryCode,
            grade: auditReport?.grade ?? prev.grade,
            score: auditReport.map { Int($0.purity_score) } ?? prev.score,
            checkedAt: auditReport?.checked_at ?? prev.checkedAt,
            gateMode: observedMode,
            spaceName: activeSpace?.name ?? prev.spaceName,
            lastExitIP: (quickCheck?.reachable == true ? quickCheck?.exit_ip : nil) ?? auditReport?.exit_ip ?? prev.lastExitIP,
            quickReachable: quickCheck?.reachable ?? prev.quickReachable,
            lastQuickCheckAt: quickCheck?.checked_at ?? prev.lastQuickCheckAt
        )
        SharedWidgetSnapshotStore.save(snap)
    }

    public func showBanner(_ message: String, tone: MobileRiskTone) {
        bannerMessage = message
        bannerTone = tone
    }

    private static func shortTimeString() -> String {
        let formatter = DateFormatter()
        formatter.dateFormat = "HH:mm:ss"
        return formatter.string(from: Date())
    }
}
