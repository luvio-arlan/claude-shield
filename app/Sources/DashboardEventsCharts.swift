import SwiftUI

enum SmoothChartPath {
    static func monotoneCurve(through points: [CGPoint]) -> Path {
        var path = Path()
        guard let first = points.first else { return path }
        path.move(to: first)
        let n = points.count
        guard n > 1 else { return path }
        if n == 2 {
            path.addLine(to: points[1])
            return path
        }
        var dx = [CGFloat](repeating: 0, count: n - 1)
        var slope = [CGFloat](repeating: 0, count: n - 1)
        for i in 0..<(n - 1) {
            dx[i] = max(0.001, points[i + 1].x - points[i].x)
            slope[i] = (points[i + 1].y - points[i].y) / dx[i]
        }
        var m = [CGFloat](repeating: 0, count: n)
        m[0] = slope[0]
        m[n - 1] = slope[n - 2]
        for i in 1..<(n - 1) {
            if slope[i - 1] * slope[i] <= 0 {
                m[i] = 0
            } else {
                m[i] = (slope[i - 1] + slope[i]) * 0.5
            }
        }
        for i in 0..<(n - 1) {
            if abs(slope[i]) < 0.0001 {
                m[i] = 0
                m[i + 1] = 0
            } else {
                let a = m[i] / slope[i]
                let b = m[i + 1] / slope[i]
                let h = hypot(a, b)
                if h > 3.0 {
                    let t = 3.0 / h
                    m[i] = t * a * slope[i]
                    m[i + 1] = t * b * slope[i]
                }
            }
        }
        for i in 0..<(n - 1) {
            let step = dx[i] / 3.0
            let c1 = CGPoint(x: points[i].x + step, y: points[i].y + m[i] * step)
            let c2 = CGPoint(x: points[i + 1].x - step, y: points[i + 1].y - m[i + 1] * step)
            path.addCurve(to: points[i + 1], control1: c1, control2: c2)
        }
        return path
    }
}

enum TrendSeriesFocus: String, CaseIterable, Identifiable {
    case all, leaks, trips, telemetry, env
    var id: String { rawValue }
    var title: String {
        switch self {
        case .all: return "全部"
        case .leaks: return "拦截泄露"
        case .trips: return "自动断流"
        case .telemetry: return "遥测"
        case .env: return "环境"
        }
    }
}

struct GuardianTrendAreaChartCard: View {
    let buckets: [GuardianPulseBucket]
    @Binding var granularity: EventsPulseGranularity
    let palette: ShieldPalette

    @StateObject private var hoverIdx = LocalState<Int?>(nil)
    @StateObject private var focus = LocalState<TrendSeriesFocus>(.all)

    private struct SeriesSpec {
        let key: TrendSeriesFocus
        let label: String
        let color: Color
        let values: [Double]
        let fillAlpha: Double
    }

    private var activeSeries: [SeriesSpec] {
        let all: [SeriesSpec] = [
            SeriesSpec(key: .leaks, label: "拦截泄露", color: palette.claudeSpark, values: buckets.map { Double($0.leaks) }, fillAlpha: 0.24),
            SeriesSpec(key: .trips, label: "自动断流", color: palette.warnAmber, values: buckets.map { Double($0.trips) }, fillAlpha: 0.18),
            SeriesSpec(key: .telemetry, label: "拦截遥测", color: palette.titaniumAccent, values: buckets.map { Double($0.telemetry) }, fillAlpha: 0.14),
            SeriesSpec(key: .env, label: "环境与空间", color: palette.safeGreen, values: buckets.map { Double($0.envOps) }, fillAlpha: 0.14)
        ]
        if focus.value == .all { return all }
        return all.filter { $0.key == focus.value }
    }

    private var peakValue: Double {
        let m = activeSeries.flatMap(\.values).max() ?? 0
        return max(1, m)
    }

    private var hasAnyData: Bool {
        activeSeries.flatMap(\.values).contains { $0 > 0 }
    }

