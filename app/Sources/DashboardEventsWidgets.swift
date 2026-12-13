import SwiftUI

struct GuardianRecoveryPurityCard: View {
    let recovery: GuardianRecoveryStats
    let purityTrend: [GuardianPurityPoint]
    let spaces: [GuardianSpaceShare]
    let profiles: [IdentityProfileModel]
    let selectedSpaceID: String?
    let wide: Bool
    let palette: ShieldPalette
    let onSelectSpace: (String) -> Void

    @StateObject private var hoverPurityIdx = LocalState<Int?>(nil)

    private var showSpacesBar: Bool {
        profiles.count > 1 && spaces.count > 1
    }

    var body: some View {
        ShieldCard(palette: palette, padding: 18, radius: ShieldRadius.card) {
            VStack(alignment: .leading, spacing: 16) {
                if wide {
                    HStack(alignment: .top, spacing: 20) {
                        recoveryPanel.frame(maxWidth: .infinity, alignment: .leading)
                        Rectangle().fill(palette.dividerColor).frame(width: 1).padding(.vertical, 2)
                        purityPanel.frame(maxWidth: .infinity, alignment: .leading)
                    }
                } else {
                    VStack(alignment: .leading, spacing: 16) {
                        recoveryPanel
                        Rectangle().fill(palette.dividerColor).frame(height: 1)
                        purityPanel
                    }
                }

                if showSpacesBar {
                    Rectangle().fill(palette.dividerColor).frame(height: 1)
                    spacesShareStrip
                }
            }
        }
    }

