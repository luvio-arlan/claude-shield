import SwiftUI

// MARK: - 身份空间 inside 「防护设置 → 出口与身份空间」 (no separate page any more)
// One place edits an identity's exit: the fields below always belong to the ACTIVE identity.
// Each space is shown like a phone's second space: its own icon, its own Claude login, its own
// exit. Entering one runs the single fail-closed transition (SpaceTransition) with auto-return.

extension ShieldDashboardView {
    private var profileColorTokens: [(String, String)] {
        [("jade", "翡翠"), ("violet", "紫罗兰"), ("indigo", "靛蓝"), ("amber", "琥珀"), ("teal", "青绿"), ("coral", "珊瑚"), ("slate", "钛灰")]
    }

    var activeIdentity: IdentityProfileModel? { vm.profileStore?.activeProfile }

    /// Space gallery + 「新建空间」 + delete confirmation + the create sheet.
    var identityStrip: some View {
        let profiles = vm.profileStore?.profiles ?? []
        let activeID = vm.profileStore?.active_profile_id
        return VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Text("身份空间")
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(inkPrimary)
                Text("每个空间都有独立的 Claude 登录、出口和图标，互不影响")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(subtleLabelColor)
                Spacer(minLength: 0)
            }

            LazyVGrid(columns: [GridItem(.adaptive(minimum: 200, maximum: 320), spacing: 12)], alignment: .leading, spacing: 12) {
                ForEach(profiles) { prof in
                    spaceCard(prof, active: prof.id == activeID)
                }
                newSpaceTile
            }

            if let deletingID = confirmingDeleteProfileID.value, let target = profiles.first(where: { $0.id == deletingID }) {
                confirmBar(
                    icon: "trash",
                    text: "删除「\(target.name)」？这个空间的 Claude 桌面版登录、Aegis 浏览器数据、终端配置和它的程序坞图标会一起清除，无法恢复。主力身份不受影响。",
                    confirmTitle: "删除",
                    tone: .danger
                ) {
                    confirmingDeleteProfileID.value = nil
                    vm.deleteProfile(id: target.id)
                }
            }

