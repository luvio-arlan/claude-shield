import SwiftUI

// MARK: - BoardUI High-Craft Custom Selectors (Proxy Nodes · Strategy Groups · Identity Spaces)
// Replaces macOS `.menuStyle(.borderlessButton)` menus with machined BoardUI input triggers
// and searchable, metadata-rich floating popovers (macOS 13+, LocalState-only, Button-driven).

enum ShieldNodeRegion {
    struct Tag: Equatable, Hashable, Identifiable {
        let code: String
        let flag: String
        let label: String
        var id: String { code }
    }

    private static let catalog: [(code: String, flag: String, label: String, words: [String])] = [
        ("US", "🇺🇸", "美国", ["美国", "美國", "洛杉矶", "圣何塞", "西雅图", "硅谷", "纽约", "达拉斯", "芝加哥", "凤凰城", "波特兰", "弗里蒙特", "加州", "united states", "america", "california", "fremont", "silicon valley", "los angeles", "san jose", "seattle", "new york", "dallas", "chicago"]),
        ("JP", "🇯🇵", "日本", ["日本", "东京", "東京", "大阪", "japan", "tokyo", "osaka"]),
        ("SG", "🇸🇬", "新加坡", ["新加坡", "狮城", "singapore"]),
        ("GB", "🇬🇧", "英国", ["英国", "英國", "伦敦", "united kingdom", "london"]),
        ("DE", "🇩🇪", "德国", ["德国", "德國", "法兰克福", "germany", "frankfurt"]),
        ("TW", "🇹🇼", "台湾", ["台湾", "台灣", "台北", "taiwan", "taipei"]),
        ("KR", "🇰🇷", "韩国", ["韩国", "韓國", "首尔", "korea", "seoul"]),
        ("CA", "🇨🇦", "加拿大", ["加拿大", "多伦多", "温哥华", "canada", "toronto", "vancouver"]),
        ("NL", "🇳🇱", "荷兰", ["荷兰", "荷蘭", "阿姆斯特丹", "netherlands", "amsterdam"]),
        ("FR", "🇫🇷", "法国", ["法国", "法國", "巴黎", "france", "paris"]),
        ("AU", "🇦🇺", "澳洲", ["澳大利亚", "澳洲", "悉尼", "australia", "sydney"]),
        ("HK", "🇭🇰", "香港", ["香港", "hong kong", "hongkong"])
    ]

    static func extractFlag(from name: String) -> String? {
        let scalars = Array(name.unicodeScalars)
        guard scalars.count >= 2 else { return nil }
        for i in 0..<(scalars.count - 1) {
            let a = scalars[i].value, b = scalars[i + 1].value
            if (0x1F1E6...0x1F1FF).contains(a) && (0x1F1E6...0x1F1FF).contains(b) {
                return String(String.UnicodeScalarView([scalars[i], scalars[i + 1]]))
            }
        }
        return nil
    }

    static func tag(for name: String) -> Tag? {
        if let flag = extractFlag(from: name) {
            let chars = flag.unicodeScalars.compactMap { UnicodeScalar($0.value - 0x1F1E6 + 65).map(Character.init) }
            let rawCode = String(chars)
            let code = rawCode == "UK" ? "GB" : rawCode
            if let hit = catalog.first(where: { $0.code == code }) {
                return Tag(code: hit.code, flag: hit.flag, label: hit.label)
            }
            return Tag(code: code, flag: flag, label: code)
        }
        let lower = name.lowercased()
        for item in catalog {
            if item.words.contains(where: { lower.contains($0) }) {
                return Tag(code: item.code, flag: item.flag, label: item.label)
            }
        }
        return nil
    }

    static func displayNameStrippingLeadingFlag(_ name: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let flag = extractFlag(from: trimmed), trimmed.hasPrefix(flag) else { return trimmed }
        return String(trimmed.dropFirst(flag.count)).trimmingCharacters(in: .whitespacesAndNewlines)
    }
}

// MARK: - 1. Machined Proxy Node Picker (SpaceEditorSheet & SpacePurifySheet)