    private var recoveryPanel: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Text("自动复原效能")
                    .font(ShieldType.headline)
                    .foregroundColor(palette.inkPrimary)
                Spacer(minLength: 4)
                Text(recovery.sampleCount > 0 ? "\(recovery.sampleCount) 次复原样本" : "暂无复原样本")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
                    .monospacedDigit()
            }

            if recovery.sampleCount == 0 {
                Text("当网络波动触发断流并自动核验复原后，这里会展示真实耗时分布。")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
                    .frame(maxWidth: .infinity, minHeight: 112, alignment: .center)
            } else {
                HStack(spacing: 10) {
                    recoveryStatPill(label: "最快", value: recovery.fastest.map(ShieldTimelineRow.durationText) ?? "—", tint: palette.safeGreen)
                    recoveryStatPill(label: "中位", value: recovery.median.map(ShieldTimelineRow.durationText) ?? "—", tint: palette.titaniumAccent)
                    recoveryStatPill(label: "平均", value: recovery.average.map(ShieldTimelineRow.durationText) ?? "—", tint: palette.inkPrimary)
                }

                VStack(spacing: 7) {
                    ForEach(Array(recovery.buckets.enumerated()), id: \.element.id) { idx, bucket in
                        let barColor: Color = idx == 0 ? palette.safeGreen : (idx == 1 ? palette.titaniumAccent : (idx == 2 ? palette.warnAmber : palette.claudeSpark))
                        HStack(spacing: 8) {
                            Text(bucket.label)
                                .font(ShieldType.caption2Medium)
                                .foregroundColor(palette.labelColor)
                                .frame(width: 62, alignment: .leading)
                            GeometryReader { g in
                                ZStack(alignment: .leading) {
                                    Capsule().fill(palette.recessedTray)
                                    if bucket.count > 0 {
                                        Capsule()
                                            .fill(barColor.opacity(0.88))
                                            .frame(width: max(6, g.size.width * CGFloat(bucket.share)))
                                    }
                                }
                            }
                            .frame(height: 6)
                            Text("\(bucket.count) 次")
                                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                                .foregroundColor(bucket.count > 0 ? palette.inkPrimary : palette.subtleLabelColor)
                                .frame(width: 42, alignment: .trailing)
                        }
                    }
                }
            }
        }
    }

    private func recoveryStatPill(label: String, value: String, tint: Color) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label)
                .font(.system(size: 10.5, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
            Text(value)
                .font(.system(size: 14, weight: .bold, design: .rounded))
                .foregroundColor(tint)
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.76)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.recessedTray.opacity(0.75)))
    }

    private var purityPanel: some View {
        let hovered = hoverPurityIdx.value.flatMap { idx in (0..<purityTrend.count).contains(idx) ? purityTrend[idx] : nil }
        let latest = purityTrend.last
        let focusPt = hovered ?? latest

        return VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .center, spacing: 6) {
                Text("出口纯净度走势")
                    .font(ShieldType.headline)
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                if purityTrend.count >= 2 {
                    Text("S 级 ≥90")
                        .font(.system(size: 10, weight: .semibold, design: .monospaced))
                        .foregroundColor(palette.safeGreen)
                        .padding(.horizontal, 6)
                        .frame(height: 18)
                        .background(Capsule().fill(palette.safeGreen.opacity(palette.isDark ? 0.16 : 0.10)))
                }
                Spacer(minLength: 4)
                if let pt = focusPt {
                    HStack(spacing: 5) {
                        Text("\(pt.score) 分")
                            .font(.system(size: 12.5, weight: .bold, design: .monospaced))
                            .foregroundColor(scoreColor(pt.score))
                        Text("\(pt.grade) 级 · \(pt.label)")
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(palette.subtleLabelColor)
                            .lineLimit(1)
                    }
                } else {
                    Text("待巡检积累")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                }
            }

            if purityTrend.count < 2 {
                VStack(spacing: 6) {
                    if let only = latest {
                        Text("\(only.score) 分（\(only.grade) 级）")
                            .font(.system(size: 20, weight: .bold, design: .rounded))
                            .foregroundColor(scoreColor(only.score))
                            .monospacedDigit()
                        Text("已记录 1 次有效巡检（\(only.label)），累积 2 次后自动绘制纯净度走势曲线。")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                            .multilineTextAlignment(.center)
                    } else {
                        Text("暂无已完成的巡检纯净度记录，开启日常巡检或手动网络体检后将如实记录。")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                            .multilineTextAlignment(.center)
                    }
                }
                .frame(maxWidth: .infinity, minHeight: 112)
            } else {
                purityChartCanvas.frame(height: 118)
            }
        }
    }

    private var purityChartCanvas: some View {
        GeometryReader { geo in
            let w = max(1, geo.size.width)
            let h = max(1, geo.size.height)
            let leftPad: CGFloat = 28
            let rightPad: CGFloat = 10
            let topPad: CGFloat = 10
            let bottomPad: CGFloat = 20
            let plotW = max(1, w - leftPad - rightPad)
            let plotH = max(1, h - topPad - bottomPad)
            let scores = purityTrend.map(\.score)
            let rawMin = scores.min() ?? 60
            let minS = max(0, min(70, (rawMin / 10) * 10 - 10))
            let maxS = 100
            let span = max(20, maxS - minS)
            let count = purityTrend.count
            let stepX = plotW / CGFloat(max(1, count - 1))
            let yForScore: (Int) -> CGFloat = { s in
                let norm = Double(s - minS) / Double(span)
                return topPad + plotH * CGFloat(1.0 - max(0, min(1, norm)))
            }
            let coords: [CGPoint] = purityTrend.enumerated().map { idx, pt in
                CGPoint(x: leftPad + stepX * CGFloat(idx), y: yForScore(pt.score))
            }
            let y90 = yForScore(90)

            ZStack(alignment: .topLeading) {
                Canvas { ctx, _ in
                    ctx.fill(
                        Path(CGRect(x: leftPad, y: topPad, width: plotW, height: max(0, y90 - topPad))),
                        with: .color(palette.safeGreen.opacity(palette.isDark ? 0.09 : 0.06))
                    )
                    var ref90 = Path()
                    ref90.move(to: CGPoint(x: leftPad, y: y90))
                    ref90.addLine(to: CGPoint(x: w - rightPad, y: y90))
                    ctx.stroke(ref90, with: .color(palette.safeGreen.opacity(0.36)), style: StrokeStyle(lineWidth: 0.85, dash: [3, 4]))

                    var baseLine = Path()
                    baseLine.move(to: CGPoint(x: leftPad, y: topPad + plotH))
                    baseLine.addLine(to: CGPoint(x: w - rightPad, y: topPad + plotH))
                    ctx.stroke(baseLine, with: .color(palette.dividerColor), style: StrokeStyle(lineWidth: 0.85))

                    let curve = SmoothChartPath.monotoneCurve(through: coords)
                    var area = curve
                    if let last = coords.last, let first = coords.first {
                        area.addLine(to: CGPoint(x: last.x, y: topPad + plotH))
                        area.addLine(to: CGPoint(x: first.x, y: topPad + plotH))
                        area.closeSubpath()
                    }
                    let lineColor = scoreColor(purityTrend.last?.score ?? 90)
                    ctx.fill(
                        area,
                        with: .linearGradient(
                            Gradient(colors: [lineColor.opacity(palette.isDark ? 0.26 : 0.16), lineColor.opacity(0.0)]),
                            startPoint: CGPoint(x: 0, y: topPad),
                            endPoint: CGPoint(x: 0, y: topPad + plotH)
                        )
                    )
                    ctx.stroke(curve, with: .color(lineColor), style: StrokeStyle(lineWidth: 2.0, lineCap: .round, lineJoin: .round))

                    for (idx, pt) in coords.enumerated() {
                        let isHov = hoverPurityIdx.value == idx
                        let isLast = idx == coords.count - 1
                        if isHov || isLast {
                            let c = scoreColor(purityTrend[idx].score)
                            ctx.fill(Path(ellipseIn: CGRect(x: pt.x - 4.5, y: pt.y - 4.5, width: 9, height: 9)), with: .color(c.opacity(0.24)))
                            ctx.fill(Path(ellipseIn: CGRect(x: pt.x - 2.8, y: pt.y - 2.8, width: 5.6, height: 5.6)), with: .color(c))
                        }
                    }
                }

                // Clean Y-axis ticks (guard 100 vs 90 collision when minS is low)
                let yTicks: [(Int, CGFloat)] = (y90 - topPad >= 14)
                    ? [(100, topPad), (90, y90), (minS, topPad + plotH)]
                    : [(90, y90), (minS, topPad + plotH)]
                ForEach(yTicks, id: \.0) { val, y in
                    Text("\(val)")
                        .font(.system(size: 10, weight: .medium, design: .monospaced))
                        .foregroundColor(val == 90 ? palette.safeGreen.opacity(0.88) : palette.subtleLabelColor)
                        .frame(width: leftPad - 6, alignment: .trailing)
                        .position(x: (leftPad - 6) / 2, y: y)
                }

                if let first = purityTrend.first, let last = purityTrend.last {
                    HStack {
                        Text(first.label)
                        Spacer()
                        if purityTrend.count >= 5 {
                            Text(purityTrend[purityTrend.count / 2].label)
                            Spacer()
                        }
                        Text(last.label)
                    }
                    .font(.system(size: 10, weight: .medium, design: .monospaced))
                    .foregroundColor(palette.subtleLabelColor)
                    .padding(.leading, leftPad)
                    .padding(.trailing, rightPad)
                    .offset(y: topPad + plotH + 5)
                }
            }
            .contentShape(Rectangle())
            .onContinuousHover { phase in
                switch phase {
                case .active(let loc):
                    let frac = (loc.x - leftPad) / max(1, plotW)
                    let idx = max(0, min(count - 1, Int((frac * CGFloat(max(1, count - 1))).rounded())))
                    if idx != hoverPurityIdx.value { hoverPurityIdx.value = idx }
                case .ended:
                    hoverPurityIdx.value = nil
                }
            }
        }
    }

    private var spacesShareStrip: some View {
        let lookup = Dictionary(uniqueKeysWithValues: profiles.map { ($0.id, $0) })
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("多身份空间防护分布")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.inkPrimary)
                Spacer()
                Text("点击空间标签筛选明细")
                    .font(.system(size: 10.5, weight: .medium))
                    .foregroundColor(palette.subtleLabelColor)
            }
            GeometryReader { g in
                HStack(spacing: 3) {
                    ForEach(spaces) { sp in
                        let col = palette.profileColor(lookup[sp.id]?.color ?? "jade")
                        RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                            .fill(col.opacity(selectedSpaceID == nil || selectedSpaceID == sp.id ? 0.88 : 0.30))
                            .frame(width: max(8, (g.size.width - CGFloat(max(0, spaces.count - 1)) * 3) * CGFloat(sp.share)))
                    }
                }
            }
            .frame(height: 7)

            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) {
                    spaceChipButtons(lookup: lookup)
                }
                LazyVGrid(
                    columns: [GridItem(.adaptive(minimum: 112), spacing: 8)],
                    alignment: .leading,
                    spacing: 6
                ) {
                    spaceChipButtons(lookup: lookup)
                }
            }
        }
    }

    @ViewBuilder
    private func spaceChipButtons(lookup: [String: IdentityProfileModel]) -> some View {
        ForEach(spaces) { sp in
            let prof = lookup[sp.id]
            let col = palette.profileColor(prof?.color ?? "jade")
            let active = selectedSpaceID == sp.id
            Button {
                onSelectSpace(sp.id)
            } label: {
                HStack(spacing: 5) {
                    Circle().fill(col).frame(width: 6, height: 6)
                    Text(prof?.name ?? sp.id)
                        .font(ShieldType.caption2Semibold)
                        .foregroundColor(active ? col : palette.labelColor)
                        .lineLimit(1)
                    Text("\(Int((sp.share * 100).rounded()))%")
                        .font(.system(size: 10.5, weight: .medium, design: .monospaced))
                        .foregroundColor(palette.subtleLabelColor)
                }
                .padding(.horizontal, 8)
                .frame(height: 22)
                .background(Capsule().fill(active ? col.opacity(palette.isDark ? 0.18 : 0.12) : palette.recessedTray.opacity(0.65)))
                .contentShape(Capsule())
            }
            .buttonStyle(.plain)
        }
    }

    private func scoreColor(_ score: Int) -> Color {
        ShieldMetricsStyle.purityColor(score, safe: palette.safeGreen, warn: palette.warnAmber, danger: palette.dangerRed)
    }
}

