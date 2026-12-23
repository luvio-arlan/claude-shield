import SwiftUI

// MARK: - Studio Console Section: 身份空间 (Single Source of Truth for Identities & Exits)
// Editorial BoardUI layout: full-width Active Space Spotlight + clean Other Spaces list.
// Zero cramped grid truncation, zero duplicate exit forms, minimal copy.

extension ShieldDashboardView {
    var activeIdentity: IdentityProfileModel? { vm.profileStore?.activeProfile }

    var spacesSectionContent: some View {
        let profiles = vm.profileStore?.profiles ?? []
        let active = vm.profileStore?.activeProfile
        let others = profiles.filter { $0.id != active?.id }

        return VStack(alignment: .leading, spacing: 18) {
            if let active {
                activeSpaceHeroCard(active)
            } else {
                ShieldCard(palette: palette, padding: 24, radius: 18) {
                    ShieldEmptyState(
                        icon: "square.stack.3d.up",
                        title: "尚未配置身份空间",
                        detail: "完成初始化向导后即可管理多个独立 Claude 身份空间。",
                        actionTitle: "运行初始化向导",
                        palette: palette
                    ) {
                        withAnimation(ShieldMotion.modalEase) {
                            state.onboardingStep = 0
                            state.setupReport = nil
                            state.showOnboarding = true
                        }
                    }
                }
            }

            if let deletingID = confirmingDeleteProfileID.value,
               let target = profiles.first(where: { $0.id == deletingID }) {
                deleteConfirmBar(for: target)
                    .transition(.opacity.combined(with: .scale(scale: 0.98, anchor: .top)))
            }

            if !others.isEmpty {
                otherSpacesSection(others)
            }
        }
        .animation(ShieldMotion.modalEase, value: confirmingDeleteProfileID.value)
        .animation(ShieldMotion.modalEase, value: profiles)
    }

    private func sharedExitPeers(for prof: IdentityProfileModel) -> [IdentityProfileModel] {
        guard !prof.expected_ip.isEmpty, prof.expected_ip != "未配置" else { return [] }
        return (vm.profileStore?.profiles ?? []).filter { $0.id != prof.id && $0.expected_ip == prof.expected_ip }
    }

    // MARK: Active Space Hero

