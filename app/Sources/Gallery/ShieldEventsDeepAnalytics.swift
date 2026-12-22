import Foundation
import SwiftUI

enum SmoothChartPath {
    static func niceCeiling(_ rawMax: Double) -> Double {
        let v = max(4.0, rawMax)
        if v <= 4.0 { return 4.0 }
        if v <= 6.0 { return 6.0 }
        if v <= 8.0 { return 8.0 }
        if v <= 10.0 { return 10.0 }
        let mag = pow(10.0, floor(log10(v)))
        let norm = v / mag
        let step: Double
        if norm <= 1.0 { step = 1.0 }
        else if norm <= 1.2 { step = 1.2 }
        else if norm <= 1.6 { step = 1.6 }
        else if norm <= 2.0 { step = 2.0 }
        else if norm <= 2.4 { step = 2.4 }
        else if norm <= 3.0 { step = 3.0 }
        else if norm <= 4.0 { step = 4.0 }
        else if norm <= 5.0 { step = 5.0 }
        else if norm <= 6.0 { step = 6.0 }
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

enum GuardianDeltaTone: Equatable {
    case better
    case steady
    case worse
}

struct GuardianPeriodDelta: Equatable {
    let current: UInt64
    let previous: UInt64
    let currentDays: Double
    let previousDays: Double
    let scope: EventsTimeScope
    let hasBaseline: Bool

    var baselineExpected: Double {
        guard hasBaseline, previousDays > 0, currentDays > 0 else { return 0 }
        return Double(previous) * (currentDays / previousDays)
    }

    var percentChange: Int? {
        guard hasBaseline, baselineExpected.isFinite, baselineExpected > 0 else { return nil }
        let diff = Double(current) - baselineExpected
        let raw = (diff / baselineExpected * 100.0).rounded()
        guard raw.isFinite else { return nil }
        return Int(max(-99_999.0, min(99_999.0, raw)))
    }

    private var status: (label: String, tone: GuardianDeltaTone)? {
        guard hasBaseline, current > 0 || previous > 0 else { return nil }
        if current == 0 { return baselineExpected >= 1.0 ? ("零异常", .better) : nil }
        if previous == 0 { return current >= 2 ? ("波动偏多", .worse) : nil }
        let diff = Double(current) - baselineExpected
        if abs(diff) < 1.5 && max(Double(current), baselineExpected) < 4.0 {
            return ("基本持平", .steady)
        }
        let pct = percentChange ?? 0
        if pct <= -30 { return ("更稳了", .better) }
        if pct <= -10 { return ("趋于平稳", .better) }
        if pct < 10 { return ("基本持平", .steady) }
        return ("波动偏多", .worse)
    }

    var badgeText: String? { status?.label }
    var tone: GuardianDeltaTone { status?.tone ?? .steady }

    var tooltipText: String? {
        guard let resolved = status else { return nil }
        let curStr = Self.fmt(current)
        let prevStr = Self.fmt(previous)
        let curLabel = scope == .week ? "本周" : "近 15 天"
        if previous == 0 {
            return "\(curLabel)累计 \(curStr) 次，上周期为 0 次 · 异常触发偏多"
        }
        let refLabel = referenceLabel(prevStr: prevStr)
        if current == 0 {
            return "\(curLabel)暂未触发，\(refLabel) · 当前网络平稳"
        }
        if resolved.tone == .steady {
            return "\(curLabel) \(curStr) 次，与\(refLabel)基本持平 · 异常越少说明网络越稳"
        }
        if baselineExpected < 1.0 && resolved.tone == .worse {
            return "\(curLabel) \(curStr) 次，高于\(refLabel) · 异常触发偏多"
        }
        let pct = abs(percentChange ?? 0)
        let pctText = pct >= 1000 ? "999%+" : "\(pct)%"
        if resolved.tone == .better {
            return "\(curLabel) \(curStr) 次，较\(refLabel)减少 \(pctText) · 异常越少说明网络越稳"
        }
        return "\(curLabel) \(curStr) 次，较\(refLabel)增加 \(pctText) · 异常触发偏多"
    }

    private func referenceLabel(prevStr: String) -> String {
        let safeExp = baselineExpected.isFinite ? max(0.0, min(Double(UInt64.max / 2), baselineExpected.rounded())) : 0.0
        let expStr = safeExp >= 1.0
            ? "约 \(Self.fmt(UInt64(safeExp))) 次"
            : "不足 1 次，上期共 \(prevStr) 次"
        if scope == .week {
            let fullWeek = currentDays >= 6.95 && previousDays >= 6.95
            return fullWeek ? "上周（\(prevStr) 次）" : "上周同进度（\(expStr)）"
        }
        if previousDays >= 14.5 {
            return "前 15 天（\(prevStr) 次）"
        }
        let days = previousDays.isFinite ? max(1, Int(min(3650.0, previousDays.rounded()))) : 1
        return "前 \(days) 天同节奏（\(expStr)）"
    }

    private static func fmt(_ value: UInt64) -> String {
        numFormatter.string(from: NSNumber(value: value)) ?? "\(value)"
    }

    private static let numFormatter: NumberFormatter = {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        return f
    }()
}

struct GuardianScopedDeltas: Equatable {
    let protections: GuardianPeriodDelta
    let trips: GuardianPeriodDelta
    let leaks: GuardianPeriodDelta
}

struct GuardianCauseSlice: Identifiable, Equatable {
    let id: String
    let label: String
    let count: UInt64
    let share: Double
    let category: EventsCategoryFilter
}

struct GuardianHeatCell: Identifiable, Equatable {
    let id: Int
    let date: Date
    let shortDate: String
    let weekdayLabel: String
    let trips: UInt64
    let leaks: UInt64
    let total: UInt64
    let intensity: Int
    let isToday: Bool
}

struct GuardianHourSlot: Identifiable, Equatable {
    let id: Int
    let label: String
    let riskCount: UInt64
    let totalCount: UInt64
    let intensity: Int
}

struct GuardianRecoveryBucket: Identifiable, Equatable {
    let id: String
    let label: String
    let count: Int
    let share: Double
}

struct GuardianRecoveryStats: Equatable {
    let sampleCount: Int
    let fastest: Int64?
    let median: Int64?
    let average: Int64?
    let p90: Int64?
    let buckets: [GuardianRecoveryBucket]
}

struct GuardianPurityPoint: Identifiable, Equatable {
    let id: String
    let ts: Int64
    let label: String
    let score: Int
    let grade: String
}

struct GuardianSpaceShare: Identifiable, Equatable {
    let id: String
    let count: UInt64
    let share: Double
}

struct GuardianSparklineSet: Equatable {
    let protections: [Double]
    let trips: [Double]
    let leaks: [Double]
    let restoreAvg: [Double]
}

struct GuardianDeepAnalytics: Equatable {
    let weekDeltas: GuardianScopedDeltas
    let monthDeltas: GuardianScopedDeltas
    let weekSparklines: GuardianSparklineSet
    let monthSparklines: GuardianSparklineSet
    let weekCauses: [GuardianCauseSlice]
    let monthCauses: [GuardianCauseSlice]
    let weekComposition: [GuardianCauseSlice]
    let monthComposition: [GuardianCauseSlice]
    let dailyHeat30d: [GuardianHeatCell]
    let quietDays30d: Int
    let hourlyRhythm24h: [GuardianHourSlot]
    let peakHourSlot: GuardianHourSlot?
    let weekRecovery: GuardianRecoveryStats
    let monthRecovery: GuardianRecoveryStats
    let purityTrend: [GuardianPurityPoint]
    let weekSpaces: [GuardianSpaceShare]
    let monthSpaces: [GuardianSpaceShare]

    func deltas(for scope: EventsTimeScope) -> GuardianScopedDeltas { scope == .week ? weekDeltas : monthDeltas }
    func sparklines(for scope: EventsTimeScope) -> GuardianSparklineSet { scope == .week ? weekSparklines : monthSparklines }
    func causes(for scope: EventsTimeScope) -> [GuardianCauseSlice] { scope == .week ? weekCauses : monthCauses }
    func composition(for scope: EventsTimeScope) -> [GuardianCauseSlice] { scope == .week ? weekComposition : monthComposition }
    func recovery(for scope: EventsTimeScope) -> GuardianRecoveryStats { scope == .week ? weekRecovery : monthRecovery }
    func spaces(for scope: EventsTimeScope) -> [GuardianSpaceShare] { scope == .week ? weekSpaces : monthSpaces }

    static func build(
        events: [ShieldEventModel],
        rows: [ShieldTimelineRow],
        weekEvents: [ShieldEventModel],
        weekRows: [ShieldTimelineRow],
        weekMetrics: GuardianScopedMetrics,
        monthMetrics: GuardianScopedMetrics,
        summary: ShieldEventsWeeklySummaryModel?,
        patrolHistory: [PatrolDigest],
        pulse7d: [GuardianPulseBucket],
        pulse14d: [GuardianPulseBucket],
        pulse30d: [GuardianPulseBucket],
        weekStartTs: Int64,
        guardSinceTs: Int64?,
        now: Date,
        cal: Calendar
    ) -> GuardianDeepAnalytics {
        let nowTs = Int64(now.timeIntervalSince1970)
        let elapsedWeekSec = max(0, min(7 * 86_400, nowTs - weekStartTs))
        let curWeekDays = max(0.25, Double(elapsedWeekSec) / 86_400.0)
        let prevWeekStart = weekStartTs - 7 * 86_400
        let prevWeekEvents = events.filter { $0.ts >= prevWeekStart && $0.ts < weekStartTs && !$0.isSleepRelated }
        let prevWeekTrips = prevWeekEvents.filter { $0.kind == "gate_trip" }.reduce(0 as UInt64) { $0 + $1.count }
        let prevWeekLeaks = prevWeekEvents.filter { $0.kind == "leak_blocked" }.reduce(0 as UInt64) { $0 + $1.count }
        let prevWeekProt = summary?.last_week_protections ?? (prevWeekTrips + prevWeekLeaks)
        let hasPriorWeekEvents = events.contains(where: { $0.ts < weekStartTs })
        let prevWeekDays = resolveBaselineDays(
            windowStart: prevWeekStart,
            windowEnd: weekStartTs,
            guardSinceTs: guardSinceTs,
            hasFallbackCount: prevWeekProt > 0 || prevWeekTrips > 0 || prevWeekLeaks > 0,
            hasPriorEvents: hasPriorWeekEvents
        )
        let hasWeekBase = prevWeekDays > 0 && elapsedWeekSec >= 3_600
        let hasEventHistory = !events.isEmpty || (prevWeekTrips + prevWeekLeaks) > 0
        let weekDeltas = GuardianScopedDeltas(
            protections: GuardianPeriodDelta(
                current: weekMetrics.protections,
                previous: prevWeekProt,
                currentDays: curWeekDays,
                previousDays: prevWeekDays,
                scope: .week,
                hasBaseline: hasWeekBase
            ),
            trips: GuardianPeriodDelta(
                current: weekMetrics.gateTrips,
                previous: prevWeekTrips,
                currentDays: curWeekDays,
                previousDays: prevWeekDays,
                scope: .week,
                hasBaseline: hasWeekBase && hasEventHistory
            ),
            leaks: GuardianPeriodDelta(
                current: weekMetrics.leaksBlocked,
                previous: prevWeekLeaks,
                currentDays: curWeekDays,
                previousDays: prevWeekDays,
                scope: .week,
                hasBaseline: hasWeekBase && hasEventHistory
            )
        )

        let midMonthTs = nowTs - 15 * 86_400
        let monthStartTs = nowTs - 30 * 86_400
        let recentHalf = events.filter { $0.ts >= midMonthTs && !$0.isSleepRelated }
        let earlierHalf = events.filter { $0.ts >= monthStartTs && $0.ts < midMonthTs && !$0.isSleepRelated }
        let rTrips = recentHalf.filter { $0.kind == "gate_trip" }.reduce(0 as UInt64) { $0 + $1.count }
        let eTrips = earlierHalf.filter { $0.kind == "gate_trip" }.reduce(0 as UInt64) { $0 + $1.count }
        let rLeaks = recentHalf.filter { $0.kind == "leak_blocked" }.reduce(0 as UInt64) { $0 + $1.count }
        let eLeaks = earlierHalf.filter { $0.kind == "leak_blocked" }.reduce(0 as UInt64) { $0 + $1.count }
        let prevMonthDays = resolveBaselineDays(
            windowStart: monthStartTs,
            windowEnd: midMonthTs,
            guardSinceTs: guardSinceTs,
            hasFallbackCount: (eTrips + eLeaks) > 0,
            hasPriorEvents: events.contains(where: { $0.ts >= monthStartTs && $0.ts < midMonthTs })
        )
        let hasMonthBase = prevMonthDays > 0
        let monthDeltas = GuardianScopedDeltas(
            protections: GuardianPeriodDelta(
                current: rTrips + rLeaks,
                previous: eTrips + eLeaks,
                currentDays: 15.0,
                previousDays: prevMonthDays,
                scope: .month,
                hasBaseline: hasMonthBase
            ),
            trips: GuardianPeriodDelta(
                current: rTrips,
                previous: eTrips,
                currentDays: 15.0,
                previousDays: prevMonthDays,
                scope: .month,
                hasBaseline: hasMonthBase
            ),
            leaks: GuardianPeriodDelta(
                current: rLeaks,
                previous: eLeaks,
                currentDays: 15.0,
                previousDays: prevMonthDays,
                scope: .month,
                hasBaseline: hasMonthBase
            )
        )

        let weekSparks = buildSparklines(buckets: pulse7d, rows: rows, days: 7, now: now, cal: cal)
        let monthSparks = buildSparklines(buckets: pulse14d, rows: rows, days: 14, now: now, cal: cal)

        let (dailyHeat, quietDays) = buildHeat30d(pulse30d: pulse30d, now: now, cal: cal)
        let (hourlySlots, peakHour) = buildHourlyRhythm(events: events, cal: cal)

        return GuardianDeepAnalytics(
            weekDeltas: weekDeltas,
            monthDeltas: monthDeltas,
            weekSparklines: weekSparks,
            monthSparklines: monthSparks,
            weekCauses: buildCauseSlices(events: weekEvents),
            monthCauses: buildCauseSlices(events: events),
            weekComposition: buildCompositionSlices(metrics: weekMetrics, events: weekEvents),
            monthComposition: buildCompositionSlices(metrics: monthMetrics, events: events),
            dailyHeat30d: dailyHeat,
            quietDays30d: quietDays,
            hourlyRhythm24h: hourlySlots,
            peakHourSlot: peakHour,
            weekRecovery: buildRecoveryStats(rows: weekRows),
            monthRecovery: buildRecoveryStats(rows: rows),
            purityTrend: buildPurityTrend(patrolHistory: patrolHistory, events: events, cal: cal),
            weekSpaces: buildSpaceShares(events: weekEvents),
            monthSpaces: buildSpaceShares(events: events)
        )
    }

    private static func resolveBaselineDays(
        windowStart: Int64,
        windowEnd: Int64,
        guardSinceTs: Int64?,
        hasFallbackCount: Bool,
        hasPriorEvents: Bool
    ) -> Double {
        let fullDays = max(1.0, Double(windowEnd - windowStart) / 86_400.0)
        if let since = guardSinceTs {
            let avail = windowEnd - max(windowStart, since)
            if avail >= 86_400 { return min(fullDays, Double(avail) / 86_400.0) }
            return hasFallbackCount ? fullDays : 0
        }
        return (hasFallbackCount || hasPriorEvents) ? fullDays : 0
    }

    private static func buildSparklines(
        buckets: [GuardianPulseBucket],
        rows: [ShieldTimelineRow],
        days: Int,
        now: Date,
        cal: Calendar
    ) -> GuardianSparklineSet {
        let todayStart = cal.startOfDay(for: now)
        let earliest = cal.date(byAdding: .day, value: -(days - 1), to: todayStart) ?? todayStart
        var restoreSums = Array(repeating: Int64(0), count: days)
        var restoreCounts = Array(repeating: Int64(0), count: days)
        for row in rows where row.event.kind == "gate_trip" && !row.event.isSleepRelated {
            guard let sec = row.pausedSeconds else { continue }
            let day = cal.startOfDay(for: row.event.date)
            if let idx = cal.dateComponents([.day], from: earliest, to: day).day, idx >= 0 && idx < days {
                restoreSums[idx] += max(1, sec)
                restoreCounts[idx] += 1
            }
        }
        let restoreSeries = (0..<days).map { idx -> Double in
            restoreCounts[idx] > 0 ? Double(restoreSums[idx]) / Double(restoreCounts[idx]) : 0
        }
        return GuardianSparklineSet(
            protections: buckets.map { Double($0.riskCount) },
            trips: buckets.map { Double($0.trips) },
            leaks: buckets.map { Double($0.leaks) },
            restoreAvg: restoreSeries
        )
    }

    private static func buildCauseSlices(events: [ShieldEventModel]) -> [GuardianCauseSlice] {
        var counts: [String: UInt64] = [:]
        for ev in events where ev.kind == "gate_trip" && !ev.isSleepRelated {
            let key: String
            switch ev.detail {
            case "drift", "offline", "route_changed", "upstream_wave_drop", "backend_restart", "direct_mode", "utun_changed":
                key = ev.detail
            default:
                key = "unknown_exit"
            }
            counts[key, default: 0] += ev.count
        }
        let total = counts.values.reduce(0, +)
        guard total > 0 else { return [] }
        let labels: [String: String] = [
            "drift": "出口 IP 变化",
            "offline": "代理中断防裸连",
            "route_changed": "代理路由变化",
            "upstream_wave_drop": "上游连接中断",
            "backend_restart": "代理后端中断",
            "direct_mode": "切入直连模式",
            "utun_changed": "虚拟网卡变化",
            "unknown_exit": "出口无法核验"
        ]
        return counts
            .map { key, count in
                GuardianCauseSlice(
                    id: key,
                    label: labels[key] ?? "其他异常",
                    count: count,
                    share: Double(count) / Double(total),
                    category: .trips
                )
            }
            .sorted { a, b in a.count != b.count ? a.count > b.count : a.id < b.id }
    }

    private static func buildCompositionSlices(metrics: GuardianScopedMetrics, events: [ShieldEventModel]) -> [GuardianCauseSlice] {
        let envCount = events.filter { EventsCategoryFilter.env.matches($0) }.reduce(0 as UInt64) { $0 + $1.count }
        let raw: [(String, String, UInt64, EventsCategoryFilter)] = [
            ("leaks", "拦截泄露", metrics.leaksBlocked, .leaks),
            ("trips", "自动断流", metrics.gateTrips, .trips),
            ("telemetry", "拦截遥测", metrics.telemetryBlocked, .leaks),
            ("env", "环境与空间", envCount, .env)
        ].filter { $0.2 > 0 }
        let total = raw.reduce(0 as UInt64) { $0 + $1.2 }
        guard total > 0 else { return [] }
        return raw.map { id, label, count, cat in
            GuardianCauseSlice(id: id, label: label, count: count, share: Double(count) / Double(total), category: cat)
        }
    }

    private static func buildHeat30d(
        pulse30d: [GuardianPulseBucket],
        now: Date,
        cal: Calendar
    ) -> ([GuardianHeatCell], Int) {
        let todayStart = cal.startOfDay(for: now)
        let maxRisk = max(1, pulse30d.map(\.riskCount).max() ?? 1)
        let weekdays = ["日", "一", "二", "三", "四", "五", "六"]
        var quiet = 0
        let cells = pulse30d.enumerated().map { idx, b -> GuardianHeatCell in
            let offset = idx - (pulse30d.count - 1)
            let day = cal.date(byAdding: .day, value: offset, to: todayStart) ?? todayStart
            let wdIdx = max(0, min(6, cal.component(.weekday, from: day) - 1))
            let risk = b.riskCount
            if risk == 0 { quiet += 1 }
            let intensity = heatLevel(value: risk, maxVal: maxRisk)
            return GuardianHeatCell(
                id: idx,
                date: day,
                shortDate: b.title,
                weekdayLabel: "周\(weekdays[wdIdx])",
                trips: b.trips,
                leaks: b.leaks,
                total: b.totalCount,
                intensity: intensity,
                isToday: b.isCurrent
            )
        }
        return (cells, quiet)
    }

    private static func buildHourlyRhythm(events: [ShieldEventModel], cal: Calendar) -> ([GuardianHourSlot], GuardianHourSlot?) {
        var risks = Array(repeating: UInt64(0), count: 24)
        var totals = Array(repeating: UInt64(0), count: 24)
        for ev in events where !ev.isSleepRelated {
            let hour = max(0, min(23, cal.component(.hour, from: ev.date)))
            if ev.kind == "gate_trip" || ev.kind == "leak_blocked" {
                risks[hour] += ev.count
                totals[hour] += ev.count
            } else if ev.kind == "telemetry_blocked" || EventsCategoryFilter.env.matches(ev) {
                totals[hour] += ev.count
            }
        }
        let maxRisk = max(1, risks.max() ?? 1)
        let slots = (0..<24).map { h in
            GuardianHourSlot(
                id: h,
                label: String(format: "%02d:00", h),
                riskCount: risks[h],
                totalCount: totals[h],
                intensity: heatLevel(value: risks[h], maxVal: maxRisk)
            )
        }
        let peak = slots.filter { $0.riskCount > 0 }.max { a, b in a.riskCount < b.riskCount }
        return (slots, peak)
    }

    private static func heatLevel(value: UInt64, maxVal: UInt64) -> Int {
        guard value > 0 else { return 0 }
        let ratio = sqrt(Double(value)) / sqrt(Double(max(1, maxVal)))
        if ratio < 0.25 { return 1 }
        if ratio < 0.52 { return 2 }
        if ratio < 0.78 { return 3 }
        return 4
    }

    private static func buildRecoveryStats(rows: [ShieldTimelineRow]) -> GuardianRecoveryStats {
        let sorted = rows.compactMap { row -> Int64? in
            guard row.event.kind == "gate_trip", !row.event.isSleepRelated, let s = row.pausedSeconds else { return nil }
            return max(1, s)
        }.sorted()
        guard !sorted.isEmpty else {
            return GuardianRecoveryStats(sampleCount: 0, fastest: nil, median: nil, average: nil, p90: nil, buckets: [])
        }
        let n = sorted.count
        let median = sorted[n / 2]
        let p90 = sorted[min(n - 1, Int(Double(n - 1) * 0.90))]
        let avg = sorted.reduce(0, +) / Int64(n)
        let b1 = sorted.filter { $0 < 15 }.count
        let b2 = sorted.filter { $0 >= 15 && $0 < 60 }.count
        let b3 = sorted.filter { $0 >= 60 && $0 < 300 }.count
        let b4 = sorted.filter { $0 >= 300 }.count
        let defs: [(String, String, Int)] = [
            ("fast", "15 秒内", b1),
            ("quick", "15–60 秒", b2),
            ("normal", "1–5 分钟", b3),
            ("slow", "5 分钟以上", b4)
        ]
        let buckets = defs.map { id, label, cnt in
            GuardianRecoveryBucket(id: id, label: label, count: cnt, share: Double(cnt) / Double(n))
        }
        return GuardianRecoveryStats(sampleCount: n, fastest: sorted.first, median: median, average: avg, p90: p90, buckets: buckets)
    }

    private static func buildPurityTrend(
        patrolHistory: [PatrolDigest],
        events: [ShieldEventModel],
        cal: Calendar
    ) -> [GuardianPurityPoint] {
        var raw: [(ts: Int64, score: Int, grade: String)] = []
        for item in patrolHistory where !item.offline {
            if let s = item.purityScore {
                raw.append((item.ts, s, item.grade ?? gradeForScore(s)))
            }
        }
        for ev in events where ev.kind == "purity_change" {
            if let p = ev.purityDelta, (1...100).contains(p.to) {
                raw.append((ev.ts, p.to, gradeForScore(p.to)))
            }
        }
        let sorted = raw.sorted { $0.ts < $1.ts }
        var deduped: [(ts: Int64, score: Int, grade: String)] = []
        for pt in sorted {
            if let last = deduped.last, abs(pt.ts - last.ts) < 120 && pt.score == last.score { continue }
            deduped.append(pt)
        }
        let tail = deduped.suffix(20)
        return tail.enumerated().map { idx, pt in
            let dt = Date(timeIntervalSince1970: TimeInterval(pt.ts))
            let md = cal.dateComponents([.month, .day], from: dt)
            let label = "\(md.month ?? 0)/\(md.day ?? 0)"
            return GuardianPurityPoint(id: "\(pt.ts)-\(idx)", ts: pt.ts, label: label, score: pt.score, grade: pt.grade)
        }
    }

    private static func gradeForScore(_ score: Int) -> String {
        RiskLevelModel.forScore(score, headline: nil).grade
    }

    private static func buildSpaceShares(events: [ShieldEventModel]) -> [GuardianSpaceShare] {
        var counts: [String: UInt64] = [:]
        for ev in events where !ev.isSleepRelated && !ev.profile_id.isEmpty {
            if ev.kind == "gate_trip" || ev.kind == "leak_blocked" || ev.kind == "telemetry_blocked" {
                counts[ev.profile_id, default: 0] += ev.count
            }
        }
        let total = counts.values.reduce(0, +)
        guard total > 0 else { return [] }
        return counts
            .map { id, count in GuardianSpaceShare(id: id, count: count, share: Double(count) / Double(total)) }
            .sorted { a, b in a.count != b.count ? a.count > b.count : a.id < b.id }
    }
}
