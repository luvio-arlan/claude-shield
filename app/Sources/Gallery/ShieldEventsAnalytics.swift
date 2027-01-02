import Foundation

// MARK: - 防护记录 Analytics Engine (100% derived from local shield-events.jsonl — zero fake metrics)

enum GuardianCount {
    private static let formatter: NumberFormatter = {
        let formatter = NumberFormatter()
        formatter.numberStyle = .decimal
        return formatter
    }()

    static func format(_ value: UInt64) -> String {
        formatter.string(from: NSNumber(value: value)) ?? "\(value)"
    }

    static func format(_ value: Int) -> String {
        formatter.string(from: NSNumber(value: value)) ?? "\(value)"
    }
}

enum EventsTimeScope: String, CaseIterable, Identifiable {
    case week
    case month

    var id: String { rawValue }
    var title: String { self == .week ? "本周" : "近 30 天" }
}

enum EventsPulseGranularity: String, CaseIterable, Identifiable {
    case day24h
    case days7
    case days14
    case days30

    var id: String { rawValue }
    var title: String {
        switch self {
        case .day24h: return "24小时"
        case .days7: return "7天"
        case .days14: return "14天"
        case .days30: return "30天"
        }
    }
}

enum EventsCategoryFilter: String, CaseIterable, Identifiable {
    case all
    case trips
    case leaks
    case env

    var id: String { rawValue }
    var title: String {
        switch self {
        case .all: return "全部"
        case .trips: return "自动断流"
        case .leaks: return "拦截泄露"
        case .env: return "环境与空间"
        }
    }

    func matches(_ event: ShieldEventModel) -> Bool {
        switch self {
        case .all:
            return true
        case .trips:
            return event.kind == "gate_trip" || event.kind == "gate_restore"
        case .leaks:
            return event.kind == "leak_blocked" || event.kind == "telemetry_blocked"
        case .env:
            return event.kind == "purity_change"
                || event.kind == "node_switch"
                || event.kind == "profile_switch"
                || event.kind == "space_purify"
                || event.kind == "patrol_result"
                || event.kind == "usage_alert"
                || event.kind == "usage_blocked"
        }
    }
}

enum LiveGateState: Equatable {
    case unknown
    case stopped
    case open
    case paused

    init(status: ProxyGateStatusModel?) {
        guard let status else { self = .unknown; return }
        guard status.running else { self = .stopped; return }
        self = status.mode == "open" ? .open : .paused
    }
}

// MARK: - Guardian Tier (Prestige Rank)

struct GuardianTier: Equatable {
    let level: Int
    let title: String
    let power: Int
    let nextPower: Int?
    let nextTitle: String?

    var edition: GuardianRankEdition {
        GuardianRankEdition.all.first(where: { $0.level == level }) ?? GuardianRankEdition.all[0]
    }

    var remaining: Int? {
        guard let next = nextPower else { return nil }
        return max(0, next - power)
    }

    static func resolve(power: Int) -> GuardianTier {
        let editions = GuardianRankEdition.all
        var idx = 0
        for i in editions.indices where power >= editions[i].minPower {
            idx = i
        }
        let cur = editions[idx]
        let next = (idx + 1 < editions.count) ? editions[idx + 1] : nil
        return GuardianTier(
            level: cur.level,
            title: cur.title,
            power: power,
            nextPower: next?.minPower,
            nextTitle: next?.title
        )
    }
}

// MARK: - Tactical Achievements

enum GuardianAchievementAccent: Equatable {
    case emerald
    case amber
    case terracotta
    case teal
    case indigo
}

struct GuardianAchievement: Identifiable, Equatable {
    let id: String
    let title: String
    let icon: String
    let unlocked: Bool
    let statLine: String
    let story: String
    let progress: Double
    let accent: GuardianAchievementAccent
}

// MARK: - Pulse Activity Buckets