struct ShieldProxyNodePicker: View {
    let selectedGroup: String?
    let selectedNode: String?
    let selectorGroups: [String]
    let nodes: [String]
    let currentProxyNode: String?
    let nodeMeta: [String: MihomoNodeMeta]
    /// nodeName -> ownerSpaceName (for nodes already bound to another space)
    let occupiedNodes: [String: String]
    /// When true (SpaceEditorSheet), occupied nodes stay selectable with a shared-exit badge.
    /// When false (SpacePurifySheet), occupied nodes remain locked so a banned space avoids healthy peers.
    var allowOccupiedSelection: Bool = false
    var avoidNode: String? = nil
    var placeholder: String = "选择代理出口节点…"
    var allowUnbound: Bool = true
    var isLoading: Bool = false
    let palette: ShieldPalette
    var onSelectGroup: ((String) -> Void)? = nil
    let onSelectNode: (String?) -> Void
    let onRefreshNodes: () -> Void

    @StateObject private var isOpen = LocalState(false)
    @StateObject private var hover = LocalState(false)

    private var selectedFlag: String? {
        selectedNode.flatMap { ShieldNodeRegion.tag(for: $0)?.flag }
    }

    private var selectedMeta: MihomoNodeMeta? {
        selectedNode.flatMap { nodeMeta[$0] }
    }

    var body: some View {
        Button {
            ShieldSoundEngine.shared.play(.softTap)
            onRefreshNodes()
            isOpen.value.toggle()
        } label: {
            HStack(spacing: 9) {
                ZStack {
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .fill(
                            selectedNode != nil
                                ? palette.titaniumAccent.opacity(palette.isDark ? 0.18 : 0.11)
                                : palette.recessedTray
                        )
                        .frame(width: 24, height: 24)
                    if let flag = selectedFlag {
                        Text(flag)
                            .font(.system(size: 13))
                    } else {
                        Image(systemName: "arrow.triangle.branch")
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundColor(selectedNode != nil ? palette.titaniumAccent : palette.subtleLabelColor)
                    }
                }

                if let node = selectedNode {
                    Text(ShieldNodeRegion.displayNameStrippingLeadingFlag(node))
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                } else {
                    Text(placeholder)
                        .font(ShieldType.body2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                }

                Spacer(minLength: 4)

                if let meta = selectedMeta, let proto = meta.shortProtocolLabel {
                    Text(proto)
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(palette.recessedTray))
                }

                Image(systemName: "chevron.up.chevron.down")
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundColor(isOpen.value || hover.value ? palette.titaniumAccent : palette.subtleLabelColor)
                    .frame(width: 20, height: 20)
                    .background(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .fill(isOpen.value ? palette.titaniumAccent.opacity(palette.isDark ? 0.18 : 0.10) : Color.clear)
                    )
            }
            .padding(.leading, 8)
            .padding(.trailing, 9)
            .frame(maxWidth: .infinity)
            .frame(height: 40)
            .background(
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .fill(palette.inputSurface)
            )
            .overlay(
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .strokeBorder(
                        isOpen.value
                            ? palette.titaniumAccent.opacity(0.85)
                            : (hover.value ? palette.borderHover : palette.cardBorder),
                        lineWidth: isOpen.value ? 1.4 : 0.9
                    )
            )
            .shadow(
                color: isOpen.value
                    ? palette.titaniumAccent.opacity(palette.isDark ? 0.22 : 0.14)
                    : (palette.isDark ? .clear : palette.cardShadow),
                radius: isOpen.value ? 6 : 2,
                y: isOpen.value ? 0 : 1
            )
            .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .popover(isPresented: $isOpen.value, arrowEdge: .bottom) {
            ShieldProxyNodePopover(
                selectedGroup: selectedGroup,
                selectedNode: selectedNode,
                selectorGroups: selectorGroups,
                nodes: nodes,
                currentProxyNode: currentProxyNode,
                nodeMeta: nodeMeta,
                occupiedNodes: occupiedNodes,
                allowOccupiedSelection: allowOccupiedSelection,
                avoidNode: avoidNode,
                allowUnbound: allowUnbound,
                isLoading: isLoading,
                palette: palette,
                onSelectGroup: onSelectGroup,
                onSelectNode: { picked in
                    onSelectNode(picked)
                    isOpen.value = false
                },
                onRefreshNodes: onRefreshNodes
            )
        }
    }
}

private struct ShieldProxyNodePopover: View {
    let selectedGroup: String?
    let selectedNode: String?
    let selectorGroups: [String]
    let nodes: [String]
    let currentProxyNode: String?
    let nodeMeta: [String: MihomoNodeMeta]
    let occupiedNodes: [String: String]
    let allowOccupiedSelection: Bool
    let avoidNode: String?
    let allowUnbound: Bool
    let isLoading: Bool
    let palette: ShieldPalette
    let onSelectGroup: ((String) -> Void)?
    let onSelectNode: (String?) -> Void
    let onRefreshNodes: () -> Void

