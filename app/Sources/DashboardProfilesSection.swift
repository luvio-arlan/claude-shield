import SwiftUI

// MARK: - 身份空间 inside 「防护设置 → 出口与身份空间」 (no separate page any more)
// One place edits an identity's exit: the fields below always belong to the ACTIVE identity.
// Progressive: a single-identity user only sees one chip and a quiet 「+ 新增身份」.

extension ShieldDashboardView {
    private var profileColorTokens: [(String, String)] {
        [("jade", "翡翠"), ("indigo", "靛蓝"), ("amber", "琥珀"), ("teal", "青绿"), ("coral", "珊瑚"), ("slate", "钛灰")]
    }

    var activeIdentity: IdentityProfileModel? { vm.profileStore?.activeProfile }

    /// Chips for every identity + add button + inline switch / delete confirmations.
    var identityStrip: some View {
        let profiles = vm.profileStore?.profiles ?? []
        let activeID = vm.profileStore?.active_profile_id
        return VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Text("当前身份")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(labelColor)
                ForEach(profiles) { prof in
                    identityChip(prof, active: prof.id == activeID)
                }
                Button(action: beginNewIdentity) {
                    HStack(spacing: 4) {
                        Image(systemName: "plus").font(.system(size: 11, weight: .bold))
                        Text("新增身份").font(ShieldType.captionSemibold)
                    }
                    .foregroundColor(titaniumAccent)
                    .padding(.horizontal, 10)
                    .frame(height: 28)
                    .background(Capsule().strokeBorder(titaniumAccent.opacity(0.35), style: StrokeStyle(lineWidth: 1, dash: [3, 3])))
                }
                .buttonStyle(ShieldTonalPressStyle())
                .help("为另一个 Claude 账号新增独立身份：独立出口 IP、时区、浏览器数据与终端配置")
                Spacer(minLength: 0)
            }

            if let pendingID = pendingSwitchProfileID.value, let target = profiles.first(where: { $0.id == pendingID }) {
                confirmBar(
                    icon: "arrow.left.arrow.right",
                    text: target.mihomo_node != nil
                        ? "切换到「\(target.name)」？会先暂停 Claude 访问，自动把代理切到节点「\(target.mihomo_node ?? "")」，出口核验通过后恢复。"
                        : "切换到「\(target.name)」？会先暂停 Claude 访问。切换后请在代理软件里选中出口为 \(target.expected_ip) 的节点，核验通过后自动恢复。",
                    confirmTitle: "切换",
                    tone: .info
                ) {
                    pendingSwitchProfileID.value = nil
                    vm.switchProfile(id: target.id)
                }
            }