struct GuardianPulseBucket: Identifiable, Equatable {
    let id: Int
    let title: String
    let axisLabel: String?
    let trips: UInt64
    let leaks: UInt64
    let telemetry: UInt64
    let envOps: UInt64
    let isCurrent: Bool

    var riskCount: UInt64 { trips + leaks }
    var totalCount: UInt64 { trips + leaks + telemetry + envOps }
}

// MARK: - Scoped Metrics & Day Groups

struct GuardianScopedMetrics: Equatable {
    let gateTrips: UInt64
    let leaksBlocked: UInt64
    let telemetryBlocked: UInt64
    let purityChanges: UInt64
    let protections: UInt64
    let offlineTrips: UInt64
    let wakeTrips: UInt64
    let avgRestoreSeconds: Int64?
    let fastestRestoreSeconds: Int64?
    let restoredTripsCount: Int
}

struct GuardianDayGroup: Identifiable, Equatable {
    let day: Date
    let label: String
    let rows: [ShieldTimelineRow]
    let trips: UInt64
    let leaks: UInt64
    let avgRestoreSeconds: Int64?
    /// Pauses because the Mac slept — shown apart, never as 断流 or in the recovery average.
    var sleepPauses: UInt64 = 0

    var id: Date { day }
}

// MARK: - Complete Snapshot Computed Once per Events Update

struct GuardianBoardSnapshot: Equatable {
    private let allRows: [ShieldTimelineRow]
    private let dayGroups: [GuardianDayGroup]
    private let groupingCalendar: Calendar
    private let groupingDay: Date
    let tier: GuardianTier
    let weekMetrics: GuardianScopedMetrics
    let monthMetrics: GuardianScopedMetrics
    let achievements: [GuardianAchievement]
    let pulse24h: [GuardianPulseBucket]
    let pulse7d: [GuardianPulseBucket]
    let pulse14d: [GuardianPulseBucket]
    let pulse30d: [GuardianPulseBucket]
    let deep: GuardianDeepAnalytics
    let recommendedPulse: EventsPulseGranularity
    let guardSinceTs: Int64?
    let guardedDays: Int
    let weekElapsedDays: Int
    let monthElapsedDays: Int

    var unlockedCount: Int {
        achievements.filter(\.unlocked).count
    }

    var guardSinceDateLabel: String? {
        guard let ts = guardSinceTs, ts >= Self.minValidGuardTs else { return nil }
        return Self.sinceDateFormatter.string(from: Date(timeIntervalSince1970: TimeInterval(ts)))
    }

    func metrics(for scope: EventsTimeScope) -> GuardianScopedMetrics {
        scope == .week ? weekMetrics : monthMetrics
    }

    func elapsedDays(for scope: EventsTimeScope) -> Int {
        scope == .week ? weekElapsedDays : monthElapsedDays
    }

    func pulse(for granularity: EventsPulseGranularity) -> [GuardianPulseBucket] {
        switch granularity {
        case .day24h: return pulse24h
        case .days7: return pulse7d
        case .days14: return pulse14d
        case .days30: return pulse30d
        }
    }

    func filteredGroups(
        filter: EventsCategoryFilter,
        scope: EventsTimeScope,
        weekStartTs: Int64,
        causeDetail: String? = nil,
        spaceID: String? = nil
    ) -> [GuardianDayGroup] {
        let cal = Calendar.current
        // The snapshot is built off the main actor. Reuse its day boundaries and labels
        // across redraws, unless the local calendar changed since the last refresh.
        let groups = cal == groupingCalendar && cal.isDateInToday(groupingDay)
            ? dayGroups : Self.groupRows(allRows, cal: cal)
        if filter == .all && scope == .month && causeDetail == nil && spaceID == nil { return groups }
        func matches(_ row: ShieldTimelineRow) -> Bool {
            if scope == .week && row.event.ts < weekStartTs { return false }
            if let sp = spaceID, !sp.isEmpty, row.event.profile_id != sp { return false }
            if let cause = causeDetail, !cause.isEmpty {
                guard row.event.kind == "gate_trip", !row.event.isSleepRelated else { return false }
                return row.event.tripCause == cause
            }
            return filter.matches(row.event)
                || (filter == .leaks && row.blockedDuringPause > 0 && !row.event.isSleepRelated)
        }
        return groups.compactMap { group in
            let rows = group.rows.filter(matches)
            guard !rows.isEmpty else { return nil }
            return rows.count == group.rows.count ? group : Self.dayGroup(day: group.day, label: group.label, rows: rows)
        }
    }

