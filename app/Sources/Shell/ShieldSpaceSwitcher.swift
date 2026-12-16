import SwiftUI

// MARK: - BoardUI Machined Identity Space Switcher & Policy Group Picker
// Used by Console Sidebar Footer, Radar Hero, Settings Policy Group, and Menu Bar Popover.

struct ShieldSpaceSwitcherButton: View {
    enum Style {
        case sidebarCard
        case heroPill
    }

    let active: IdentityProfileModel
    let profiles: [IdentityProfileModel]
    let verifiedAt: [String: Int64]
    let isSwitching: Bool
    var style: Style = .sidebarCard
    let palette: ShieldPalette
    let onSwitch: (IdentityProfileModel) -> Void
    let onCreateSpace: () -> Void
    let onManageSpaces: () -> Void

    @StateObject private var isOpen = LocalState(false)
    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button {
            ShieldSoundEngine.shared.play(.softTap)
            isOpen.value.toggle()
        } label: {
            switch style {
            case .sidebarCard: sidebarTrigger
            case .heroPill: heroPillTrigger
            }
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .popover(isPresented: $isOpen.value, arrowEdge: style == .sidebarCard ? .trailing : .bottom) {
            ShieldSpaceSwitcherPopover(
                active: active,
                profiles: profiles,
                verifiedAt: verifiedAt,
                isSwitching: isSwitching,
                palette: palette,
                onSwitch: { target in
                    isOpen.value = false
                    onSwitch(target)
                },
                onCreateSpace: {
                    isOpen.value = false
                    onCreateSpace()
                },
                onManageSpaces: {
                    isOpen.value = false
                    onManageSpaces()
                }
            )
        }
    }

    private var sidebarTrigger: some View {
        let accent = palette.profileColor(active.color)
        return HStack(spacing: 9.5) {
            SpaceGlyph(colorToken: active.color, name: active.name, isPrimary: active.is_primary, size: 32)

            VStack(alignment: .leading, spacing: 1.5) {
                HStack(spacing: 5) {
                    Text(active.name)
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                }
                Text(active.expected_ip)
                    .font(.system(size: 12, weight: .medium, design: .monospaced))
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }

            Spacer(minLength: 4)

            Image(systemName: "chevron.up.chevron.down")
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundColor(isOpen.value || hover.value ? accent : palette.subtleLabelColor)
        }
        .padding(.horizontal, 9)
        .padding(.vertical, 10)
        .help("切换空间 · \(active.name) · \(active.cityName)")
        .background(
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(hover.value || isOpen.value ? palette.cardSurfaceHover : palette.cardSurface)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .strokeBorder(
                    isOpen.value
                        ? accent.opacity(0.65)
                        : (hover.value ? palette.borderHover : palette.cardBorder),
                    lineWidth: isOpen.value ? 1.2 : 0.85
                )
        )
        .shadow(color: isOpen.value ? accent.opacity(0.14) : palette.cardShadow, radius: isOpen.value ? 7 : 4, y: 1.5)
        .contentShape(RoundedRectangle(cornerRadius: 11, style: .continuous))
    }

    private var heroPillTrigger: some View {
        let accent = palette.profileColor(active.color)
        return HStack(spacing: 6) {
            Circle()
                .fill(accent)
                .frame(width: 7.5, height: 7.5)
            Text(active.name)
                .font(ShieldType.captionSemibold)
                .foregroundColor(palette.inkPrimary)
                .lineLimit(1)
            Image(systemName: "chevron.down")
                .font(.system(size: 10, weight: .bold))
                .foregroundColor(palette.subtleLabelColor)
        }
        .padding(.horizontal, 10)
        .frame(height: 25)
        .background(
            Capsule().fill(hover.value || isOpen.value ? palette.recessedHover : palette.recessedTray)
        )
        .overlay(
            Capsule().strokeBorder(isOpen.value ? accent.opacity(0.55) : palette.cardBorder, lineWidth: 0.75)
        )
        .contentShape(Capsule())
    }
}

private struct ShieldSpaceSwitcherPopover: View {
    let active: IdentityProfileModel
    let profiles: [IdentityProfileModel]
    let verifiedAt: [String: Int64]
    let isSwitching: Bool
    let palette: ShieldPalette
    let onSwitch: (IdentityProfileModel) -> Void
    let onCreateSpace: () -> Void
    let onManageSpaces: () -> Void

    @StateObject private var search = LocalState("")
    @StateObject private var createHover = LocalState(false)
    @StateObject private var manageHover = LocalState(false)