    var body: some View {
        ShieldCard(palette: palette, padding: 20, radius: ShieldRadius.card) {
            VStack(alignment: .leading, spacing: 14) {
                headerRow
                seriesLegendRow
                chartBody.frame(height: 196)
            }
        }
    }

    private var headerRow: some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .center, spacing: 10) {
                titleCluster
                Spacer(minLength: 8)
                granularityPicker
            }
            VStack(alignment: .leading, spacing: 8) {
                titleCluster
                granularityPicker
            }
        }
    }

    private var titleCluster: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text("防护趋势分析")
                .font(ShieldType.headline)
                .foregroundColor(palette.inkPrimary)
            if let idx = hoverIdx.value, idx >= 0, idx < buckets.count {
                Text(buckets[idx].hoverSummary)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
            } else {
                Text(hasAnyData ? "峰值 \(Int(peakValue)) · 悬停查看时段明细" : "所选时段暂无风险事件")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
                    .monospacedDigit()
                    .lineLimit(1)
            }
        }
    }

    private var granularityPicker: some View {
        ShieldSegmentedControl(
            items: EventsPulseGranularity.allCases.map { .init(id: $0, title: $0.title) },
            selection: granularity,
            fullWidth: false,
            height: 25,
            palette: palette
        ) { next in
            hoverIdx.value = nil
            granularity = next
        }
        .fixedSize(horizontal: true, vertical: false)
    }

    private var seriesLegendRow: some View {
        HStack(spacing: 6) {
            ForEach(TrendSeriesFocus.allCases) { item in
                let active = focus.value == item
                let dotColor: Color = {
                    switch item {
                    case .all: return palette.inkPrimary
                    case .leaks: return palette.claudeSpark
                    case .trips: return palette.warnAmber
                    case .telemetry: return palette.titaniumAccent
                    case .env: return palette.safeGreen
                    }
                }()
                Button {
                    withAnimation(ShieldMotion.snappySpring) { focus.value = item }
                } label: {
                    HStack(spacing: 5) {
                        if item != .all {
                            Circle().fill(dotColor).frame(width: 6, height: 6)
                        }
                        Text(item.title)
                            .font(ShieldType.caption2Semibold)
                            .foregroundColor(active ? palette.inkPrimary : palette.labelColor)
                    }
                    .padding(.horizontal, 9)
                    .frame(height: 22)
                    .background(
                        Capsule().fill(active ? palette.activeSegmentFill : palette.recessedTray.opacity(0.65))
                            .shadow(color: active ? palette.cardShadow : .clear, radius: 2, y: 0.5)
                    )
                    .overlay(
                        Capsule().strokeBorder(active ? palette.borderHover : Color.clear, lineWidth: 0.7)
                    )
                    .contentShape(Capsule())
                }
                .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
            }
            Spacer(minLength: 0)
        }
    }

    private var chartBody: some View {
        GeometryReader { geo in
            let w = max(1, geo.size.width)
            let h = max(1, geo.size.height)
            let leftPad: CGFloat = 34
            let rightPad: CGFloat = 12
            let topPad: CGFloat = 14
            let bottomPad: CGFloat = 24
            let plotW = max(1, w - leftPad - rightPad)
            let plotH = max(1, h - topPad - bottomPad)
            let count = max(1, buckets.count)
            let stepX = count > 1 ? plotW / CGFloat(count - 1) : plotW
            let yMax = peakValue
            let series = activeSeries

            ZStack(alignment: .topLeading) {
                Canvas { ctx, _ in
                    for frac in [0.0, 0.5, 1.0] {
                        let y = topPad + plotH * CGFloat(1.0 - frac)
                        var grid = Path()
                        grid.move(to: CGPoint(x: leftPad, y: y))
                        grid.addLine(to: CGPoint(x: w - rightPad, y: y))
                        ctx.stroke(
                            grid,
                            with: .color(palette.dividerColor),
                            style: StrokeStyle(lineWidth: frac == 0 ? 0.9 : 0.7, dash: frac == 0 ? [] : [3, 4])
                        )
                    }

                    for spec in series.reversed() {
                        let vals = spec.values
                        guard vals.count >= 2 else { continue }
                        let pts: [CGPoint] = vals.enumerated().map { idx, v in
                            let x = leftPad + stepX * CGFloat(idx)
                            let norm = hasAnyData ? min(1.0, max(0.0, v / yMax)) : 0
                            let y = topPad + plotH * CGFloat(1.0 - norm)
                            return CGPoint(x: x, y: y)
                        }
                        let curve = SmoothChartPath.monotoneCurve(through: pts)
                        var area = curve
                        if let last = pts.last, let first = pts.first {
                            area.addLine(to: CGPoint(x: last.x, y: topPad + plotH))
                            area.addLine(to: CGPoint(x: first.x, y: topPad + plotH))
                            area.closeSubpath()
                        }
                        let peakBoost = focus.value == .all ? 1.0 : 1.35
                        ctx.fill(
                            area,
                            with: .linearGradient(
                                Gradient(colors: [
                                    spec.color.opacity(spec.fillAlpha * peakBoost * (palette.isDark ? 1.15 : 1.0)),
                                    spec.color.opacity(0.01)
                                ]),
                                startPoint: CGPoint(x: 0, y: topPad),
                                endPoint: CGPoint(x: 0, y: topPad + plotH)
                            )
                        )
                        ctx.stroke(
                            curve,
                            with: .color(spec.color.opacity(vals.contains { $0 > 0 } ? 0.95 : 0.25)),
                            style: StrokeStyle(lineWidth: focus.value == .all ? 1.85 : 2.3, lineCap: .round, lineJoin: .round)
                        )
                    }

                    if let idx = hoverIdx.value, idx >= 0, idx < count {
                        let hx = leftPad + stepX * CGFloat(idx)
                        var guide = Path()
                        guide.move(to: CGPoint(x: hx, y: topPad))
                        guide.addLine(to: CGPoint(x: hx, y: topPad + plotH))
                        ctx.stroke(guide, with: .color(palette.inkPrimary.opacity(0.28)), style: StrokeStyle(lineWidth: 1, dash: [3, 3]))

                        for spec in series where idx < spec.values.count {
                            let v = spec.values[idx]
                            let norm = hasAnyData ? min(1.0, max(0.0, v / yMax)) : 0
                            let hy = topPad + plotH * CGFloat(1.0 - norm)
                            ctx.fill(Path(ellipseIn: CGRect(x: hx - 5, y: hy - 5, width: 10, height: 10)), with: .color(spec.color.opacity(0.24)))
                            ctx.fill(Path(ellipseIn: CGRect(x: hx - 3, y: hy - 3, width: 6, height: 6)), with: .color(spec.color))
                            ctx.stroke(Path(ellipseIn: CGRect(x: hx - 3, y: hy - 3, width: 6, height: 6)), with: .color(palette.cardSurface), lineWidth: 1.4)
                        }
                    }
                }

                // Y-axis labels
                ForEach([(1.0, formatTick(yMax)), (0.5, formatTick(yMax * 0.5)), (0.0, "0")], id: \.0) { frac, text in
                    Text(text)
                        .font(.system(size: 10.5, weight: .medium, design: .monospaced))
                        .foregroundColor(palette.subtleLabelColor)
                        .frame(width: leftPad - 6, alignment: .trailing)
                        .position(x: (leftPad - 6) / 2, y: topPad + plotH * CGFloat(1.0 - frac))
                }

                // X-axis labels
                ForEach(Array(buckets.enumerated()), id: \.element.id) { idx, bucket in
                    if let label = bucket.axisLabel {
                        let cx = leftPad + stepX * CGFloat(idx)
                        let clampedX = min(max(cx, leftPad + 16), w - rightPad - 16)
                        Text(label)
                            .font(.system(size: 10.5, weight: bucket.isCurrent ? .semibold : .medium))
                            .foregroundColor(bucket.isCurrent ? palette.inkPrimary : palette.subtleLabelColor)
                            .position(x: clampedX, y: topPad + plotH + 14)
                    }
                }

                // Floating crosshair tooltip
                if let idx = hoverIdx.value, idx >= 0, idx < buckets.count {
                    let b = buckets[idx]
                    let hx = leftPad + stepX * CGFloat(idx)
                    let placeLeft = hx > w * 0.62
                    let tipX = placeLeft ? max(leftPad + 86, hx - 92) : min(w - rightPad - 86, hx + 92)
                    floatingTooltip(bucket: b)
                        .position(x: tipX, y: topPad + 42)
                }
            }
            .contentShape(Rectangle())
            .onContinuousHover { phase in
                switch phase {
                case .active(let loc):
                    let frac = (loc.x - leftPad) / max(1, plotW)
                    let idx = max(0, min(count - 1, Int((frac * CGFloat(max(1, count - 1))).rounded())))
                    if idx != hoverIdx.value { hoverIdx.value = idx }
                case .ended:
                    hoverIdx.value = nil
                }
            }
        }
    }

    private func floatingTooltip(bucket: GuardianPulseBucket) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(bucket.title)
                .font(ShieldType.caption2Semibold)
                .foregroundColor(palette.inkPrimary)
            tooltipRow(color: palette.claudeSpark, label: "拦截泄露", value: bucket.leaks)
            tooltipRow(color: palette.warnAmber, label: "自动断流", value: bucket.trips)
            if bucket.telemetry > 0 { tooltipRow(color: palette.titaniumAccent, label: "拦截遥测", value: bucket.telemetry) }
            if bucket.envOps > 0 { tooltipRow(color: palette.safeGreen, label: "环境空间", value: bucket.envOps) }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .frame(width: 152, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(palette.dialogCardSurface)
                .shadow(color: palette.cardShadow.opacity(1.6), radius: 10, y: 4)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(palette.borderHover, lineWidth: 0.8)
        )
        .allowsHitTesting(false)
    }

    private func tooltipRow(color: Color, label: String, value: UInt64) -> some View {
        HStack(spacing: 6) {
            Circle().fill(color).frame(width: 5.5, height: 5.5)
            Text(label)
                .font(ShieldType.caption2Medium)
                .foregroundColor(palette.labelColor)
            Spacer(minLength: 4)
            Text("\(value)")
                .font(.system(size: 11, weight: .bold, design: .monospaced))
                .foregroundColor(palette.inkPrimary)
        }
    }

    private func formatTick(_ val: Double) -> String {
        let v = Int(val.rounded())
        if v >= 1000 { return String(format: "%.1fk", Double(v) / 1000.0) }
        return "\(v)"
    }
}