    // Adjacent events usually share a local day. Bound the fast path by both ends
    // of the calendar interval, since late records can arrive out of order.
    private struct LocalDay {
        let calendar: Calendar
        private var interval: DateInterval?

        init(_ calendar: Calendar) { self.calendar = calendar }

        mutating func start(for date: Date) -> Date {
            if let interval, interval.start <= date && date < interval.end { return interval.start }
            interval = calendar.dateInterval(of: .day, for: date)
            return interval?.start ?? calendar.startOfDay(for: date)
        }
    }

    private static func groupRows(_ rows: [ShieldTimelineRow], cal: Calendar) -> [GuardianDayGroup] {
        var localDay = LocalDay(cal)
        let grouped = Dictionary(grouping: rows) { localDay.start(for: $0.event.date) }
        return grouped.keys.sorted(by: >).map { day in
            let dayRows = grouped[day] ?? []
            let label: String
            if cal.isDateInToday(day) {
                label = "今天"
            } else if cal.isDateInYesterday(day) {
                label = "昨天"
            } else {
                label = Self.dayFormatter.string(from: day)
            }
            return dayGroup(day: day, label: label, rows: dayRows)
        }
    }

    private static func dayGroup(day: Date, label: String, rows dayRows: [ShieldTimelineRow]) -> GuardianDayGroup {
        var trips: UInt64 = 0
        var leaks: UInt64 = 0
        var restoreSum: Int64 = 0
        var restoreCount: Int64 = 0
        var sleepPauses: UInt64 = 0
        for r in dayRows where !r.event.isSleepRelated || r.event.kind != "leak_blocked" {
            if r.event.kind == "gate_trip" && r.event.isSleepRelated {
                sleepPauses += r.event.count
            } else if r.event.kind == "gate_trip" {
                trips += r.event.count
                leaks += r.blockedDuringPause
                if let s = r.pausedSeconds {
                    restoreSum += max(1, s)
                    restoreCount += 1
                }
            } else if r.event.kind == "leak_blocked" {
                leaks += r.event.count
            }
        }
        let avgSec = restoreCount > 0 ? (restoreSum / restoreCount) : nil
        return GuardianDayGroup(day: day, label: label, rows: dayRows, trips: trips, leaks: leaks, avgRestoreSeconds: avgSec, sleepPauses: sleepPauses)
    }

    func latestOpenPauseID() -> String? {
        guard let newestGate = allRows.first(where: { $0.event.kind == "gate_trip" || $0.event.kind == "gate_restore" }),
              newestGate.event.kind == "gate_trip", newestGate.pausedSeconds == nil else {
            return nil
        }
        return newestGate.id
    }

    // MARK: - Factory

