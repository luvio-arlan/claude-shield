import SwiftUI

// MARK: - 防护记录 Quiet Bento Widgets: Single-Tone Pulse Rhythm & Minimalist Milestone Shelf

// MARK: - 1. Restrained Terracotta Pulse Bar Chart (24h / 14d / 30d with Hover Scrub)

struct GuardianPulseChartCard: View {
    let buckets: [GuardianPulseBucket]
    @Binding var granularity: EventsPulseGranularity
    let palette: ShieldPalette

    @StateObject private var hoverIdx = LocalState<Int?>(nil)

    private var maxVal: UInt64 {
        max(1, buckets.map(\.totalCount).max() ?? 1)
    }

    private var activeSlotsCount: Int {
        buckets.filter { $0.totalCount > 0 }.count
    }

    private var subtitleText: String? {
        if let idx = hoverIdx.value, idx >= 0, idx < buckets.count {
            return buckets[idx].hoverSummary
        }
        return activeSlotsCount == 0 ? "所选周期平稳运行" : nil
    }

    var body: some View {
        ShieldCard(palette: palette, padding: 18, radius: 18) {
            VStack(alignment: .leading, spacing: 11) {
                HStack(alignment: .center, spacing: 8) {
                    Text("拦截脉冲")
                        .font(ShieldType.headline)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)

                    Spacer(minLength: 4)

                    compactGranularityPicker
                }

                if subtitleText != nil || (activeSlotsCount > 0 && hoverIdx.value == nil) {
                    HStack(spacing: 8) {
                        if let text = subtitleText {
                            Text(text)
                                .font(ShieldType.captionRegular)
                                .foregroundColor(hoverIdx.value != nil ? palette.inkPrimary : palette.subtleLabelColor)
                                .lineLimit(1)
                                .minimumScaleFactor(0.9)
                        }
                        Spacer(minLength: 4)
                        if activeSlotsCount > 0 && hoverIdx.value == nil {
                            Text("峰值 \(maxVal)")
                                .font(ShieldType.monoCaption)
                                .foregroundColor(palette.subtleLabelColor)
                                .fixedSize(horizontal: true, vertical: false)
                        }
                    }
                }

                pulseBarCanvas
                    .frame(minHeight: 146, maxHeight: .infinity)
            }
            .frame(maxHeight: .infinity, alignment: .top)
        }
    }

    private var compactGranularityPicker: some View {
        HStack(spacing: 2) {
            ForEach(EventsPulseGranularity.allCases) { item in
                let active = item == granularity
                Button {
                    withAnimation(ShieldMotion.snappySpring) {
                        hoverIdx.value = nil
                        granularity = item
                    }
                } label: {
                    Text(item.title)
                        .font(.system(size: 11.5, weight: active ? .semibold : .medium))
                        .foregroundColor(active ? palette.inkPrimary : palette.labelColor)
                        .fixedSize(horizontal: true, vertical: false)
                        .padding(.horizontal, 8)
                        .frame(height: 23)
                        .background(
                            RoundedRectangle(cornerRadius: 6.5, style: .continuous)
                                .fill(active ? palette.activeSegmentFill : Color.clear)
                                .shadow(color: active ? palette.cardShadow : .clear, radius: 2, y: 0.5)
                        )
                        .contentShape(RoundedRectangle(cornerRadius: 6.5, style: .continuous))
                }
                .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
            }
        }
        .padding(2.5)
        .background(RoundedRectangle(cornerRadius: 8.5, style: .continuous).fill(palette.recessedTray))
        .overlay(RoundedRectangle(cornerRadius: 8.5, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.7))
        .fixedSize(horizontal: true, vertical: false)
    }

    private var pulseBarCanvas: some View {
        GeometryReader { geo in
            let w = max(1, geo.size.width)
            let chartH = max(44, geo.size.height - 22)
            let count = max(1, buckets.count)
            let sidePad: CGFloat = 10
            let usableW = max(1, w - sidePad * 2)
            let slotW = usableW / CGFloat(count)
            let barW = max(4, min(14, slotW * 0.54))

            ZStack(alignment: .topLeading) {
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(palette.recessedTray.opacity(palette.isDark ? 0.50 : 0.58))
                    .frame(height: chartH)

                ForEach([0.35, 0.70], id: \.self) { frac in
                    let y = chartH * CGFloat(frac)
                    Path { p in
                        p.move(to: CGPoint(x: sidePad, y: y))
                        p.addLine(to: CGPoint(x: w - sidePad, y: y))
                    }
                    .stroke(palette.dividerColor, style: StrokeStyle(lineWidth: 0.7, dash: [3, 4]))
                }

                HStack(alignment: .bottom, spacing: 0) {
                    ForEach(Array(buckets.enumerated()), id: \.element.id) { idx, bucket in
                        let isHovered = hoverIdx.value == idx
                        let totalH = barHeight(for: bucket.totalCount, maxHeight: chartH - 24)
                        let hasRisk = bucket.riskCount > 0

                        VStack(spacing: 0) {
                            Spacer(minLength: 0)
                            if bucket.totalCount == 0 {
                                Capsule()
                                    .fill(
                                        bucket.isCurrent
                                            ? palette.safeGreen.opacity(0.55)
                                            : palette.subtleLabelColor.opacity(isHovered ? 0.45 : 0.18)
                                    )
                                    .frame(width: barW, height: isHovered ? 5 : 3.5)
                            } else {
                                Capsule()
                                    .fill(
                                        LinearGradient(
                                            colors: hasRisk
                                                ? [palette.claudeSpark, palette.claudeSpark.opacity(0.70)]
                                                : [palette.titaniumAccent.opacity(0.85), palette.titaniumAccent.opacity(0.55)],
                                            startPoint: .top,
                                            endPoint: .bottom
                                        )
                                    )
                                    .opacity(isHovered ? 1.0 : 0.88)
                                    .frame(width: barW, height: totalH)
                            }
                        }
                        .frame(width: slotW, height: chartH - 10)
                        .background(
                            RoundedRectangle(cornerRadius: 6, style: .continuous)
                                .fill(isHovered ? palette.inkPrimary.opacity(palette.isDark ? 0.08 : 0.045) : Color.clear)
                                .padding(.horizontal, 1)
                        )
                    }
                }
                .padding(.horizontal, sidePad)
                .padding(.top, 5)

                if let idx = hoverIdx.value, idx >= 0, idx < buckets.count {
                    let b = buckets[idx]
                    let shortTitle = b.title.split(separator: "–").first.map(String.init) ?? b.title
                    let cx = sidePad + slotW * (CGFloat(idx) + 0.5)
                    let clampedX = min(max(cx, 50), w - 50)
                    Text("\(shortTitle) · \(b.totalCount)")
                        .font(ShieldType.caption2Semibold)
                        .foregroundColor(palette.isDark ? palette.inkPrimary : .white)
                        .monospacedDigit()
                        .padding(.horizontal, 8)
                        .frame(height: 20)
                        .background(Capsule().fill(palette.toastSurface))
                        .position(x: clampedX, y: 14)
                }

                ZStack(alignment: .topLeading) {
                    ForEach(Array(buckets.enumerated()), id: \.element.id) { idx, bucket in
                        if let label = bucket.axisLabel {
                            let cx = sidePad + slotW * (CGFloat(idx) + 0.5)
                            let clampedX = min(max(cx, 20), w - 20)
                            Text(label)
                                .font(ShieldType.caption2Medium)
                                .foregroundColor(bucket.isCurrent ? palette.inkPrimary : palette.subtleLabelColor)
                                .position(x: clampedX, y: 10)
                        }
                    }
                }
                .frame(height: 18)
                .offset(y: chartH + 4)
            }
            .contentShape(Rectangle())
            .onContinuousHover { phase in
                switch phase {
                case .active(let loc):
                    let frac = (loc.x - sidePad) / max(1, usableW)
                    let idx = max(0, min(count - 1, Int(floor(frac * CGFloat(count)))))
                    if idx != hoverIdx.value { hoverIdx.value = idx }
                case .ended:
                    hoverIdx.value = nil
                }
            }
        }
    }

    private func barHeight(for count: UInt64, maxHeight: CGFloat) -> CGFloat {
        guard count > 0 else { return 3.5 }
        let norm = sqrt(Double(count)) / sqrt(Double(maxVal))
        return max(10, maxHeight * CGFloat(norm))
    }
}

