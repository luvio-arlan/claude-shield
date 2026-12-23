import SwiftUI

// MARK: - Unified Space Create / Edit Modal Sheet (BoardUI Craft)
// One calm flow for creating a new 身份空间 or editing any existing space (name, color, exit node,
// port, timezone). Proxy node selection and exit measurement are unified so a space's bound node,
// exit IP and timezone can never contradict each other.

struct SpaceEditorSheet: View {
    private struct SheetError: Equatable {
        let title: String
        let detail: String
        let retryTitle: String?
    }
    let mode: SpaceEditorMode
    @ObservedObject var vm: ShieldViewModel
    @ObservedObject var nodeSwitcher: MihomoNodeSwitcher
    let palette: ShieldPalette
    let onClose: () -> Void

    private static let colorTokens: [(String, String)] = [
        ("jade", "翡翠"), ("violet", "紫罗兰"), ("indigo", "靛蓝"),
        ("amber", "琥珀"), ("teal", "青绿"), ("coral", "珊瑚"), ("slate", "钛灰")
    ]

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var draftName: LocalState<String>
    @StateObject private var draftColor: LocalState<String>
    @StateObject private var draftGroup: LocalState<String?>
    @StateObject private var draftNode: LocalState<String?>
    @StateObject private var draftProfileIP: LocalState<String>
    @StateObject private var draftPort: LocalState<String>
    @StateObject private var draftTZ: LocalState<String>
    @StateObject private var measured = LocalState<SpaceExitMeasurementModel?>(nil)
    @StateObject private var measureGen = LocalState<UInt64>(0)
    @StateObject private var measuredBinding = LocalState<(port: Int, group: String?, node: String?)?>(nil)
    @StateObject private var isDetecting = LocalState(false)
    @StateObject private var showAdvanced = LocalState(false)
    @StateObject private var errorState = LocalState<SheetError?>(nil)
    @StateObject private var confirmingDelete = LocalState(false)
    @StateObject private var useVPN: LocalState<Bool>
    @StateObject private var portEdited = LocalState(false)
    @StateObject private var presented = LocalState(ShieldSnapshot.isRendering)
    @StateObject private var isDismissing = LocalState(false)

    init(
        mode: SpaceEditorMode,
        vm: ShieldViewModel,
        nodeSwitcher: MihomoNodeSwitcher,
        palette: ShieldPalette,
        onClose: @escaping () -> Void
    ) {
        self.mode = mode
        self.vm = vm
        self.nodeSwitcher = nodeSwitcher
        self.palette = palette
        self.onClose = onClose
        _useVPN = StateObject(wrappedValue: LocalState((mode.editingProfile?.proxy_port ?? vm.snapshot.proxy_port) == 0))

        if let prof = mode.editingProfile {
            _draftName = StateObject(wrappedValue: LocalState(prof.name))
            _draftColor = StateObject(wrappedValue: LocalState(prof.color))
            _draftGroup = StateObject(wrappedValue: LocalState(prof.mihomo_group))
            _draftNode = StateObject(wrappedValue: LocalState(prof.mihomo_node))
            _draftProfileIP = StateObject(wrappedValue: LocalState(prof.expected_ip))
            _draftPort = StateObject(wrappedValue: LocalState(prof.proxy_port == 0 ? "7897" : String(prof.proxy_port)))
            _draftTZ = StateObject(wrappedValue: LocalState(prof.target_tz))
        } else {
            let used = Set((vm.profileStore?.profiles ?? []).map(\.color))
            let nextColor = Self.colorTokens.map(\.0).first { !used.contains($0) } ?? "violet"
            _draftName = StateObject(wrappedValue: LocalState(""))
            _draftColor = StateObject(wrappedValue: LocalState(nextColor))
            _draftGroup = StateObject(wrappedValue: LocalState(nil))
            _draftNode = StateObject(wrappedValue: LocalState(nil))
            // Start empty on creation so every new space runs a live three-point exit measurement.
            _draftProfileIP = StateObject(wrappedValue: LocalState(""))
            let initial = SpaceExitMeasurementModel.editorPort(preferred: nodeSwitcher.liveListenPort,
                fallback: vm.snapshot.proxy_port == 0 ? 7897 : vm.snapshot.proxy_port, excluding: vm.gateStatus?.gate_port)
            _draftPort = StateObject(wrappedValue: LocalState(initial.map(String.init) ?? ""))
            _draftTZ = StateObject(wrappedValue: LocalState(vm.snapshot.target_tz))
        }
    }