struct GuardianCauseDonutCard: View {
    let causes: [GuardianCauseSlice]
    let composition: [GuardianCauseSlice]
    let selectedCause: String?
    let palette: ShieldPalette
    let onSelectSlice: (GuardianCauseSlice, Bool) -> Void

    @StateObject private var mode = LocalState<Int>(0)
    @StateObject private var hoverID = LocalState<String?>(nil)

    private var showingCauses: Bool {
        if causes.isEmpty { return false }
        return mode.value == 0
    }

    private var activeSlices: [GuardianCauseSlice] {
        showingCauses ? causes : composition
    }

    private var totalCount: UInt64 {
        activeSlices.reduce(0) { $0 + $1.count }
    }

    private var focusedSlice: GuardianCauseSlice? {
        if let id = hoverID.value, let found = activeSlices.first(where: { $0.id == id }) { return found }
        if let sel = selectedCause, showingCauses, let found = activeSlices.first(where: { $0.id == sel }) { return found }
        return activeSlices.first
    }

    var body: some View {
        ShieldCard(palette: palette, padding: 18, radius: ShieldRadius.card) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .center, spacing: 8) {
                    Text(showingCauses ? "断流成因分布" : "防护类型构成")
                        .font(ShieldType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer(minLength: 4)
                    if !causes.isEmpty && !composition.isEmpty {
                        ShieldSegmentedControl(
                            items: [.init(id: 0, title: "断流成因"), .init(id: 1, title: "防护构成")],
                            selection: mode.value,
                            fullWidth: false,
                            height: 24,
                            palette: palette
                        ) { mode.value = $0 }
                        .fixedSize(horizontal: true, vertical: false)
                    }
                }

                if activeSlices.isEmpty {
                    VStack(spacing: 6) {
                        Image(systemName: "checkmark.shield")
                            .font(.system(size: 22, weight: .medium))
                            .foregroundColor(palette.safeGreen)
                        Text("当前时段无异常触发")
                            .font(ShieldType.body2Medium)
                            .foregroundColor(palette.inkPrimary)
                        Text("网络与出口持续稳定，无需介入断流。")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                    .frame(maxWidth: .infinity, minHeight: 156)
                } else {
                    HStack(alignment: .center, spacing: 18) {
                        donutRing.frame(width: 122, height: 122)
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(Array(activeSlices.prefix(5).enumerated()), id: \.element.id) { idx, slice in
                                sliceRow(slice: slice, color: sliceColor(index: idx, slice: slice))
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(minHeight: 156)
                }
            }
            .frame(maxHeight: .infinity, alignment: .top)
        }
    }

    private var donutRing: some View {
        ZStack {
            Canvas { ctx, size in
                let center = CGPoint(x: size.width / 2, y: size.height / 2)
                let radius = min(size.width, size.height) * 0.41
                let lineW: CGFloat = 13.5
                var startAngle = -Double.pi / 2
                let gap = activeSlices.count > 1 ? 0.055 : 0.0

                for (idx, slice) in activeSlices.enumerated() {
                    let sweep = max(0.04, slice.share * 2 * Double.pi - gap)
                    let endAngle = startAngle + sweep
                    let isFocused = hoverID.value == slice.id || (showingCauses && selectedCause == slice.id)
                    var arc = Path()
                    arc.addArc(center: center, radius: radius, startAngle: .radians(startAngle), endAngle: .radians(endAngle), clockwise: false)
                    ctx.stroke(
                        arc,
                        with: .color(sliceColor(index: idx, slice: slice).opacity(hoverID.value == nil || isFocused ? 1.0 : 0.35)),
                        style: StrokeStyle(lineWidth: isFocused ? lineW + 2.5 : lineW, lineCap: .round)
                    )
                    startAngle += slice.share * 2 * Double.pi
                }
            }

            VStack(spacing: 2) {
                if let f = focusedSlice {
                    Text("\(Int((f.share * 100).rounded()))%")
                        .font(.system(size: 19, weight: .bold, design: .rounded))
                        .foregroundColor(palette.inkPrimary)
                        .monospacedDigit()
                    Text(f.label)
                        .font(.system(size: 10.5, weight: .medium))
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                        .frame(maxWidth: 74)
                } else {
                    Text("\(totalCount)")
                        .font(.system(size: 19, weight: .bold, design: .rounded))
                        .foregroundColor(palette.inkPrimary)
                        .monospacedDigit()
                }
            }
        }
    }

    private func sliceRow(slice: GuardianCauseSlice, color: Color) -> some View {
        let isSelected = showingCauses && selectedCause == slice.id
        let isHovered = hoverID.value == slice.id
        return Button {
            onSelectSlice(slice, showingCauses)
        } label: {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Circle().fill(color).frame(width: 6.5, height: 6.5)
                    Text(slice.label)
                        .font(ShieldType.captionMedium)
                        .foregroundColor(isSelected ? color : palette.inkPrimary)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    Text("\(slice.count)")
                        .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                        .foregroundColor(palette.inkPrimary)
                    Text("\(Int((slice.share * 100).rounded()))%")
                        .font(.system(size: 10.5, weight: .medium, design: .monospaced))
                        .foregroundColor(palette.subtleLabelColor)
                        .frame(width: 30, alignment: .trailing)
                }
                GeometryReader { g in
                    ZStack(alignment: .leading) {
                        Capsule().fill(palette.recessedTray)
                        Capsule()
                            .fill(color.opacity(isHovered || isSelected ? 1.0 : 0.82))
                            .frame(width: max(4, g.size.width * CGFloat(slice.share)))
                    }
                }
                .frame(height: 4)
            }
            .padding(.horizontal, 6)
            .padding(.vertical, 3)
            .background(
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(isSelected || isHovered ? palette.recessedTray.opacity(0.65) : Color.clear)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { h in hoverID.value = h ? slice.id : (hoverID.value == slice.id ? nil : hoverID.value) }
    }

    private func sliceColor(index: Int, slice: GuardianCauseSlice) -> Color {
        if !showingCauses {
            switch slice.id {
            case "leaks": return palette.claudeSpark
            case "trips": return palette.warnAmber
            case "telemetry": return palette.titaniumAccent
            default: return palette.safeGreen
            }
        }
        let tones: [Color] = [palette.claudeSpark, palette.warnAmber, palette.titaniumAccent, palette.safeGreen, palette.profileColor("violet"), palette.subtleLabelColor]
        return tones[index % tones.count]
    }
}

struct GuardianRhythmHeatmapCard: View {
    let dailyHeat: [GuardianHeatCell]
    let quietDays: Int
    let hourlySlots: [GuardianHourSlot]
    let peakHour: GuardianHourSlot?
    let palette: ShieldPalette

