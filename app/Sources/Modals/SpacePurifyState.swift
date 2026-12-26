import Foundation
import SwiftUI

// MARK: - Unified Space Purify State Machine (Shared by Onboarding & Console Sheet)

enum SpacePurifyStage: Int, Equatable {
    case scan = 0
    case purifying = 1
    case rotateExit = 2
    case complete = 3
}

struct PurifyBlueprintStep: Identifiable, Equatable {
    let id: String
    let title: String
    let subtitle: String
}

@MainActor
final class SpacePurifyState: ObservableObject {
    static let blueprintSteps: [PurifyBlueprintStep] = [
        PurifyBlueprintStep(id: "gate", title: "拉下断流闸门", subtitle: "暂时隔离 Claude 通道，防止后台静默上报"),
        PurifyBlueprintStep(id: "processes", title: "请出旧会话进程", subtitle: "让桌面版、终端与 Aegis 安稳退场"),
        PurifyBlueprintStep(id: "desktop", title: "清净桌面端缓存", subtitle: "抹去旧登录态与追踪存储，并重钉英文环境"),
        PurifyBlueprintStep(id: "cli", title: "剥离终端身份指纹", subtitle: "清除旧凭据与设备标识，守护你的 Skills 与指令"),
        PurifyBlueprintStep(id: "aegis", title: "换发全新 Aegis 容器", subtitle: "签发全新独立容器编号，旧容器列队销毁"),
        PurifyBlueprintStep(id: "verify", title: "二次复检取证", subtitle: "重新核验目录、容器与钥匙串，确认零残留")
    ]

    @Published var stage: SpacePurifyStage = .scan
    @Published var targetProfile: IdentityProfileModel? {
        didSet {
            if oldValue?.id != targetProfile?.id || oldValue?.proxy_port != targetProfile?.proxy_port {
                proxyPortText = targetProfile.map { String($0.proxy_port) } ?? ""
                invalidateMeasuredExit()
            }
        }
    }
    @Published var scanReport: PurifyScanReportModel?
    @Published var executionReport: PurifyExecutionReportModel?
    @Published var isScanning: Bool = false
    @Published var isExecuting: Bool = false
    @Published var revealedStepCount: Int = 0
    @Published var preserveCLIAssets: Bool = true
    @Published var preserveAegisBookmarks: Bool = true
    @Published var errorMessage: String?

    // Stage 3: Exit rotation state (Console sheet)
    @Published var proxyPortText = "" {
        didSet { if oldValue != proxyPortText { invalidateMeasuredExit() } }
    }
    @Published var selectedGroup: String? {
        didSet { if oldValue != selectedGroup { invalidateMeasuredExit() } }
    }
    @Published var selectedNode: String? {
        didSet { if oldValue != selectedNode { invalidateMeasuredExit() } }
    }
    @Published private(set) var measuredExit: SpaceExitMeasurementModel?
    @Published var isMeasuringExit: Bool = false
    @Published var isApplyingExit: Bool = false
    @Published var exitApplied: Bool = false
    @Published var exitFeedback: String?
    private var didRefreshPurify: Bool = false

    // Stage 4: Honest 5-item external & new-account checklist
    @Published var checkedNewIP: Bool = false
    @Published var checkedNewPayment: Bool = false
    @Published var checkedNewPhoneEmail: Bool = false
    @Published var checkedWarmupPace: Bool = false

    /// Tracks whether purification completed cleanly in Onboarding (to show reassurance banner in next step).
    @Published var purifiedInOnboarding: Bool = false

    private var choreographyTask: Task<Void, Never>?
    private var measureGeneration: UInt64 = 0
    private var measuredTarget: (port: Int, group: String?, node: String?)?

    var previousIP: String? {
        executionReport?.previous_expected_ip ?? scanReport?.last_purified_from_ip ?? scanReport?.expected_ip
    }

    var isMeasuredExitBurnedExact: Bool {
        guard let m = measuredExit, m.ok else { return false }
        return isMeasuredExitSameAsOld || m.burned_match == "exact"
    }

    var isMeasuredExitBurnedSubnet: Bool {
        guard let m = measuredExit, m.ok, !isMeasuredExitBurnedExact else { return false }
        return m.burned_match == "subnet24"
    }