    private var editing: IdentityProfileModel? { mode.editingProfile }
    private var isCreating: Bool { editing == nil }
    private var hasMihomo: Bool { !useVPN.value && !nodeSwitcher.selectorGroups.isEmpty }

    private var resolvedGroup: String? {
        if let g = draftGroup.value, nodeSwitcher.groupNodes[g] != nil { return g }
        if let d = nodeSwitcher.detectedGroup, nodeSwitcher.groupNodes[d] != nil { return d }
        if let p = nodeSwitcher.preferredGroup, nodeSwitcher.groupNodes[p] != nil { return p }
        return nodeSwitcher.selectorGroups.first
    }

    private var effectiveGroup: String? { effectiveNode == nil ? nil : resolvedGroup }
    private var canProbe: Bool { (useVPN.value || !nodeSwitcher.isLoadingGroups) && !vm.isMutatingProfile && !isDismissing.value }
    private var effectiveNode: String? { hasMihomo ? draftNode.value : nil }

    private var isEditingActive: Bool {
        guard let prof = editing else { return false }
        return vm.profileStore?.active_profile_id == prof.id
    }

    private var switchFallbackProfile: IdentityProfileModel? {
        guard let prof = editing else { return nil }
        let all = vm.profileStore?.profiles ?? []
        return all.first(where: { $0.is_primary && $0.id != prof.id }) ?? all.first(where: { $0.id != prof.id })
    }

    private var availableNodes: [String] {
        resolvedGroup.flatMap { nodeSwitcher.groupNodes[$0] } ?? []
    }

    private var occupiedNodesByOthers: [String: String] {
        let others = (vm.profileStore?.profiles ?? []).filter { $0.id != editing?.id }
        var map: [String: String] = [:]
        for p in others {
            if let node = p.mihomo_node, !node.isEmpty {
                map[node] = p.name
            }
        }
        return map
    }

    private var parsedDraftPort: Int? {
        useVPN.value ? 0 : SpaceExitMeasurementModel.proxyPort(draftPort.value, excluding: vm.gateStatus?.gate_port)
    }

    private var needsMeasure: Bool {
        if currentMeasurement != nil { return false }
        guard let prof = editing else { return true }
        let nodeChanged = hasMihomo && draftNode.value != prof.mihomo_node
        let groupChanged = hasMihomo && draftNode.value != nil && (resolvedGroup ?? draftGroup.value) != prof.mihomo_group
        let portChanged = parsedDraftPort != prof.proxy_port
        let ipMissing = prof.expected_ip.isEmpty || prof.expected_ip == "未配置"
        return nodeChanged || groupChanged || portChanged || ipMissing
    }

    private var currentMeasurement: SpaceExitMeasurementModel? {
        guard let port = parsedDraftPort, let target = measuredBinding.value,
              target == (port, effectiveGroup, effectiveNode),
              let m = measured.value, m.ok, m.proxy_port == port, !m.exit_ip.isEmpty else { return nil }
        return m
    }

    private var portBinding: Binding<String> {
        Binding(get: { draftPort.value }, set: { port in
            guard port != draftPort.value else { return }
            portEdited.value = true
            draftPort.value = port
            invalidateMeasurement()
        })
    }

    private func invalidateMeasurement() {
        errorState.value = nil
        measureGen.value &+= 1
        measured.value = nil
        measuredBinding.value = nil
        isDetecting.value = false
    }

    private var sharedExitPeerNames: [String] {
        let candidateIP = currentMeasurement?.exit_ip ?? (needsMeasure ? "" : draftProfileIP.value)
        guard !candidateIP.isEmpty, candidateIP != "未配置" else { return [] }
        return (vm.profileStore?.profiles ?? [])
            .filter { $0.id != editing?.id && $0.expected_ip == candidateIP }
            .map(\.name)
    }

