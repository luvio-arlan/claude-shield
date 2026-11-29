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

struct SpaceEditorSheet: View {
    let mode: SpaceEditorMode
    @ObservedObject var vm: ShieldViewModel
    @ObservedObject var nodeSwitcher: MihomoNodeSwitcher
    let palette: ShieldPalette
    let onClose: () -> Void

    private static let colorTokens: [(String, String)] = [
        ("jade", "翡翠"), ("violet", "紫罗兰"), ("indigo", "靛蓝"),
        ("amber", "琥珀"), ("teal", "青绿"), ("coral", "珊瑚"), ("slate", "钛灰")
    ]

    @StateObject private var draftName: LocalState<String>
    @StateObject private var draftColor: LocalState<String>
    @StateObject private var draftGroup: LocalState<String?>
    @StateObject private var draftNode: LocalState<String?>
    @StateObject private var draftProfileIP: LocalState<String>
    @StateObject private var draftPort: LocalState<String>
    @StateObject private var draftTZ: LocalState<String>
    @StateObject private var measured = LocalState<SpaceExitMeasurementModel?>(nil)
    @StateObject private var isDetecting = LocalState(false)
    @StateObject private var showAdvanced = LocalState(false)
    @StateObject private var errorMessage = LocalState<String?>(nil)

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
            // Never prefill the active exit IP on creation: two spaces on one IP link their accounts.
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

    private var usedNodesByOthers: Set<String> {
        let others = (vm.profileStore?.profiles ?? []).filter { $0.id != editing?.id }
        return Set(others.compactMap(\.mihomo_node))
    }

