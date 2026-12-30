import Cocoa
import SwiftUI

// MARK: - Kernel Firewall (pf) Rules Inspector (Memoized · BoardUI Segmented Ledger)

struct PfRulesInspectorView: View {
    let status: PfGuardStatusModel
    let palette: ShieldPalette
    let onCopied: (String) -> Void

    @StateObject private var mode = LocalState<PfRulesViewMode>(.summary)
    @StateObject private var expandedGroupIDs = LocalState<Set<String>>([])
    @StateObject private var justCopied = LocalState(false)
    @StateObject private var copyResetToken = LocalState<UUID?>(nil)
    @StateObject private var copyHovered = LocalState(false)
    @StateObject private var cachedSnap = LocalState<PfRulesParsedSnapshot?>(nil)

    private var snapshot: PfRulesParsedSnapshot {
        cachedSnap.value ?? PfRulesParser.parse(status)
    }

    var body: some View {
        let snap = snapshot

        VStack(alignment: .leading, spacing: 0) {
            headerBar(snap: snap)
            Rectangle().fill(palette.dividerColor).frame(height: 1)

            if mode.value == .summary {
                summaryLedger(snap: snap)
            } else {
                rawRulesSurface(snap: snap)
            }
        }
        .background(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .fill(palette.recessedTray.opacity(palette.isDark ? 0.42 : 0.45))
        )
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.75)
        )
        .onAppear {
            if cachedSnap.value == nil { cachedSnap.value = PfRulesParser.parse(status) }
        }
        .onChange(of: status.loaded_rules) { _ in
            cachedSnap.value = PfRulesParser.parse(status)
        }
    }

    // MARK: - Single-Row Header with Expand All & Segmented View Switcher

    private func headerBar(snap: PfRulesParsedSnapshot) -> some View {
        let allIDs = Set(snap.groups.map(\.id))
        let allExpanded = !allIDs.isEmpty && expandedGroupIDs.value.isSuperset(of: allIDs)

        return HStack(spacing: 8) {
            Text(status.anchor_name)
                .font(ShieldType.monoCaption)
                .foregroundColor(palette.inkPrimary.opacity(0.80))
                .lineLimit(1)

            Text("·")
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.subtleLabelColor.opacity(0.65))

            Text("放行 \(snap.allowCount) · 阻断 \(snap.blockCount)")
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)

            Spacer(minLength: 10)

            if mode.value == .summary && snap.groups.count > 1 {
                Button {
                    withAnimation(ShieldMotion.hoverEase) {
                        expandedGroupIDs.value = allExpanded ? [] : allIDs
                    }
                } label: {
                    Text(allExpanded ? "全部收起" : "展开全部")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.labelColor)
                        .padding(.horizontal, 8)
                        .frame(height: 24)
                        .contentShape(Rectangle())
                }
                .buttonStyle(ShieldTonalPressStyle())
            }

            ShieldSegmentedControl(
                items: PfRulesViewMode.allCases.map { .init(id: $0, title: $0.label) },
                selection: mode.value,
                fullWidth: false,
                height: 24,
                palette: palette
            ) { mode.value = $0 }

            Button {
                let text = PfRulesFormatter.copyText(snap, mode: mode.value)
                let toast = mode.value == .raw ? "已复制原始防火墙规则" : "已复制防火墙规则摘要"
                copyToClipboard(text, toast: toast)
            } label: {
                HStack(spacing: 4.5) {
                    Image(systemName: justCopied.value ? "checkmark" : "doc.on.doc")
                        .font(.system(size: 11, weight: .medium))
                    Text(justCopied.value ? "已复制" : "复制")
                        .font(ShieldType.captionMedium)
                }
                .foregroundColor(
                    justCopied.value
                        ? palette.safeGreen
                        : (copyHovered.value ? palette.inkPrimary : palette.labelColor)
                )
                .padding(.horizontal, 8)
                .frame(height: 26)
                .background(
                    RoundedRectangle(cornerRadius: 6, style: .continuous)
                        .fill(copyHovered.value ? palette.inkPrimary.opacity(palette.isDark ? 0.08 : 0.045) : Color.clear)
                )
                .contentShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
            }
            .buttonStyle(ShieldTonalPressStyle())
            .onHover { h in withAnimation(ShieldMotion.hoverEase) { copyHovered.value = h } }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8.5)
        .background(palette.recessedTray.opacity(palette.isDark ? 0.56 : 0.52))
    }

    // MARK: - Quiet Semantic-Dot Rule Ledger

    private func summaryLedger(snap: PfRulesParsedSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(snap.groups.enumerated()), id: \.element.id) { idx, group in
                let isExpanded = expandedGroupIDs.value.contains(group.id)
                PfRuleLedgerRow(
                    group: group,
                    isExpanded: isExpanded,
                    palette: palette
                ) {
                    withAnimation(ShieldMotion.hoverEase) {
                        if isExpanded {
                            expandedGroupIDs.value.remove(group.id)
                        } else {
                            expandedGroupIDs.value.insert(group.id)
                        }
                    }
                }

                if idx < snap.groups.count - 1 {
                    Rectangle()
                        .fill(palette.dividerColor)
                        .frame(height: 1)
                        .padding(.leading, 14)
                }
            }
        }
    }

    // MARK: - Monospace Raw pfctl Surface with Line Numbers

    private func rawRulesSurface(snap: PfRulesParsedSnapshot) -> some View {
        ScrollView([.vertical, .horizontal], showsIndicators: true) {
            VStack(alignment: .leading, spacing: 4) {
                ForEach(Array(snap.rawLines.enumerated()), id: \.offset) { idx, line in
                    HStack(alignment: .firstTextBaseline, spacing: 12) {
                        Text(String(format: "%2d", idx + 1))
                            .font(.system(size: 11, weight: .medium, design: .monospaced))
                            .foregroundColor(palette.subtleLabelColor.opacity(0.65))
                            .frame(width: 22, alignment: .trailing)
                        Text(line)
                            .font(.system(size: 12, weight: .regular, design: .monospaced))
                            .foregroundColor(palette.inkPrimary.opacity(0.86))
                            .textSelection(.enabled)
                            .fixedSize(horizontal: true, vertical: false)
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(minHeight: 130, maxHeight: 248)
    }

    // MARK: - Clipboard Helper

    private func copyToClipboard(_ text: String, toast: String) {
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString(text, forType: .string)

        let token = UUID()
        copyResetToken.value = token
        withAnimation(ShieldMotion.hoverEase) {
            justCopied.value = true
        }
        onCopied(toast)

        DispatchQueue.main.asyncAfter(deadline: .now() + 1.6) {
            if copyResetToken.value == token {
                withAnimation(ShieldMotion.hoverEase) {
                    justCopied.value = false
                }
            }
        }
    }
}

// MARK: - Single Rule Row

private struct PfRuleLedgerRow: View {
    let group: PfRuleGroup
    let isExpanded: Bool
    let palette: ShieldPalette
    let onToggle: () -> Void

    @StateObject private var hovered = LocalState(false)

    var body: some View {
        let isBlock = group.action == .block
        let dotColor = isBlock ? palette.warnAmber : palette.safeGreen

        VStack(alignment: .leading, spacing: 0) {
            Button(action: onToggle) {
                HStack(alignment: .top, spacing: 12) {
                    HStack(spacing: 5) {
                        Circle().fill(dotColor).frame(width: 6, height: 6)
                        Text(group.action.label)
                            .font(isBlock ? ShieldType.captionSemibold : ShieldType.captionMedium)
                            .foregroundColor(isBlock ? palette.inkPrimary : palette.labelColor)
                    }
                    .padding(.horizontal, 8)
                    .frame(height: 22)
                    .background(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .fill(isBlock ? palette.inkPrimary.opacity(palette.isDark ? 0.14 : 0.075) : Color.clear)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .strokeBorder(isBlock ? Color.clear : palette.cardBorder, lineWidth: 0.75)
                    )
                    .padding(.top, 1)

                    VStack(alignment: .leading, spacing: 3) {
                        Text(group.title)
                            .font(ShieldType.body2Medium)
                            .foregroundColor(palette.inkPrimary)

                        Text(group.detail)
                            .font(ShieldType.monoCaption)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(2)
                            .fixedSize(horizontal: false, vertical: true)
                    }

                    Spacer(minLength: 12)

                    HStack(spacing: 6) {
                        Text("\(group.ruleCount) 条")
                            .font(ShieldType.monoCaption)
                            .foregroundColor(palette.subtleLabelColor)

                        Image(systemName: "chevron.right")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(
                                palette.subtleLabelColor.opacity(hovered.value || isExpanded ? 0.85 : 0.45)
                            )
                            .rotationEffect(.degrees(isExpanded ? 90 : 0))
                    }
                    .padding(.top, 2)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 11)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    hovered.value
                        ? palette.inkPrimary.opacity(palette.isDark ? 0.032 : 0.022)
                        : Color.clear
                )
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { h in withAnimation(ShieldMotion.hoverEase) { hovered.value = h } }

            if isExpanded {
                let isTall = group.rawLines.count > 6
                HStack(alignment: .top, spacing: 10) {
                    Rectangle()
                        .fill(palette.dividerColor)
                        .frame(width: 1.5)
                        .padding(.vertical, 2)

                    ScrollView(isTall ? [.vertical, .horizontal] : .horizontal, showsIndicators: isTall) {
                        Text(group.rawLines.joined(separator: "\n"))
                            .font(.system(size: 12, weight: .regular, design: .monospaced))
                            .foregroundColor(palette.labelColor)
                            .lineSpacing(4)
                            .textSelection(.enabled)
                            .fixedSize(horizontal: true, vertical: true)
                    }
                    .frame(maxHeight: isTall ? 152 : nil)
                }
                .padding(.leading, 68)
                .padding(.trailing, 14)
                .padding(.bottom, 11)
                .transition(.opacity)
            }
        }
    }
}
