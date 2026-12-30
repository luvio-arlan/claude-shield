import Cocoa
import Foundation

// MARK: - 防护记录 data store (local-only timeline from core/src/shield_events.rs)

@MainActor
final class ShieldEventsStore: ObservableObject {
    static let shared = ShieldEventsStore()

    /// How far back the console timeline reaches.
    static let timelineDays = 30
    private static let digestKey = "weeklyDigestEnabled"
    private static let digestSentWeekKey = "weeklyDigestSentWeekStart"

    @Published private(set) var events: [ShieldEventModel] = []
    @Published private(set) var summary: ShieldEventsWeeklySummaryModel?
    @Published private(set) var boardSnapshot: GuardianBoardSnapshot = GuardianBoardSnapshot.build(events: [], summary: nil)
    @Published private(set) var hasLoaded = false
    @Published private(set) var loadFailed = false
    /// What each `patrol_result` row found, keyed by the event's timestamp (local patrol-history.jsonl).
    @Published private(set) var patrolDetails: [Int64: PatrolDigest] = [:]
    @Published private(set) var patrolHistory: [PatrolDigest] = []
    @Published var weeklyDigestEnabled: Bool {
        didSet { UserDefaults.standard.set(weeklyDigestEnabled, forKey: Self.digestKey) }
    }

    private var isRefreshing = false
    private var lastSnapshotHour: Int64 = Int64(Date().timeIntervalSince1970) / 3600
    private var snapshotGeneration: UInt64 = 0

    private var wakeObserver: NSObjectProtocol?

    private init() {
        weeklyDigestEnabled = UserDefaults.standard.object(forKey: Self.digestKey) as? Bool ?? true
    }