    /// True whenever the exit IP has not yet been measured for the current node/port selection.
    private var parsedDraftPort: Int? {
        Int(draftPort.value.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    private var needsMeasure: Bool {
        if let m = measured.value, m.ok, m.proxy_port == parsedDraftPort { return false }
        guard let prof = editing else { return true }
        let nodeChanged = draftNode.value != nil && draftNode.value != prof.mihomo_node
        let portChanged = parsedDraftPort != prof.proxy_port
        let ipMissing = prof.expected_ip.isEmpty || prof.expected_ip == "未配置"
        return nodeChanged || portChanged || ipMissing
    }

    private var currentCityLabel: String {
        draftTZ.value.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") } ?? draftTZ.value
    }

    var body: some View {
        GeometryReader { geo in
            ZStack {
                Color.black.opacity(palette.isDark ? 0.48 : 0.28)
                    .ignoresSafeArea()

                if ShieldSnapshot.isRendering {
                    editorCard
                } else {
                    ScrollView(.vertical, showsIndicators: false) {
                        editorCard
                    }
                    .frame(maxHeight: min(640, geo.size.height - 56))
                    .fixedSize(horizontal: true, vertical: false)
                }
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
        .onAppear {
            nodeSwitcher.refreshSelectorGroups()
        }
        .onChange(of: draftPort.value) { _ in
            if let m = measured.value, m.proxy_port != parsedDraftPort {
                measured.value = nil
            }
        }
    }

    private var editorCard: some View {
        VStack(alignment: .leading, spacing: 20) {
            headerRow
            nameAndColorSection
            exitSection
            advancedDisclosure

            if let err = errorMessage.value {
                ShieldAnnouncementBanner(
                    icon: "exclamationmark.triangle.fill",
                    title: isCreating ? "暂不能创建" : "暂不能保存",
                    detail: err,
                    tone: .warn,
                    palette: palette
                )
            }

            footerRow
        }
        .padding(24)
        .frame(width: 528)
        .background(
            RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous)
                .fill(palette.cardSurface)
                .shadow(color: Color.black.opacity(palette.isDark ? 0.42 : 0.18), radius: 28, y: 12)
        )
        .overlay(
            RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.9)
        )
        .animation(ShieldMotion.modalEase, value: showAdvanced.value)
        .animation(ShieldMotion.modalEase, value: measured.value)
        .animation(ShieldMotion.modalEase, value: errorMessage.value)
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
                Text(isCreating ? "独立登录、独立出口 IP 与时区" : "修改名称、颜色或重新绑定出口节点")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
            }
            Spacer()
            ShieldCloseButton(helpText: "关闭", palette: palette) {
                guard !isDetecting.value else { return }
                onClose()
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
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .center) {
                Text(availableNodes.isEmpty ? "代理出口" : "出口节点")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.labelColor)
                Spacer()
                if nodeSwitcher.selectorGroups.count > 1, let g = resolvedGroup {
                    Menu {
                        ForEach(nodeSwitcher.selectorGroups, id: \.self) { groupName in
                            Button(groupName) {
                                draftGroup.value = groupName
                                if let cur = draftNode.value, !(nodeSwitcher.groupNodes[groupName] ?? []).contains(cur) {
                                    draftNode.value = nil
                                    measured.value = nil
                                }
                            }
                        }
                    } label: {
                        HStack(spacing: 4) {
                            Text("策略组：\(g)")
                                .font(ShieldType.caption2Medium)
                                .foregroundColor(palette.subtleLabelColor)
                            Image(systemName: "chevron.down")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundColor(palette.subtleLabelColor)
                        }
                    }
                    .menuStyle(.borderlessButton)
                    .fixedSize()
                }
            }

            HStack(spacing: 10) {
                if !availableNodes.isEmpty {
                    Menu {
                        ForEach(availableNodes, id: \.self) { node in
                            let taken = usedNodesByOthers.contains(node)
                            Button(taken ? "\(node)（已被其他空间使用）" : node) {
                                draftNode.value = node
                                measured.value = nil
                                errorMessage.value = nil
                                if isCreating { draftProfileIP.value = "" }
                            }
                            .disabled(taken)
                        }
                        Divider()
                        Button("不绑定节点（手动切换代理）") {
                            draftNode.value = nil
                            measured.value = nil
                            errorMessage.value = nil
                        }
                    } label: {
                        HStack(spacing: 8) {
                            Image(systemName: "arrow.triangle.branch")
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundColor(draftNode.value != nil ? palette.titaniumAccent : palette.subtleLabelColor)
                            Text(draftNode.value ?? (isCreating ? "选择代理节点…" : "未绑定（跟随当前代理）"))
                                .font(ShieldType.body2Medium)
                                .foregroundColor(draftNode.value != nil ? palette.inkPrimary : palette.labelColor)
                                .lineLimit(1)
                            Spacer(minLength: 4)
                            Image(systemName: "chevron.up.chevron.down")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundColor(palette.subtleLabelColor)
                        }
                        .padding(.horizontal, 12)
                        .frame(maxWidth: .infinity)
                        .frame(height: 36)
                        .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(palette.inputSurface))
                        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.9))
                    }
                    .menuStyle(.borderlessButton)
                } else {
                    HStack(spacing: 8) {
                        Text("端口")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(palette.subtleLabelColor)
                        ShieldTextField(placeholder: "7897", text: $draftPort.value, height: 36, palette: palette)
                            .frame(width: 100)
                        Spacer(minLength: 0)
                    }
                }

                ShieldSecondaryButton(
                    title: isDetecting.value ? "核验中…" : "检测出口",
                    icon: "antenna.radiowaves.left.and.right",
                    isLoading: isDetecting.value,
                    height: 36,
                    palette: palette
                ) {
                    measureExit()
                }
            }

            exitVerificationStrip
        }
    }

    @ViewBuilder
    private var exitVerificationStrip: some View {
        if let m = measured.value, m.ok, m.proxy_port == parsedDraftPort {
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
                Text("点击「检测出口」核验真实 IP 并自动匹配时区")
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
                    if !availableNodes.isEmpty {
                        HStack(spacing: 12) {
                            Text("本地代理端口")
                                .font(ShieldType.captionSemibold)
                                .foregroundColor(palette.labelColor)
                            Spacer()
                            ShieldTextField(placeholder: "7897", text: $draftPort.value, height: 34, palette: palette)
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
            ShieldGhostButton(title: "取消", isEnabled: !isDetecting.value, palette: palette, action: onClose)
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

    private func measureExit() {
        guard !isDetecting.value else { return }
        guard let port = Int(draftPort.value.trimmingCharacters(in: .whitespacesAndNewlines)), (1...65535).contains(port) else {
            errorMessage.value = "请输入有效的本地代理端口（1–65535）"
            return
        }
        errorMessage.value = nil
        isDetecting.value = true
        let node = draftNode.value
        let group = node == nil ? nil : (resolvedGroup ?? draftGroup.value)
        SpaceTransition.shared.measure(port: port, group: group, node: node, editingID: editing?.id) { m in
            isDetecting.value = false
            guard let m else {
                errorMessage.value = "出口核验失败，请确认代理软件运行正常"
                return
            }
            if m.ok {
                measured.value = m
                draftProfileIP.value = m.exit_ip
                if !m.detected_tz.isEmpty { draftTZ.value = m.detected_tz }
                if draftName.value.trimmingCharacters(in: .whitespaces).isEmpty, !m.city.isEmpty {
                    draftName.value = "空间 · \(m.city)"
                }
            } else {
                measured.value = nil
                errorMessage.value = m.message
            }
        }
    }

    private func saveSpace() {
        let trimmedName = draftName.value.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmedName.isEmpty {
            errorMessage.value = "请填写空间名称（例如：工作账号）"
            return
        }
        guard let port = Int(draftPort.value.trimmingCharacters(in: .whitespacesAndNewlines)), (1...65535).contains(port) else {
            errorMessage.value = "请输入有效的本地代理端口（1–65535）"
            return
        }
        let tz = draftTZ.value.trimmingCharacters(in: .whitespacesAndNewlines)
        if tz.isEmpty {
            errorMessage.value = "请填写目标时区（例如 America/Los_Angeles）"
            return
        }
        if needsMeasure {
            errorMessage.value = "请先点击「检测出口」核验节点真实出口 IP"
            return
        }
        let finalIP = (measured.value?.proxy_port == port ? measured.value?.exit_ip : nil)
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
                onClose()
            } else {
                errorMessage.value = msg
            }
        }
    }
}