    var isMeasuredExitFresh: Bool {
        guard let m = measuredExit, m.ok, !m.exit_ip.isEmpty else { return false }
        return !isMeasuredExitBurnedExact && !isMeasuredExitBurnedSubnet
    }

    var isMeasuredExitSameAsOld: Bool {
        guard let m = measuredExit, m.ok, let prev = previousIP, !prev.isEmpty, prev != "未配置" else {
            return false
        }
        return m.exit_ip == prev
    }

    func resetForProfile(_ profile: IdentityProfileModel?) {
        choreographyTask?.cancel()
        targetProfile = profile
        stage = .scan
        scanReport = nil
        executionReport = nil
        isScanning = false
        isExecuting = false
        revealedStepCount = 0
        preserveCLIAssets = true
        preserveAegisBookmarks = true
        errorMessage = nil
        selectedGroup = profile?.mihomo_group
        selectedNode = profile?.mihomo_node
        invalidateMeasuredExit()
        isApplyingExit = false
        didRefreshPurify = false
        exitApplied = false
        exitFeedback = nil
        checkedNewIP = false
        checkedNewPayment = false
        checkedNewPhoneEmail = false
        checkedWarmupPace = false
    }

    func runScan(profileID: String? = nil) {
        guard !isScanning && !isExecuting else { return }
        let pid = profileID ?? targetProfile?.id
        isScanning = true
        errorMessage = nil
        Task.detached(priority: .userInitiated) {
            let report = CoreWorkerClient.shared.scanSpacePurify(profileID: pid)
            await MainActor.run {
                self.isScanning = false
                if let report {
                    self.scanReport = report
                } else {
                    self.errorMessage = "无法扫描本机空间痕迹，请重试。"
                }
            }
        }
    }

    private static var isGlobalPurifyInFlight = false

    func executePurify(vm: ShieldViewModel, reduceMotion: Bool, autoAdvanceToNextStage: Bool = false) {
        guard !isExecuting, !Self.isGlobalPurifyInFlight, !vm.isMutatingProfile else { return }
        let pid = targetProfile?.id ?? scanReport?.profile_id
        let keepCLI = preserveCLIAssets
        let keepBookmarks = preserveAegisBookmarks

        choreographyTask?.cancel()
        Self.isGlobalPurifyInFlight = true
        vm.isMutatingProfile = true
        isExecuting = true
        errorMessage = nil
        executionReport = nil
        revealedStepCount = 0
        stage = .purifying
        SpaceTransition.shared.beginExternalQuietTransition()

        choreographyTask = Task { @MainActor in
            let report: PurifyExecutionReportModel? = await Task.detached(priority: .userInitiated) {
                CoreWorkerClient.shared.executeSpacePurify(
                    profileID: pid,
                    preserveCLIAssets: keepCLI,
                    preserveAegisBookmarks: keepBookmarks
                )
            }.value

            Self.isGlobalPurifyInFlight = false
            vm.isMutatingProfile = false
            SpaceTransition.shared.endExternalQuietTransition()
            if let report {
                // Always refresh profiles/radar immediately after Core rotated store_uuid, even if the sheet closes mid-animation.
                let freshStore = await Task.detached(priority: .utility) {
                    CoreWorkerClient.shared.fetchProfiles()
                }.value
                if let freshStore {
                    vm.profileStore = freshStore
                    if let updated = freshStore.profiles.first(where: { $0.id == report.profile_id }) {
                        self.targetProfile = updated
                    }
                }
                ShieldEventsStore.shared.refreshTimeline()
                vm.refresh(force: true, mode: .full, resetPool: true)
            }
            guard !Task.isCancelled else {
                self.isExecuting = false
                return
            }

            guard let report else {
                self.isExecuting = false
                self.errorMessage = "净尘执行未能返回结果，请检查本地核心状态后重试。"
                self.stage = .scan
                return
            }

            self.executionReport = report
            if report.verified_clean {
                self.purifiedInOnboarding = true
            }
            defer { self.isExecuting = false }
            let total = max(report.steps.count, Self.blueprintSteps.count)
            if reduceMotion {
                self.revealedStepCount = total
            } else {
                for step in 1...total {
                    guard !Task.isCancelled else { return }
                    withAnimation(ShieldMotion.decelEase) {
                        self.revealedStepCount = step
                    }
                    try? await Task.sleep(nanoseconds: 230_000_000)
                }
            }
            guard !Task.isCancelled else { return }

            if autoAdvanceToNextStage && report.verified_clean {
                try? await Task.sleep(nanoseconds: reduceMotion ? 150_000_000 : 520_000_000)
                guard !Task.isCancelled else { return }
                withAnimation(ShieldMotion.modalEase) {
                    self.stage = .rotateExit
                }
            }
        }
    }