    static func build(
        events rawEvents: [ShieldEventModel],
        summary: ShieldEventsWeeklySummaryModel?,
        patrolHistory: [PatrolDigest] = [],
        now: Date = Date()
    ) -> GuardianBoardSnapshot {
        let events = ShieldEventModel.tagSleepEpisodes(rawEvents)
        let rows = ShieldTimelineRow.build(from: events)
        let cal = Calendar.current
        let weekStartTs = summary?.week_start_ts ?? Self.mondayStartTimestamp(for: now, calendar: cal)

        let weekEvents = events.filter { $0.ts >= weekStartTs }
        let weekRows = rows.filter { $0.event.ts >= weekStartTs }

        let weekMetrics = computeMetrics(events: weekEvents, rows: weekRows, summaryOverride: summary)
        let monthMetrics = computeMetrics(events: events, rows: rows, summaryOverride: nil)

        // Calendar days can be 23 or 25 hours. Bucket each raw event once before
        // selecting the 7/14/30-day windows, including sleep-only days as active.
        var daily: [Date: PulseSlot] = [:]
        var localDay = LocalDay(cal)
        for event in events {
            let day = localDay.start(for: event.date)
            accumulate(&daily[day, default: (day, 0, 0, 0, 0)], event: event)
        }
        let activeDaysCount = daily.count

        let nodeSwitches30d = events.filter { $0.kind == "node_switch" }.reduce(0) { $0 + Int(clamping: $1.count) }
        let passedPatrols30d = events.filter { $0.kind == "patrol_result" && $0.detail == "passed" }.reduce(0) { $0 + Int(clamping: $1.count) }
        let totalPatrols30d = events.filter { $0.kind == "patrol_result" && $0.detail != "offline" }.reduce(0) { $0 + Int(clamping: $1.count) }
        let profileSwitches30d = events.filter { $0.kind == "profile_switch" }.reduce(0) { $0 + Int(clamping: $1.count) }

        let power = Int(clamping: monthMetrics.gateTrips) * 15
            + Int(clamping: monthMetrics.leaksBlocked)
            + Int(clamping: monthMetrics.telemetryBlocked)
            + nodeSwitches30d * 20
            + passedPatrols30d * 10
            + activeDaysCount * 12

        let tier = GuardianTier.resolve(power: power)
        let achievements = computeAchievements(
            events: events,
            monthMetrics: monthMetrics,
            nodeSwitches30d: nodeSwitches30d,
            totalPatrols30d: totalPatrols30d,
            profileSwitches30d: profileSwitches30d
        )

        let todayStart = cal.startOfDay(for: now)
        let hasOlderThanToday = daily.keys.contains(where: { $0 < todayStart })
        let recommended: EventsPulseGranularity = hasOlderThanToday ? .days14 : .day24h

        let summarySince = summary?.guard_since_ts.flatMap { $0 >= Self.minValidGuardTs ? $0 : nil }
        let earliestEventTs = events.map(\.ts).filter { $0 >= Self.minValidGuardTs }.min()
        let guardSinceTs: Int64? = {
            switch (summarySince, earliestEventTs) {
            case let (a?, b?): return min(a, b)
            case let (a?, nil): return a
            case let (nil, b?): return b
            case (nil, nil): return nil
            }
        }()
        let guardedDays: Int = {
            let fromSummary = Int(clamping: summary?.guarded_days ?? 0)
            guard let since = guardSinceTs else { return fromSummary }
            let startDay = cal.startOfDay(for: Date(timeIntervalSince1970: TimeInterval(since)))
            let computed = max(0, cal.dateComponents([.day], from: startDay, to: todayStart).day ?? 0) + 1
            return max(computed, fromSummary)
        }()
        let weekStartDay = cal.startOfDay(for: Date(timeIntervalSince1970: TimeInterval(weekStartTs)))
        let rawWeekDays = max(1, min(7, (cal.dateComponents([.day], from: weekStartDay, to: todayStart).day ?? 0) + 1))
        let weekElapsedDays = guardedDays > 0 ? min(rawWeekDays, guardedDays) : rawWeekDays
        let monthElapsedDays = guardedDays > 0 ? min(30, guardedDays) : 30

        let pulse24h = build24hBuckets(events: events, now: now, cal: cal)
        let pulse7d = buildDailyBuckets(days: 7, daily: daily, todayStart: todayStart, cal: cal)
        let pulse14d = buildDailyBuckets(days: 14, daily: daily, todayStart: todayStart, cal: cal)
        let pulse30d = buildDailyBuckets(days: 30, daily: daily, todayStart: todayStart, cal: cal)
        let deep = GuardianDeepAnalytics.build(
            events: events,
            rows: rows,
            weekEvents: weekEvents,
            weekRows: weekRows,
            weekMetrics: weekMetrics,
            monthMetrics: monthMetrics,
            summary: summary,
            patrolHistory: patrolHistory,
            pulse7d: pulse7d,
            pulse14d: pulse14d,
            pulse30d: pulse30d,
            weekStartTs: weekStartTs,
            guardSinceTs: guardSinceTs,
            now: now,
            cal: cal
        )

        return GuardianBoardSnapshot(
            allRows: rows,
            dayGroups: groupRows(rows, cal: cal),
            groupingCalendar: cal,
            groupingDay: todayStart,
            tier: tier,
            weekMetrics: weekMetrics,
            monthMetrics: monthMetrics,
            achievements: achievements,
            pulse24h: pulse24h,
            pulse7d: pulse7d,
            pulse14d: pulse14d,
            pulse30d: pulse30d,
            deep: deep,
            recommendedPulse: recommended,
            guardSinceTs: guardSinceTs,
            guardedDays: guardedDays,
            weekElapsedDays: weekElapsedDays,
            monthElapsedDays: monthElapsedDays
        )
    }