struct GuardianAchievementWallCard: View {
    let achievements: [GuardianAchievement]
    let unlockedCount: Int
    let palette: ShieldPalette

    @StateObject private var selectedID = LocalState<String?>(nil)

    private var activeBadge: GuardianAchievement? {
        if let id = selectedID.value, let found = achievements.first(where: { $0.id == id }) {
            return found
        }
        return achievements.first(where: \.unlocked) ?? achievements.first
    }

    var body: some View {
        let cols = [
            GridItem(.flexible(), spacing: 10),
            GridItem(.flexible(), spacing: 10),
            GridItem(.flexible(), spacing: 10)
        ]

        return ShieldCard(palette: palette, padding: 20, radius: ShieldRadius.card) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("守护里程碑")
                            .font(ShieldType.headline)
                            .foregroundColor(palette.inkPrimary)
                        Text("近 30 天真实防护达成")
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                    Spacer()
                    Text("\(unlockedCount) / \(achievements.count)")
                        .font(ShieldType.monoCaption)
                        .foregroundColor(palette.labelColor)
                        .padding(.horizontal, 9)
                        .frame(height: 22)
                        .background(Capsule().fill(palette.recessedTray))
                }

                LazyVGrid(columns: cols, spacing: 10) {
                    ForEach(achievements) { badge in
                        QuietMilestoneTile(
                            badge: badge,
                            selected: activeBadge?.id == badge.id,
                            palette: palette
                        ) {
                            withAnimation(ShieldMotion.snappySpring) {
                                selectedID.value = badge.id
                            }
                        }
                    }
                }