    func invalidateMeasuredExit() {
        measureGeneration &+= 1
        measuredTarget = nil
        measuredExit = nil
        isMeasuringExit = false
        checkedNewIP = false
        exitFeedback = nil
    }

    func measureCandidateExit(port: Int, group: String?, node: String?, otherProfiles: [IdentityProfileModel] = []) {
        invalidateMeasuredExit()
        guard SpaceExitMeasurementModel.verifiedPort(port, vpn: targetProfile?.proxy_port == 0, excluding: nil) != nil, group == selectedGroup, node == selectedNode else { return }
        guard node == nil || (node?.isEmpty == false && group?.isEmpty == false) else { return }
        let gen = measureGeneration
        isMeasuringExit = true
        let editingID = targetProfile?.id ?? executionReport?.profile_id

        SpaceTransition.shared.measure(port: port, group: group, node: node, editingID: editingID) { [weak self] m in
            guard let self, gen == self.measureGeneration else { return }
            self.isMeasuringExit = false
            guard let m else {
                self.exitFeedback = "暂时无法探测出口，请检查代理软件是否正在运行。"
                return
            }
            guard !m.ok || SpaceExitMeasurementModel.verifiedPort(m.proxy_port, vpn: port == 0, excluding: nil) != nil else {
                self.exitFeedback = "出口方式已变化，请重新核验。"
                return
            }
            let resolvedPort = m.ok ? m.proxy_port : port
            if resolvedPort != port { self.proxyPortText = String(resolvedPort) }
            self.measuredTarget = (resolvedPort, group, node)
            self.measuredExit = m
            if !m.ok {
                self.exitFeedback = m.message.isEmpty ? "该节点未能通过出口校验，请换另一个支持地区的节点。" : m.message
            } else if self.isMeasuredExitBurnedExact {
                self.exitFeedback = m.burned_detail ?? "当前测出的出口仍是近期重置记录中的 \(m.exit_ip)，建议更换全新的独立出口以保持工作区环境隔离。"
                self.checkedNewIP = false
            } else if self.isMeasuredExitBurnedSubnet {
                self.exitFeedback = m.burned_detail ?? "当前测出的出口 \(m.exit_ip) 与近期净尘的旧出口同属 /24 网段，商业代理同段易被连带追踪，建议改用不同机房或 ISP 的干净节点。"
                self.checkedNewIP = false
            } else if let owner = otherProfiles.first(where: { $0.id != editingID && $0.expected_ip == m.exit_ip })?.name {
                self.exitFeedback = "当前测出的出口 \(m.exit_ip) 正在被「\(owner)」使用，净尘换新建议改用未关联其他空间的独立节点。"
                self.checkedNewIP = true
            } else {
                self.exitFeedback = nil
                self.checkedNewIP = true
            }
        }
    }