    private static func computeMetrics(
        events: [ShieldEventModel],
        rows: [ShieldTimelineRow],
        summaryOverride: ShieldEventsWeeklySummaryModel?
    ) -> GuardianScopedMetrics {
        var trips: UInt64 = 0
        var leaks: UInt64 = 0
        var telemetry: UInt64 = 0
        var purityChanges: UInt64 = 0
        var offline: UInt64 = 0
        var wake: UInt64 = 0

        for ev in events {
            switch ev.kind {
            case "gate_trip":
                if ev.isSleepRelated { wake += ev.count; continue }
                trips += ev.count
                if ev.detail == "offline" { offline += ev.count }
            case "leak_blocked":
                if !ev.isSleepRelated { leaks += ev.count }
            case "telemetry_blocked":
                telemetry += ev.count
            case "purity_change":
                purityChanges += ev.count
            default:
                break
            }
        }

        let restoredDurations: [Int64] = rows.compactMap { row in
            guard row.event.kind == "gate_trip", !row.event.isSleepRelated, let s = row.pausedSeconds else { return nil }
            return max(1, s)
        }
        let avgSec: Int64? = restoredDurations.isEmpty ? nil : (restoredDurations.reduce(0, +) / Int64(restoredDurations.count))
        let fastSec = restoredDurations.min()

        let finalTrips = summaryOverride?.gate_trips ?? trips
        let finalLeaks = summaryOverride?.leaks_blocked ?? leaks
        let finalTel = summaryOverride?.telemetry_blocked ?? telemetry
        let finalPurity = summaryOverride?.purity_changes ?? purityChanges
        let finalProtections = summaryOverride?.protections ?? (finalTrips + finalLeaks)

        return GuardianScopedMetrics(
            gateTrips: finalTrips,
            leaksBlocked: finalLeaks,
            telemetryBlocked: finalTel,
            purityChanges: finalPurity,
            protections: finalProtections,
            offlineTrips: offline,
            wakeTrips: wake,
            avgRestoreSeconds: avgSec,
            fastestRestoreSeconds: fastSec,
            restoredTripsCount: restoredDurations.count
        )
    }