// MARK: - 2. Minimalist Milestone Shelf (Zero Micro-Tag Clutter)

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
            GridItem(.flexible(), spacing: 9),
            GridItem(.flexible(), spacing: 9),
            GridItem(.flexible(), spacing: 9)
        ]

        return ShieldCard(palette: palette, padding: 18, radius: 18) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(alignment: .firstTextBaseline) {
                    Text("守护功业")
                        .font(ShieldType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    Text("\(unlockedCount) / \(achievements.count)")
                        .font(ShieldType.monoCaption)
                        .foregroundColor(palette.subtleLabelColor)
                }

                LazyVGrid(columns: cols, spacing: 9) {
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
                    HStack(spacing: 8) {
                        Image(systemName: active.unlocked ? active.icon : "lock.fill")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(active.unlocked ? palette.claudeSpark : palette.subtleLabelColor)
                            .frame(width: 16)
                        Text(active.story)
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.horizontal, 11)
                    .padding(.vertical, 9)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.recessedTray.opacity(0.75)))
                }
            }
            .frame(maxHeight: .infinity, alignment: .top)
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
        // Restrained two-tone brand language: Terracotta / Jade when lit, quiet neutral when locked
        let tint = badge.accent == .emerald || badge.accent == .teal ? palette.safeGreen : palette.claudeSpark
        let fgIcon = badge.unlocked ? tint : palette.subtleLabelColor.opacity(0.50)

        return Button(action: action) {
            VStack(alignment: .leading, spacing: 5) {
                Image(systemName: badge.icon)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(fgIcon)
                    .frame(height: 20)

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
            .padding(.horizontal, 11)
            .padding(.vertical, 10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(
                        selected
                            ? palette.recessedHover.opacity(palette.isDark ? 0.85 : 0.72)
                            : palette.recessedTray.opacity(badge.unlocked ? 0.55 : 0.36)
                    )
            )
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(
                        selected
                            ? (badge.unlocked ? tint.opacity(0.45) : palette.borderHover)
                            : (hover.value ? palette.borderHover : Color.clear),
                        lineWidth: 1.0
                    )
            )
            .contentShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