    func applyRotatedExit(vm: ShieldViewModel) {
        guard !exitApplied, !isApplyingExit, !vm.isMutatingProfile, !vm.spaceTransitionActive else { return }
        let prof = targetProfile ?? vm.profileStore?.activeProfile
        guard let prof, let m = measuredExit, m.ok, !m.exit_ip.isEmpty,
              let measuredTarget, measuredTarget.group == selectedGroup, measuredTarget.node == selectedNode,
              SpaceExitMeasurementModel.verifiedPort(measuredTarget.port, vpn: prof.proxy_port == 0, excluding: vm.gateStatus?.gate_port) == m.proxy_port else { return }
        isApplyingExit = true
        vm.isMutatingProfile = true
        SpaceTransition.shared.beginExternalQuietTransition()
        let tz = m.detected_tz.isEmpty ? prof.target_tz : m.detected_tz
        let binding: (group: String, node: String)? = {
            if let g = selectedGroup, let n = selectedNode, !g.isEmpty, !n.isEmpty {
                return (g, n)
            }
            return prof.mihomo_node == nil && prof.mihomo_group == nil ? nil : ("", "")
        }()
        let id = prof.id
        let name = prof.name
        let color = prof.color
        let port = measuredTarget.port
        let newIP = m.exit_ip

        Task.detached(priority: .userInitiated) {
            let outcome = CoreWorkerClient.shared.upsertProfile(
                id: id,
                name: name,
                color: color,
                expectedIP: newIP,
                proxyPort: port,
                targetTZ: tz,
                binding: binding
            )
            // The probe restores the old node. Keep the gate cut until live verification.
            let isActive = outcome?.store.active_profile_id == id
            var nodeSwitchOK = true
            if outcome?.ok == true && isActive {
                if let (group, node) = binding, !group.isEmpty, !node.isEmpty {
                    let allowed = CharacterSet.urlPathAllowed.subtracting(CharacterSet(charactersIn: "/?#"))
                    let encoded = group.addingPercentEncoding(withAllowedCharacters: allowed) ?? group
                    if let bodyData = try? JSONSerialization.data(withJSONObject: ["name": node]),
                       let bodyStr = String(data: bodyData, encoding: .utf8) {
                        let putResp = CoreWorkerClient.shared.mihomoRequest(method: "PUT", path: "/proxies/\(encoded)", body: bodyStr)
                        nodeSwitchOK = putResp?.ok == true
                        let cfgResp = CoreWorkerClient.shared.mihomoRequest(method: "GET", path: "/configs", body: nil)
                        if let raw = cfgResp?.body,
                           let obj = try? JSONSerialization.jsonObject(with: Data(raw.utf8)) as? [String: Any],
                           ((obj["mode"] as? String) ?? "").lowercased() == "global" {
                            var globalOK = CoreWorkerClient.shared.mihomoRequest(method: "PUT", path: "/proxies/GLOBAL", body: bodyStr)?.ok == true
                            if !globalOK,
                               let grpData = try? JSONSerialization.data(withJSONObject: ["name": group]),
                               let grpBody = String(data: grpData, encoding: .utf8) {
                                globalOK = CoreWorkerClient.shared.mihomoRequest(method: "PUT", path: "/proxies/GLOBAL", body: grpBody)?.ok == true
                            }
                            nodeSwitchOK = nodeSwitchOK && globalOK
                        }
                        if nodeSwitchOK {
                            try? await Task.sleep(nanoseconds: 600_000_000)
                        }
                    } else {
                        nodeSwitchOK = false
                    }
                }
            }
            let switchedOK = nodeSwitchOK
            await MainActor.run {
                self.isApplyingExit = false
                vm.isMutatingProfile = false
                SpaceTransition.shared.endExternalQuietTransition()
                if let outcome, outcome.ok {
                    vm.profileStore = outcome.store
                    if let updated = outcome.store.profiles.first(where: { $0.id == id }) {
                        self.targetProfile = updated
                    }
                    if isActive { vm.purity = nil }
                    self.exitApplied = true
                    self.checkedNewIP = true
                    self.exitFeedback = switchedOK ? nil : "新出口已保存，但未能自动切换代理节点，请在代理软件中手动切到该节点"
                    vm.mihomoMonitor.adoptCurrentRoute {
                        Task { @MainActor in
                            vm.refresh(force: true, mode: .full, resetPool: true)
                            vm.refreshPurity(silent: true)
                        }
                    }
                    withAnimation(ShieldMotion.modalEase) {
                        self.stage = .complete
                    }
                } else {
                    self.exitFeedback = outcome?.message ?? "保存新出口失败，请重试。"
                }
            }
        }
    }

    func refreshAfterPurify(vm: ShieldViewModel, completion: (@MainActor () -> Void)? = nil) {
        if executionReport != nil && !exitApplied && !didRefreshPurify {
            didRefreshPurify = true
            vm.refresh(force: true, mode: .full, resetPool: true)
        }
        completion?()
    }

    func cancelTasks() {
        choreographyTask?.cancel()
        invalidateMeasuredExit()
    }

    static func formatBytes(_ bytes: UInt64) -> String {
        if bytes == 0 { return "0 KB" }
        let kb = Double(bytes) / 1024.0
        if kb < 1024.0 {
            return String(format: "%.0f KB", max(1.0, kb))
        }
        let mb = kb / 1024.0
        if mb < 1024.0 {
            return String(format: "%.1f MB", mb)
        }
        return String(format: "%.2f GB", mb / 1024.0)
    }
}