    private static func computeAchievements(
        events: [ShieldEventModel],
        monthMetrics: GuardianScopedMetrics,
        nodeSwitches30d: Int,
        totalPatrols30d: Int,
        profileSwitches30d: Int
    ) -> [GuardianAchievement] {
        // 1. Fast Reflex
        let fastUnlocked = monthMetrics.restoredTripsCount > 0
        let fastest = monthMetrics.fastestRestoreSeconds
        let fastBadge = GuardianAchievement(
            id: "fast_cut",
            title: "极速复原",
            icon: "bolt.shield.fill",
            unlocked: fastUnlocked,
            statLine: fastest.map { "最快 \(ShieldTimelineRow.durationText($0))" } ?? "待触发",
            story: fastUnlocked
                ? "近 30 天自动断流复原 \(monthMetrics.restoredTripsCount) 次，最快 \(ShieldTimelineRow.durationText(fastest ?? 1))恢复。"
                : "首次触发自动断流并核验复原后解锁。",
            progress: fastUnlocked ? 1.0 : 0.0,
            accent: .amber
        )

        // 2. Cumulative Blocks
        let leaks = monthMetrics.leaksBlocked
        let wallSteps: [(Int, UInt64)] = [(1, 10), (2, 50), (3, 100), (4, 500), (5, 1000)]
        var wallLv = 0
        var nextGoal: UInt64 = 10
        for (lv, goal) in wallSteps {
            if leaks >= goal {
                wallLv = lv
            } else {
                nextGoal = goal
                break
            }
        }
        let wallMaxed = leaks >= 1000
        let wallProgress = wallMaxed ? 1.0 : min(1.0, Double(leaks) / Double(nextGoal))
        let wallBadge = GuardianAchievement(
            id: "iron_wall",
            title: "累计拦截",
            icon: "hand.raised.fill",
            unlocked: wallLv > 0,
            statLine: leaks > 0 ? "累计 \(GuardianCount.format(leaks)) 次" : "0 / 10",
            story: wallLv > 0
                ? "近 30 天累计拦下 \(GuardianCount.format(leaks)) 次异常连接" + (wallMaxed ? "，已达最高阶。" : "，再拦 \(GuardianCount.format(nextGoal - leaks)) 次进阶。")
                : "暂停保护期间累计拦下 10 次异常连接后解锁。",
            progress: wallProgress,
            accent: .terracotta
        )

        // 3. Peak Burst Blocks
        let peakEvent = events.filter { $0.kind == "leak_blocked" && !$0.isSleepRelated }.max(by: { $0.count < $1.count })
        let peakCount = peakEvent?.count ?? 0
        let waveUnlocked = peakCount >= 15
        let peakTimeText = peakEvent.map { Self.shortDateTimeFormatter.string(from: $0.date) } ?? ""
        let waveBadge = GuardianAchievement(
            id: "wave_breaker",
            title: "单次连挡",
            icon: "flame.fill",
            unlocked: waveUnlocked,
            statLine: peakCount > 0 ? "最高 \(GuardianCount.format(peakCount)) 次" : "0 / 15",
            story: waveUnlocked
                ? "\(peakTimeText) 单次断流期间连续拦下 \(GuardianCount.format(peakCount)) 次重连。"
                : "单次断流期间连续拦下 15 次后解锁（当前最高 \(GuardianCount.format(peakCount)) 次）。",
            progress: min(1.0, Double(peakCount) / 15.0),
            accent: .amber
        )

        // 4. Offline & Sleep Guard
        let nightCount = monthMetrics.wakeTrips + monthMetrics.offlineTrips
        let nightUnlocked = nightCount > 0
        let nightBadge = GuardianAchievement(
            id: "night_watch",
            title: "离线护航",
            icon: "moon.stars.fill",
            unlocked: nightUnlocked,
            statLine: nightUnlocked ? "护航 \(GuardianCount.format(nightCount)) 次" : "待触发",
            story: nightUnlocked
                ? "休眠暂停 \(monthMetrics.wakeTrips) 次、代理中断断流 \(monthMetrics.offlineTrips) 次，全程防裸连。"
                : "电脑休眠或代理中断自动锁闸后解锁。",
            progress: nightUnlocked ? 1.0 : 0.0,
            accent: .indigo
        )

        // 5. Purity Improvement / Auto Switch
        let bestSurge = events.compactMap { ev -> (from: Int, to: Int, delta: Int, date: Date)? in
            guard ev.kind == "purity_change", let p = ev.purityDelta else { return nil }
            return (p.from, p.to, p.to - p.from, ev.date)
        }.max(by: { $0.delta < $1.delta })
        let surgeFromImprovement = bestSurge.map { $0.delta > 0 && ($0.delta >= 15 || $0.to >= 90) } ?? false
        let surgeQualified = surgeFromImprovement || nodeSwitches30d > 0
        let surgeStat: String = {
            if let s = bestSurge, s.delta > 0 { return "\(s.from) → \(s.to)" }
            if nodeSwitches30d > 0 { return "换节点 \(nodeSwitches30d) 次" }
            return "待达成"
        }()
        let surgeStory: String = {
            if let s = bestSurge, s.delta > 0 && (s.delta >= 15 || s.to >= 90) {
                return "\(Self.shortDateTimeFormatter.string(from: s.date)) 出口纯净度从 \(s.from) 升至 \(s.to)（+\(s.delta)）。"
            }
            if nodeSwitches30d > 0 {
                return "近 30 天自动切至同地区更优节点 \(nodeSwitches30d) 次。"
            }
            return "纯净度单次提升 15 分、达 90 分或自动换节点后解锁。"
        }()
        let surgeBadge = GuardianAchievement(
            id: "purity_surge",
            title: "纯净跃升",
            icon: "sparkles",
            unlocked: surgeQualified,
            statLine: surgeStat,
            story: surgeStory,
            progress: surgeQualified ? 1.0 : min(0.85, Double(max(0, bestSurge?.delta ?? 0)) / 15.0),
            accent: .emerald
        )

        // 6. Multi-Space & Patrol
        let sentinelTotal = profileSwitches30d + totalPatrols30d
        let sentinelUnlocked = sentinelTotal > 0
        let sentinelStat: String = {
            if profileSwitches30d > 0 && totalPatrols30d > 0 {
                return "空间 \(profileSwitches30d) · 巡检 \(totalPatrols30d)"
            }
            if profileSwitches30d > 0 { return "切换 \(profileSwitches30d) 次" }
            if totalPatrols30d > 0 { return "巡检 \(totalPatrols30d) 次" }
            return "待触发"
        }()
        let sentinelBadge = GuardianAchievement(
            id: "space_sentinel",
            title: "空间巡检",
            icon: "person.2.crop.square.stack.fill",
            unlocked: sentinelUnlocked,
            statLine: sentinelStat,
            story: sentinelUnlocked
                ? "近 30 天完成 \(profileSwitches30d) 次空间切换、\(totalPatrols30d) 次自动巡检。"
                : "切换身份空间或完成一次自动巡检后解锁。",
            progress: sentinelUnlocked ? 1.0 : 0.0,
            accent: .teal
        )

        return [fastBadge, wallBadge, waveBadge, nightBadge, surgeBadge, sentinelBadge]
    }