            if profileEditorOpen.value {
                newIdentityEditor
                    .transition(.opacity.combined(with: .scale(scale: 0.98, anchor: .top)))
            }
        }
        .animation(ShieldMotion.modalEase, value: profileEditorOpen.value)
        .animation(ShieldMotion.modalEase, value: confirmingDeleteProfileID.value)
        .animation(ShieldMotion.modalEase, value: profiles)
    }

    private func spaceSubtitle(_ prof: IdentityProfileModel) -> String {
        let node = prof.mihomo_node.map { " · \($0)" } ?? ""
        return "\(prof.cityName) · \(prof.expected_ip)\(node)"
    }

    private func verifiedText(_ prof: IdentityProfileModel) -> String? {
        guard let ts = spaceTransition.verifiedAt[prof.id] else { return nil }
        let mins = max(0, Int(Date().timeIntervalSince1970 - Double(ts)) / 60)
        if mins < 1 { return "刚刚核验通过" }
        if mins < 60 { return "\(mins) 分钟前核验通过" }
        if mins < 1440 { return "\(mins / 60) 小时前核验通过" }
        return "\(mins / 1440) 天前核验通过"
    }

    private func spaceCard(_ prof: IdentityProfileModel, active: Bool) -> some View {
        let accent = palette.profileColor(prof.color)
        let busy = spaceTransition.isBusy && spaceTransition.target?.id == prof.id
        return VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 12) {
                SpaceGlyph(colorToken: prof.color, name: prof.name, isPrimary: prof.is_primary, size: 46)
                VStack(alignment: .leading, spacing: 3) {
                    Text(prof.name)
                        .font(ShieldType.bodyMedium)
                        .foregroundColor(inkPrimary)
                        .lineLimit(1)
                    Text(spaceSubtitle(prof))
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(subtleLabelColor)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                Spacer(minLength: 0)
                spaceMenu(prof, active: active)
            }
            HStack(spacing: 8) {
                if active {
                    ShieldChip(text: "当前所在", icon: "checkmark.circle.fill", tone: .good, bold: true, palette: palette)
                } else if busy {
                    ProgressView().controlSize(.small)
                    Text("正在进入…").font(ShieldType.captionSemibold).foregroundColor(labelColor)
                } else if let v = verifiedText(prof) {
                    Text(v).font(ShieldType.caption2Medium).foregroundColor(subtleLabelColor)
                } else {
                    Text(prof.is_primary ? "你原来的账号" : "新空间，进入后重新登录 Claude")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(subtleLabelColor)
                }
                Spacer(minLength: 6)
                if active {
                    ShieldSecondaryButton(title: "打开 Claude", icon: "arrow.up.forward.app", height: 28, palette: palette) {
                        vm.launchClaudeSafe()
                    }
                } else {
                    ShieldSecondaryButton(title: "进入空间", icon: "arrow.right.circle", isEnabled: !spaceTransition.isBusy, height: 28, palette: palette) {
                        confirmingDeleteProfileID.value = nil
                        vm.switchProfile(id: prof.id)
                    }
                    .help("暂停访问 → 关闭当前空间的 Claude 与 Aegis → 切到这个空间的节点 → 核验出口后恢复；核验不通过会自动回到当前空间")
                }
            }
        }
        .padding(14)
        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(active ? accent.opacity(isDark ? 0.14 : 0.07) : palette.recessedTray))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(active ? accent.opacity(0.5) : cardBorder, lineWidth: active ? 1.4 : 0.8))
    }

    private func spaceMenu(_ prof: IdentityProfileModel, active: Bool) -> some View {
        Menu {
            Button(active ? "打开 Claude 桌面版" : "进入并打开 Claude 桌面版") {
                if active { vm.launchClaudeSafe() } else { vm.switchProfile(id: prof.id, then: .desktop) }
            }
            Button(active ? "打开 Aegis 浏览器" : "进入并打开 Aegis 浏览器") {
                if active { vm.openAegis() } else { vm.switchProfile(id: prof.id, then: .aegis) }
            }
            if !prof.is_primary {
                Divider()
                Button(SpaceLaunchers.isInDock(prof) ? "已在程序坞中" : "添加到程序坞") {
                    vm.showToast(SpaceLaunchers.addToDock(prof) ? "已把「\(SpaceLaunchers.displayName(prof))」放进程序坞，点它就能直接进入这个空间" : "图标还在生成，请稍后再试")
                }
                .disabled(SpaceLaunchers.isInDock(prof))
                Button("在访达中显示图标") { SpaceLaunchers.revealInFinder(prof) }
                Divider()
                // Deleting the space you're in would wipe a running Desktop's data: switch away first.
                Button(active ? "删除（请先进入其他空间）" : "删除这个空间…") {
                    profileEditorOpen.value = false
                    confirmingDeleteProfileID.value = prof.id
                }
                .disabled(active)
            }
        } label: {
            Image(systemName: "ellipsis")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(labelColor)
                .frame(width: 26, height: 22)
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
        .help("更多操作")
    }

    private var newSpaceTile: some View {
        Button(action: beginNewIdentity) {
            VStack(spacing: 6) {
                Image(systemName: "plus").font(.system(size: 18, weight: .semibold))
                Text("新建空间").font(ShieldType.captionSemibold)
                Text("给另一个 Claude 账号用").font(ShieldType.caption2Medium).foregroundColor(subtleLabelColor)
            }
            .foregroundColor(titaniumAccent)
            .frame(maxWidth: .infinity, minHeight: 104)
            .background(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(titaniumAccent.opacity(0.35), style: StrokeStyle(lineWidth: 1, dash: [4, 4])))
            .contentShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .help("新建独立身份空间：独立出口 IP、时区、Claude 桌面版登录、浏览器数据与终端配置")
    }

    private func confirmBar(icon: String, text: String, confirmTitle: String, tone: ShieldTone, onConfirm: @escaping () -> Void) -> some View {
        let c = palette.color(for: tone)
        return HStack(alignment: .center, spacing: 10) {
            Image(systemName: icon).font(.system(size: 13, weight: .semibold)).foregroundColor(c)
            Text(text)
                .font(ShieldType.captionMedium)
                .foregroundColor(inkPrimary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 8)
            ShieldGhostButton(title: "取消", palette: palette) {
                pendingSwitchProfileID.value = nil
                confirmingDeleteProfileID.value = nil
            }
            ShieldSecondaryButton(title: confirmTitle, tone: tone == .danger ? .danger : .neutral, height: 30, palette: palette, action: onConfirm)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(c.opacity(isDark ? 0.12 : 0.07)))
        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(c.opacity(0.25), lineWidth: 0.8))
    }

    /// 「切换到这个身份时自动选中的节点」 for the active identity (applies immediately).
    var nodeBindingRow: some View {
        let switcher = nodeSwitcher
        let active = activeIdentity
        let group = active?.mihomo_group ?? switcher.detectedGroup ?? switcher.preferredGroup
        let nodes = group.flatMap { switcher.groupNodes[$0] } ?? []
        return HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text("绑定代理节点（可选）")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(labelColor)
                Text("进入这个空间时，自动在代理软件里选中它，不用再手动切节点")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(subtleLabelColor)
            }
            Spacer(minLength: 10)
            Menu {
                Button("不绑定") { bindActive(group: "", node: "") }
                if !nodes.isEmpty { Divider() }
                ForEach(nodes, id: \.self) { n in
                    Button(n) { if let group { bindActive(group: group, node: n) } }
                }
            } label: {
                Text(active?.mihomo_node ?? (nodes.isEmpty ? "未连接代理软件" : "不绑定"))
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(inkPrimary)
                    .lineLimit(1)
            }
            .menuStyle(.borderlessButton)
            .fixedSize()
            .disabled(active == nil || (nodes.isEmpty && active?.mihomo_node == nil))
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(palette.recessedTray))
        .onAppear { switcher.refreshSelectorGroups() }
    }

    private func bindActive(group: String, node: String) {
        guard let p = activeIdentity else { return }
        vm.upsertProfile(id: p.id, name: p.name, color: p.color, expectedIP: p.expected_ip, proxyPort: p.proxy_port, targetTZ: p.target_tz, binding: (group, node))
    }

    private func beginNewIdentity() {
        pendingSwitchProfileID.value = nil
        confirmingDeleteProfileID.value = nil
        editingProfileID.value = nil
        draftProfileName.value = ""
        let used = Set((vm.profileStore?.profiles ?? []).map(\.color))
        draftProfileColor.value = profileColorTokens.map(\.0).first { !used.contains($0) } ?? "violet"
        // Never prefill the current exit: two identities on one exit IP link their accounts.
        draftProfileIP.value = ""
        draftProfileNode.value = nil
        profileMeasure.value = nil
        draftProfilePort.value = String(vm.snapshot.proxy_port)
        draftProfileTZ.value = vm.snapshot.target_tz
        profileEditorError.value = nil
        profileEditorOpen.value = true
        nodeSwitcher.refreshSelectorGroups()
    }

    private var draftGroup: String? {
        nodeSwitcher.detectedGroup ?? nodeSwitcher.preferredGroup ?? nodeSwitcher.selectorGroups.first
    }

    private var newIdentityEditor: some View {
        let nodes = draftGroup.flatMap { nodeSwitcher.groupNodes[$0] } ?? []
        let usedNodes = Set((vm.profileStore?.profiles ?? []).compactMap(\.mihomo_node))
        return VStack(alignment: .leading, spacing: 16) {
            HStack(alignment: .top, spacing: 14) {
                SpaceGlyph(colorToken: draftProfileColor.value, name: draftProfileName.value.isEmpty ? "新" : draftProfileName.value, isPrimary: false, size: 64)
                VStack(alignment: .leading, spacing: 3) {
                    Text("新建身份空间")
                        .font(ShieldType.bodyMedium)
                        .foregroundColor(inkPrimary)
                    Text("就像手机的分身空间：它会有自己的图标和独立的 Claude 登录，你原来的账号和数据不受影响。需要一个和现有空间不同的节点出口，否则两个账号会被关联。")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 10)
                ShieldCloseButton(helpText: "取消新建", palette: palette) { profileEditorOpen.value = false }
            }

            HStack(alignment: .top, spacing: 12) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("名称").font(ShieldType.captionSemibold).foregroundColor(labelColor)
                    ShieldTextField(placeholder: "例如：工作账号", text: $draftProfileName.value, isMonospaced: false, palette: palette)
                }
                VStack(alignment: .leading, spacing: 6) {
                    Text("颜色").font(ShieldType.captionSemibold).foregroundColor(labelColor)
                    HStack(spacing: 7) {
                        ForEach(profileColorTokens, id: \.0) { token, label in
                            let c = palette.profileColor(token)
                            let selected = draftProfileColor.value == token
                            Button(action: { draftProfileColor.value = token }) {
                                Circle().fill(c).frame(width: 20, height: 20)
                                    .overlay(Circle().strokeBorder(Color.white, lineWidth: selected ? 2 : 0).padding(3))
                                    .padding(2)
                                    .overlay(Circle().strokeBorder(selected ? c : Color.clear, lineWidth: 1.5))
                            }
                            .buttonStyle(.plain)
                            .help(label)
                        }
                    }
                    .frame(height: 38)
                }
            }

            VStack(alignment: .leading, spacing: 8) {
                Text("这个空间走哪个节点").font(ShieldType.captionSemibold).foregroundColor(labelColor)
                HStack(spacing: 10) {
                    if !nodes.isEmpty {
                        Menu {
                            ForEach(nodes, id: \.self) { n in
                                Button(usedNodes.contains(n) ? "\(n)（已被其他空间使用）" : n) {
                                    draftProfileNode.value = n
                                    profileMeasure.value = nil
                                    draftProfileIP.value = ""
                                }
                                .disabled(usedNodes.contains(n))
                            }
                        } label: {
                            Text(draftProfileNode.value ?? "选择节点…")
                                .font(ShieldType.captionSemibold)
                                .foregroundColor(inkPrimary)
                                .lineLimit(1)
                                .frame(minWidth: 180, alignment: .leading)
                        }
                        .menuStyle(.borderlessButton)
                        .padding(.horizontal, 12)
                        .frame(height: 36)
                        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.recessedTray))
                    } else {
                        Text("没有连上代理软件的节点列表。可以在代理软件里先切到新节点再检测，或填写这个空间专用的本地端口")
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(subtleLabelColor)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 6)
                    Text("本地端口").font(ShieldType.caption2Medium).foregroundColor(subtleLabelColor)
                    ShieldTextField(placeholder: "7897", text: $draftProfilePort.value, palette: palette).frame(width: 90)
                    ShieldSecondaryButton(title: profileDetecting.value ? "检测中…" : "检测出口", icon: "antenna.radiowaves.left.and.right", isLoading: profileDetecting.value, height: 34, palette: palette) {
                        measureDraftExit()
                    }
                }
                if let m = profileMeasure.value, m.ok {
                    HStack(spacing: 8) {
                        Image(systemName: "checkmark.seal.fill").foregroundColor(safeGreen)
                        Text("出口 \(m.exit_ip) · \(m.country_code)\(m.city.isEmpty ? "" : " · \(m.city)")\(m.isp.isEmpty ? "" : " · \(m.isp)")")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(inkPrimary)
                            .lineLimit(1)
                        Spacer()
                        Text("已实际连通核验").font(ShieldType.caption2Medium).foregroundColor(safeGreen)
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 9)
                    .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(safeGreen.opacity(isDark ? 0.12 : 0.07)))
                } else {
                    Text(draftProfileNode.value != nil ? "检测时 Claude 会暂停几秒：Shield 临时切到这个节点测出真实出口，再切回原节点并核验后恢复" : "Shield 会实际连一次这个节点，确认出口真实可用后才能创建")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(subtleLabelColor)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }

            VStack(alignment: .leading, spacing: 8) {
                Text("时区（检测后自动匹配出口所在城市）").font(ShieldType.captionSemibold).foregroundColor(labelColor)
                ShieldTimezonePicker(selectedTZ: $draftProfileTZ.value, palette: palette)
            }

            if let err = profileEditorError.value {
                ShieldAnnouncementBanner(icon: "exclamationmark.triangle.fill", title: "还不能创建", detail: err, tone: .warn, palette: palette)
            }

            HStack {
                Text("创建后会生成「Claude · 名称」图标，可放进程序坞，点它就进入这个空间")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(subtleLabelColor)
                Spacer()
                ShieldPrimaryButton(title: "创建空间", icon: "checkmark", isLoading: vm.isMutatingProfile, height: 34, palette: palette) {
                    saveNewIdentity()
                }
            }
        }
        .padding(16)
        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(palette.recessedTray.opacity(0.6)))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.profileColor(draftProfileColor.value).opacity(0.35), lineWidth: 0.9))
    }

    private func measureDraftExit() {
        guard !profileDetecting.value else { return }
        guard let port = Int(draftProfilePort.value.trimmingCharacters(in: .whitespacesAndNewlines)), (1...65535).contains(port) else {
            profileEditorError.value = "请输入有效的本地代理端口（1–65535）"
            return
        }
        profileEditorError.value = nil
        profileDetecting.value = true
        let node = draftProfileNode.value
        SpaceTransition.shared.measure(port: port, group: node == nil ? nil : draftGroup, node: node, editingID: nil) { m in
            profileDetecting.value = false
            guard let m else {
                profileEditorError.value = "检测失败，请稍后再试"
                return
            }
            if m.ok {
                profileMeasure.value = m
                draftProfileIP.value = m.exit_ip
                if !m.detected_tz.isEmpty { draftProfileTZ.value = m.detected_tz }
                if draftProfileName.value.trimmingCharacters(in: .whitespaces).isEmpty, !m.city.isEmpty {
                    draftProfileName.value = "空间 · \(m.city)"
                }
            } else {
                profileMeasure.value = nil
                profileEditorError.value = m.message
            }
        }
    }

    private func saveNewIdentity() {
        if draftProfileName.value.trimmingCharacters(in: .whitespaces).isEmpty {
            profileEditorError.value = "给这个空间起个名字，方便区分（例如「工作账号」）"
            return
        }
        guard let m = profileMeasure.value, m.ok, !m.exit_ip.isEmpty else {
            profileEditorError.value = "请先点「检测出口」：Shield 要实际连一次这个节点，确认出口真实可用，才能创建空间"
            return
        }
        let binding: (group: String, node: String)? = draftProfileNode.value.flatMap { n in draftGroup.map { ($0, n) } }
        vm.upsertProfile(id: nil, name: draftProfileName.value, color: draftProfileColor.value, expectedIP: m.exit_ip, proxyPort: m.proxy_port, targetTZ: draftProfileTZ.value, binding: binding) { ok, msg in
            if ok {
                profileEditorOpen.value = false
                profileEditorError.value = nil
                profileMeasure.value = nil
            } else {
                profileEditorError.value = msg
            }
        }
    }
}
