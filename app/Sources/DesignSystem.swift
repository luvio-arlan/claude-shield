import SwiftUI

// MARK: - BoardUI Data-Visualization & Composite Dashboard Components (Claude Shield App)
// Core primitives (ShieldCard, ShieldSwitch, ShieldChip, buttons, banners, etc.) live in
// ShieldPrimitives.swift so Claude Shield and Aegis share one exact design language.

/// BoardUI `area-chart-card` + `number-fade`: Interactive Claude API latency monitor
/// surfacing Hampel-MAD Warm P50, P95, RFC 3550 Jitter, Cold Connect & 24-point sparkline.
struct ShieldLatencyAreaCard: View {
    let metrics: ApiLatencyModel
    let palette: ShieldPalette

    @StateObject private var hoverIdx = ShieldLocal<Int?>(nil)

    private var samples: [Int] { metrics.sparklineSamples }

    private var gradeTone: ShieldTone {
        switch metrics.resolvedGrade {
        case "S", "A": return .good
        case "B": return .warn
        case "C": return .danger
        default: return .neutral
        }
    }

    private var gradeLabel: String {
        switch metrics.resolvedGrade {
        case "S": return "S · 极速"
        case "A": return "A · 流畅"
        case "B": return "B · 稳定"
        case "C": return "C · 偏慢"
        default: return "测速中"
        }
    }

    private var headlineText: String {
        if let idx = hoverIdx.value, idx >= 0, idx < samples.count {
            return "\(samples[idx]) ms"
        }
        if let warm = metrics.warm_rtt_ms {
            return "\(warm) ms"
        }
        return "-- ms"
    }

    private var headlineColor: Color {
        guard let warm = metrics.warm_rtt_ms else { return palette.subtleLabelColor }
        return ShieldMetricsStyle.apiLatencyColor(
            warm,
            jitter: metrics.jitter_ms,
            safe: palette.safeGreen,
            warn: palette.warnAmber,
            danger: palette.dangerRed
        )
    }

    private var staleLabel: String? {
        guard let age = metrics.sample_age_secs, age >= 60 else { return nil }
        let mins = max(1, age / 60)
        return "\(mins) 分钟前采样"
    }

    var body: some View {
        let accent = headlineColor
        ShieldCard(palette: palette, padding: 20) {
            VStack(alignment: .leading, spacing: 14) {
                // Header: KPI + Grade Pill + Sample Context
                HStack(alignment: .top, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: 8) {
                            Text("Claude API 真实响应")
                                .font(ShieldType.body2Semibold)
                                .foregroundColor(palette.labelColor)
                            if let stale = staleLabel {
                                ShieldChip(text: stale, icon: "clock", tone: metrics.isStale ? .warn : .neutral, palette: palette)
                            }
                        }
                        HStack(alignment: .firstTextBaseline, spacing: 10) {
                            Text(headlineText)
                                .font(ShieldType.kpiLarge)
                                .foregroundColor(accent)
                                .monospacedDigit()
                                .contentTransition(.numericText())
                                .animation(.easeOut(duration: 0.22), value: headlineText)
                            if let idx = hoverIdx.value, idx >= 0, idx < samples.count {
                                Text("第 \(idx + 1)/\(samples.count) 次采样")
                                    .font(ShieldType.captionMedium)
                                    .foregroundColor(palette.subtleLabelColor)
                            } else {
                                Text(metrics.warm_rtt_ms != nil ? "热连接中位延迟（Hampel-MAD 去毛刺）" : "等待安全出口核验后开始测速")
                                    .font(ShieldType.captionRegular)
                                    .foregroundColor(palette.subtleLabelColor)
                                    .lineLimit(1)
                            }
                        }
                    }

                    Spacer(minLength: 8)

                    ShieldChip(
                        text: gradeLabel,
                        tone: gradeTone,
                        bold: metrics.warm_rtt_ms != nil,
                        palette: palette
                    )
                }

                // Interactive Area Sparkline (BoardUI area-chart-card)
                LatencySparklineChart(
                    samples: samples,
                    accent: accent,
                    hoverIdx: $hoverIdx.value,
                    palette: palette
                )
                .frame(height: 76)

                // 4-Metric Footer Strip
                HStack(spacing: 10) {
                    footerCell(
                        title: "热响应 P50",
                        value: metrics.warm_rtt_ms.map { "\($0) ms" } ?? "—",
                        tint: accent
                    )
                    footerCell(
                        title: "尾部 P95",
                        value: metrics.p95_rtt_ms.map { "\($0) ms" } ?? "—",
                        tint: metrics.p95_rtt_ms.map {
                            ShieldMetricsStyle.latencyColor($0, safe: palette.safeGreen, warn: palette.warnAmber, danger: palette.dangerRed)
                        } ?? palette.subtleLabelColor
                    )
                    footerCell(
                        title: "网络抖动",
                        value: metrics.jitter_ms.map { "±\($0) ms" } ?? "—",
                        tint: palette.inkPrimary
                    )
                    footerCell(
                        title: "首次建连",
                        value: metrics.cold_connect_ms.map { "\($0) ms" } ?? "—",
                        tint: palette.inkPrimary
                    )
                }
            }
        }
    }

    private func footerCell(title: String, value: String, tint: Color) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title)
                .font(ShieldType.captionMedium)
                .foregroundColor(palette.subtleLabelColor)
            Text(value)
                .font(ShieldType.monoBody)
                .foregroundColor(tint)
                .monospacedDigit()
                .contentTransition(.numericText())
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(palette.recessedTray))
    }
}