    private var filteredProfiles: [IdentityProfileModel] {
        let q = search.value.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !q.isEmpty else { return profiles }
        return profiles.filter {
            $0.name.lowercased().contains(q)
                || $0.expected_ip.lowercased().contains(q)
                || $0.cityName.lowercased().contains(q)
                || ($0.mihomo_node?.lowercased().contains(q) ?? false)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Header
            HStack(spacing: 6) {
                Text("身份空间")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.labelColor)
                Text("\(profiles.count)")
                    .font(.system(size: 10.5, weight: .semibold, design: .rounded))
                    .foregroundColor(palette.subtleLabelColor)
                    .padding(.horizontal, 5.5)
                    .padding(.vertical, 1)
                    .background(Capsule().fill(palette.recessedTray))
                Spacer()
                Button(action: onCreateSpace) {
                    HStack(spacing: 4) {
                        Image(systemName: "plus")
                            .font(.system(size: 10, weight: .bold))
                        Text("新建空间")
                            .font(ShieldType.caption2Semibold)
                    }
                    .foregroundColor(palette.inkPrimary)
                    .padding(.horizontal, 9)
                    .frame(height: 24)
                    .background(
                        RoundedRectangle(cornerRadius: 7.5, style: .continuous)
                            .fill(createHover.value ? palette.recessedHover : palette.cardSurface)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 7.5, style: .continuous)
                            .strokeBorder(createHover.value ? palette.borderHover : palette.cardBorder, lineWidth: 0.8)
                    )
                }
                .buttonStyle(ShieldTonalPressStyle())
                .onHover { h in withAnimation(ShieldMotion.hoverEase) { createHover.value = h } }
            }
            .padding(.horizontal, 14)
            .padding(.top, 12)
            .padding(.bottom, 10)

            if profiles.count >= 5 {
                HStack(spacing: 7) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 11.5, weight: .medium))
                        .foregroundColor(palette.subtleLabelColor)
                    TextField("搜索空间名称或 IP…", text: $search.value)
                        .textFieldStyle(.plain)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.inkPrimary)
                }
                .padding(.horizontal, 9)
                .frame(height: 30)
                .background(RoundedRectangle(cornerRadius: 8.5, style: .continuous).fill(palette.inputSurface))
                .overlay(RoundedRectangle(cornerRadius: 8.5, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))
                .padding(.horizontal, 12)
                .padding(.bottom, 8)
            }

            // Profile list
            ScrollView(.vertical, showsIndicators: filteredProfiles.count > 5) {
                if filteredProfiles.isEmpty {
                    Text("未找到匹配的身份空间")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 20)
                } else {
                    VStack(spacing: 4) {
                        ForEach(filteredProfiles) { prof in
                            ShieldSpaceOptionRow(
                                profile: prof,
                                isActive: prof.id == active.id,
                                verifiedText: verifiedLabel(for: prof.id),
                                isSwitching: isSwitching,
                                palette: palette
                            ) {
                                onSwitch(prof)
                            }
                        }
                    }
                    .padding(.horizontal, 8)
                    .padding(.bottom, 8)
                }
            }
            .frame(maxHeight: 280)

            Rectangle()
                .fill(palette.dividerColor)
                .frame(height: 1)

            // Sleek native popover footer
            Button(action: onManageSpaces) {
                HStack(spacing: 8) {
                    Image(systemName: "square.stack.3d.up")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundColor(manageHover.value ? palette.inkPrimary : palette.subtleLabelColor)
                    Text("管理空间与净尘")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(manageHover.value ? palette.inkPrimary : palette.labelColor)
                    Spacer()
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundColor(palette.subtleLabelColor.opacity(manageHover.value ? 0.95 : 0.6))
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
                .background(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(manageHover.value ? palette.recessedTray : Color.clear)
                )
                .contentShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
            }
            .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
            .onHover { h in withAnimation(ShieldMotion.hoverEase) { manageHover.value = h } }
            .padding(.horizontal, 6)
            .padding(.vertical, 6)
        }
        .frame(width: 304)
        .background(ShieldGlassSurfaceBackground(role: .popover, palette: palette).ignoresSafeArea())
    }

    private func verifiedLabel(for id: String) -> String? {
        guard let ts = verifiedAt[id] else { return nil }
        let mins = max(0, Int(Date().timeIntervalSince1970 - Double(ts)) / 60)
        if mins < 1 { return "刚刚核验" }
        if mins < 60 { return "\(mins)分前" }
        if mins < 1440 { return "\(mins / 60)时前" }
        return "\(mins / 1440)天前"
    }
}

private struct ShieldSpaceOptionRow: View {
    let profile: IdentityProfileModel
    let isActive: Bool
    let verifiedText: String?
    let isSwitching: Bool
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                SpaceGlyph(colorToken: profile.color, name: profile.name, isPrimary: profile.is_primary, size: 32)

