import SwiftUI

// MARK: - Studio Console Section: 身份空间 (Multi-Identity Spaces)
// Default 1 primary identity out of the box; add/switch isolated spaces on demand.

extension ShieldDashboardView {
    private var profileColorTokens: [(String, String)] {
        [
            ("jade", "翡翠"),
            ("indigo", "靛蓝"),
            ("amber", "琥珀"),
            ("teal", "青绿"),
            ("coral", "珊瑚"),
            ("slate", "钛灰")
        ]
    }

    func profilesSectionContent() -> some View {
        let store = vm.profileStore
        let profiles = store?.profiles ?? []
        let activeID = store?.active_profile_id ?? "primary"

        return VStack(alignment: .leading, spacing: 18) {
            ShieldCard(palette: palette, padding: 22, radius: 18) {
                HStack(alignment: .center, spacing: 16) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 13, style: .continuous)
                            .fill(safeGreen.opacity(isDark ? 0.18 : 0.11))
                            .frame(width: 48, height: 48)
                        Image(systemName: "person.2.crop.square.stack.fill")
                            .font(.system(size: 20, weight: .semibold))
                            .foregroundColor(safeGreen)
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text("多账号身份空间")
                            .font(ShieldType.title3)
                            .foregroundColor(inkPrimary)
                        Text("每个空间拥有独立的 Aegis 浏览器数据与终端配置，互不串号")
                            .font(ShieldType.body2Regular)
                            .foregroundColor(labelColor)
                    }

                    Spacer(minLength: 12)

                    ShieldPrimaryButton(
                        title: profileEditorOpen.value ? "收起编辑" : "新增身份空间",
                        icon: profileEditorOpen.value ? "chevron.up" : "plus",
                        palette: palette
                    ) {
                        if profileEditorOpen.value {
                            profileEditorOpen.value = false
                        } else {
                            beginNewProfileEdit()
                        }
                    }
                }
            }

            if profileEditorOpen.value {
                profileEditorCard
                    .transition(.opacity.combined(with: .scale(scale: 0.98, anchor: .top)))
            }

            if profiles.isEmpty {
                ShieldCard(palette: palette, padding: 12, radius: 16) {
                    ShieldEmptyState(
                        icon: "person.2.crop.square.stack",
                        title: "尚未创建身份空间",
                        detail: "创建一个身份空间来绑定专属出口节点、时区和独立浏览器容器。",
                        actionTitle: "新增身份空间",
                        palette: palette,
                        onAction: { beginNewProfileEdit() }
                    )
                }
            } else {
                VStack(spacing: 12) {
                    ForEach(profiles) { prof in
                        profileRowCard(prof, isActive: prof.id == activeID)
                    }
                }
            }
        }
        .animation(ShieldMotion.modalEase, value: profileEditorOpen.value)
    }

    private func beginNewProfileEdit() {
        editingProfileID.value = nil
        draftProfileName.value = ""
        draftProfileColor.value = "indigo"
        draftProfileIP.value = vm.snapshot.expected_ip == "未配置" ? "" : vm.snapshot.expected_ip
        draftProfilePort.value = String(vm.snapshot.proxy_port)
        draftProfileTZ.value = vm.snapshot.target_tz
        profileEditorError.value = nil
        profileEditorOpen.value = true
    }

    private func beginEditProfile(_ prof: IdentityProfileModel) {
        editingProfileID.value = prof.id
        draftProfileName.value = prof.name
        draftProfileColor.value = prof.color
        draftProfileIP.value = prof.expected_ip == "未配置" ? "" : prof.expected_ip
        draftProfilePort.value = String(prof.proxy_port)
        draftProfileTZ.value = prof.target_tz
        profileEditorError.value = nil
        profileEditorOpen.value = true
    }

    private func profileRowCard(_ prof: IdentityProfileModel, isActive: Bool) -> some View {
        let accent = palette.profileColor(prof.color)
        let confirmingDelete = confirmingDeleteProfileID.value == prof.id
        let metaCols = [
            GridItem(.flexible(), spacing: 10),
            GridItem(.flexible(), spacing: 10)
        ]
        return ShieldCard(
            palette: palette,
            padding: 18,
            radius: 16,
            tintBorder: isActive ? accent.opacity(isDark ? 0.42 : 0.30) : nil
        ) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .center, spacing: 12) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 11, style: .continuous)
                            .fill(accent.opacity(isDark ? 0.20 : 0.12))
                            .frame(width: 40, height: 40)
                        Circle().fill(accent).frame(width: 12, height: 12)
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text(prof.name)
                            .font(ShieldType.headline)
                            .foregroundColor(inkPrimary)
                            .lineLimit(1)
                            .minimumScaleFactor(0.9)

                        HStack(spacing: 8) {
                            if isActive {
                                ShieldStatusLine(tone: .good, text: "当前使用中", palette: palette)
                            }
                            if prof.is_primary {
                                ShieldChip(text: "主身份", tone: .neutral, palette: palette)
                            }
                        }
                    }

                    Spacer(minLength: 8)

                    HStack(spacing: 8) {
                        if confirmingDelete {
                            ShieldGhostButton(title: "取消", palette: palette) {
                                confirmingDeleteProfileID.value = nil
                            }
                            ShieldSecondaryButton(title: "确认删除", icon: "trash.fill", tone: .danger, palette: palette) {
                                confirmingDeleteProfileID.value = nil
                                vm.deleteProfile(id: prof.id)
                            }
                        } else {
                            if !isActive {
                                ShieldPrimaryButton(
                                    title: "切换使用",
                                    icon: "arrow.left.arrow.right",
                                    isLoading: vm.isMutatingProfile,
                                    palette: palette
                                ) {
                                    vm.switchProfile(id: prof.id)
                                }
                            } else {
                                ShieldSecondaryButton(title: "打开 Aegis", icon: "arrow.up.forward.app", palette: palette) {
                                    vm.openAegis(url: "https://claude.ai/")
                                }
                            }

                            ShieldSecondaryButton(title: "编辑", icon: "pencil", palette: palette) {
                                beginEditProfile(prof)
                            }

                            if !prof.is_primary {
                                ShieldGhostButton(title: "删除", icon: "trash", tone: .danger, palette: palette) {
                                    confirmingDeleteProfileID.value = prof.id
                                }
                            }
                        }
                    }
                    .layoutPriority(1)
                }

                LazyVGrid(columns: metaCols, alignment: .leading, spacing: 10) {
                    profileMetaChip("network", "绑定出口 IP", prof.expected_ip)
                    profileMetaChip("clock", "锁定位置时区", prof.target_tz)
                    profileMetaChip("arrow.triangle.branch", "本地代理端口", ":\(String(prof.proxy_port))")
                    profileMetaChip("lock.square.stack", "数据隔离编号", String(prof.store_uuid.prefix(8)))
                }
            }
        }
    }

    private func profileMetaChip(_ icon: String, _ title: String, _ value: String) -> some View {
        HStack(alignment: .center, spacing: 10) {
            ZStack {
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(palette.cardSurface.opacity(isDark ? 0.55 : 0.78))
                    .frame(width: 26, height: 26)
                Image(systemName: icon)
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(subtleLabelColor)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(subtleLabelColor)
                Text(value)
                    .font(.system(size: 13, weight: .semibold, design: .monospaced))
                    .foregroundColor(inkPrimary)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.recessedTray))
    }

    private var profileEditorCard: some View {
        let isEditing = editingProfileID.value != nil
        return ShieldCard(palette: palette, padding: 22, radius: 18, tintBorder: titaniumAccent.opacity(0.35)) {
            VStack(alignment: .leading, spacing: 16) {
                HStack {
                    Text(isEditing ? "编辑身份空间" : "创建新身份空间")
                        .font(ShieldType.title3)
                        .foregroundColor(inkPrimary)
                    Spacer()
                    ShieldSecondaryButton(
                        title: profileDetecting.value ? "识别中…" : "识别当前节点",
                        icon: "wand.and.stars",
                        isLoading: profileDetecting.value,
                        palette: palette
                    ) {
                        profileDetecting.value = true
                        let portHint = Int(draftProfilePort.value)
                        Task.detached(priority: .userInitiated) {
                            let res = RustCoreBridge.detectEnvironment(port: portHint)
                            await MainActor.run {
                                profileDetecting.value = false
                                guard let res else { return }
                                if !res.exit_ip.isEmpty { draftProfileIP.value = res.exit_ip }
                                draftProfilePort.value = String(res.proxy_port)
                                if !res.detected_tz.isEmpty { draftProfileTZ.value = res.detected_tz }
                                if draftProfileName.value.trimmingCharacters(in: .whitespaces).isEmpty && !res.city.isEmpty {
                                    draftProfileName.value = "备用身份 · \(res.city)"
                                }
                            }
                        }
                    }
                }

                HStack(spacing: 14) {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("空间名称")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(labelColor)
                        ShieldTextField(placeholder: "例如：工作账号 · 东京", text: $draftProfileName.value, isMonospaced: false, palette: palette)
                    }

                    VStack(alignment: .leading, spacing: 6) {
                        Text("标识色")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(labelColor)
                        HStack(spacing: 8) {
                            ForEach(profileColorTokens, id: \.0) { token, label in
                                let c = palette.profileColor(token)
                                let selected = draftProfileColor.value == token
                                Button(action: { draftProfileColor.value = token }) {
                                    ZStack {
                                        Circle().fill(c).frame(width: 24, height: 24)
                                        if selected {
                                            Circle().strokeBorder(Color.white, lineWidth: 2).frame(width: 18, height: 18)
                                        }
                                    }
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

                HStack(spacing: 14) {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("绑定出口 IP")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(labelColor)
                        ShieldTextField(placeholder: "例如 104.28.1.9", text: $draftProfileIP.value, palette: palette)
                    }
                    VStack(alignment: .leading, spacing: 6) {
                        Text("本地代理端口")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(labelColor)
                        ShieldTextField(placeholder: "7897", text: $draftProfilePort.value, palette: palette)
                            .frame(width: 140)
                    }
                }

                VStack(alignment: .leading, spacing: 8) {
                    Text("绑定时区")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(labelColor)
                    ShieldTextField(placeholder: "America/Los_Angeles", text: $draftProfileTZ.value, palette: palette)
                    ShieldTimezonePicker(selectedTZ: $draftProfileTZ.value, palette: palette)
                }

                if let err = profileEditorError.value {
                    ShieldAnnouncementBanner(icon: "exclamationmark.triangle.fill", title: "保存失败", detail: err, tone: .warn, palette: palette)
                }

                HStack {
                    Spacer()
                    ShieldSecondaryButton(title: "取消", palette: palette) {
                        profileEditorOpen.value = false
                    }
                    ShieldPrimaryButton(
                        title: isEditing ? "保存修改" : "创建身份空间",
                        icon: "checkmark",
                        isLoading: vm.isMutatingProfile,
                        palette: palette
                    ) {
                        guard let port = Int(draftProfilePort.value.trimmingCharacters(in: .whitespacesAndNewlines)), port > 0, port <= 65535 else {
                            profileEditorError.value = "请输入有效的本地代理端口（1–65535）"
                            return
                        }
                        vm.upsertProfile(
                            id: editingProfileID.value,
                            name: draftProfileName.value,
                            color: draftProfileColor.value,
                            expectedIP: draftProfileIP.value,
                            proxyPort: port,
                            targetTZ: draftProfileTZ.value
                        ) { ok, msg in
                            if ok {
                                profileEditorOpen.value = false
                                profileEditorError.value = nil
                            } else {
                                profileEditorError.value = msg
                            }
                        }
                    }
                }
            }
        }
    }
}