private struct LatencySparklineChart: View {
    let samples: [Int]
    let accent: Color
    @Binding var hoverIdx: Int?
    let palette: ShieldPalette

    var body: some View {
        GeometryReader { geo in
            let w = max(1, geo.size.width)
            let h = max(1, geo.size.height)
            ZStack {
                RoundedRectangle(cornerRadius: 11, style: .continuous)
                    .fill(palette.recessedTray.opacity(0.65))

                if samples.count >= 2 {
                    let minV = Double(max(0, (samples.min() ?? 0) - 25))
                    let maxV = Double(max((samples.max() ?? 100) + 25, Int(minV) + 60))
                    let span = max(1.0, maxV - minV)
                    let pts: [CGPoint] = samples.enumerated().map { idx, val in
                        let x = 10 + (w - 20) * CGFloat(idx) / CGFloat(samples.count - 1)
                        let norm = (Double(val) - minV) / span
                        let y = (h - 12) - CGFloat(norm) * (h - 24)
                        return CGPoint(x: x, y: y)
                    }

                    // Soft horizontal guide lines
                    Path { p in
                        for frac in [0.25, 0.55, 0.82] as [CGFloat] {
                            let y = h * frac
                            p.move(to: CGPoint(x: 8, y: y))
                            p.addLine(to: CGPoint(x: w - 8, y: y))
                        }
                    }
                    .stroke(palette.dividerColor, style: StrokeStyle(lineWidth: 0.6, dash: [3, 4]))

                    // Area gradient fill
                    Path { p in
                        guard let first = pts.first, let last = pts.last else { return }
                        p.move(to: CGPoint(x: first.x, y: h - 4))
                        p.addLine(to: first)
                        for pt in pts.dropFirst() { p.addLine(to: pt) }
                        p.addLine(to: CGPoint(x: last.x, y: h - 4))
                        p.closeSubpath()
                    }
                    .fill(
                        LinearGradient(
                            colors: [accent.opacity(palette.isDark ? 0.28 : 0.22), accent.opacity(0.01)],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                    )

                    // Crisp trend stroke
                    Path { p in
                        guard let first = pts.first else { return }
                        p.move(to: first)
                        for pt in pts.dropFirst() { p.addLine(to: pt) }
                    }
                    .stroke(accent, style: StrokeStyle(lineWidth: 2.0, lineCap: .round, lineJoin: .round))

                    // Active hover dot or latest point dot
                    let active = hoverIdx.flatMap { ($0 >= 0 && $0 < pts.count) ? $0 : nil } ?? (pts.count - 1)
                    let pt = pts[active]
                    if hoverIdx != nil {
                        Path { p in
                            p.move(to: CGPoint(x: pt.x, y: 6))
                            p.addLine(to: CGPoint(x: pt.x, y: h - 6))
                        }
                        .stroke(accent.opacity(0.38), style: StrokeStyle(lineWidth: 1, dash: [2, 2]))
                    }
                    Circle()
                        .fill(accent)
                        .frame(width: 7, height: 7)
                        .overlay(Circle().strokeBorder(palette.cardSurface, lineWidth: 1.8))
                        .position(pt)
                } else {
                    HStack(spacing: 8) {
                        Image(systemName: "waveform.path.ecg")
                            .font(.system(size: 13, weight: .medium))
                            .foregroundColor(palette.subtleLabelColor)
                        Text(samples.isEmpty ? "暂无历史采样，连接就绪后自动绘制波动曲线" : "已采集 1 次样本，继续采样中...")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                }
            }
            .contentShape(Rectangle())
            .onContinuousHover { phase in
                guard samples.count >= 2 else { return }
                switch phase {
                case .active(let loc):
                    let frac = max(0, min(1, (loc.x - 10) / max(1, w - 20)))
                    hoverIdx = Int(round(frac * CGFloat(samples.count - 1)))
                case .ended:
                    hoverIdx = nil
                }
            }
        }
    }
}

/// BoardUI `bar-list-card`: Ranked horizontal risk bars across multi-source fraud engines.
struct ShieldBarListCard: View {
    struct Entry: Identifiable {
        let id: String
        let name: String
        let weightLabel: String
        let score: Int?
    }

    let title: String
    let subtitle: String
    let entries: [Entry]
    let palette: ShieldPalette

    var body: some View {
        ShieldCard(palette: palette, padding: 20) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .firstTextBaseline) {
                    Text(title)
                        .font(ShieldType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    Text(subtitle)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                }

                VStack(spacing: 9) {
                    ForEach(entries) { entry in
                        barRow(entry)
                    }
                }
            }
        }
    }