            if let deletingID = confirmingDeleteProfileID.value, let target = profiles.first(where: { $0.id == deletingID }) {
                confirmBar(
                    icon: "trash",
                    text: "删除「\(target.name)」？它的浏览器登录状态和终端配置会一起清除，无法恢复。",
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
        .animation(ShieldMotion.modalEase, value: pendingSwitchProfileID.value)
        .animation(ShieldMotion.modalEase, value: confirmingDeleteProfileID.value)
    }

    private func identityChip(_ prof: IdentityProfileModel, active: Bool) -> some View {
        let accent = palette.profileColor(prof.color)
        return Button(action: {
            guard !active, !vm.isMutatingProfile else { return }
            confirmingDeleteProfileID.value = nil
            pendingSwitchProfileID.value = prof.id
        }) {
            HStack(spacing: 6) {
                Circle().fill(accent).frame(width: 8, height: 8)
                Text(prof.name).font(ShieldType.captionSemibold).lineLimit(1)
                if active && vm.isMutatingProfile { ProgressView().controlSize(.mini) }
            }
            .foregroundColor(active ? inkPrimary : labelColor)
            .padding(.horizontal, 11)
            .frame(height: 28)
            .background(Capsule().fill(active ? accent.opacity(isDark ? 0.22 : 0.13) : palette.recessedTray))
            .overlay(Capsule().strokeBorder(active ? accent.opacity(0.45) : Color.clear, lineWidth: 1))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .help(active ? "正在使用：\(prof.expected_ip) · \(prof.target_tz)" : "切换到这个身份（\(prof.expected_ip)）")
        .contextMenu {
            if !prof.is_primary {
                Button("删除这个身份…") {
                    pendingSwitchProfileID.value = nil
                    confirmingDeleteProfileID.value = prof.id
                }
            }
        }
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
                Text("切换到这个身份时，自动在代理软件里选中它，不用再手动切节点")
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
        draftProfileColor.value = "indigo"
        // Never prefill the current exit: two identities on one exit IP link their accounts.
        draftProfileIP.value = ""
        draftProfilePort.value = String(vm.snapshot.proxy_port)
        draftProfileTZ.value = vm.snapshot.target_tz
        profileEditorError.value = nil
        profileEditorOpen.value = true
    }

    private var newIdentityEditor: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .top) {
                VStack(alignment: .leading, spacing: 3) {
                    Text("新增身份")
                        .font(ShieldType.bodyMedium)
                        .foregroundColor(inkPrimary)
                    Text("给另一个 Claude 账号用：需要一个与现有身份不同的出口 IP（另一个节点），否则两个账号会被关联")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 10)
                ShieldCloseButton(helpText: "取消新增", palette: palette) { profileEditorOpen.value = false }
            }

            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("名称").font(ShieldType.captionSemibold).foregroundColor(labelColor)
                    ShieldTextField(placeholder: "例如：工作账号 · 东京", text: $draftProfileName.value, isMonospaced: false, palette: palette)
                }
                VStack(alignment: .leading, spacing: 6) {
                    Text("标识色").font(ShieldType.captionSemibold).foregroundColor(labelColor)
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

            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("这个身份的出口 IP").font(ShieldType.captionSemibold).foregroundColor(labelColor)
                    ShieldTextField(placeholder: "另一个节点的出口，例如 104.28.1.9", text: $draftProfileIP.value, palette: palette)
                }
                VStack(alignment: .leading, spacing: 6) {
                    Text("本地代理端口").font(ShieldType.captionSemibold).foregroundColor(labelColor)
                    ShieldTextField(placeholder: "7897", text: $draftProfilePort.value, palette: palette).frame(width: 120)
                }
            }

            VStack(alignment: .leading, spacing: 8) {
                Text("时区（与出口所在城市一致）").font(ShieldType.captionSemibold).foregroundColor(labelColor)
                ShieldTimezonePicker(selectedTZ: $draftProfileTZ.value, palette: palette)
            }

            if let err = profileEditorError.value {
                ShieldAnnouncementBanner(icon: "exclamationmark.triangle.fill", title: "还不能创建", detail: err, tone: .warn, palette: palette)
            }

            HStack {
                Text("创建后不会自动切换，点上方的身份即可切换")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(subtleLabelColor)
                Spacer()
                ShieldPrimaryButton(title: "创建身份", icon: "checkmark", isLoading: vm.isMutatingProfile, height: 34, palette: palette) {
                    saveNewIdentity()
                }
            }
        }
        .padding(16)
        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(palette.recessedTray.opacity(0.6)))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(titaniumAccent.opacity(0.25), lineWidth: 0.9))
    }

    private func saveNewIdentity() {
        let ip = draftProfileIP.value.trimmingCharacters(in: .whitespacesAndNewlines)
        if draftProfileName.value.trimmingCharacters(in: .whitespaces).isEmpty {
            profileEditorError.value = "给这个身份起个名字，方便区分（例如「工作账号 · 东京」）"
            return
        }
        guard SetupWizardState.isValidIPAddress(ip) else {
            profileEditorError.value = "请填写这个身份要用的出口 IP（在代理软件里切到该节点后，用「自动检测节点」即可看到）"
            return
        }
        if let clash = vm.profileStore?.profiles.first(where: { $0.expected_ip == ip }) {
            profileEditorError.value = "「\(clash.name)」已经在用出口 \(ip)。两个身份共用同一个出口，账号之间就会产生关联，请换另一个节点的出口 IP"
            return
        }
        guard let port = Int(draftProfilePort.value.trimmingCharacters(in: .whitespacesAndNewlines)), (1...65535).contains(port) else {
            profileEditorError.value = "请输入有效的本地代理端口（1–65535）"
            return
        }
        vm.upsertProfile(id: nil, name: draftProfileName.value, color: draftProfileColor.value, expectedIP: ip, proxyPort: port, targetTZ: draftProfileTZ.value) { ok, msg in
            if ok {
                profileEditorOpen.value = false
                profileEditorError.value = nil
            } else {
                profileEditorError.value = msg
            }
        }
    }
}