    /// Called once at launch: refresh the weekly counter and arm the Monday digest on wake.
    func start() {
        guard wakeObserver == nil else { return }
        wakeObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification,
            object: nil,
            queue: .main
        ) { _ in
            Task { @MainActor in ShieldEventsStore.shared.refreshSummary(checkDigest: true) }
        }
        refreshSummary(checkDigest: true)
    }

    func refreshSummary(checkDigest: Bool = false) {
        let shouldRebuildBoard = hasLoaded || !events.isEmpty
        let currentEvents = events
        let currentDetails = patrolDetails
        let currentHistory = patrolHistory
        let gen = snapshotGeneration
        Task.detached(priority: .utility) {
            let s = CoreWorkerClient.shared.fetchWeeklyEventSummary()
            let now = Date()
            let rebuilt: GuardianBoardSnapshot? = shouldRebuildBoard ? s.map {
                GuardianBoardSnapshot.build(events: PatrolDigest.normalize(currentEvents, details: currentDetails), summary: $0, patrolHistory: currentHistory, now: now)
            } : nil
            await MainActor.run {
                let store = ShieldEventsStore.shared
                if let s, s != store.summary {
                    store.summary = s
                    if let rebuilt, store.snapshotGeneration == gen {
                        store.lastSnapshotHour = Int64(now.timeIntervalSince1970) / 3600
                        if rebuilt != store.boardSnapshot {
                            store.boardSnapshot = rebuilt
                        }
                    } else if shouldRebuildBoard && !store.isRefreshing {
                        store.rebuildSnapshotAsync(force: true)
                    }
                }
                if checkDigest, let s { store.maybeSendWeeklyDigest(s) }
            }
        }
    }

    func refreshTimeline() {
        guard !isRefreshing else { return }
        isRefreshing = true
        let since = Int64(Date().addingTimeInterval(-Double(Self.timelineDays) * 86_400).timeIntervalSince1970)
        let fallbackEvents = events
        let prevSummary = summary
        let prevDetails = patrolDetails
        let prevHistory = patrolHistory
        let prevHour = lastSnapshotHour
        let hadLoaded = hasLoaded
        snapshotGeneration &+= 1
        let gen = snapshotGeneration
        Task.detached(priority: .userInitiated) {
            let list = CoreWorkerClient.shared.fetchEvents(since: since)
            let s = CoreWorkerClient.shared.fetchWeeklyEventSummary()
            let history = PatrolDigest.loadHistory()
            let effectiveEvents = list ?? fallbackEvents
            let effectiveSummary = s ?? prevSummary
            let details = PatrolDigest.match(events: effectiveEvents, history: history)
            let now = Date()
            let curHour = Int64(now.timeIntervalSince1970) / 3600
            let changed = details != prevDetails
                || history != prevHistory
                || (list != nil && list != fallbackEvents)
                || (s != nil && s != prevSummary)
            let nextBoard: GuardianBoardSnapshot? = (changed || !hadLoaded || curHour != prevHour)
                ? GuardianBoardSnapshot.build(events: PatrolDigest.normalize(effectiveEvents, details: details), summary: effectiveSummary, patrolHistory: history, now: now)
                : nil
            await MainActor.run {
                let store = ShieldEventsStore.shared
                if details != store.patrolDetails { store.patrolDetails = details }
                if history != store.patrolHistory { store.patrolHistory = history }
                if let list, list != store.events { store.events = list }
                if let s, s != store.summary { store.summary = s }
                if let nextBoard, store.snapshotGeneration == gen && effectiveSummary == store.summary {
                    store.lastSnapshotHour = curHour
                    if nextBoard != store.boardSnapshot {
                        store.boardSnapshot = nextBoard
                    }
                } else if changed || !hadLoaded || curHour != prevHour || store.snapshotGeneration != gen {
                    store.rebuildSnapshotAsync(force: true)
                }
                if !store.hasLoaded {
                    if list != nil || s != nil {
                        store.hasLoaded = true
                        store.loadFailed = false
                    } else {
                        store.loadFailed = true
                    }
                } else if list != nil || s != nil, store.loadFailed {
                    store.loadFailed = false
                }
                store.isRefreshing = false
            }
        }
    }

    private func rebuildSnapshotAsync(force: Bool) {
        let now = Date()
        let curHour = Int64(now.timeIntervalSince1970) / 3600
        guard force || curHour != lastSnapshotHour else { return }
        lastSnapshotHour = curHour
        snapshotGeneration &+= 1
        let gen = snapshotGeneration
        let evs = events
        let dets = patrolDetails
        let hist = patrolHistory
        let sum = summary
        Task.detached(priority: .utility) {
            let next = GuardianBoardSnapshot.build(events: PatrolDigest.normalize(evs, details: dets), summary: sum, patrolHistory: hist, now: now)
            await MainActor.run {
                let store = ShieldEventsStore.shared
                guard store.snapshotGeneration == gen, next != store.boardSnapshot else { return }
                store.boardSnapshot = next
            }
        }
    }

    /// First wake (or launch) on a Monday: one local notification about last week. Never repeats
    /// within the same week, and stays silent when nothing happened (no "0 次" noise).
    private func maybeSendWeeklyDigest(_ s: ShieldEventsWeeklySummaryModel) {
        guard weeklyDigestEnabled, Calendar.current.component(.weekday, from: Date()) == 2 else { return }
        let defaults = UserDefaults.standard
        guard (defaults.object(forKey: Self.digestSentWeekKey) as? Int64) != s.week_start_ts else { return }
        defaults.set(s.week_start_ts, forKey: Self.digestSentWeekKey)
        guard s.last_week_protections > 0 else { return }
        Self.postNotification(
            title: "Claude Shield 每周防护报告",
            body: "上周 Shield 为你拦截了 \(s.last_week_protections) 次风险，详情见控制台「防护记录」"
        )
    }

    /// Local macOS notification (shared by the weekly digest and node-switch alerts).
    nonisolated static func notifySystem(title: String, body: String) {
        postNotification(title: title, body: body)
    }

    nonisolated private static func postNotification(title: String, body: String) {
        PatrolPermissionMonitor.postNotification(title: title, body: body, sound: nil)
    }
}

// MARK: - Timeline rows: a protective pause and its restore read as ONE line

struct ShieldTimelineRow: Identifiable, Equatable {
    let id: String
    let event: ShieldEventModel
    /// Seconds between this pause and the verified restore (nil = not a pause, or not restored yet).
    let pausedSeconds: Int64?
    /// Connections refused while THIS pause was in effect (folded in instead of one row per minute).
    var blockedDuringPause: UInt64 = 0

    static func durationText(_ seconds: Int64) -> String {
        let s = max(seconds, 1)
        if s < 60 { return "\(s) 秒" }
        if s < 3600 { return "\(s / 60) 分钟" }
        let h = s / 3600, m = (s % 3600) / 60
        return m == 0 ? "\(h) 小时" : "\(h) 小时 \(m) 分钟"
    }