                if let active = activeBadge {
                    HStack(spacing: 10) {
                        Image(systemName: active.unlocked ? active.icon : "lock.fill")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(active.unlocked ? palette.claudeSpark : palette.subtleLabelColor)
                            .frame(width: 24, height: 24)
                            .background(Circle().fill((active.unlocked ? palette.claudeSpark : palette.subtleLabelColor).opacity(palette.isDark ? 0.18 : 0.11)))
                        Text(active.story)
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(palette.recessedTray.opacity(0.75)))
                }
            }
        }
    }
}

private struct QuietMilestoneTile: View {
    let badge: GuardianAchievement
    let selected: Bool
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        let tint = badge.accent == .emerald || badge.accent == .teal ? palette.safeGreen : palette.claudeSpark
        let fgIcon = badge.unlocked ? tint : palette.subtleLabelColor.opacity(0.50)

        return Button(action: action) {
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Image(systemName: badge.icon)
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(fgIcon)
                        .frame(width: 26, height: 26)
                        .background(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .fill(badge.unlocked ? tint.opacity(palette.isDark ? 0.16 : 0.10) : palette.cardSurface.opacity(0.45))
                        )
                    Spacer()
                    if badge.unlocked {
                        Circle().fill(tint).frame(width: 5.5, height: 5.5)
                    }
                }

                Text(badge.title)
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(badge.unlocked ? palette.inkPrimary : palette.labelColor)
                    .lineLimit(1)

                if badge.unlocked {
                    Text(badge.statLine)
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                        .monospacedDigit()
                        .lineLimit(1)
                        .minimumScaleFactor(0.88)
                } else {
                    ShieldMeterBar(value: max(0.06, badge.progress), tint: palette.subtleLabelColor.opacity(0.55), palette: palette, height: 3.5)
                        .padding(.top, 3)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 11)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: 13, style: .continuous)
                    .fill(
                        selected
                            ? palette.recessedHover.opacity(palette.isDark ? 0.85 : 0.72)
                            : palette.recessedTray.opacity(badge.unlocked ? 0.58 : 0.36)
                    )
            )
            .overlay(
                RoundedRectangle(cornerRadius: 13, style: .continuous)
                    .strokeBorder(
                        selected
                            ? (badge.unlocked ? tint.opacity(0.48) : palette.borderHover)
                            : (hover.value ? palette.borderHover : Color.clear),
                        lineWidth: 1.0
                    )
            )
            .contentShape(RoundedRectangle(cornerRadius: 13, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
