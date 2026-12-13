import SwiftUI

// MARK: - 同地区自动换节点 — settings rows + radar "last switch" line

/// 「系统设置」: the opt-in switch plus which mihomo group Claude uses (auto-detected or manual).
struct NodeSwitchSettingsRows: View {
    @ObservedObject var switcher: MihomoNodeSwitcher
    let palette: ShieldPalette

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 14) {
                iconTile("arrow.triangle.swap", on: switcher.autoSwitchEnabled)
                VStack(alignment: .leading, spacing: 2.5) {
                    Text("同地区自动换节点")
                        .font(ShieldType.bodyMedium)
                        .foregroundColor(palette.inkPrimary)
                    Text("节点变差时自动切换到同地区更好节点，不跨国；关闭时仅提醒")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .lineLimit(1)
                }
                Spacer(minLength: 14)
                ShieldSwitch(isOn: switcher.autoSwitchEnabled, palette: palette) {
                    switcher.autoSwitchEnabled.toggle()
                }
            }
            .padding(.horizontal, 22)
            .padding(.vertical, 15)

            Rectangle()
                .fill(palette.dividerColor)
                .frame(height: 1)
                .padding(.leading, 70)

            HStack(spacing: 10) {
                Text("策略组")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.labelColor)
                Spacer(minLength: 10)
                ShieldPolicyGroupPicker(
                    selectedGroup: switcher.preferredGroup,
                    detectedGroup: switcher.detectedGroup,
                    groups: switcher.selectorGroups,
                    groupNodes: switcher.groupNodes,
                    groupCurrentNode: switcher.groupCurrentNode,
                    palette: palette,
                    onSelect: { switcher.preferredGroup = $0 },
                    onRefresh: { switcher.refreshSelectorGroups() }
                )
            }
            .padding(.leading, 70)
            .padding(.trailing, 22)
            .padding(.vertical, 12)
            .onAppear { switcher.refreshSelectorGroups() }
        }
    }

    private func iconTile(_ name: String, on: Bool) -> some View {
        ZStack {
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .fill(palette.recessedTray)
                .frame(width: 34, height: 34)
            Image(systemName: name)
                .font(.system(size: 14, weight: .semibold))
                .foregroundColor(on ? palette.safeGreen : palette.subtleLabelColor)
        }
    }
}

/// Radar hero: "最近一次自动换节点：今天 14:02 · 切到「…」" (only when one happened recently).
struct ShieldLastNodeSwitchLine: View {
    @ObservedObject var store: ShieldEventsStore
    let palette: ShieldPalette

    var body: some View {
        if let ts = store.summary?.last_node_switch_ts {
            HStack(spacing: 6) {
                Image(systemName: "arrow.triangle.swap")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(palette.titaniumAccent)
                Text("最近一次自动换节点：\(Self.when(ts)) · 切到「\(store.summary?.last_node_switch_to ?? "")」")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
            }
        }
    }

    private static let todayFormatter: DateFormatter = {
        let f = DateFormatter(); f.dateFormat = "今天 HH:mm"; return f
    }()
    private static let yesterdayFormatter: DateFormatter = {
        let f = DateFormatter(); f.dateFormat = "昨天 HH:mm"; return f
    }()
    private static let dateFormatter: DateFormatter = {
        let f = DateFormatter(); f.dateFormat = "M月d日 HH:mm"; return f
    }()

    static func when(_ ts: Int64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(ts))
        if Calendar.current.isDateInToday(date) { return todayFormatter.string(from: date) }
        if Calendar.current.isDateInYesterday(date) { return yesterdayFormatter.string(from: date) }
        return dateFormatter.string(from: date)
    }
}