    /// The gate daemon samples its blocked-connection counter once a minute, so the last sample of a
    /// pause lands up to ~65s after the restore.
    static let pauseSampleGrace: Int64 = 65

    /// `events` in chronological order → newest-first rows. Each restore folds into its pause, and the
    /// once-a-minute `leak_blocked` samples of a pause fold into that pause's row (no per-minute spam).
    static func build(from events: [ShieldEventModel]) -> [ShieldTimelineRow] {
        var rows: [ShieldTimelineRow] = []
        var openPause: Int?
        var closedPause: (row: Int, graceUntil: Int64)?
        for (i, ev) in events.enumerated() {
            let id = "\(ev.ts)-\(ev.kind)-\(i)"
            switch ev.kind {
            case "gate_trip":
                rows.append(ShieldTimelineRow(id: id, event: ev, pausedSeconds: nil))
                openPause = rows.count - 1
                closedPause = nil
            case "leak_blocked":
                // A delayed sample may arrive after the next, unrelated trip.
                let recent = openPause ?? closedPause.flatMap { ev.ts <= $0.graceUntil ? $0.row : nil }
                let matching = rows.lastIndex { row in
                    row.event.kind == "gate_trip" && row.event.profile_id == ev.profile_id &&
                        row.event.detail == ev.detail &&
                        (row.pausedSeconds.map { ev.ts <= row.event.ts + $0 + pauseSampleGrace } ?? true)
                }
                if let idx = ev.detail.isEmpty ? recent : matching {
                    rows[idx].blockedDuringPause += ev.count
                } else if let last = rows.last, last.event.kind == "leak_blocked", last.event.detail == ev.detail,
                          ev.ts - last.event.ts <= 300 {
                    let merged = ShieldEventModel(ts: ev.ts, kind: ev.kind, profile_id: ev.profile_id, detail: ev.detail, count: last.event.count + ev.count)
                    rows[rows.count - 1] = ShieldTimelineRow(id: last.id, event: merged, pausedSeconds: nil)
                } else {
                    rows.append(ShieldTimelineRow(id: id, event: ev, pausedSeconds: nil))
                }
            case "gate_restore":
                if let idx = openPause {
                    let trip = rows[idx]
                    rows[idx] = ShieldTimelineRow(id: trip.id, event: trip.event, pausedSeconds: ev.ts - trip.event.ts, blockedDuringPause: trip.blockedDuringPause)
                    openPause = nil
                    closedPause = (idx, ev.ts + pauseSampleGrace)
                } else {
                    rows.append(ShieldTimelineRow(id: id, event: ev, pausedSeconds: nil))
                }
            default:
                rows.append(ShieldTimelineRow(id: id, event: ev, pausedSeconds: nil))
            }
        }
        return rows.reversed()
    }
}

// MARK: - Plain-Chinese presentation (never show internal names like `gate_trip`)

extension ShieldEventModel {
    var date: Date { Date(timeIntervalSince1970: TimeInterval(ts)) }

    /// A pause caused by the Mac going to sleep, or a connection refused while it slept (Power Nap /
    /// DarkWake reconnects). Real and shown, but never counted as a network incident or protection.
    var isSleepRelated: Bool { detail == "wake" && (kind == "gate_trip" || kind == "leak_blocked") }

    /// Mirror of `shield_events::tag_sleep_episodes`: `leak_blocked` samples recorded inside a sleep
    /// pause (or within the sampling grace after its restore) get `detail = "wake"`, so history written
    /// before the daemon tagged them is classified the same way.
    static func tagSleepEpisodes(_ events: [ShieldEventModel]) -> [ShieldEventModel] {
        var sleepUntil: Int64?
        return events.map { ev in
            switch ev.kind {
            case "gate_trip":
                sleepUntil = ev.detail == "wake" ? .max : nil
            case "gate_restore":
                if sleepUntil == .max { sleepUntil = ev.ts + ShieldTimelineRow.pauseSampleGrace }
            case "leak_blocked" where ev.detail.isEmpty && (sleepUntil.map { ev.ts <= $0 } ?? false):
                return ShieldEventModel(ts: ev.ts, kind: ev.kind, profile_id: ev.profile_id, detail: "wake", count: ev.count)
            default:
                break
            }
            return ev
        }
    }

