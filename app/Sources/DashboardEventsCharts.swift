import SwiftUI

enum SmoothChartPath {
    static func niceCeiling(_ rawMax: Double) -> Double {
        let v = max(4.0, rawMax)
        let mag = pow(10.0, floor(log10(v)))
        let norm = v / mag
        let step: Double
        if norm <= 1.0 { step = 1.0 }
        else if norm <= 1.5 { step = 1.5 }
        else if norm <= 2.0 { step = 2.0 }
        else if norm <= 2.5 { step = 2.5 }
        else if norm <= 4.0 { step = 4.0 }
        else if norm <= 5.0 { step = 5.0 }
        else if norm <= 8.0 { step = 8.0 }
        else { step = 10.0 }
        return max(4.0, step * mag)
    }

    static func smoothedSparkline(_ values: [Double], targetPoints: Int = 7) -> [Double] {
        guard !values.isEmpty else { return [0, 0] }
        let binned: [Double]
        if values.count <= targetPoints {
            binned = values
        } else {
            let k = max(2, targetPoints)
            binned = (0..<k).map { i in
                let start = Int(floor(Double(i) * Double(values.count) / Double(k)))
                let end = max(start + 1, Int(floor(Double(i + 1) * Double(values.count) / Double(k))))
                let slice = values[start..<min(values.count, end)]
                return slice.reduce(0, +) / Double(max(1, slice.count))
            }
        }
        guard binned.count >= 4 else { return binned.count >= 2 ? binned : [0, 0] }
        var out = binned
        for i in 1..<(binned.count - 1) {
            out[i] = binned[i - 1] * 0.22 + binned[i] * 0.56 + binned[i + 1] * 0.22
        }
        return out
    }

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
                if h > 2.2 {
                    let t = 2.2 / h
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
    case total, leaks, trips, telemetry, env
    var id: String { rawValue }
    var title: String {
        switch self {
        case .total: return "总防护"
        case .leaks: return "拦截泄露"
        case .trips: return "自动断流"
        case .telemetry: return "拦截遥测"
        case .env: return "环境空间"
        }
    }
}

struct GuardianTrendAreaChartCard: View {
    let buckets: [GuardianPulseBucket]
    @Binding var granularity: EventsPulseGranularity
    let palette: ShieldPalette

    @StateObject private var hoverIdx = LocalState<Int?>(nil)
    @StateObject private var focus = LocalState<TrendSeriesFocus>(.total)

    private var activeTint: Color {
        switch focus.value {
        case .total: return palette.claudeSpark
        case .leaks: return palette.safeGreen
        case .trips: return palette.warnAmber
        case .telemetry: return palette.titaniumAccent
        case .env: return palette.profileColor("violet")
        }
    }

    private func value(of b: GuardianPulseBucket) -> UInt64 {
        switch focus.value {
        case .total: return b.riskCount
        case .leaks: return b.leaks
        case .trips: return b.trips
        case .telemetry: return b.telemetry
        case .env: return b.envOps
        }
    }

    private var seriesValues: [Double] {
        buckets.map { Double(value(of: $0)) }
    }

    private var rawPeak: UInt64 {
        buckets.map(value(of:)).max() ?? 0
    }

    private var totalSum: UInt64 {
        buckets.map(value(of:)).reduce(0, +)
    }

    private var yCeiling: Double {
        rawPeak > 0 ? SmoothChartPath.niceCeiling(Double(rawPeak)) : 4.0
    }

    private var tickIndices: [Int] {
        let n = buckets.count
        guard n >= 2 else { return n == 1 ? [0] : [] }
        let raw = [0, (n - 1) / 4, (n - 1) / 2, ((n - 1) * 3) / 4, n - 1]
        var out: [Int] = []
        for idx in raw {
            if let last = out.last, idx - last < 2 && idx != n - 1 { continue }
            if idx == n - 1, let last = out.last, idx - last < 2 {
                out[out.count - 1] = idx
            } else {
                out.append(idx)
            }
        }
        return out
    }