    @StateObject private var mode = LocalState<Int>(0)
    @StateObject private var hoverDayIdx = LocalState<Int?>(nil)
    @StateObject private var hoverHourIdx = LocalState<Int?>(nil)

    var body: some View {
        ShieldCard(palette: palette, padding: 18, radius: ShieldRadius.card) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(alignment: .center, spacing: 8) {
                    Text("守护节律热力")
                        .font(ShieldType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer(minLength: 4)
                    ShieldSegmentedControl(
                        items: [.init(id: 0, title: "30天"), .init(id: 1, title: "24h时段")],
                        selection: mode.value,
                        fullWidth: false,
                        height: 24,
                        palette: palette
                    ) {
                        hoverDayIdx.value = nil
                        hoverHourIdx.value = nil
                        mode.value = $0
                    }
                    .fixedSize(horizontal: true, vertical: false)
                }

                subtitleReadout

                if mode.value == 0 {
                    calendarGrid
                } else {
                    hourlyRhythmGrid
                }

                legendFooter
            }
            .frame(maxHeight: .infinity, alignment: .top)
        }
    }

    private var subtitleReadout: some View {
        let totalDays = max(1, dailyHeat.count)
        let quietPct = Int((Double(quietDays) / Double(totalDays) * 100.0).rounded())
        let summaryText: String = {
            if mode.value == 0, let idx = hoverDayIdx.value, idx >= 0, idx < dailyHeat.count {
                let c = dailyHeat[idx]
                if c.trips + c.leaks == 0 { return "\(c.shortDate)（\(c.weekdayLabel)）· 零风险静默守护" }
                return "\(c.shortDate)（\(c.weekdayLabel)）· 断流 \(c.trips) · 拦截 \(c.leaks)"
            }
            if mode.value == 1, let idx = hoverHourIdx.value, idx >= 0, idx < hourlySlots.count {
                let s = hourlySlots[idx]
                return s.riskCount > 0 ? "\(s.label) 时段 · 累计风险防护 \(s.riskCount) 次" : "\(s.label) 时段 · 平稳零风险"
            }
            if let peak = peakHour {
                return "静默零风险 \(quietDays)/\(totalDays) 天（\(quietPct)%）· 高发时段 \(peak.label)"
            }
            return "近 30 天持续静默零风险守护"
        }()

        return Text(summaryText)
            .font(ShieldType.captionRegular)
            .foregroundColor((hoverDayIdx.value != nil || hoverHourIdx.value != nil) ? palette.inkPrimary : palette.subtleLabelColor)
            .monospacedDigit()
            .lineLimit(1)
    }