    private func barRow(_ entry: Entry) -> some View {
        let score = entry.score
        let tint: Color = {
            guard let s = score else { return palette.subtleLabelColor }
            if s <= 20 { return palette.safeGreen }
            if s <= 55 { return palette.warnAmber }
            return palette.dangerRed
        }()
        let frac = score.map { max(0.04, min(1.0, Double($0) / 100.0)) } ?? 0.0

        return GeometryReader { geo in
            ZStack(alignment: .leading) {
                RoundedRectangle(cornerRadius: ShieldRadius.small, style: .continuous)
                    .fill(palette.recessedTray.opacity(0.65))
                if score != nil {
                    RoundedRectangle(cornerRadius: ShieldRadius.small, style: .continuous)
                        .fill(tint.opacity(palette.isDark ? 0.22 : 0.14))
                        .frame(width: max(22, geo.size.width * CGFloat(frac)))
                }
                HStack(spacing: 10) {
                    Text(entry.name)
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                    Text(entry.weightLabel)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                    Spacer()
                    if let s = score {
                        Text("\(s) / 100")
                            .font(ShieldType.monoCaption)
                            .foregroundColor(tint)
                            .monospacedDigit()
                    } else {
                        Text("暂未返回")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                }
                .padding(.horizontal, 12)
            }
        }
        .frame(height: 36)
    }
}

/// BoardUI skeleton placeholder matching the Purity dashboard while deep inspection runs.
struct ShieldPuritySkeleton: View {
    let palette: ShieldPalette

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            ShieldCard(palette: palette) {
                HStack(spacing: 20) {
                    ShieldSkeleton(height: 82, radius: 41, palette: palette).frame(width: 82)
                    VStack(alignment: .leading, spacing: 10) {
                        ShieldSkeleton(height: 18, radius: 6, palette: palette).frame(width: 220)
                        ShieldSkeleton(height: 13, radius: 5, palette: palette).frame(width: 320)
                        ShieldSkeleton(height: 12, radius: 5, palette: palette).frame(width: 260)
                    }
                    Spacer()
                }
            }
            HStack(spacing: 14) {
                ForEach(0..<3, id: \.self) { _ in
                    ShieldCard(palette: palette, padding: 16, radius: 14) {
                        VStack(alignment: .leading, spacing: 8) {
                            ShieldSkeleton(height: 12, radius: 5, palette: palette).frame(width: 84)
                            ShieldSkeleton(height: 18, radius: 6, palette: palette).frame(width: 110)
                            ShieldSkeleton(height: 11, radius: 5, palette: palette)
                        }
                    }
                }
            }
            ShieldCard(palette: palette, padding: 20) {
                VStack(alignment: .leading, spacing: 10) {
                    ShieldSkeleton(height: 16, radius: 6, palette: palette).frame(width: 160)
                    ForEach(0..<4, id: \.self) { _ in
                        ShieldSkeleton(height: 34, radius: 8, palette: palette)
                    }
                }
            }
        }
    }
}