    @StateObject private var search = LocalState("")
    @StateObject private var regionFilter = LocalState<String?>(nil)
    @StateObject private var refreshHover = LocalState(false)
    @FocusState private var searchFocused: Bool

    private var availableRegions: [ShieldNodeRegion.Tag] {
        var counts: [ShieldNodeRegion.Tag: Int] = [:]
        for n in nodes {
            if let t = ShieldNodeRegion.tag(for: n) {
                counts[t, default: 0] += 1
            }
        }
        return counts.keys.sorted { (counts[$0] ?? 0) > (counts[$1] ?? 0) }
    }

    private var filteredNodes: [String] {
        let q = search.value.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return nodes.filter { name in
            if let rf = regionFilter.value, ShieldNodeRegion.tag(for: name)?.code != rf {
                return false
            }
            guard !q.isEmpty else { return true }
            let proto = nodeMeta[name]?.shortProtocolLabel?.lowercased() ?? ""
            let region = ShieldNodeRegion.tag(for: name)?.label.lowercased() ?? ""
            return name.lowercased().contains(q) || proto.contains(q) || region.contains(q)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                HStack(spacing: 7) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(searchFocused ? palette.titaniumAccent : palette.subtleLabelColor)
                    TextField("搜索节点名称、地区或协议…", text: $search.value)
                        .textFieldStyle(.plain)
                        .font(ShieldType.body2Regular)
                        .foregroundColor(palette.inkPrimary)
                        .focused($searchFocused)
                    if !search.value.isEmpty {
                        Button { search.value = "" } label: {
                            Image(systemName: "xmark.circle.fill")
                                .font(.system(size: 12))
                                .foregroundColor(palette.subtleLabelColor)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 10)
                .frame(height: 34)
                .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(palette.inputSurface))
                .overlay(
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .strokeBorder(searchFocused ? palette.titaniumAccent.opacity(0.75) : palette.cardBorder, lineWidth: searchFocused ? 1.2 : 0.8)
                )

                Button(action: onRefreshNodes) {
                    ZStack {
                        if isLoading {
                            ProgressView().controlSize(.mini).scaleEffect(0.75)
                        } else {
                            Image(systemName: "arrow.clockwise")
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundColor(refreshHover.value ? palette.inkPrimary : palette.labelColor)
                        }
                    }
                    .frame(width: 34, height: 34)
                    .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(refreshHover.value ? palette.recessedHover : palette.recessedTray))
                    .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))
                    .contentShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
                }
                .buttonStyle(ShieldTonalPressStyle())
                .onHover { h in withAnimation(ShieldMotion.hoverEase) { refreshHover.value = h } }
                .help("刷新代理软件节点列表")
            }

            if selectorGroups.count > 1, let onSelectGroup {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        Text("策略组")
                            .font(ShieldType.caption2Semibold)
                            .foregroundColor(palette.subtleLabelColor)
                        ForEach(selectorGroups, id: \.self) { g in
                            let active = g == selectedGroup
                            Button {
                                regionFilter.value = nil
                                onSelectGroup(g)
                            } label: {
                                Text(g)
                                    .font(ShieldType.caption2Semibold)
                                    .foregroundColor(active ? palette.primaryCTAForeground : palette.labelColor)
                                    .padding(.horizontal, 9)
                                    .frame(height: 24)
                                    .background(
                                        Capsule().fill(active ? AnyShapeStyle(palette.primaryCTAGradient) : AnyShapeStyle(palette.recessedTray))
                                    )
                                    .overlay(Capsule().strokeBorder(active ? Color.clear : palette.cardBorder, lineWidth: 0.65))
                            }
                            .buttonStyle(ShieldTonalPressStyle())
                        }
                    }
                }
            }

            if availableRegions.count >= 2 {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        regionChip(title: "全部 \(nodes.count)", active: regionFilter.value == nil) {
                            regionFilter.value = nil
                        }
                        ForEach(availableRegions) { reg in
                            regionChip(title: "\(reg.flag) \(reg.label)", active: regionFilter.value == reg.code) {
                                regionFilter.value = (regionFilter.value == reg.code) ? nil : reg.code
                            }
                        }
                    }
                }
            }

            if filteredNodes.isEmpty {
                VStack(spacing: 8) {
                    Image(systemName: nodes.isEmpty ? "network.slash" : "magnifyingglass")
                        .font(.system(size: 18, weight: .semibold))
                        .foregroundColor(palette.subtleLabelColor)
                    Text(nodes.isEmpty ? "当前策略组暂无可选代理节点" : "没有找到匹配的节点")
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                    Text(nodes.isEmpty ? "已自动过滤 DIRECT / REJECT 及套餐信息项，可切换上方策略组或选择手动代理" : "试试其他关键词或重置地区筛选")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                        .multilineTextAlignment(.center)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 24)
                .padding(.horizontal, 12)
            } else {
                ScrollView(.vertical, showsIndicators: true) {
                    LazyVStack(spacing: 4) {
                        ForEach(filteredNodes, id: \.self) { node in
                            ShieldProxyNodeRow(
                                name: node,
                                meta: nodeMeta[node],
                                isSelected: selectedNode == node,
                                isCurrentInProxy: currentProxyNode == node,
                                occupiedBy: occupiedNodes[node],
                                allowOccupiedSelection: allowOccupiedSelection,
                                isOldAvoidNode: avoidNode == node,
                                palette: palette
                            ) {
                                onSelectNode(node)
                            }
                        }
                    }
                    .padding(.vertical, 2)
                }
                .frame(maxHeight: 276)
            }

            if allowUnbound {
                Rectangle().fill(palette.dividerColor).frame(height: 1)
                ShieldPickerFooterButton(
                    icon: "hand.tap",
                    title: "不绑定节点（手动在代理软件切换）",
                    selected: selectedNode == nil,
                    palette: palette
                ) {
                    onSelectNode(nil)
                }
            }
        }
        .padding(14)
        .frame(width: 422)
        .onAppear {
            if nodes.count >= 6 { searchFocused = true }
        }
    }

    private func regionChip(title: String, active: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(ShieldType.caption2Semibold)
                .foregroundColor(active ? palette.titaniumAccent : palette.labelColor)
                .padding(.horizontal, 9)
                .frame(height: 24)
                .background(
                    Capsule().fill(active ? palette.titaniumAccent.opacity(palette.isDark ? 0.20 : 0.12) : palette.recessedTray)
                )
                .overlay(
                    Capsule().strokeBorder(active ? palette.titaniumAccent.opacity(0.45) : palette.cardBorder, lineWidth: 0.7)
                )
        }
        .buttonStyle(ShieldTonalPressStyle())
    }
}