    private var calendarGrid: some View {
        let cols = Array(repeating: GridItem(.flexible(), spacing: 6), count: 10)
        return LazyVGrid(columns: cols, spacing: 6) {
            ForEach(Array(dailyHeat.enumerated()), id: \.element.id) { idx, cell in
                let hovered = hoverDayIdx.value == idx
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .fill(heatColor(intensity: cell.intensity))
                    .frame(height: 28)
                    .overlay(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .strokeBorder(
                                hovered ? palette.inkPrimary.opacity(0.65) : (cell.isToday ? palette.safeGreen.opacity(0.85) : palette.cardBorder.opacity(0.55)),
                                lineWidth: hovered || cell.isToday ? 1.3 : 0.6
                            )
                    )
                    .overlay(
                        Text(cell.isToday ? "今" : "\(Calendar.current.component(.day, from: cell.date))")
                            .font(.system(size: 10, weight: cell.isToday ? .bold : .medium, design: .monospaced))
                            .foregroundColor(cell.intensity >= 3 ? .white.opacity(0.92) : palette.subtleLabelColor.opacity(0.85))
                    )
                    .onHover { h in hoverDayIdx.value = h ? idx : (hoverDayIdx.value == idx ? nil : hoverDayIdx.value) }
            }
        }
        .frame(minHeight: 112, alignment: .center)
    }