/// Shared timezone preset picker used across Settings, Profiles, and Onboarding.
struct ShieldTimezonePicker: View {
    static let presets: [(label: String, tz: String)] = [
        ("美西 · 洛杉矶", "America/Los_Angeles"),
        ("美东 · 纽约", "America/New_York"),
        ("日本 · 东京", "Asia/Tokyo"),
        ("新加坡", "Asia/Singapore"),
        ("英国 · 伦敦", "Europe/London"),
        ("德国 · 法兰克福", "Europe/Berlin")
    ]

    @Binding var selectedTZ: String
    let palette: ShieldPalette

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 7) {
                ForEach(Self.presets, id: \.tz) { preset in
                    let active = selectedTZ == preset.tz
                    Button {
                        selectedTZ = preset.tz
                    } label: {
                        Text(preset.label)
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(active ? palette.primaryCTAForeground : palette.labelColor)
                            .padding(.horizontal, 11)
                            .frame(height: 28)
                            .background(
                                Capsule().fill(active ? AnyShapeStyle(palette.primaryCTAGradient) : AnyShapeStyle(palette.recessedTray))
                            )
                            .overlay(
                                Capsule().strokeBorder(active ? Color.clear : palette.cardBorder, lineWidth: 0.7)
                            )
                    }
                    .buttonStyle(ShieldTonalPressStyle())
                }
            }
            .padding(.vertical, 2)
        }
    }
}

/// Commercial step indicator for the 4-step Onboarding Wizard (supports clickable completed steps).
struct ShieldStepIndicator: View {
    let steps: [String]
    let currentIndex: Int
    let palette: ShieldPalette
    var onSelectStep: ((Int) -> Void)? = nil