                VStack(alignment: .leading, spacing: 2.5) {
                    HStack(spacing: 6) {
                        Text(profile.name)
                            .font(isActive ? ShieldType.body2Semibold : ShieldType.body2Medium)
                            .foregroundColor(palette.inkPrimary)
                            .lineLimit(1)
                        if !isActive, let vt = verifiedText {
                            Text(vt)
                                .font(ShieldType.caption2Medium)
                                .foregroundColor(palette.subtleLabelColor)
                                .lineLimit(1)
                                .fixedSize(horizontal: true, vertical: false)
                        }
                    }

                    HStack(spacing: 5) {
                        Text(profile.expected_ip)
                            .font(.system(size: 11, weight: .medium, design: .monospaced))
                            .foregroundColor(palette.labelColor)
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                            .layoutPriority(1)
                        Text("· \(profile.cityName)")
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(palette.subtleLabelColor)
                            .lineLimit(1)
                    }

                    if let node = profile.mihomo_node, !node.isEmpty {
                        HStack(spacing: 4) {
                            Image(systemName: "arrow.triangle.branch")
                                .font(.system(size: 10, weight: .medium))
                                .foregroundColor(palette.subtleLabelColor)
                            Text(ShieldNodeRegion.displayNameStrippingLeadingFlag(node))
                                .font(ShieldType.caption2Medium)
                                .foregroundColor(palette.subtleLabelColor)
                                .lineLimit(1)
                        }
                    }
                }

                Spacer(minLength: 6)

                if isActive {
                    Image(systemName: "checkmark")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundColor(palette.safeGreen)
                } else if hover.value {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10.5, weight: .semibold))
                        .foregroundColor(palette.subtleLabelColor)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 9)
            .background(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .fill(
                        isActive
                            ? palette.recessedTray.opacity(palette.isDark ? 0.85 : 0.72)
                            : (hover.value ? palette.recessedTray.opacity(0.6) : Color.clear)
                    )
            )
            .overlay(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .strokeBorder(isActive ? palette.cardBorder : Color.clear, lineWidth: 0.75)
            )
            .contentShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .disabled(isActive || isSwitching)
    }
}

// MARK: - Inline Menu Bar Popover Space Switcher Drawer (Zero nested-popover dismiss risk)

struct PopoverHeaderSpaceBar: View {
    let profile: IdentityProfileModel
    let isExpanded: Bool
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hovered = LocalState(false)

    var body: some View {
        let pColor = palette.profileColor(profile.color)
        let rowFill: Color = isExpanded
            ? pColor.opacity(palette.isDark ? 0.16 : 0.10)
            : (hovered.value ? palette.recessedTray : Color.clear)

        Button(action: action) {
            HStack(spacing: 8) {
                Text("身份空间")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
                    .fixedSize()

                HStack(spacing: 5) {
                    Circle()
                        .fill(pColor)
                        .frame(width: 6.5, height: 6.5)
                    Text(profile.name)
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }

                Spacer(minLength: 8)

                HStack(spacing: 3.5) {
                    Text(isExpanded ? "收起" : "切换")
                        .font(ShieldType.caption2Medium)
                    Image(systemName: isExpanded ? "chevron.up" : "chevron.down")
                        .font(.system(size: 11, weight: .semibold))
                }
                .foregroundColor(isExpanded ? pColor : palette.labelColor)
                .fixedSize()
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 5.5)
            .background(RoundedRectangle(cornerRadius: 8.5, style: .continuous).fill(rowFill))
            .contentShape(RoundedRectangle(cornerRadius: 8.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hovered.value = h } }
        .help("点击切换身份空间")
    }
}

struct PopoverSpaceSwitcherTray: View {
    let active: IdentityProfileModel
    let profiles: [IdentityProfileModel]
    let palette: ShieldPalette
    let onSwitch: (IdentityProfileModel) -> Void
    let onManage: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("快速切换身份空间")
                    .font(ShieldType.caption2Semibold)
                    .foregroundColor(palette.subtleLabelColor)
                Spacer()
                Button("管理空间") { onManage() }
                    .buttonStyle(.plain)
                    .font(ShieldType.caption2Semibold)
                    .foregroundColor(palette.titaniumAccent)
            }
            .padding(.horizontal, 4)

            ScrollView(.vertical, showsIndicators: profiles.count > 4) {
                VStack(spacing: 4) {
                    ForEach(profiles) { prof in
                        PopoverSpaceRow(
                            profile: prof,
                            isActive: prof.id == active.id,
                            palette: palette
                        ) {
                            onSwitch(prof)
                        }
                    }
                }
            }
            .frame(maxHeight: 204)
        }
        .padding(10)
        .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.popoverCardSurface))
        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.8))
        .shadow(color: palette.cardShadow, radius: 6, y: 2)
    }
}

private struct PopoverSpaceRow: View {
    let profile: IdentityProfileModel
    let isActive: Bool
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hover = LocalState(false)