    private func activeSpaceHeroCard(_ prof: IdentityProfileModel) -> some View {
        let accent = palette.profileColor(prof.color)
        let sharedPeers = sharedExitPeers(for: prof)
        return ShieldCard(palette: palette, padding: 22, radius: 18, tintBorder: accent.opacity(isDark ? 0.34 : 0.24)) {
            VStack(alignment: .leading, spacing: 18) {
                HStack(alignment: .top, spacing: 16) {
                    SpaceGlyph(colorToken: prof.color, name: prof.name, isPrimary: prof.is_primary, size: 54)

                    VStack(alignment: .leading, spacing: 6) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(prof.name)
                                .font(ShieldType.title3)
                                .foregroundColor(inkPrimary)
                                .lineLimit(1)

                            ShieldTitleBadge(
                                text: vm.showsSafe ? "当前使用" : "当前空间",
                                tone: vm.showsSafe ? .good : (vm.statusPresentation.tone == .danger ? .danger : .warn),
                                palette: palette
                            )

                            if !sharedPeers.isEmpty {
                                ShieldTitleBadge(
                                    text: "共用出口",
                                    tone: .warn,
                                    dot: false,
                                    palette: palette
                                )
                                .help("与「\(sharedPeers.map(\.name).joined(separator: "、"))」共用出口 \(prof.expected_ip)；切换时会自动关闭旧空间进程防止并发")
                            }

                            Spacer(minLength: 0)
                        }

                        HStack(spacing: 8) {
                            Text(prof.expected_ip)
                                .font(ShieldType.monoBody)
                                .foregroundColor(inkPrimary.opacity(0.88))
                                .lineLimit(1)
                                .fixedSize(horizontal: true, vertical: false)
                                .textSelection(.enabled)

                            Text("·")
                                .foregroundColor(subtleLabelColor)

                            Text(prof.cityName)
                                .font(ShieldType.body2Medium)
                                .foregroundColor(labelColor)
                                .lineLimit(1)
                                .truncationMode(.tail)

                            Text("·")
                                .foregroundColor(subtleLabelColor)

                            Text("en-US")
                                .font(ShieldType.monoCaption)
                                .foregroundColor(subtleLabelColor)
                                .lineLimit(1)
                                .fixedSize(horizontal: true, vertical: false)

                            Text("·")
                                .foregroundColor(subtleLabelColor)

                            Text(prof.proxy_port == 0 ? "系统 VPN" : ":\(String(prof.proxy_port))")
                                .font(ShieldType.monoCaption)
                                .foregroundColor(subtleLabelColor)
                                .lineLimit(1)
                                .fixedSize(horizontal: true, vertical: false)
                        }

                        if let node = prof.mihomo_node, !node.isEmpty {
                            HStack(spacing: 5.5) {
                                Image(systemName: "arrow.triangle.branch")
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundColor(titaniumAccent)
                                Text(node)
                                    .font(ShieldType.captionMedium)
                                    .foregroundColor(labelColor)
                                    .lineLimit(1)
                            }
                            .padding(.horizontal, 9)
                            .padding(.vertical, 3.5)
                            .background(Capsule().fill(palette.recessedTray))
                        }
                    }
                }

                Rectangle()
                    .fill(dividerColor)
                    .frame(height: 1)

                HStack(spacing: 10) {
                    ShieldPrimaryButton(
                        title: vm.snapshot.desktopRunning ? "切回 Claude" : "打开 Claude",
                        icon: "arrow.up.forward.app",
                        isLoading: vm.isCheckingLaunch,
                        height: 34,
                        palette: palette
                    ) {
                        vm.launchClaudeSafe()
                    }

                    ShieldSecondaryButton(
                        title: vm.isOpeningAegis ? "打开中…" : "Aegis 浏览器",
                        icon: "globe",
                        isLoading: vm.isOpeningAegis,
                        height: 34,
                        palette: palette
                    ) {
                        vm.openAegis()
                    }

                    Spacer(minLength: 8)

                    ShieldSecondaryButton(
                        title: "重置环境",
                        icon: "sparkles",
                        height: 34,
                        palette: palette
                    ) {
                        openSpacePurify(prof)
                    }
                    .help("清空当前空间的旧账号本地痕迹与浏览器容器，为启用新号做准备")

                    ShieldSecondaryButton(
                        title: "编辑",
                        icon: "slider.horizontal.3",
                        height: 34,
                        palette: palette
                    ) {
                        openSpaceEditor(.edit(prof))
                    }

                    if !prof.is_primary {
                        SpaceIconButton(icon: "trash", helpText: "删除空间", isDanger: true, palette: palette) {
                            confirmingDeleteProfileID.value = prof.id
                        }
                    }
                }
            }
        }
    }

    // MARK: Other Spaces List

    private func otherSpacesSection(_ others: [IdentityProfileModel]) -> some View {
        VStack(alignment: .leading, spacing: 11) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text("其他空间")
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(labelColor)
                Text("\(others.count)")
                    .font(ShieldType.monoCaption)
                    .foregroundColor(subtleLabelColor)
                Spacer()
            }
            .padding(.horizontal, 2)

            ShieldCard(palette: palette, padding: 0, radius: 18) {
                VStack(spacing: 0) {
                    ForEach(Array(others.enumerated()), id: \.element.id) { idx, prof in
                        if idx > 0 {
                            Rectangle()
                                .fill(dividerColor)
                                .frame(height: 1)
                                .padding(.leading, 76)
                        }
                        otherSpaceRow(prof)
                    }
                }
                .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
            }
        }
    }

    private func otherSpaceRow(_ prof: IdentityProfileModel) -> some View {
        let busy = spaceTransition.isBusy && spaceTransition.target?.id == prof.id
        let sharedPeers = sharedExitPeers(for: prof)
        return OtherSpaceInteractiveRow(palette: palette) {
            HStack(spacing: 14) {
                SpaceGlyph(colorToken: prof.color, name: prof.name, isPrimary: prof.is_primary, size: 42)

            VStack(alignment: .leading, spacing: 3.5) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(prof.name)
                        .font(ShieldType.bodyMedium)
                        .foregroundColor(inkPrimary)
                        .lineLimit(1)

                    if !sharedPeers.isEmpty {
                        ShieldTitleBadge(
                            text: "共用出口",
                            tone: .warn,
                            dot: false,
                            palette: palette
                        )
                        .help("与「\(sharedPeers.map(\.name).joined(separator: "、"))」共用出口 \(prof.expected_ip)；切换时会自动关闭旧空间进程防止并发")
                    }

                    if let verified = verifiedText(prof) {
                        Text(verified)
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(safeGreen)
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .background(Capsule().fill(safeGreen.opacity(isDark ? 0.14 : 0.08)))
                    }
                }

                HStack(spacing: 6) {
                    Text(prof.expected_ip)
                        .font(ShieldType.monoCaption)
                        .foregroundColor(labelColor)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                    Text("· \(prof.cityName)")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(subtleLabelColor)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                    if let node = prof.mihomo_node, !node.isEmpty {
                        Text("· \(node)")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(subtleLabelColor)
                            .lineLimit(1)
                            .truncationMode(.tail)
                    }
                }
            }

            Spacer(minLength: 12)

            if busy {
                HStack(spacing: 7) {
                    ProgressView().controlSize(.small)
                    Text("切换中…")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(labelColor)
                }
            } else {
                ShieldSecondaryButton(
                    title: "切换",
                    icon: "arrow.right.circle",
                    isEnabled: !spaceTransition.isBusy,
                    height: 32,
                    palette: palette
                ) {
                    confirmingDeleteProfileID.value = nil
                    vm.switchProfile(id: prof.id)
                }
                .help("暂停访问 → 关闭旧空间进程 → 核验出口后放行；失败自动退回原空间")

                SpaceIconButton(icon: "pencil", helpText: "编辑空间", palette: palette) {
                    openSpaceEditor(.edit(prof))
                }

                if !prof.is_primary {
                    SpaceIconButton(icon: "trash", helpText: "删除空间", isDanger: true, palette: palette) {
                        confirmingDeleteProfileID.value = prof.id
                    }
                }

                spaceOverflowMenu(prof, active: false)
            }
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 14)
        }
    }

    private func spaceOverflowMenu(_ prof: IdentityProfileModel, active: Bool) -> some View {
        Menu {
            if !active {
                Button("切换并打开 Claude 桌面版") {
                    vm.switchProfile(id: prof.id, then: .desktop)
                }
                Button("切换并打开 Aegis 浏览器") {
                    vm.switchProfile(id: prof.id, then: .aegis)
                }
            }
            if !active { Divider() }
            Button("重置环境（清痕迹换容器）…") {
                openSpacePurify(prof)
            }
            if !prof.is_primary, !active {
                Divider()
                Button("删除空间…") {
                    confirmingDeleteProfileID.value = prof.id
                }
            }
        } label: {
            Image(systemName: "ellipsis")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(labelColor)
                .frame(width: 32, height: 32)
                .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(palette.isDark ? palette.recessedTray : palette.cardSurface))
                .overlay(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.85))
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
        .help("更多操作")
    }

    private func deleteConfirmBar(for target: IdentityProfileModel) -> some View {
        let isActive = target.id == vm.profileStore?.active_profile_id
        let fallback = (vm.profileStore?.profiles ?? [])
            .first(where: { $0.is_primary && $0.id != target.id })
            ?? (vm.profileStore?.profiles ?? []).first(where: { $0.id != target.id })
        return SpaceDeleteConfirmStrip(
            targetName: target.name,
            isActive: isActive,
            hasFallback: fallback != nil,
            isBusy: vm.isMutatingProfile,
            compact: false,
            palette: palette,
            onCancel: { confirmingDeleteProfileID.value = nil },
            onSwitchFallback: {
                confirmingDeleteProfileID.value = nil
                if let fallback { vm.switchProfile(id: fallback.id) }
            },
            onConfirmDelete: {
                confirmingDeleteProfileID.value = nil
                vm.deleteProfile(id: target.id)
            }
        )
    }

    private func verifiedText(_ prof: IdentityProfileModel) -> String? {
        guard let ts = spaceTransition.verifiedAt[prof.id] else { return nil }
        let mins = max(0, Int(Date().timeIntervalSince1970 - Double(ts)) / 60)
        if mins < 1 { return "刚刚核验" }
        if mins < 60 { return "\(mins) 分钟前核验" }
        if mins < 1440 { return "\(mins / 60) 小时前核验" }
        return "\(mins / 1440) 天前核验"
    }

    func beginNewIdentity() {
        openSpaceEditor(.create)
    }

    private func openSpaceEditor(_ mode: SpaceEditorMode) {
        confirmingDeleteProfileID.value = nil
        withAnimation(ShieldMotion.modalEase) {
            nav.editorMode = mode
        }
    }

    private func openSpacePurify(_ profile: IdentityProfileModel) {
        confirmingDeleteProfileID.value = nil
        withAnimation(ShieldMotion.modalEase) {
            purifyingProfile.value = profile
        }
    }
}

