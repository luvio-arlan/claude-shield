import SwiftUI

// MARK: - Console Modal Sheet: 「空间净尘」 (4-Stage Ritual: Scan -> Purify -> Rotate Exit -> Ready)

struct SpacePurifySheet: View {
    let profile: IdentityProfileModel
    @ObservedObject var vm: ShieldViewModel
    @ObservedObject var nodeSwitcher: MihomoNodeSwitcher
    let palette: ShieldPalette
    let onClose: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var purify = SpacePurifyState()
    @StateObject private var appeared = LocalState(false)
    @StateObject private var isDismissing = LocalState(false)
    @StateObject private var confirmingPurify = LocalState(false)

    private func dismissAnimated() {
        guard !isDismissing.value else { return }
        isDismissing.value = true
        ShieldSoundEngine.shared.play(.sheetClose)
        appeared.value = false
        if reduceMotion {
            onClose()
            return
        }
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 185_000_000)
            onClose()
        }
    }

    private let stageLabels = ["痕迹透视", "空间净尘", "换新出口", "澄明启程"]

    private var resolvedGroup: String? {
        if let g = purify.selectedGroup, nodeSwitcher.groupNodes[g] != nil { return g }
        if let d = nodeSwitcher.detectedGroup, nodeSwitcher.groupNodes[d] != nil { return d }
        if let p = nodeSwitcher.preferredGroup, nodeSwitcher.groupNodes[p] != nil { return p }
        return nodeSwitcher.selectorGroups.first
    }

    private var availableNodes: [String] {
        resolvedGroup.flatMap { nodeSwitcher.groupNodes[$0] } ?? []
    }

    var body: some View {
        GeometryReader { geo in
            ZStack {
                ShieldModalBackdropScrim(palette: palette)
                    .opacity(appeared.value ? 1 : 0)
                    .animation(appeared.value ? .easeOut(duration: 0.22) : .easeIn(duration: 0.17), value: appeared.value)

                VStack(alignment: .leading, spacing: 18) {
                    sheetHeader

                    ShieldStepIndicator(
                        steps: stageLabels,
                        currentIndex: purify.stage.rawValue,
                        palette: palette,
                        onSelectStep: nil
                    )

                    ScrollView(.vertical, showsIndicators: false) {
                        VStack(alignment: .leading, spacing: 16) {
                            switch purify.stage {
                            case .scan: scanStageContent
                            case .purifying: purifyingStageContent
                            case .rotateExit: rotateExitStageContent
                            case .complete: completeStageContent
                            }
                        }
                        .padding(.vertical, 2)
                    }
                    .frame(maxHeight: max(280, geo.size.height - 230))

                    Rectangle().fill(palette.dividerColor).frame(height: 1)
                    sheetFooter
                }
                .padding(24)
                .frame(width: min(740, max(580, geo.size.width - 56)))
                .shieldModalSheetSurface(radius: ShieldRadius.sheet, shadowRadius: 28, shadowY: 12, palette: palette)
                .shieldBlurCondense(appeared.value, scale: 0.97, blur: 2.5)

                if confirmingPurify.value {
                    PurifyConfirmDialog(
                        spaceName: profile.name,
                        palette: palette,
                        onCancel: { confirmingPurify.value = false },
                        onConfirm: {
                            confirmingPurify.value = false
                            purify.executePurify(vm: vm, reduceMotion: reduceMotion, autoAdvanceToNextStage: false)
                        }
                    )
                    .zIndex(1)
                }
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
        .animation(ShieldMotion.modalEase, value: purify.stage)
        .onAppear {
            purify.resetForProfile(profile)
            purify.runScan(profileID: profile.id)
            nodeSwitcher.refreshSelectorGroups()
            ShieldSoundEngine.shared.play(.sheetOpen)
            appeared.value = true
        }
        .onChange(of: purify.stage) { stage in
            if stage == .complete {
                ShieldSoundEngine.shared.play(.successChime)
            }
        }
        .onChange(of: resolvedGroup) { group in
            if group != purify.selectedGroup, purify.selectedNode != nil { purify.invalidateMeasuredExit() }
        }
        .onChange(of: profile.proxy_port) { _ in
            purify.targetProfile = profile
            purify.invalidateMeasuredExit()
        }
        .onDisappear {
            purify.refreshAfterPurify(vm: vm)
            purify.cancelTasks()
        }
    }

    // MARK: Header

    private var sheetHeader: some View {
        HStack(spacing: 13) {
            SpaceGlyph(colorToken: profile.color, name: profile.name, isPrimary: profile.is_primary, size: 42)

            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text("空间净尘 · \(profile.name)")
                        .font(ShieldType.title3)
                        .foregroundColor(palette.inkPrimary)
                    ShieldTitleBadge(
                        text: profile.is_primary ? "主身份空间" : "独立隔离空间",
                        tone: .neutral,
                        dot: false,
                        palette: palette
                    )
                }
                Text("旧账号的经历留在过去就好——先彻底清净本机关联痕迹，再以全新身份稳妥启程")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
            }

            Spacer(minLength: 8)

            if !purify.isExecuting {
                if confirmingPurify.value {
                    ShieldCloseButton(palette: palette) {
                        confirmingPurify.value = false
                    }
                } else {
                    ShieldCloseButton(palette: palette) {
                        purify.refreshAfterPurify(vm: vm)
                        dismissAnimated()
                    }
                    .keyboardShortcut(.cancelAction)
                }
            }
        }
    }

    // MARK: Stage 1 — Pre-Scan & Scope

    @ViewBuilder
    private var scanStageContent: some View {
        if purify.isScanning && purify.scanReport == nil {
            HStack(spacing: 12) {
                ProgressView().controlSize(.small)
                Text("正在静默体检本机桌面端、终端、Aegis 容器与钥匙串痕迹…")
                    .font(ShieldType.body2Medium)
                    .foregroundColor(palette.labelColor)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(20)
            .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray))
        } else if let scan = purify.scanReport {
            HStack(spacing: 18) {
                PurifyClarityGauge(score: scan.risk_score, grade: scan.risk_grade, palette: palette)
                VStack(alignment: .leading, spacing: 6) {
                    Text(scan.headline)
                        .font(ShieldType.headline)
                        .foregroundColor(palette.inkPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                    HStack(spacing: 12) {
                        Label("\(scan.total_items) 项本地痕迹", systemImage: "doc.text.magnifyingglass")
                        if scan.total_bytes > 0 {
                            Label(SpacePurifyState.formatBytes(scan.total_bytes), systemImage: "internaldrive")
                        }
                        Label("当前容器 \(scan.shortStoreID)", systemImage: "cube.transparent")
                    }
                    .font(ShieldType.captionMedium)
                    .foregroundColor(palette.labelColor)
                }
                Spacer(minLength: 0)
            }
            .padding(16)
            .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray))
            .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.8))

            PurifyCategoryGrid(categories: scan.categories, palette: palette)

            PurifyPreserveOptionsBar(
                preservableAssets: scan.preservable_assets,
                bookmarkCount: scan.aegis_bookmark_count,
                preserveCLIAssets: $purify.preserveCLIAssets,
                preserveAegisBookmarks: $purify.preserveAegisBookmarks,
                palette: palette
            )

            if !scan.env_warnings.isEmpty {
                PurifyEnvWarningsCard(warnings: scan.env_warnings, palette: palette)
            }

            if !profile.is_primary {
                ShieldStatusLine(
                    tone: .good,
                    text: "仅清理「\(profile.name)」专属隔离目录，不会影响你的主空间或其他账号",
                    palette: palette
                )
            }
        } else if let err = purify.errorMessage {
            ShieldAnnouncementBanner(icon: "exclamationmark.triangle.fill", title: "扫描未完成", detail: err, tone: .warn, palette: palette)
        }
    }

    // MARK: Stage 2 — Live Purify Choreography

    private var purifyingStageContent: some View {
        VStack(alignment: .leading, spacing: 14) {
            PurifyChoreographyCard(purify: purify, palette: palette)
            if let rep = purify.executionReport, !rep.env_warnings.isEmpty {
                PurifyEnvWarningsCard(warnings: rep.env_warnings, palette: palette)
            }
        }
    }

    // MARK: Stage 3 — Rotate Exit IP (Avoid Reusing Old Banned IP)

    private var rotateExitStageContent: some View {
        VStack(alignment: .leading, spacing: 16) {
            ShieldStatusLine(
                tone: .good,
                text: "本机空间已净零（全新容器 \(purify.executionReport?.shortNewStoreID ?? "")）——现在为新账号切换全新出口",
                palette: palette
            )

            // Old vs New Exit Comparison Strip
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("净尘前旧出口（建议避开）")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                    Text(purify.previousIP ?? "未记录")
                        .font(ShieldType.monoBody)
                        .foregroundColor(palette.labelColor)
                        .strikethrough(purify.isMeasuredExitFresh, color: palette.subtleLabelColor)
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.recessedTray))

                Image(systemName: "arrow.right")
                    .font(.system(size: 13, weight: .bold))
                    .foregroundColor(palette.subtleLabelColor)

                VStack(alignment: .leading, spacing: 4) {
                    Text("当前探测新出口")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(
                            purify.isMeasuredExitFresh
                                ? palette.safeGreen
                                : (purify.isMeasuredExitBurnedExact ? palette.dangerRed : palette.subtleLabelColor)
                        )
                    if let m = purify.measuredExit, m.ok {
                        Text("\(m.exit_ip)\(m.country_code.isEmpty ? "" : " · \(m.country_code)") · \(m.proxy_port == 0 ? "VPN" : ":" + String(m.proxy_port))")
                            .font(ShieldType.monoBody)
                            .foregroundColor(
                                purify.isMeasuredExitFresh
                                    ? palette.safeGreen
                                    : (purify.isMeasuredExitBurnedExact ? palette.dangerRed : palette.warnAmber)
                            )
                    } else {
                        Text(purify.isMeasuringExit ? "核验中…" : (purify.exitFeedback == nil ? "尚未探测" : "核验未通过"))
                            .font(ShieldType.body2Medium)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.recessedTray))
                .overlay(
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .strokeBorder(
                            purify.isMeasuredExitFresh
                                ? palette.safeGreen.opacity(0.45)
                                : (purify.isMeasuredExitBurnedExact
                                    ? palette.dangerRed.opacity(0.55)
                                    : (purify.isMeasuredExitBurnedSubnet ? palette.warnAmber.opacity(0.45) : Color.clear)),
                            lineWidth: 1
                        )
                )
            }

            // Optional direct mihomo node picker when local controller is available
            if profile.proxy_port != 0, !nodeSwitcher.selectorGroups.isEmpty, let group = resolvedGroup {
                let othersOccupied: [String: String] = Dictionary(
                    (vm.profileStore?.profiles ?? [])
                        .filter { $0.id != profile.id }
                        .compactMap { p in p.mihomo_node.map { ($0, p.name) } },
                    uniquingKeysWith: { first, _ in first }
                )
                VStack(alignment: .leading, spacing: 8) {
                    Text("直接选择一个新代理节点（策略组：\(group)）")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.labelColor)

                    HStack(spacing: 10) {
                        ShieldProxyNodePicker(
                            selectedGroup: group,
                            selectedNode: purify.selectedNode,
                            selectorGroups: nodeSwitcher.selectorGroups,
                            nodes: availableNodes,
                            currentProxyNode: nodeSwitcher.groupCurrentNode[group],
                            nodeMeta: nodeSwitcher.nodeMeta,
                            occupiedNodes: othersOccupied,
                            avoidNode: profile.mihomo_node,
                            placeholder: "选择全新代理节点…",
                            allowUnbound: false,
                            isLoading: nodeSwitcher.isLoadingGroups,
                            palette: palette,
                            onSelectGroup: { nextGroup in
                                purify.selectedGroup = nextGroup
                                purify.selectedNode = nil
                                purify.invalidateMeasuredExit()
                            },
                            onSelectNode: { node in
                                guard let node else { return }
                                purify.selectedGroup = group
                                purify.selectedNode = node
                                purify.measureCandidateExit(port: profile.proxy_port, group: group, node: node, otherProfiles: vm.profileStore?.profiles ?? [])
                            },
                            onRefreshNodes: { nodeSwitcher.refreshSelectorGroups() }
                        )

                        ShieldSecondaryButton(
                            title: purify.isMeasuringExit ? "测出口中…" : "测试当前出口",
                            icon: "antenna.radiowaves.left.and.right",
                            isLoading: purify.isMeasuringExit,
                            height: 40,
                            palette: palette
                        ) {
                            if purify.selectedGroup != group, let node = purify.selectedNode, !availableNodes.contains(node) {
                                purify.selectedNode = nil
                            }
                            purify.selectedGroup = group
                            purify.measureCandidateExit(port: profile.proxy_port, group: group, node: purify.selectedNode, otherProfiles: vm.profileStore?.profiles ?? [])
                        }
                    }
                }
            } else {
                let vpn = profile.proxy_port == 0
                let port = vpn ? 0 : SpaceExitMeasurementModel.proxyPort(purify.proxyPortText, excluding: vm.gateStatus?.gate_port)
                HStack(spacing: 12) {
                    if vpn {
                        Text("系统 VPN")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(palette.inkPrimary)
                    } else {
                        Text("本地代理端口")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(palette.inkPrimary)
                    ShieldTextField(placeholder: "7897", text: $purify.proxyPortText, height: 34, palette: palette)
                        .frame(width: 90)
                        .accessibilityLabel("本地代理端口")
                        .disabled(purify.isApplyingExit)
                    Text(port == nil ? "请输入 1–65535 的端口，不能使用保护闸门端口。" : "填写代理软件的 HTTP 或混合端口，核验通过后再保存。")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 8)
                    ShieldSecondaryButton(
                        title: purify.isMeasuringExit ? "核验中…" : "探测当前出口",
                        icon: "wand.and.stars",
                        isLoading: purify.isMeasuringExit,
                        isEnabled: port != nil && !purify.isApplyingExit,
                        height: 34,
                        palette: palette
                    ) {
                        guard let port else { return }
                        purify.selectedGroup = nil
                        purify.selectedNode = nil
                        purify.measureCandidateExit(port: port, group: nil, node: nil, otherProfiles: vm.profileStore?.profiles ?? [])
                    }
                }
                .padding(14)
                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.recessedTray))
            }

            ShieldStatusLine(
                tone: .info,
                text: "优先选用 A/S 级原生或独享干净节点，避开刚净尘的旧 IP 及同 /24 商业代理网段",
                palette: palette
            )

            if let feedback = purify.exitFeedback {
                ShieldAnnouncementBanner(
                    icon: purify.isMeasuredExitBurnedExact ? "flame.fill" : "exclamationmark.triangle.fill",
                    title: purify.isMeasuredExitBurnedExact
                        ? "该出口 IP 为近期重置记录，建议更换新出口"
                        : (purify.isMeasuredExitBurnedSubnet ? "同 /24 网段风险提示" : "出口核验提示"),
                    detail: feedback,
                    tone: purify.isMeasuredExitBurnedExact ? .danger : .warn,
                    palette: palette
                )
            }
        }
    }

    // MARK: Stage 4 — Celebratory Receipt & Honest 4-Item Checklist

    private var completeStageContent: some View {
        let rep = purify.executionReport
        let clean = rep?.verified_clean == true
        let activeIP = purify.exitApplied ? purify.measuredExit?.exit_ip : nil

        return VStack(alignment: .leading, spacing: 16) {
            ZStack(alignment: .top) {
                RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous)
                    .fill(palette.recessedTray)
                RadialGradient(
                    colors: [palette.safeGreen.opacity(palette.isDark ? 0.20 : 0.12), Color.clear],
                    center: .top,
                    startRadius: 8,
                    endRadius: 210
                )
                .frame(height: 150)
                .allowsHitTesting(false)

                VStack(spacing: 14) {
                    ClawdPixelMascot(level: clean ? 9 : 3, pixelSize: 3.4, showShadow: true)
                        .frame(width: 66, height: 46)
                        .padding(.top, 4)

                    VStack(spacing: 4) {
                        Text(clean ? "空间已澄明，随时安心启程" : "空间清理已收尾")
                            .font(ShieldType.title2)
                            .foregroundColor(palette.inkPrimary)
                        Text(rep?.summary ?? "本机关联痕迹已处理完成")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .multilineTextAlignment(.center)
                    }

                    HStack(spacing: 0) {
                        receiptCell(label: "清除痕迹", value: "\(rep?.removed_items ?? 0) 项 · \(SpacePurifyState.formatBytes(rep?.freed_bytes ?? 0))")
                        Rectangle().fill(palette.dividerColor).frame(width: 1, height: 28)
                        receiptCell(label: "全新容器", value: rep?.shortNewStoreID ?? "已换发")
                        Rectangle().fill(palette.dividerColor).frame(width: 1, height: 28)
                        receiptCell(label: "当前出口", value: activeIP ?? (purify.targetProfile?.expected_ip ?? profile.expected_ip))
                    }
                    .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(palette.cardSurface))
                    .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))
                }
                .padding(18)
            }
            .clipShape(RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous).strokeBorder(palette.safeGreen.opacity(0.28), lineWidth: 0.9))

            PurifyHonestChecklist(
                localVerifiedClean: clean,
                newExitIP: activeIP,
                checkedNewIP: $purify.checkedNewIP,
                checkedPayment: $purify.checkedNewPayment,
                checkedPhoneEmail: $purify.checkedNewPhoneEmail,
                checkedWarmupPace: $purify.checkedWarmupPace,
                palette: palette
            )
        }
    }

    private func receiptCell(label: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label).font(ShieldType.caption2Medium).foregroundColor(palette.subtleLabelColor)
            Text(value).font(ShieldType.monoCaption).foregroundColor(palette.inkPrimary).lineLimit(1)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    // MARK: Footer Actions

    private var sheetFooter: some View {
        HStack(spacing: 10) {
            switch purify.stage {
            case .scan:
                ShieldGhostButton(title: "暂不清理", palette: palette, action: dismissAnimated)
                Spacer()
                ShieldSecondaryButton(
                    title: purify.isScanning ? "扫描中…" : "重新扫描",
                    icon: "arrow.clockwise",
                    isLoading: purify.isScanning,
                    height: 34,
                    palette: palette
                ) {
                    purify.runScan(profileID: profile.id)
                }
                ShieldPrimaryButton(
                    title: "立即净尘并换新容器",
                    icon: "sparkles",
                    isEnabled: purify.scanReport != nil && !purify.isScanning,
                    height: 34,
                    palette: palette
                ) {
                    confirmingPurify.value = true
                }

            case .purifying:
                if purify.isExecuting {
                    Text("正在安全净化本机空间，请稍候片刻…")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.subtleLabelColor)
                    Spacer()
                } else {
                    ShieldGhostButton(title: "稍后处理出口", palette: palette) {
                        withAnimation(ShieldMotion.modalEase) { purify.stage = .complete }
                    }
                    Spacer()
                    ShieldPrimaryButton(
                        title: "下一步：切换全新出口",
                        icon: "arrow.right",
                        height: 34,
                        palette: palette
                    ) {
                        withAnimation(ShieldMotion.modalEase) { purify.stage = .rotateExit }
                    }
                }

            case .rotateExit:
                ShieldGhostButton(title: "暂缓更换，先看清单", palette: palette) {
                    withAnimation(ShieldMotion.modalEase) { purify.stage = .complete }
                }
                Spacer()
                ShieldPrimaryButton(
                    title: purify.isMeasuredExitBurnedExact
                        ? "不能复用旧出口，请换节点"
                        : (purify.isMeasuredExitBurnedSubnet
                            ? "仍要绑定这个同段出口"
                            : (purify.isMeasuredExitFresh ? "绑定这个全新出口" : "先探测全新出口")),
                    icon: purify.isMeasuredExitBurnedExact ? "nosign" : "checkmark.shield.fill",
                    isLoading: purify.isApplyingExit,
                    isEnabled: purify.measuredExit?.ok == true && !purify.isMeasuringExit && !purify.isMeasuredExitBurnedExact && !purify.isApplyingExit,
                    height: 34,
                    palette: palette
                ) {
                    if purify.selectedNode != nil, let group = resolvedGroup, group != purify.selectedGroup {
                        purify.invalidateMeasuredExit()
                        return
                    }
                    purify.applyRotatedExit(vm: vm)
                }

            case .complete:
                ShieldSecondaryButton(title: "返回身份空间", height: 34, palette: palette) {
                    purify.refreshAfterPurify(vm: vm)
                    dismissAnimated()
                }
                Spacer()
                ShieldPrimaryButton(
                    title: "打开全新 Aegis 前往 Claude",
                    icon: "globe",
                    height: 34,
                    palette: palette
                ) {
                    purify.refreshAfterPurify(vm: vm) {
                        dismissAnimated()
                        vm.openAegis(url: "https://claude.ai/")
                    }
                }
            }
        }
    }
}