    private var hourlyRhythmGrid: some View {
        let maxR = max(1, hourlySlots.map(\.riskCount).max() ?? 1)
        return VStack(spacing: 6) {
            HStack(alignment: .bottom, spacing: 3) {
                ForEach(Array(hourlySlots.enumerated()), id: \.element.id) { idx, slot in
                    let hovered = hoverHourIdx.value == idx
                    let ratio = slot.riskCount > 0 ? sqrt(Double(slot.riskCount)) / sqrt(Double(maxR)) : 0
                    let barH = slot.riskCount > 0 ? max(12, CGFloat(ratio) * 86) : 5
                    VStack(spacing: 0) {
                        Spacer(minLength: 0)
                        RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                            .fill(heatColor(intensity: slot.intensity))
                            .frame(height: barH)
                            .overlay(
                                RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                                    .strokeBorder(hovered ? palette.inkPrimary.opacity(0.65) : Color.clear, lineWidth: 1)
                            )
                    }
                    .frame(maxWidth: .infinity)
                    .frame(height: 92)
                    .contentShape(Rectangle())
                    .onHover { h in hoverHourIdx.value = h ? idx : (hoverHourIdx.value == idx ? nil : hoverHourIdx.value) }
                }
            }
            HStack {
                ForEach(["00:00", "06:00", "12:00", "18:00", "23:00"], id: \.self) { label in
                    Text(label)
                        .font(.system(size: 10, weight: .medium, design: .monospaced))
                        .foregroundColor(palette.subtleLabelColor)
                    if label != "23:00" { Spacer() }
                }
            }
        }
        .frame(minHeight: 112, alignment: .bottom)
    }