struct SpaceDeleteConfirmStrip: View {
    let targetName: String
    let isActive: Bool
    let hasFallback: Bool
    let isBusy: Bool
    let compact: Bool
    let palette: ShieldPalette
    let onCancel: () -> Void
    let onSwitchFallback: () -> Void
    let onConfirmDelete: () -> Void

    var body: some View {
        let radius: CGFloat = compact ? ShieldRadius.control : 14
        let btnHeight: CGFloat = compact ? 28 : 30
        HStack(alignment: .center, spacing: compact ? 10 : 12) {
            Image(systemName: isActive ? "arrow.uturn.backward.circle.fill" : "trash.fill")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(isActive ? palette.warnAmber : palette.dangerRed)
            Text(
                isActive
                    ? "「\(targetName)」正在使用中，删除前需先切换到其他空间。"
                    : "删除「\(targetName)」？它的 Claude 登录与 Aegis 浏览器数据会一并清除，无法恢复。"
            )
            .font(ShieldType.captionMedium)
            .foregroundColor(palette.inkPrimary)
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: compact ? 8 : 10)
            ShieldGhostButton(title: "取消", palette: palette, action: onCancel)
            if isActive, hasFallback {
                ShieldSecondaryButton(title: "切回主空间", icon: compact ? nil : "arrow.uturn.backward", height: btnHeight, palette: palette, action: onSwitchFallback)
            } else if !isActive {
                ShieldSecondaryButton(title: "确认删除", tone: .danger, isLoading: isBusy, height: btnHeight, palette: palette, action: onConfirmDelete)
            }
        }
        .padding(.horizontal, compact ? 12 : 16)
        .padding(.vertical, compact ? 10 : 12)
        .background(RoundedRectangle(cornerRadius: radius, style: .continuous).fill(isActive ? palette.amberBannerBg : palette.dangerBannerBg))
        .overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(isActive ? palette.amberBannerBorder : palette.dangerBannerBorder, lineWidth: 0.9))
    }
}

private struct SpaceIconButton: View {
    let icon: String
    let helpText: String
    var isDanger: Bool = false
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hover = LocalState(false)

    var body: some View {
        let fg = isDanger ? palette.dangerRed : (hover.value ? palette.inkPrimary : palette.labelColor)
        let bg = hover.value
            ? (isDanger ? palette.dangerBannerBg : (palette.isDark ? palette.recessedHover : palette.recessedTray))
            : (palette.isDark ? palette.recessedTray : palette.cardSurface)
        let border = hover.value ? (isDanger ? palette.dangerBannerBorder : palette.borderHover) : palette.cardBorder
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 12.5, weight: .semibold))
                .foregroundColor(fg)
                .frame(width: 32, height: 32)
                .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(bg))
                .overlay(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).strokeBorder(border, lineWidth: 0.85))
                .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .help(helpText)
    }
}

private struct OtherSpaceInteractiveRow<Content: View>: View {
    let palette: ShieldPalette
    @ViewBuilder let content: () -> Content
    @StateObject private var hover = LocalState(false)

    var body: some View {
        content()
            .background(hover.value ? (palette.isDark ? Color.white.opacity(0.032) : Color.black.opacity(0.022)) : Color.clear)
            .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