    private typealias PulseSlot = (start: Date, trips: UInt64, leaks: UInt64, tel: UInt64, env: UInt64)

    private static func build24hBuckets(events: [ShieldEventModel], now: Date, cal: Calendar) -> [GuardianPulseBucket] {
        let currentHourStart = cal.dateInterval(of: .hour, for: now)?.start ?? now
        var slots: [PulseSlot] = []
        for offset in stride(from: -23, through: 0, by: 1) {
            let start = cal.date(byAdding: .hour, value: offset, to: currentHourStart) ?? currentHourStart
            slots.append((start, 0, 0, 0, 0))
        }
        guard let earliest = slots.first?.start else { return [] }
        for ev in events where ev.date >= earliest {
            let diff = Int(ev.date.timeIntervalSince(earliest) / 3600)
            guard diff >= 0 && diff < slots.count else { continue }
            accumulate(&slots[diff], event: ev)
        }
        return slots.enumerated().map { idx, s in
            let hour = cal.component(.hour, from: s.start)
            let nextHour = (hour + 1) % 24
            let label = String(format: "%02d:00–%02d:00", hour, nextHour)
            let axis: String? = (idx == 0 || idx == 6 || idx == 12 || idx == 18 || idx == 23)
                ? (idx == 23 ? "现在" : String(format: "%02d:00", hour))
                : nil
            return GuardianPulseBucket(
                id: idx,
                title: label,
                axisLabel: axis,
                trips: s.trips,
                leaks: s.leaks,
                telemetry: s.tel,
                envOps: s.env,
                isCurrent: idx == slots.count - 1
            )
        }
    }