    private var legendFooter: some View {
        HStack(spacing: 6) {
            Text("静默")
                .font(.system(size: 10.5, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
            ForEach(0..<5, id: \.self) { lv in
                RoundedRectangle(cornerRadius: 3, style: .continuous)
                    .fill(heatColor(intensity: lv))
                    .frame(width: 11, height: 11)
                    .overlay(
                        RoundedRectangle(cornerRadius: 3, style: .continuous)
                            .strokeBorder(palette.cardBorder.opacity(0.5), lineWidth: 0.5)
                    )
            }
            Text("高发")
                .font(.system(size: 10.5, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
            Spacer(minLength: 4)
            if mode.value == 0 {
                HStack(spacing: 4) {
                    Circle().fill(palette.safeGreen).frame(width: 5.5, height: 5.5)
                    Text("绿框为今日")
                        .font(.system(size: 10.5, weight: .medium))
                        .foregroundColor(palette.subtleLabelColor)
                }
            }
        }
    }

    private func heatColor(intensity: Int) -> Color {
        switch intensity {
        case 0: return palette.recessedTray.opacity(palette.isDark ? 0.72 : 0.88)
        case 1: return palette.warnAmber.opacity(palette.isDark ? 0.30 : 0.24)
        case 2: return palette.warnAmber.opacity(palette.isDark ? 0.58 : 0.52)
        case 3: return palette.claudeSpark.opacity(palette.isDark ? 0.78 : 0.72)
        default: return palette.claudeSpark
        }
    }
}