    var title: String {
        switch kind {
        case "gate_trip":
            switch detail {
            case "wake": return "电脑进入睡眠，已暂停访问"
            case "drift": return "出口 IP 变化，已自动断开 Claude 流量"
            case "direct_mode": return "代理切入直连模式，已立即断开 Claude 流量"
            case "route_changed": return "代理路由变化，已暂停访问"
            case "upstream_wave_drop": return "上游连接中断，已暂停访问"
            case "backend_restart": return "代理后端连接中断，已暂停访问"
            case "utun_changed": return "虚拟网卡状态变化，已立即暂停访问"
            case "offline": return "代理中断，已自动暂停访问防止裸连"
            default: return "出口无法核验，已自动暂停访问"
            }
        case "gate_restore": return "出口核验通过，已恢复访问"
        case "leak_blocked":
            return detail == "wake" ? "睡眠期间拦下 \(count) 次后台连接" : "暂停期间拦截了 \(count) 次连接尝试"
        case "telemetry_blocked": return "拦截了 \(count) 次遥测上报"
        case "purity_change":
            let parts = detail.split(separator: ":")
            if parts.count == 2 { return "出口纯净度 \(parts[0]) → \(parts[1])" }
            return "出口纯净度发生变化"
        case "usage_alert":
            return detail == "burst" ? "Claude 用量明显偏高，已提醒放慢节奏" : "发现其他程序在后台调用 Claude，已提醒"
        case "usage_blocked": return count > 1 ? "已拦下 \(count) 次 AI 代跑 Claude" : "已拦下一次 AI 代跑 Claude"
        case "node_switch": return "已自动切换到同地区的更好节点"
        case "profile_switch": return "已切换身份空间"
        case "space_purify":
            return detail == "clean" ? "已完成空间净尘（复检零残留）" : "已执行空间净尘（部分项需手动处理）"
        case "patrol_result":
            if detail == "passed" { return "自动巡检通过" }
            if detail == "offline" { return "自动巡检时连不上网络，这次没有检测" }
            let n = detail.split(separator: ":").last.map(String.init) ?? ""
            return n.isEmpty ? "自动巡检发现需要注意的问题" : "自动巡检发现 \(n) 项需要注意"
        default: return "防护事件"
        }
    }

    var icon: String {
        switch kind {
        case "gate_trip": return detail == "wake" ? "moon.zzz.fill" : "bolt.shield.fill"
        case "gate_restore": return "checkmark.shield.fill"
        case "leak_blocked": return "hand.raised.fill"
        case "telemetry_blocked": return "eye.slash.fill"
        case "purity_change": return "sparkle.magnifyingglass"
        case "node_switch": return "arrow.triangle.swap"
        case "profile_switch": return "person.2.crop.square.stack.fill"
        case "space_purify": return "sparkles"
        case "usage_alert": return detail == "burst" ? "gauge.with.dots.needle.67percent" : "person.crop.circle.badge.exclamationmark"
        case "usage_blocked": return "hand.raised.fill"
        default: return "checklist"
        }
    }

    var tone: ShieldTone {
        switch kind {
        case "gate_trip", "leak_blocked": return isSleepRelated ? .info : .warn
        case "gate_restore", "usage_blocked": return .good
        case "usage_alert": return .warn
        case "telemetry_blocked", "node_switch", "profile_switch": return .info
        case "space_purify": return detail == "clean" ? .good : .warn
        case "purity_change":
            let parts = detail.split(separator: ":").compactMap { Int($0) }
            return parts.count == 2 && parts[1] < parts[0] ? .warn : .good
        case "patrol_result": return detail == "passed" ? .good : (detail == "offline" ? .neutral : .warn)
        default: return .neutral
        }
    }
}

// MARK: - Patrol run details (what "自动巡检发现 N 项需要注意" actually found)

/// One patrol run from the local `patrol-history.jsonl` (never leaves the Mac).
struct PatrolDigest: Equatable, Sendable {
    let ts: Int64
    let alerts: [String]
    let autoHealed: [String]
    let offline: Bool
    let purityScore: Int?
    let grade: String?