private struct ShieldProxyNodeRow: View {
    let name: String
    let meta: MihomoNodeMeta?
    let isSelected: Bool
    let isCurrentInProxy: Bool
    let occupiedBy: String?
    let allowOccupiedSelection: Bool
    let isOldAvoidNode: Bool
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    private var isDisabled: Bool { occupiedBy != nil && !allowOccupiedSelection }

    var body: some View {
        let region = ShieldNodeRegion.tag(for: name)
        let cleanName = ShieldNodeRegion.displayNameStrippingLeadingFlag(name)
        Button(action: action) {
            HStack(spacing: 10) {
                ZStack {
                    RoundedRectangle(cornerRadius: 7.5, style: .continuous)
                        .fill(
                            isSelected
                                ? palette.safeGreen.opacity(palette.isDark ? 0.22 : 0.14)
                                : palette.recessedTray
                        )
                        .frame(width: 28, height: 28)
                    if let flag = region?.flag {
                        Text(flag).font(.system(size: 14))
                    } else {
                        Image(systemName: "globe")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(isSelected ? palette.safeGreen : palette.subtleLabelColor)
                    }
                }
                .opacity(isDisabled ? 0.52 : 1)

                VStack(alignment: .leading, spacing: 2.5) {
                    Text(cleanName)
                        .font(isSelected ? ShieldType.body2Semibold : ShieldType.body2Medium)
                        .foregroundColor(isDisabled ? palette.subtleLabelColor : palette.inkPrimary)
                        .lineLimit(1)
                        .truncationMode(.tail)

                    HStack(spacing: 6) {
                        if let owner = occupiedBy, !allowOccupiedSelection {
                            Text("已被「\(owner)」绑定")
                                .font(ShieldType.caption2Medium)
                                .foregroundColor(palette.subtleLabelColor)
                                .lineLimit(1)
                        } else {
                            if let proto = meta?.shortProtocolLabel {
                                Text(proto)
                                    .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                                    .foregroundColor(palette.subtleLabelColor)
                                    .lineLimit(1)
                            }
                            if let owner = occupiedBy {
                                Text("与「\(owner)」共用")
                                    .font(ShieldType.caption2Medium)
                                    .foregroundColor(palette.warnAmber)
                                    .lineLimit(1)
                            }
                            if isCurrentInProxy {
                                Text("代理当前正在用")
                                    .font(ShieldType.caption2Medium)
                                    .foregroundColor(palette.safeGreen)
                                    .lineLimit(1)
                            }
                            if isOldAvoidNode {
                                Text("净尘前旧节点 · 建议避开")
                                    .font(ShieldType.caption2Semibold)
                                    .foregroundColor(palette.warnAmber)
                                    .lineLimit(1)
                            }
                        }
                    }
                }

                Spacer(minLength: 6)

                if let ms = meta?.lastDelayMs, ms > 0, !isDisabled {
                    let lc = ShieldMetricsStyle.latencyColor(ms, safe: palette.safeGreen, warn: palette.warnAmber, danger: palette.dangerRed)
                    Text("\(ms)ms")
                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                        .foregroundColor(lc)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        .padding(.horizontal, 6.5)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(lc.opacity(palette.isDark ? 0.16 : 0.10)))
                }

                if isDisabled {
                    Image(systemName: "lock.fill")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(palette.subtleLabelColor.opacity(0.75))
                } else if isSelected {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: 14.5, weight: .semibold))
                        .foregroundColor(palette.safeGreen)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .background(
                RoundedRectangle(cornerRadius: 9.5, style: .continuous)
                    .fill(
                        isSelected
                            ? palette.safeGreen.opacity(palette.isDark ? 0.14 : 0.08)
                            : (hover.value && !isDisabled ? palette.recessedTray : Color.clear)
                    )
            )
            .overlay(
                RoundedRectangle(cornerRadius: 9.5, style: .continuous)
                    .strokeBorder(
                        isSelected ? palette.safeGreen.opacity(0.32) : Color.clear,
                        lineWidth: 0.8
                    )
            )
            .contentShape(RoundedRectangle(cornerRadius: 9.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .disabled(isDisabled)
    }
}

struct ShieldPickerFooterButton: View {
    let icon: String
    let title: String
    let selected: Bool
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: icon)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(selected ? palette.titaniumAccent : palette.subtleLabelColor)
                Text(title)
                    .font(selected ? ShieldType.captionSemibold : ShieldType.captionMedium)
                    .foregroundColor(selected ? palette.inkPrimary : palette.labelColor)
                    .lineLimit(1)
                    .truncationMode(.tail)
                Spacer(minLength: 6)
                if selected {
                    Image(systemName: "checkmark")
                        .font(.system(size: 11.5, weight: .bold))
                        .foregroundColor(palette.safeGreen)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7.5)
            .background(
                RoundedRectangle(cornerRadius: 8.5, style: .continuous)
                    .fill(hover.value || selected ? palette.recessedTray : Color.clear)
            )
            .contentShape(RoundedRectangle(cornerRadius: 8.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