    var body: some View {
        HStack(spacing: 0) {
            ForEach(Array(steps.enumerated()), id: \.offset) { idx, label in
                let done = idx < currentIndex
                let active = idx == currentIndex
                let canJump = done && onSelectStep != nil
                Button {
                    if canJump { onSelectStep?(idx) }
                } label: {
                    HStack(spacing: 8) {
                        ZStack {
                            Circle()
                                .fill(done ? palette.safeGreen : (active ? palette.inkPrimary : palette.recessedTray))
                                .frame(width: 24, height: 24)
                            if done {
                                Image(systemName: "checkmark")
                                    .font(.system(size: 11, weight: .bold))
                                    .foregroundColor(palette.solidFillForeground(for: .good))
                            } else {
                                Text("\(idx + 1)")
                                    .font(.system(size: 12, weight: .bold, design: .rounded))
                                    .foregroundColor(active ? palette.primaryCTAForeground : palette.subtleLabelColor)
                            }
                        }
                        Text(label)
                            .font(active ? ShieldType.body2Semibold : ShieldType.captionMedium)
                            .foregroundColor(active ? palette.inkPrimary : (done ? palette.safeGreen : palette.subtleLabelColor))
                            .lineLimit(1)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .disabled(!canJump)

                if idx < steps.count - 1 {
                    Rectangle()
                        .fill(done ? palette.safeGreen.opacity(0.55) : palette.dividerColor)
                        .frame(height: 1.5)
                        .frame(minWidth: 20, maxWidth: .infinity)
                        .padding(.horizontal, 10)
                }
            }
        }
    }
}

/// BoardUI dismissible Announcement Banner (for kernel anti-leak reminder or updates).
struct ShieldAnnouncementBanner: View {
    let icon: String
    let title: String
    let detail: String
    var tone: ShieldTone = .warn
    var actionTitle: String? = nil
    var isBusy: Bool = false
    let palette: ShieldPalette
    var onAction: (() -> Void)? = nil
    var onDismiss: (() -> Void)? = nil

    var body: some View {
        let tint = palette.color(for: tone)
        let bg: Color = {
            switch tone {
            case .warn: return palette.amberBannerBg
            case .danger: return palette.dangerBannerBg
            default: return tint.opacity(palette.isDark ? 0.14 : 0.08)
            }
        }()
        let border: Color = {
            switch tone {
            case .warn: return palette.amberBannerBorder
            case .danger: return palette.dangerBannerBorder
            default: return tint.opacity(palette.isDark ? 0.30 : 0.22)
            }
        }()

        HStack(spacing: 14) {
            ZStack {
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .fill(tint.opacity(palette.isDark ? 0.22 : 0.14))
                    .frame(width: 36, height: 36)
                Image(systemName: icon)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(tint)
            }
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(ShieldType.body2Semibold).foregroundColor(palette.inkPrimary)
                Text(detail)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 10)
            if isBusy {
                ProgressView().controlSize(.small)
            } else if let actionTitle, let onAction {
                Button(action: onAction) {
                    Text(actionTitle)
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.primaryCTAForeground)
                        .padding(.horizontal, 14)
                        .frame(height: 32)
                        .background(Capsule().fill(palette.primaryCTAGradient))
                }
                .buttonStyle(ShieldTonalPressStyle())
            }
            if let onDismiss {
                ShieldCloseButton(size: 26, helpText: "暂时关闭", palette: palette, action: onDismiss)
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 13)
        .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(bg))
        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(border, lineWidth: 0.9))
    }
}

/// BoardUI editorial feature tile for Onboarding Welcome.
struct ShieldFeatureTile: View {
    let icon: String
    let title: String
    let detail: String
    let palette: ShieldPalette

    var body: some View {
        HStack(alignment: .top, spacing: 14) {
            ZStack {
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .fill(palette.recessedTray)
                    .frame(width: 36, height: 36)
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                    .frame(width: 36, height: 36)
                Image(systemName: icon)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(palette.safeGreen)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(ShieldType.bodyMedium).foregroundColor(palette.inkPrimary)
                Text(detail)
                    .font(ShieldType.body2Regular)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(2.5)
            }
            Spacer(minLength: 0)
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray.opacity(0.65)))
        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.cardBorder.opacity(0.75), lineWidth: 0.75))
    }
}

/// BoardUI task-progress checklist used during Onboarding / deployment.
struct ShieldTaskProgressCard: View {
    struct Step: Identifiable {
        let id: String
        let title: String
        let detail: String
        let isActive: Bool
        let isDone: Bool
    }

    let heading: String
    let steps: [Step]
    let palette: ShieldPalette

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(heading).font(ShieldType.body2Semibold).foregroundColor(palette.inkPrimary)
            }
            VStack(spacing: 8) {
                ForEach(steps) { step in
                    HStack(spacing: 10) {
                        Image(systemName: step.isDone ? "checkmark.circle.fill" : (step.isActive ? "arrow.triangle.2.circlepath" : "circle"))
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(step.isDone ? palette.safeGreen : (step.isActive ? palette.titaniumAccent : palette.subtleLabelColor.opacity(0.55)))
                            .frame(width: 16)
                        Text(step.title)
                            .font(step.isActive ? ShieldType.body2Semibold : ShieldType.body2Regular)
                            .foregroundColor(step.isDone || step.isActive ? palette.inkPrimary : palette.subtleLabelColor)
                        Spacer()
                        Text(step.detail)
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                }
            }
        }
        .padding(16)
        .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray))
        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.8))
    }
}