    private static func buildDailyBuckets(days: Int, daily: [Date: PulseSlot], todayStart: Date, cal: Calendar) -> [GuardianPulseBucket] {
        let slots: [PulseSlot] = (-(days - 1)...0).map { offset in
            let date = cal.date(byAdding: .day, value: offset, to: todayStart) ?? todayStart
            let day = cal.startOfDay(for: date)
            return daily[day] ?? (day, 0, 0, 0, 0)
        }
        let step = days <= 7 ? 2 : (days <= 14 ? 3 : 7)
        let minTailGap = days <= 7 ? 1 : max(2, (step + 1) / 2)
        return slots.enumerated().map { idx, s in
            let md = cal.dateComponents([.month, .day], from: s.start)
            let shortDate = "\(md.month ?? 0)/\(md.day ?? 0)"
            let title = cal.isDateInToday(s.start) ? "今天" : shortDate
            let isEdge = idx == 0 || idx == slots.count - 1 || (idx % step == 0 && (slots.count - 1 - idx) >= minTailGap)
            let axis: String? = isEdge ? (idx == slots.count - 1 ? "今天" : shortDate) : nil
            return GuardianPulseBucket(
                id: idx,
                title: title,
                axisLabel: axis,
                trips: s.trips,
                leaks: s.leaks,
                telemetry: s.tel,
                envOps: s.env,
                isCurrent: idx == slots.count - 1
            )
        }
    }

    private static func accumulate(
        _ slot: inout PulseSlot,
        event: ShieldEventModel
    ) {
        if event.isSleepRelated { return }
        switch event.kind {
        case "gate_trip": slot.trips += event.count
        case "leak_blocked": slot.leaks += event.count
        case "telemetry_blocked": slot.tel += event.count
        case "purity_change", "node_switch", "profile_switch", "space_purify", "patrol_result",
             "usage_alert", "usage_blocked":
            slot.env += event.count
        default: break
        }
    }

    static func mondayStartTimestamp(for date: Date, calendar: Calendar) -> Int64 {
        let weekday = calendar.component(.weekday, from: date)
        let daysFromMonday = (weekday + 5) % 7
        let startOfToday = calendar.startOfDay(for: date)
        let monday = calendar.date(byAdding: .day, value: -daysFromMonday, to: startOfToday) ?? startOfToday
        return Int64(monday.timeIntervalSince1970)
    }

    private static let dayFormatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.dateFormat = "M月d日 EEEE"
        return f
    }()

    private static let minValidGuardTs: Int64 = 1_577_836_800

    private static let sinceDateFormatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.dateFormat = "yyyy 年 M 月 d 日"
        return f
    }()

    private static let shortDateTimeFormatter: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "M/d HH:mm"
        return f
    }()
}

// MARK: - Event Visual Metadata Helpers

extension ShieldEventModel {
    var tripCause: String {
        switch detail {
        case "drift", "offline", "route_changed", "upstream_wave_drop", "backend_restart", "direct_mode", "utun_changed":
            return detail
        default:
            return "unknown_exit"
        }
    }

    var purityDelta: (from: Int, to: Int)? {
        guard kind == "purity_change" else { return nil }
        let parts = detail.split(separator: ":").compactMap { Int($0) }
        guard parts.count == 2 else { return nil }
        return (parts[0], parts[1])
    }
}