    var body: some View {
        ShieldCard(palette: palette, padding: 20, radius: ShieldRadius.card) {
            VStack(alignment: .leading, spacing: 12) {
                headerRow
                seriesTabsAndReadout
                chartBody.frame(height: 192)
            }
        }
    }

    private var headerRow: some View {
        HStack(alignment: .center, spacing: 10) {
            Text("防护趋势分析")
                .font(ShieldType.headline)
                .foregroundColor(palette.inkPrimary)
            Spacer(minLength: 8)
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
    }

    private var seriesTabsAndReadout: some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .center, spacing: 10) {
                seriesTabs
                Spacer(minLength: 8)
                readoutPill
            }
            VStack(alignment: .leading, spacing: 8) {
                seriesTabs
                readoutPill
            }
        }
    }

    private var seriesTabs: some View {
        HStack(spacing: 6) {
            ForEach(TrendSeriesFocus.allCases) { item in
                let active = focus.value == item
                let dotColor: Color = {
                    switch item {
                    case .total: return palette.claudeSpark
                    case .leaks: return palette.safeGreen
                    case .trips: return palette.warnAmber
                    case .telemetry: return palette.titaniumAccent
                    case .env: return palette.profileColor("violet")
                    }
                }()
                Button {
                    withAnimation(ShieldMotion.snappySpring) { focus.value = item }
                } label: {
                    HStack(spacing: 5) {
                        Circle().fill(dotColor).frame(width: 6, height: 6)
                        Text(item.title)
                            .font(ShieldType.caption2Semibold)
                            .foregroundColor(active ? palette.inkPrimary : palette.labelColor)
                    }
                    .padding(.horizontal, 9)
                    .frame(height: 24)
                    .background(
                        Capsule().fill(active ? palette.activeSegmentFill : palette.recessedTray.opacity(0.68))
                            .shadow(color: active ? palette.cardShadow : .clear, radius: 2, y: 0.5)
                    )
                    .overlay(
                        Capsule().strokeBorder(active ? dotColor.opacity(0.42) : Color.clear, lineWidth: 0.8)
                    )
                    .contentShape(Capsule())
                }
                .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
            }
        }
    }

    private var readoutPill: some View {
        let hovered = hoverIdx.value.flatMap { i in (0..<buckets.count).contains(i) ? buckets[i] : nil }
        return HStack(spacing: 6) {
            if let b = hovered {
                Text(b.title)
                    .font(ShieldType.caption2Semibold)
                    .foregroundColor(palette.inkPrimary)
                Text("·")
                    .foregroundColor(palette.subtleLabelColor)
                Text("\(focus.value.title) \(formatNum(value(of: b)))")
                    .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                    .foregroundColor(activeTint)
                if focus.value == .total && (b.trips > 0 || b.leaks > 0) {
                    Text("(拦截 \(formatNum(b.leaks)) · 断流 \(b.trips))")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                        .monospacedDigit()
                }
            } else if rawPeak > 0 {
                Text("区间合计 \(formatNum(totalSum))")
                    .font(ShieldType.caption2Semibold)
                    .foregroundColor(palette.labelColor)
                    .monospacedDigit()
                Text("· 峰值 \(formatNum(rawPeak))")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
                    .monospacedDigit()
            } else {
                Text("所选时段无触发记录")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
            }
        }
        .padding(.horizontal, 10)
        .frame(height: 24)
        .background(
            Capsule().fill(hovered != nil ? activeTint.opacity(palette.isDark ? 0.14 : 0.08) : palette.recessedTray.opacity(0.65))
        )
        .lineLimit(1)
    }

    private var chartBody: some View {
        GeometryReader { geo in
            let w = max(1, geo.size.width)
            let h = max(1, geo.size.height)
            let leftPad: CGFloat = 40
            let rightPad: CGFloat = 14
            let topPad: CGFloat = 12
            let bottomPad: CGFloat = 24
            let plotW = max(1, w - leftPad - rightPad)
            let plotH = max(1, h - topPad - bottomPad)
            let count = max(1, buckets.count)
            let stepX = count > 1 ? plotW / CGFloat(count - 1) : plotW
            let yMax = yCeiling
            let vals = seriesValues
            let tint = activeTint
            let ticks = tickIndices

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
                            style: StrokeStyle(lineWidth: frac == 0 ? 0.95 : 0.75, dash: frac == 0 ? [] : [3, 4])
                        )
                    }

                    guard vals.count >= 2 else { return }
                    let pts: [CGPoint] = vals.enumerated().map { idx, v in
                        let x = leftPad + stepX * CGFloat(idx)
                        let norm = rawPeak > 0 ? min(1.0, max(0.0, v / yMax)) : 0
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
                    ctx.fill(
                        area,
                        with: .linearGradient(
                            Gradient(colors: [
                                tint.opacity(palette.isDark ? 0.30 : 0.22),
                                tint.opacity(palette.isDark ? 0.06 : 0.03),
                                tint.opacity(0.0)
                            ]),
                            startPoint: CGPoint(x: 0, y: topPad),
                            endPoint: CGPoint(x: 0, y: topPad + plotH)
                        )
                    )
                    ctx.stroke(
                        curve,
                        with: .color(rawPeak > 0 ? tint : tint.opacity(0.32)),
                        style: StrokeStyle(lineWidth: 2.2, lineCap: .round, lineJoin: .round)
                    )

                    if let idx = hoverIdx.value, idx >= 0, idx < pts.count {
                        let p = pts[idx]
                        var guide = Path()
                        guide.move(to: CGPoint(x: p.x, y: topPad))
                        guide.addLine(to: CGPoint(x: p.x, y: topPad + plotH))
                        ctx.stroke(guide, with: .color(tint.opacity(0.36)), style: StrokeStyle(lineWidth: 1.0, dash: [3, 3]))

                        ctx.fill(Path(ellipseIn: CGRect(x: p.x - 6, y: p.y - 6, width: 12, height: 12)), with: .color(tint.opacity(0.24)))
                        ctx.fill(Path(ellipseIn: CGRect(x: p.x - 3.5, y: p.y - 3.5, width: 7, height: 7)), with: .color(tint))
                        ctx.stroke(Path(ellipseIn: CGRect(x: p.x - 3.5, y: p.y - 3.5, width: 7, height: 7)), with: .color(palette.cardSurface), lineWidth: 1.6)
                    }
                }

                // Clean rounded Y-axis labels
                ForEach([(1.0, formatTick(yMax)), (0.5, formatTick(yMax * 0.5)), (0.0, "0")], id: \.0) { frac, text in
                    Text(text)
                        .font(.system(size: 10.5, weight: .medium, design: .monospaced))
                        .foregroundColor(palette.subtleLabelColor)
                        .frame(width: leftPad - 8, alignment: .trailing)
                        .position(x: (leftPad - 8) / 2, y: topPad + plotH * CGFloat(1.0 - frac))
                }

                // Guaranteed non-overlapping evenly spaced X-axis ticks
                ForEach(ticks, id: \.self) { idx in
                    let b = buckets[idx]
                    let cx = leftPad + stepX * CGFloat(idx)
                    let label: String = {
                        if idx == count - 1 { return granularity == .day24h ? "现在" : "今天" }
                        return b.title.split(separator: "–").first.map(String.init) ?? b.title
                    }()
                    let isFirst = idx == ticks.first
                    let isLast = idx == ticks.last
                    let clampedX = isFirst ? max(leftPad + 18, cx) : (isLast ? min(w - rightPad - 16, cx) : cx)
                    Text(label)
                        .font(.system(size: 10.5, weight: b.isCurrent ? .semibold : .medium))
                        .foregroundColor(b.isCurrent ? palette.inkPrimary : palette.subtleLabelColor)
                        .position(x: clampedX, y: topPad + plotH + 14)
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

    private func formatTick(_ val: Double) -> String {
        let v = Int(val.rounded())
        if v >= 1000 {
            let k = Double(v) / 1000.0
            return k.truncatingRemainder(dividingBy: 1) == 0 ? "\(Int(k))k" : String(format: "%.1fk", k)
        }
        return "\(v)"
    }

    private func formatNum(_ v: UInt64) -> String {
        Self.numFormatter.string(from: NSNumber(value: v)) ?? "\(v)"
    }

    private static let numFormatter: NumberFormatter = {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        return f
    }()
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

    private var displaySlices: [GuardianCauseSlice] {
        let source = showingCauses ? causes : composition
        guard source.count > 4 else { return source }
        let top = Array(source.prefix(3))
        let tail = source.dropFirst(3)
        let otherCount = tail.reduce(0 as UInt64) { $0 + $1.count }
        let otherShare = tail.reduce(0.0) { $0 + $1.share }
        let other = GuardianCauseSlice(id: "__other__", label: "其他原因", count: otherCount, share: otherShare, category: .trips)
        return top + [other]
    }

    private var focusedSlice: GuardianCauseSlice? {
        let slices = displaySlices
        if let id = hoverID.value, let found = slices.first(where: { $0.id == id }) { return found }
        if let sel = selectedCause, showingCauses, let found = slices.first(where: { $0.id == sel }) { return found }
        return slices.first
    }

    var body: some View {
        let slices = displaySlices
        return ShieldCard(palette: palette, padding: 18, radius: ShieldRadius.card) {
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

                if slices.isEmpty {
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
                    .frame(maxWidth: .infinity, minHeight: 152)
                } else {
                    HStack(alignment: .center, spacing: 20) {
                        donutRing(slices: slices).frame(width: 126, height: 126)
                        VStack(alignment: .leading, spacing: 9) {
                            ForEach(Array(slices.enumerated()), id: \.element.id) { idx, slice in
                                sliceRow(slice: slice, color: sliceColor(index: idx, slice: slice))
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(minHeight: 152)
                }
            }
            .frame(maxHeight: .infinity, alignment: .top)
        }
    }

    private func donutRing(slices: [GuardianCauseSlice]) -> some View {
        ZStack {
            Canvas { ctx, size in
                let center = CGPoint(x: size.width / 2, y: size.height / 2)
                let radius = min(size.width, size.height) * 0.41
                let lineW: CGFloat = 13.0
                let gap = slices.count > 1 ? 0.045 : 0.0
                let totalGap = gap * Double(slices.count)
                let avail = max(0.2, 2.0 * Double.pi - totalGap)
                let minArc = slices.count > 1 ? 0.075 : avail
                let rawArcs = slices.map { max(minArc, $0.share * avail) }
                let sumArcs = rawArcs.reduce(0, +)
                let scale = sumArcs > 0 ? avail / sumArcs : 1.0

                var start = -Double.pi / 2
                for (idx, slice) in slices.enumerated() {
                    let sweep = rawArcs[idx] * scale
                    let end = start + sweep
                    let isFocused = hoverID.value == slice.id || (showingCauses && selectedCause == slice.id)
                    var arc = Path()
                    arc.addArc(center: center, radius: radius, startAngle: .radians(start), endAngle: .radians(end), clockwise: false)
                    ctx.stroke(
                        arc,
                        with: .color(sliceColor(index: idx, slice: slice).opacity(hoverID.value == nil || isFocused ? 1.0 : 0.34)),
                        style: StrokeStyle(lineWidth: isFocused ? lineW + 2.2 : lineW, lineCap: .butt)
                    )
                    start = end + gap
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
                        .frame(maxWidth: 78)
                }
            }
        }
    }

    private func sliceRow(slice: GuardianCauseSlice, color: Color) -> some View {
        let canFilter = slice.id != "__other__"
        let isSelected = canFilter && showingCauses && selectedCause == slice.id
        let isHovered = hoverID.value == slice.id
        return Button {
            if canFilter { onSelectSlice(slice, showingCauses) }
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
                            .fill(color.opacity(isHovered || isSelected ? 1.0 : 0.85))
                            .frame(width: max(4, g.size.width * CGFloat(slice.share)))
                    }
                }
                .frame(height: 4.5)
            }
            .padding(.horizontal, 6)
            .padding(.vertical, 3)
            .background(
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill((isSelected || isHovered) && canFilter ? palette.recessedTray.opacity(0.68) : Color.clear)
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
        let tones: [Color] = [palette.claudeSpark, palette.warnAmber, palette.titaniumAccent, palette.safeGreen]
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

                subtitleReadout.frame(height: 16, alignment: .leading)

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
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(heatColor(intensity: cell.intensity))
                    .frame(height: 29)
                    .overlay(
                        RoundedRectangle(cornerRadius: 7, style: .continuous)
                            .strokeBorder(
                                hovered ? palette.inkPrimary.opacity(0.75) : (cell.isToday ? palette.safeGreen : palette.cardBorder.opacity(0.5)),
                                lineWidth: hovered || cell.isToday ? 1.4 : 0.6
                            )
                    )
                    .overlay(
                        Text(cell.isToday ? "今" : "\(Calendar.current.component(.day, from: cell.date))")
                            .font(.system(size: 10.5, weight: cell.isToday || cell.intensity >= 3 ? .bold : .medium, design: .monospaced))
                            .foregroundColor(heatInkColor(intensity: cell.intensity))
                    )
                    .onHover { h in hoverDayIdx.value = h ? idx : (hoverDayIdx.value == idx ? nil : hoverDayIdx.value) }
            }
        }
        .frame(minHeight: 112, alignment: .center)
    }

    private var hourlyRhythmGrid: some View {
        let maxR = max(1, hourlySlots.map(\.riskCount).max() ?? 1)
        return VStack(spacing: 6) {
            HStack(alignment: .bottom, spacing: 3.5) {
                ForEach(Array(hourlySlots.enumerated()), id: \.element.id) { idx, slot in
                    let hovered = hoverHourIdx.value == idx
                    let ratio = slot.riskCount > 0 ? sqrt(Double(slot.riskCount)) / sqrt(Double(maxR)) : 0
                    let barH = slot.riskCount > 0 ? max(12, CGFloat(ratio) * 84) : 5
                    VStack(spacing: 0) {
                        Spacer(minLength: 0)
                        Capsule()
                            .fill(heatColor(intensity: slot.intensity))
                            .frame(height: barH)
                            .overlay(
                                Capsule().strokeBorder(hovered ? palette.inkPrimary.opacity(0.7) : Color.clear, lineWidth: 1)
                            )
                    }
                    .frame(maxWidth: .infinity)
                    .frame(height: 90)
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

    private func heatInkColor(intensity: Int) -> Color {
        if intensity >= 3 { return palette.isDark ? Color(red: 0.08, green: 0.09, blue: 0.11) : .white }
        if intensity >= 1 { return palette.inkPrimary }
        return palette.subtleLabelColor
    }

    private func heatColor(intensity: Int) -> Color {
        switch intensity {
        case 0: return palette.recessedTray.opacity(palette.isDark ? 0.72 : 0.88)
        case 1: return palette.warnAmber.opacity(palette.isDark ? 0.30 : 0.22)
        case 2: return palette.warnAmber.opacity(palette.isDark ? 0.56 : 0.48)
        case 3: return palette.claudeSpark.opacity(palette.isDark ? 0.82 : 0.76)
        default: return palette.claudeSpark
        }
    }
}
