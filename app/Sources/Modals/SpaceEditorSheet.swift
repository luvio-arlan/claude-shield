import SwiftUI

// MARK: - Unified Space Create / Edit Modal Sheet (BoardUI Craft)
// One calm flow for creating a new 身份空间 or editing any existing space (name, color, exit node,
// port, timezone). Proxy node selection and exit measurement are unified so a space's bound node,
// exit IP and timezone can never contradict each other.

enum SpaceEditorMode: Equatable {
    case create
    case edit(IdentityProfileModel)

    var editingProfile: IdentityProfileModel? {
        if case .edit(let p) = self { return p }
        return nil
    }
}

private struct SpaceEditorTopChromeKey: PreferenceKey {
    static var defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}

private struct SpaceEditorBodyHeightKey: PreferenceKey {
    static var defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}

private struct SpaceEditorBottomChromeKey: PreferenceKey {
    static var defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) { value = max(value, nextValue()) }
}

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
    @StateObject private var topChromeHeight = LocalState<CGFloat>(0)
    @StateObject private var bodyContentHeight = LocalState<CGFloat>(0)
    @StateObject private var bottomChromeHeight = LocalState<CGFloat>(0)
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

        if let prof = mode.editingProfile {
            _draftName = StateObject(wrappedValue: LocalState(prof.name))
            _draftColor = StateObject(wrappedValue: LocalState(prof.color))
            _draftGroup = StateObject(wrappedValue: LocalState(prof.mihomo_group))
            _draftNode = StateObject(wrappedValue: LocalState(prof.mihomo_node))
            _draftProfileIP = StateObject(wrappedValue: LocalState(prof.expected_ip))
            _draftPort = StateObject(wrappedValue: LocalState(String(prof.proxy_port)))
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
            _draftPort = StateObject(wrappedValue: LocalState(String(vm.snapshot.proxy_port)))
            _draftTZ = StateObject(wrappedValue: LocalState(vm.snapshot.target_tz))
        }
    }

    private var editing: IdentityProfileModel? { mode.editingProfile }
    private var isCreating: Bool { editing == nil }

    private var resolvedGroup: String? {
        if let g = draftGroup.value, nodeSwitcher.groupNodes[g] != nil { return g }
        if let d = nodeSwitcher.detectedGroup, nodeSwitcher.groupNodes[d] != nil { return d }
        if let p = nodeSwitcher.preferredGroup, nodeSwitcher.groupNodes[p] != nil { return p }
        return nodeSwitcher.selectorGroups.first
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
        Int(draftPort.value.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    private var needsMeasure: Bool {
        if currentMeasurement != nil { return false }
        guard let prof = editing else { return true }
        let nodeChanged = draftNode.value != prof.mihomo_node
        let groupChanged = draftNode.value != nil && (resolvedGroup ?? draftGroup.value) != prof.mihomo_group
        let portChanged = parsedDraftPort != prof.proxy_port
        let ipMissing = prof.expected_ip.isEmpty || prof.expected_ip == "未配置"
        return nodeChanged || groupChanged || portChanged || ipMissing
    }

    private var currentMeasurement: SpaceExitMeasurementModel? {
        guard let port = parsedDraftPort, let target = measuredBinding.value,
              target == (port, resolvedGroup, draftNode.value),
              let m = measured.value, m.ok, m.proxy_port == port, !m.exit_ip.isEmpty else { return nil }
        return m
    }

    private var portBinding: Binding<String> {
        Binding(get: { draftPort.value }, set: { port in
            guard port != draftPort.value else { return }
            draftPort.value = port
            invalidateMeasurement()
        })
    }

    private func invalidateMeasurement() {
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

                editorCard(availableHeight: geo.size.height)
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
            nodeSwitcher.refreshSelectorGroups()
            guard !ShieldSnapshot.isRendering, !presented.value else { return }
            ShieldSoundEngine.shared.play(.sheetOpen)
            DispatchQueue.main.async {
                presented.value = true
            }
        }
        .onChange(of: resolvedGroup) { nextGroup in
            // Only invalidate if the user bound a node to a specific group that actually changed away.
            if !isDetecting.value, draftNode.value != nil,
               let measuredGrp = measuredBinding.value?.group,
               measuredGrp != nextGroup {
                invalidateMeasurement()
            }
        }
    }

    private func heightReader<K: PreferenceKey>(_ key: K.Type) -> some View where K.Value == CGFloat {
        GeometryReader { proxy in
            Color.clear.preference(key: key, value: proxy.size.height)
        }
    }

    private var formBody: some View {
        VStack(alignment: .leading, spacing: 18) {
            nameAndColorSection
            exitSection
            advancedDisclosure
        }
    }

    private func editorCard(availableHeight: CGFloat) -> some View {
        let maxCardHeight = max(360, availableHeight - 48)
        let measuredChrome = topChromeHeight.value + bottomChromeHeight.value
        let reservedChrome = measuredChrome > 0 ? measuredChrome : 164
        let maxBodyHeight = max(140, maxCardHeight - reservedChrome)
        let isOverflowing = bodyContentHeight.value > maxBodyHeight + 1

        return VStack(alignment: .leading, spacing: 0) {
            headerRow
                .padding(.horizontal, 24)
                .padding(.top, 24)
                .padding(.bottom, 16)
                .background(heightReader(SpaceEditorTopChromeKey.self))

            if ShieldSnapshot.isRendering {
                formBody
                    .padding(.horizontal, 24)
                    .padding(.bottom, 16)
            } else {
                ScrollView(.vertical, showsIndicators: isOverflowing) {
                    formBody
                        .padding(.horizontal, 24)
                        .padding(.top, 2)
                        .padding(.bottom, 14)
                        .background(heightReader(SpaceEditorBodyHeightKey.self))
                }
                .frame(height: bodyContentHeight.value > 0 ? min(bodyContentHeight.value, maxBodyHeight) : nil)
                .frame(maxHeight: maxBodyHeight)
            }

            bottomChrome(showTopDivider: isOverflowing)
                .background(heightReader(SpaceEditorBottomChromeKey.self))
        }
        .frame(width: 552)
        .shieldModalSheetSurface(radius: ShieldRadius.sheet, shadowRadius: 28, shadowY: 12, palette: palette)
        .onPreferenceChange(SpaceEditorTopChromeKey.self) { h in
            if abs(h - topChromeHeight.value) > 0.5 { topChromeHeight.value = h }
        }
        .onPreferenceChange(SpaceEditorBodyHeightKey.self) { h in
            if abs(h - bodyContentHeight.value) > 0.5 { bodyContentHeight.value = h }
        }
        .onPreferenceChange(SpaceEditorBottomChromeKey.self) { h in
            if abs(h - bottomChromeHeight.value) > 0.5 { bottomChromeHeight.value = h }
        }
        .animation(ShieldMotion.modalEase, value: showAdvanced.value)
        .animation(ShieldMotion.modalEase, value: measured.value)
        .animation(ShieldMotion.modalEase, value: errorState.value)
    }

    private func bottomChrome(showTopDivider: Bool) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Rectangle()
                .fill(palette.dividerColor)
                .frame(height: 1)
                .opacity(showTopDivider ? 1 : 0)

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
                .padding(.bottom, 22)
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
            VStack(alignment: .leading, spacing: 2) {
                Text(isCreating ? "新建身份空间" : "编辑身份空间")
                    .font(ShieldType.title3)
                    .foregroundColor(palette.inkPrimary)
                Text(isCreating ? "独立保存登录与容器；支持独立或共用干净出口" : "修改名称、颜色或重新绑定出口节点")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
            }
            Spacer()
            ShieldCloseButton(helpText: "关闭", palette: palette) {
                guard !isDetecting.value else { return }
                dismissAnimated()
            }
            .disabled(isDetecting.value)
            .keyboardShortcut(.cancelAction)
        }
    }

    private var nameAndColorSection: some View {
        HStack(alignment: .top, spacing: 16) {
            VStack(alignment: .leading, spacing: 6) {
                Text("空间名称")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.labelColor)
                ShieldTextField(
                    placeholder: "例如：工作账号",
                    text: $draftName.value,
                    isMonospaced: false,
                    height: 36,
                    palette: palette
                )
            }

            VStack(alignment: .leading, spacing: 6) {
                Text("标识颜色")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.labelColor)
                HStack(spacing: 7) {
                    ForEach(Self.colorTokens, id: \.0) { token, label in
                        let c = palette.profileColor(token)
                        let selected = draftColor.value == token
                        Button {
                            draftColor.value = token
                        } label: {
                            Circle()
                                .fill(c)
                                .frame(width: 20, height: 20)
                                .overlay(Circle().strokeBorder(Color.white, lineWidth: selected ? 2 : 0).padding(3))
                                .padding(2)
                                .overlay(Circle().strokeBorder(selected ? c : Color.clear, lineWidth: 1.5))
                        }
                        .buttonStyle(.plain)
                        .help(label)
                    }
                }
                .frame(height: 36)
            }
        }
    }

    private var exitSection: some View {
        let hasMihomo = !nodeSwitcher.selectorGroups.isEmpty
        return VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .center) {
                Text(hasMihomo ? "出口节点" : "代理出口")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.labelColor)
                Spacer()
                if hasMihomo, let g = resolvedGroup {
                    Text("策略组 · \(g) · \(availableNodes.count) 个可用节点")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                }
            }

            HStack(spacing: 10) {
                if hasMihomo {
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
                    HStack(spacing: 8) {
                        Text("端口")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(palette.subtleLabelColor)
                        ShieldTextField(placeholder: "7897", text: portBinding, height: 40, palette: palette)
                            .frame(width: 110)
                        Spacer(minLength: 0)
                    }
                }

                ShieldSecondaryButton(
                    title: isDetecting.value ? "核验中…" : "检测出口",
                    icon: "antenna.radiowaves.left.and.right",
                    tone: needsMeasure && draftNode.value != nil ? .good : .neutral,
                    isLoading: isDetecting.value,
                    height: 40,
                    palette: palette
                ) {
                    measureExit()
                }
            }

            exitVerificationStrip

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

    @ViewBuilder
    private var exitVerificationStrip: some View {
        if let m = currentMeasurement {
            let place = [m.country_code, m.city].filter { !$0.isEmpty }.joined(separator: " · ")
            HStack(spacing: 8) {
                Image(systemName: "checkmark.seal.fill")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(palette.safeGreen)
                Text(m.exit_ip)
                    .font(ShieldType.monoCaption)
                    .foregroundColor(palette.inkPrimary)
                if !place.isEmpty {
                    Text("· \(place)")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.labelColor)
                        .lineLimit(1)
                }
                Spacer(minLength: 6)
                Text("已核验")
                    .font(ShieldType.caption2Semibold)
                    .foregroundColor(palette.safeGreen)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 9)
            .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(palette.safeGreen.opacity(palette.isDark ? 0.14 : 0.08)))
            .overlay(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).strokeBorder(palette.safeGreen.opacity(0.24), lineWidth: 0.75))
        } else if let prof = editing, !needsMeasure {
            HStack(spacing: 8) {
                Circle()
                    .fill(palette.safeGreen)
                    .frame(width: 7, height: 7)
                Text(prof.expected_ip)
                    .font(ShieldType.monoCaption)
                    .foregroundColor(palette.inkPrimary)
                Text("· \(currentCityLabel)")
                    .font(ShieldType.captionMedium)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
                Spacer(minLength: 6)
                Text("当前出口")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 9)
            .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(palette.recessedTray))
        } else if isDetecting.value {
            HStack(spacing: 8) {
                ProgressView().controlSize(.mini)
                Text("正在连通节点核验真实出口，期间会短暂暂停 Claude 访问…")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 9)
            .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(palette.recessedTray))
        } else {
            HStack(spacing: 7) {
                Image(systemName: "info.circle")
                    .font(.system(size: 12, weight: .medium))
                    .foregroundColor(palette.subtleLabelColor)
                Text("点击「检测出口」核验真实 IP 并自动匹配时区（支持共用当前干净节点）")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 2)
        }
    }

    private var advancedDisclosure: some View {
        VStack(alignment: .leading, spacing: 12) {
            Button {
                showAdvanced.value.toggle()
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: showAdvanced.value ? "chevron.down" : "chevron.right")
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundColor(palette.subtleLabelColor)
                        .frame(width: 12)
                    Text("高级设置")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.labelColor)
                    Spacer()
                    Text(":\(draftPort.value) · \(currentCityLabel) · en-US")
                        .font(ShieldType.monoCaption)
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 9)
                .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(palette.recessedTray.opacity(0.7)))
                .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous))
            }
            .buttonStyle(.plain)

            if showAdvanced.value {
                VStack(alignment: .leading, spacing: 12) {
                    if !nodeSwitcher.selectorGroups.isEmpty {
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
                .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray.opacity(0.45)))
                .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.7))
                .transition(.opacity.combined(with: .scale(scale: 0.99, anchor: .top)))
            }
        }
    }

    private var footerRow: some View {
        HStack(spacing: 10) {
            Spacer()
            ShieldGhostButton(title: "取消", isEnabled: !isDetecting.value, palette: palette, action: dismissAnimated)
            ShieldPrimaryButton(
                title: isCreating ? "创建空间" : "保存修改",
                icon: "checkmark",
                isLoading: vm.isMutatingProfile,
                isEnabled: !isDetecting.value,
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
        guard !isDetecting.value else { return }
        guard let port = parsedDraftPort, (1...65535).contains(port) else {
            errorState.value = SheetError(title: "出口核验未通过", detail: "请输入有效的本地代理端口（1–65535）", retryTitle: nil)
            return
        }
        let node = draftNode.value
        let target = (port: port, group: resolvedGroup, node: node)
        let group = node == nil ? nil : (target.group ?? draftGroup.value)
        guard node == nil || (node?.isEmpty == false && group?.isEmpty == false) else {
            errorState.value = SheetError(title: "出口核验未通过", detail: "无法确认所选节点的策略组，请刷新节点列表后重试", retryTitle: nil)
            return
        }
        invalidateMeasurement()
        let gen = measureGen.value
        errorState.value = nil
        isDetecting.value = true
        SpaceTransition.shared.measure(port: port, group: group, node: node, editingID: editing?.id) { m in
            guard gen == measureGen.value else { return }
            isDetecting.value = false
            guard parsedDraftPort == port, resolvedGroup == target.group, draftNode.value == node else { return }
            guard let m, m.proxy_port == port else {
                errorState.value = SheetError(title: "出口核验未通过", detail: "出口核验失败，请确认代理软件运行正常", retryTitle: "重新检测")
                return
            }
            if m.ok && !m.exit_ip.isEmpty {
                measuredBinding.value = target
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
        guard let port = parsedDraftPort, (1...65535).contains(port) else {
            setSaveError("请输入有效的本地代理端口（1–65535）")
            return
        }
        let tz = draftTZ.value.trimmingCharacters(in: .whitespacesAndNewlines)
        if tz.isEmpty {
            setSaveError("请填写目标时区（例如 America/Los_Angeles）")
            return
        }
        if needsMeasure {
            setSaveError("请先点击「检测出口」核验节点真实出口 IP，确认一致后再保存。", title: "需要先检测出口", retryTitle: "立即检测")
            return
        }
        let finalIP = currentMeasurement?.exit_ip
            ?? draftProfileIP.value.trimmingCharacters(in: .whitespacesAndNewlines)
        let finalPort = port

        let binding: (group: String, node: String)? = {
            if let node = draftNode.value, !node.isEmpty {
                if let g = resolvedGroup ?? draftGroup.value, !g.isEmpty {
                    if editing?.mihomo_node == node && editing?.mihomo_group == g { return nil }
                    return (g, node)
                }
                // Mihomo selector catalog not loaded yet while keeping an existing bound node: preserve binding.
                return nil
            }
            if editing?.mihomo_node != nil {
                return ("", "")
            }
            return nil
        }()

        vm.upsertProfile(
            id: editing?.id,
            name: trimmedName,
            color: draftColor.value,
            expectedIP: finalIP,
            proxyPort: finalPort,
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