    private var currentCityLabel: String {
        draftTZ.value.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") } ?? draftTZ.value
    }

    private var selectedColorLabel: String {
        Self.colorTokens.first(where: { $0.0 == draftColor.value })?.1 ?? "翡翠"
    }

    private var exitModeHint: String {
        if useVPN.value { return "仅使用当前 IPv4 隧道" }
        if hasMihomo, let g = resolvedGroup { return "策略组 · \(g) · \(availableNodes.count) 个可用节点" }
        return "HTTP 或混合代理端口"
    }

    private var advancedSummary: String {
        let endpoint = useVPN.value ? "系统 VPN" : ":\(draftPort.value.isEmpty ? "—" : draftPort.value)"
        return "\(endpoint) · \(currentCityLabel) · en-US"
    }

    private func dismissAnimated() {
        guard !isDismissing.value else { return }
        isDismissing.value = true
        ShieldSoundEngine.shared.play(.sheetClose)
        presented.value = false
        if reduceMotion || ShieldSnapshot.isRendering {
            onClose()
            return
        }
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 185_000_000)
            onClose()
        }
    }

    var body: some View {
        GeometryReader { geo in
            ZStack {
                ShieldModalBackdropScrim(palette: palette)
                    .opacity(presented.value ? 1 : 0)
                    .animation(presented.value ? .easeOut(duration: 0.22) : .easeIn(duration: 0.17), value: presented.value)

                editorCard
                    .opacity(presented.value ? 1 : 0)
                    .scaleEffect(presented.value || reduceMotion ? 1.0 : (isDismissing.value ? 0.968 : 0.955))
                    .offset(y: presented.value || reduceMotion ? 0 : (isDismissing.value ? 6 : 10))
                    .animation(
                        presented.value
                            ? .timingCurve(0.16, 1.0, 0.30, 1.0, duration: 0.28)
                            : .easeIn(duration: 0.17),
                        value: presented.value
                    )
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
        .onAppear {
            if case .editPort = mode { showAdvanced.value = true }
            nodeSwitcher.refreshSelectorGroups()
            guard !ShieldSnapshot.isRendering, !presented.value else { return }
            ShieldSoundEngine.shared.play(.sheetOpen)
            DispatchQueue.main.async {
                presented.value = true
            }
        }
        .onChange(of: nodeSwitcher.liveListenPort) { nextPort in
            guard isCreating, !useVPN.value, !portEdited.value else { return }
            let next = SpaceExitMeasurementModel.editorPort(preferred: nextPort,
                fallback: vm.snapshot.proxy_port == 0 ? 7897 : vm.snapshot.proxy_port, excluding: vm.gateStatus?.gate_port)
            invalidateMeasurement()
            draftPort.value = next.map(String.init) ?? ""
        }
        .onChange(of: availableNodes) { nodes in
            if let node = effectiveNode, !nodes.contains(node) { invalidateMeasurement() }
        }
        .onChange(of: effectiveGroup) { _ in invalidateMeasurement() }
    }

    private var formBody: some View {
        VStack(alignment: .leading, spacing: 18) {
            nameAndColorSection
            exitSection
            advancedDisclosure
        }
    }

    private var editorCard: some View {
        VStack(alignment: .leading, spacing: 0) {
            headerRow
                .padding(.horizontal, 24)
                .padding(.top, 20)
                .padding(.bottom, 16)

            Rectangle()
                .fill(palette.dividerColor.opacity(0.85))
                .frame(height: 1)

            if ShieldSnapshot.isRendering {
                formBody
                    .padding(.horizontal, 24)
                    .padding(.top, 18)
                    .padding(.bottom, 18)
            } else {
                // Hug form content tightly when it fits; fall back to scrolling only on real overflow.
                ViewThatFits(in: .vertical) {
                    formBody
                        .padding(.horizontal, 24)
                        .padding(.top, 18)
                        .padding(.bottom, 18)
                        .fixedSize(horizontal: false, vertical: true)

                    ScrollView(.vertical, showsIndicators: true) {
                        formBody
                            .padding(.horizontal, 24)
                            .padding(.top, 18)
                            .padding(.bottom, 18)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }

            bottomChrome
        }
        .frame(width: 552)
        .shieldModalSheetSurface(radius: ShieldRadius.sheet, shadowRadius: 28, shadowY: 12, palette: palette)
        .padding(.vertical, 24)
        .animation(reduceMotion ? nil : ShieldMotion.modalEase, value: showAdvanced.value)
        .animation(reduceMotion ? nil : ShieldMotion.modalEase, value: useVPN.value)
        .animation(reduceMotion ? nil : ShieldMotion.modalEase, value: measured.value)
        .animation(reduceMotion ? nil : ShieldMotion.modalEase, value: errorState.value)
        .animation(reduceMotion ? nil : ShieldMotion.modalEase, value: confirmingDelete.value)
    }

    private var bottomChrome: some View {
        VStack(alignment: .leading, spacing: 12) {
            Rectangle()
                .fill(palette.dividerColor)
                .frame(height: 1)

            if confirmingDelete.value, let prof = editing, !prof.is_primary {
                SpaceDeleteConfirmStrip(
                    targetName: prof.name,
                    isActive: isEditingActive,
                    hasFallback: switchFallbackProfile != nil,
                    isBusy: vm.isMutatingProfile,
                    compact: true,
                    palette: palette,
                    onCancel: { confirmingDelete.value = false },
                    onSwitchFallback: {
                        confirmingDelete.value = false
                        if let fallback = switchFallbackProfile {
                            dismissAnimated()
                            vm.switchProfile(id: fallback.id)
                        }
                    },
                    onConfirmDelete: {
                        vm.deleteProfile(id: prof.id) { ok, msg in
                            if ok {
                                dismissAnimated()
                            } else {
                                confirmingDelete.value = false
                                setSaveError(msg, title: "暂不能删除")
                            }
                        }
                    }
                )
                .padding(.horizontal, 24)
            }

            if let err = errorState.value {
                ShieldAnnouncementBanner(
                    icon: "exclamationmark.triangle.fill",
                    title: err.title,
                    detail: err.detail,
                    tone: .warn,
                    actionTitle: err.retryTitle,
                    isBusy: err.retryTitle != nil && isDetecting.value,
                    palette: palette,
                    onAction: err.retryTitle != nil ? { measureExit() } : nil
                )
                .padding(.horizontal, 24)
            }

            footerRow
                .padding(.horizontal, 24)
                .padding(.bottom, 20)
        }
    }

    private var headerRow: some View {
        HStack(spacing: 14) {
            SpaceGlyph(
                colorToken: draftColor.value,
                name: draftName.value.isEmpty ? (isCreating ? "新" : "主") : draftName.value,
                isPrimary: editing?.is_primary ?? false,
                size: 46
            )
            .animation(reduceMotion ? nil : ShieldMotion.hoverEase, value: draftColor.value)

            VStack(alignment: .leading, spacing: 3) {
                Text(isCreating ? "新建身份空间" : "编辑身份空间")
                    .font(ShieldType.title3)
                    .foregroundColor(palette.inkPrimary)
                Text(isCreating ? "独立保存登录与容器，支持独立或共用干净出口" : "修改名称、颜色或重新绑定出口节点")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
            }
            Spacer(minLength: 10)
            ShieldCloseButton(size: 28, helpText: "关闭", palette: palette) {
                guard !isDetecting.value else { return }
                dismissAnimated()
            }
            .disabled(isDetecting.value)
            .keyboardShortcut(.cancelAction)
        }
    }

    private var nameAndColorSection: some View {
        HStack(alignment: .top, spacing: 14) {
            VStack(alignment: .leading, spacing: 7) {
                Text("空间名称")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.labelColor)
                ShieldTextField(
                    placeholder: "例如：工作账号",
                    text: $draftName.value,
                    isMonospaced: false,
                    height: 38,
                    palette: palette
                )
            }

            VStack(alignment: .leading, spacing: 7) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text("标识颜色")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.labelColor)
                    Spacer(minLength: 4)
                    Text(selectedColorLabel)
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                }
                SpaceColorSwatchBar(
                    tokens: Self.colorTokens,
                    selection: $draftColor.value,
                    height: 38,
                    palette: palette
                )
            }
            .fixedSize(horizontal: true, vertical: false)
        }
    }

    private var exitSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline) {
                Text("出口方式")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.labelColor)
                Spacer(minLength: 8)
                Text(exitModeHint)
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
            }

            VStack(alignment: .leading, spacing: 12) {
                SpaceExitModeToggle(
                    useVPN: useVPN.value,
                    isEnabled: !isDetecting.value,
                    height: 32,
                    palette: palette
                ) { vpn in
                    guard vpn != useVPN.value else { return }
                    invalidateMeasurement()
                    useVPN.value = vpn
                }

                HStack(spacing: 10) {
                    if useVPN.value {
                        SpaceVPNExitBadge(height: 40, palette: palette)
                    } else if hasMihomo {
                        ShieldProxyNodePicker(
                            selectedGroup: resolvedGroup,
                            selectedNode: draftNode.value,
                            selectorGroups: nodeSwitcher.selectorGroups,
                            nodes: availableNodes,
                            currentProxyNode: resolvedGroup.flatMap { nodeSwitcher.groupCurrentNode[$0] },
                            nodeMeta: nodeSwitcher.nodeMeta,
                            occupiedNodes: occupiedNodesByOthers,
                            allowOccupiedSelection: true,
                            placeholder: isCreating ? "选择代理出口节点…" : "未绑定（跟随当前代理）",
                            allowUnbound: true,
                            isLoading: nodeSwitcher.isLoadingGroups,
                            palette: palette,
                            onSelectGroup: { groupName in
                                if draftGroup.value != groupName { invalidateMeasurement() }
                                draftGroup.value = groupName
                                if let cur = draftNode.value, !(nodeSwitcher.groupNodes[groupName] ?? []).contains(cur) {
                                    draftNode.value = nil
                                    invalidateMeasurement()
                                }
                            },
                            onSelectNode: { node in
                                if draftNode.value != node { invalidateMeasurement() }
                                draftNode.value = node
                                errorState.value = nil
                            },
                            onRefreshNodes: { nodeSwitcher.refreshSelectorGroups() }
                        )
                    } else {
                        SpacePortInputField(text: portBinding, height: 40, palette: palette)
                    }

                    ShieldSecondaryButton(
                        title: isDetecting.value ? "核验中…" : "检测出口",
                        icon: "antenna.radiowaves.left.and.right",
                        tone: needsMeasure && (!hasMihomo || draftNode.value != nil) ? .good : .neutral,
                        isLoading: isDetecting.value,
                        isEnabled: canProbe,
                        height: 40,
                        palette: palette
                    ) {
                        measureExit()
                    }
                }

                exitVerificationStrip
            }
            .padding(14)
            .background(
                RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous)
                    .fill(palette.recessedTray.opacity(palette.isDark ? 0.44 : 0.52))
            )
            .overlay(
                RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous)
                    .strokeBorder(palette.cardBorder, lineWidth: 0.85)
            )

            if let m = currentMeasurement,
               let burnedMatch = m.burned_match, let burnedDetail = m.burned_detail {
                ShieldAnnouncementBanner(
                    icon: burnedMatch == "exact" ? "flame.fill" : "exclamationmark.triangle.fill",
                    title: burnedMatch == "exact" ? "该出口 IP 为近期环境重置历史记录" : "该出口与近期重置的旧出口同属 /24 网段",
                    detail: burnedDetail,
                    tone: burnedMatch == "exact" ? .danger : .warn,
                    palette: palette
                )
            }

            if !sharedExitPeerNames.isEmpty {
                ShieldAnnouncementBanner(
                    icon: "person.2.fill",
                    title: "共用出口",
                    detail: "与「\(sharedExitPeerNames.joined(separator: "、"))」共用出口 IP。浏览器、桌面版与终端登录互相隔离，切换空间时会自动关闭旧空间进程防止并发。请确保该出口干净独享，且不要与历史异常或已停用的出口共用。",
                    tone: .warn,
                    palette: palette
                )
            }
        }
    }

    private var exitVerificationState: SpaceExitVerificationStrip.State {
        if let m = currentMeasurement {
            let place = [m.country_code, m.city].filter { !$0.isEmpty }.joined(separator: " · ")
            return .verified(ip: m.exit_ip, place: place)
        }
        if let prof = editing, !needsMeasure, !isDetecting.value {
            return .saved(ip: prof.expected_ip, city: currentCityLabel)
        }
        if isDetecting.value {
            return .detecting(bindingNode: hasMihomo && draftNode.value != nil)
        }
        return .idle
    }

    private var exitVerificationStrip: some View {
        SpaceExitVerificationStrip(state: exitVerificationState, palette: palette)
    }

    private var advancedDisclosure: some View {
        let shape = RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous)
        return VStack(alignment: .leading, spacing: 0) {
            SpaceAdvancedDisclosureHeader(
                isExpanded: showAdvanced.value,
                summary: advancedSummary,
                palette: palette
            ) {
                showAdvanced.value.toggle()
            }

            if showAdvanced.value {
                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(height: 1)

                VStack(alignment: .leading, spacing: 12) {
                    if hasMihomo {
                        HStack(spacing: 12) {
                            Text("本地代理端口")
                                .font(ShieldType.captionSemibold)
                                .foregroundColor(palette.labelColor)
                            Spacer()
                            ShieldTextField(placeholder: "7897", text: portBinding, height: 34, palette: palette)
                                .frame(width: 110)
                        }
                    }

                    VStack(alignment: .leading, spacing: 7) {
                        HStack {
                            Text("目标时区")
                                .font(ShieldType.captionSemibold)
                                .foregroundColor(palette.labelColor)
                            Spacer()
                            Text("语言自动锁定 en-US")
                                .font(ShieldType.caption2Medium)
                                .foregroundColor(palette.subtleLabelColor)
                        }
                        ShieldTextField(placeholder: "America/Los_Angeles", text: $draftTZ.value, height: 34, palette: palette)
                        ShieldTimezonePicker(selectedTZ: $draftTZ.value, palette: palette)
                    }
                }
                .padding(14)
                .transition(.opacity)
            }
        }
        .background(shape.fill(palette.recessedTray.opacity(palette.isDark ? 0.38 : 0.45)))
        .clipShape(shape)
        .overlay(shape.strokeBorder(palette.cardBorder, lineWidth: 0.8))
    }

    private var footerRow: some View {
        HStack(spacing: 10) {
            if let prof = editing {
                if prof.is_primary {
                    HStack(spacing: 5) {
                        Image(systemName: "lock.shield")
                            .font(.system(size: 11, weight: .medium))
                        Text("主空间不可删除")
                            .font(ShieldType.captionRegular)
                    }
                    .foregroundColor(palette.subtleLabelColor)
                } else {
                    ShieldSecondaryButton(
                        title: "删除空间",
                        icon: "trash",
                        tone: .danger,
                        isEnabled: !isDetecting.value && !vm.isMutatingProfile,
                        height: 36,
                        palette: palette
                    ) {
                        errorState.value = nil
                        confirmingDelete.value.toggle()
                    }
                }
            }
            Spacer()
            ShieldGhostButton(title: "取消", isEnabled: !isDetecting.value, height: 36, palette: palette, action: dismissAnimated)
            ShieldPrimaryButton(
                title: isCreating ? "创建空间" : "保存修改",
                icon: "checkmark",
                isLoading: vm.isMutatingProfile,
                isEnabled: canProbe && !isDetecting.value,
                height: 36,
                palette: palette
            ) {
                saveSpace()
            }
        }
        .padding(.top, 2)
    }

    private func setSaveError(_ detail: String, title: String? = nil, retryTitle: String? = nil) {
        errorState.value = SheetError(
            title: title ?? (isCreating ? "暂不能创建" : "暂不能保存"),
            detail: detail,
            retryTitle: retryTitle
        )
    }

    private func measureExit() {
        guard canProbe, !isDetecting.value else { return }
        guard let port = parsedDraftPort else {
            setSaveError("请输入 1–65535 的本地代理端口，不能使用保护闸门端口。", title: "出口核验未通过")
            return
        }
        let node = effectiveNode
        let group = effectiveGroup
        if let node, group == nil || !availableNodes.contains(node) {
            setSaveError("所选节点已不可用，请刷新后重新选择节点或取消绑定。", title: "出口核验未通过")
            return
        }
        invalidateMeasurement()
        let gen = measureGen.value
        isDetecting.value = true
        Task { @MainActor in
            var requested = port
            if port != 0, isCreating, !portEdited.value, nodeSwitcher.liveListenPort == nil {
                requested = await mode.discoverPort(defaultPort: port, excluding: vm.gateStatus?.gate_port)
            }
            guard gen == measureGen.value else { return }
            guard canProbe, parsedDraftPort == port, requested != vm.gateStatus?.gate_port,
                  effectiveGroup == group, effectiveNode == node else { invalidateMeasurement(); return }
            if requested != port { draftPort.value = String(requested) }
            verify(port: requested, group: group, node: node, gen: gen)
        }
    }

    private func verify(port: Int, group: String?, node: String?, gen: UInt64) {
        SpaceTransition.shared.measure(port: port, group: group, node: node, editingID: editing?.id) { m in
            guard gen == measureGen.value else { return }
            isDetecting.value = false
            guard parsedDraftPort == port, effectiveGroup == group, effectiveNode == node else { return }
            guard let m else {
                errorState.value = SheetError(title: "出口核验未通过", detail: "出口核验失败，请确认代理软件运行正常", retryTitle: "重新检测")
                return
            }
            if m.ok && !m.exit_ip.isEmpty {
                guard let resolvedPort = SpaceExitMeasurementModel.verifiedPort(m.proxy_port, vpn: useVPN.value, excluding: vm.gateStatus?.gate_port) else {
                    setSaveError("核验返回的代理端口无效，请检查端口后重试。", title: "出口核验未通过")
                    return
                }
                if resolvedPort != port {
                    guard isCreating, !portEdited.value else {
                        showAdvanced.value = true
                        setSaveError("端口 \(port) 未通过核验。检测到可用端口 \(resolvedPort)，请确认后手动修改并重新检测。", title: "代理端口不一致")
                        return
                    }
                    draftPort.value = String(resolvedPort)
                }
                measuredBinding.value = (port: resolvedPort, group: group, node: node)
                measured.value = m
                if !m.detected_tz.isEmpty { draftTZ.value = m.detected_tz }
                if draftName.value.trimmingCharacters(in: .whitespaces).isEmpty, !m.city.isEmpty {
                    draftName.value = "空间 · \(m.city)"
                }
            } else {
                errorState.value = SheetError(title: "出口核验未通过", detail: m.message, retryTitle: "重新检测")
            }
        }
    }

    private func saveSpace() {
        let trimmedName = draftName.value.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmedName.isEmpty {
            setSaveError("请填写空间名称（例如：工作账号）")
            return
        }
        guard let port = parsedDraftPort else {
            setSaveError("请输入 1–65535 的本地代理端口，不能使用保护闸门端口。")
            return
        }
        let tz = draftTZ.value.trimmingCharacters(in: .whitespacesAndNewlines)
        if tz.isEmpty {
            setSaveError("请填写目标时区（例如 America/Los_Angeles）")
            return
        }
        if needsMeasure || effectiveNode.map({ !availableNodes.contains($0) }) == true {
            setSaveError("请先点击「检测出口」核验节点真实出口 IP，确认一致后再保存。", title: "需要先检测出口", retryTitle: "立即检测")
            return
        }
        let finalIP = currentMeasurement?.exit_ip
            ?? draftProfileIP.value.trimmingCharacters(in: .whitespacesAndNewlines)

        let binding = mode.updatedBinding(group: effectiveGroup, node: effectiveNode,
            clear: hasMihomo || port != editing?.proxy_port)
        vm.upsertProfile(
            id: editing?.id,
            name: trimmedName,
            color: draftColor.value,
            expectedIP: finalIP,
            proxyPort: port,
            targetTZ: tz,
            binding: binding
        ) { ok, msg in
            if ok {
                dismissAnimated()
            } else {
                setSaveError(msg)
            }
        }
    }
}