    static let offlineNote = "巡检时连不上网络（电脑在睡眠或代理没开），这次没有检测，也没有做任何处理"
    private static let legacyOfflinePrefixes = ["出口地区", "出口 IP 漂移", "DNS 泄露探测未完成", "IP 纯净度评分偏低", "目标时区"]

    private struct Line: Decodable {
        struct Purity: Decodable {
            let exit_ip: String
            let claude_edge_ip: String
        }
        let timestamp: String
        let alerts: [String]
        let auto_healed: [String]
        let status: String?
        let unix_ts: Int64?
        let purity_score: Int?
        let grade: String?
        let purity: Purity
    }

    private final class HistoryCache: @unchecked Sendable {
        static let shared = HistoryCache()
        let lock = NSLock()
        var mtime: Date?
        var size: UInt64 = 0
        var items: [PatrolDigest] = []
    }

    nonisolated static func loadHistory() -> [PatrolDigest] {
        let url = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".config/claude-guard/patrol-history.jsonl")
        let attrs = try? FileManager.default.attributesOfItem(atPath: url.path)
        let mtime = attrs?[.modificationDate] as? Date
        let size = (attrs?[.size] as? NSNumber)?.uint64Value ?? 0
        if let mtime, let hit = HistoryCache.shared.lock.withLock({ () -> [PatrolDigest]? in
            HistoryCache.shared.mtime == mtime && HistoryCache.shared.size == size ? HistoryCache.shared.items : nil
        }) {
            return hit
        }
        guard let text = try? String(contentsOf: url, encoding: .utf8) else { return [] }
        let formatter = DateFormatter()
        formatter.calendar = Calendar(identifier: .gregorian)
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.dateFormat = "yyyy-MM-dd HH:mm:ss"
        let decoder = JSONDecoder()
        let parsed: [PatrolDigest] = text.split(separator: "\n").compactMap { raw in
            guard let line = try? decoder.decode(Line.self, from: Data(raw.utf8)) else { return nil }
            // Prefer the zone-free Unix time; older runs only have local wall time.
            let ts = line.unix_ts.flatMap { $0 > 0 ? $0 : nil }
                ?? formatter.date(from: line.timestamp).map { Int64($0.timeIntervalSince1970) }
            guard let ts else { return nil }
            let offline = line.status == "offline"
                || (line.purity.exit_ip == "无法连通" && line.purity.claude_edge_ip == "无法连通")
            let alerts = line.alerts.filter { a in
                a != offlineNote && !(offline && legacyOfflinePrefixes.contains { a.hasPrefix($0) })
            }
            let score = offline ? nil : line.purity_score.flatMap { (1...100).contains($0) ? $0 : nil }
            let grade = offline ? nil : line.grade.flatMap { $0.isEmpty ? nil : $0 }
            return PatrolDigest(ts: ts, alerts: alerts, autoHealed: line.auto_healed, offline: offline, purityScore: score, grade: grade)
        }
        if let mtime {
            HistoryCache.shared.lock.withLock {
                HistoryCache.shared.mtime = mtime
                HistoryCache.shared.size = size
                HistoryCache.shared.items = parsed
            }
        }
        return parsed
    }

    /// The event is written when a run ends; the run's timestamp is when it started (<= 5 min before).
    static func match(events: [ShieldEventModel], history: [PatrolDigest]) -> [Int64: PatrolDigest] {
        var out: [Int64: PatrolDigest] = [:]
        for ev in events where ev.kind == "patrol_result" {
            if let run = history.filter({ $0.ts <= ev.ts && ev.ts - $0.ts <= 300 }).max(by: { $0.ts < $1.ts }) {
                out[ev.ts] = run
            }
        }
        return out
    }

    /// Re-label runs older builds counted as "N 项需要注意" although the network was simply unreachable.
    static func normalize(_ events: [ShieldEventModel], details: [Int64: PatrolDigest]) -> [ShieldEventModel] {
        events.map { ev in
            guard ev.kind == "patrol_result", ev.detail != "offline",
                  let run = details[ev.ts], run.offline, run.alerts.isEmpty else { return ev }
            return ShieldEventModel(ts: ev.ts, kind: ev.kind, profile_id: ev.profile_id, detail: "offline", count: ev.count)
        }
    }
}