    var body: some View {
        let accent = palette.profileColor(profile.color)
        Button(action: action) {
            HStack(spacing: 8.5) {
                Circle()
                    .fill(accent)
                    .frame(width: 8, height: 8)
                Text(profile.name)
                    .font(.system(size: 12, weight: isActive ? .semibold : .medium))
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                Spacer(minLength: 6)
                Text("\(profile.expected_ip) · \(profile.cityName)")
                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
                if isActive {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundColor(palette.safeGreen)
                }
            }
            .padding(.horizontal, 9)
            .padding(.vertical, 7)
            .background(
                RoundedRectangle(cornerRadius: 8.5, style: .continuous)
                    .fill(isActive ? accent.opacity(palette.isDark ? 0.16 : 0.10) : (hover.value ? palette.recessedTray : Color.clear))
            )
            .contentShape(RoundedRectangle(cornerRadius: 8.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .disabled(isActive)
    }
}

// MARK: - Machined Policy Group Picker (Settings -> 同地区自动换节点)

struct ShieldPolicyGroupPicker: View {
    let selectedGroup: String?
    let detectedGroup: String?
    let groups: [String]
    let groupNodes: [String: [String]]
    let groupCurrentNode: [String: String]
    let palette: ShieldPalette
    let onSelect: (String?) -> Void
    let onRefresh: () -> Void

    @StateObject private var isOpen = LocalState(false)
    @StateObject private var hover = LocalState(false)

    private var triggerLabel: String {
        if let manual = selectedGroup { return manual }
        if let detected = detectedGroup { return "自动识别 · \(detected)" }
        return "自动识别（推荐）"
    }

    var body: some View {
        Button {
            onRefresh()
            isOpen.value.toggle()
        } label: {
            HStack(spacing: 7) {
                Image(systemName: selectedGroup == nil ? "wand.and.stars" : "square.stack.3d.up")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(palette.titaniumAccent)
                Text(triggerLabel)
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                    .truncationMode(.tail)
                Image(systemName: "chevron.up.chevron.down")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundColor(isOpen.value || hover.value ? palette.titaniumAccent : palette.subtleLabelColor)
            }
            .padding(.horizontal, 11)
            .frame(height: 32)
            .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(palette.inputSurface))
            .overlay(
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .strokeBorder(
                        isOpen.value ? palette.titaniumAccent.opacity(0.8) : (hover.value ? palette.borderHover : palette.cardBorder),
                        lineWidth: isOpen.value ? 1.3 : 0.85
                    )
            )
            .contentShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .popover(isPresented: $isOpen.value, arrowEdge: .bottom) {
            VStack(alignment: .leading, spacing: 6) {
                Text("选择代理策略组")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.subtleLabelColor)
                    .padding(.horizontal, 8)
                    .padding(.top, 2)

                ShieldPickerFooterButton(
                    icon: "wand.and.stars",
                    title: detectedGroup.map { "自动识别（当前：\($0)）" } ?? "自动识别（推荐）",
                    selected: selectedGroup == nil,
                    palette: palette
                ) {
                    onSelect(nil)
                    isOpen.value = false
                }

                if !groups.isEmpty {
                    Rectangle().fill(palette.dividerColor).frame(height: 1).padding(.vertical, 2)
                    ScrollView(.vertical, showsIndicators: groups.count > 6) {
                        VStack(spacing: 3) {
                            ForEach(groups, id: \.self) { g in
                                ShieldPolicyGroupRow(
                                    name: g,
                                    currentNode: groupCurrentNode[g].map { ShieldNodeRegion.displayNameStrippingLeadingFlag($0) },
                                    nodeCount: groupNodes[g]?.count ?? 0,
                                    isSelected: selectedGroup == g,
                                    palette: palette
                                ) {
                                    onSelect(g)
                                    isOpen.value = false
                                }
                            }
                        }
                    }
                    .frame(maxHeight: 220)
                }
            }
            .padding(12)
            .frame(width: 304)
            .background(ShieldGlassSurfaceBackground(role: .popover, palette: palette).ignoresSafeArea())
        }
    }
}

private struct ShieldPolicyGroupRow: View {
    let name: String
    let currentNode: String?
    let nodeCount: Int
    let isSelected: Bool
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 1.5) {
                    Text(name)
                        .font(isSelected ? ShieldType.body2Semibold : ShieldType.body2Medium)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    if let currentNode, !currentNode.isEmpty {
                        Text("当前：\(currentNode) · \(nodeCount) 节点")
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(palette.subtleLabelColor)
                            .lineLimit(1)
                            .truncationMode(.tail)
                    }
                }
                Spacer(minLength: 6)
                if isSelected {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(palette.safeGreen)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 10)
            .background(
                RoundedRectangle(cornerRadius: 8.5, style: .continuous)
                    .fill(isSelected || hover.value ? palette.recessedTray : Color.clear)
            )
            .contentShape(RoundedRectangle(cornerRadius: 8.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
