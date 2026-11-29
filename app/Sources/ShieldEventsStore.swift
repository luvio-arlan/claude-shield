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
    @Published private(set) var hasLoaded = false
    @Published var weeklyDigestEnabled: Bool {
        didSet { UserDefaults.standard.set(weeklyDigestEnabled, forKey: Self.digestKey) }
    }

    private var wakeObserver: NSObjectProtocol?
    private var isRefreshing = false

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
        Task.detached(priority: .utility) {
            let s = CoreWorkerClient.shared.fetchWeeklyEventSummary()
            await MainActor.run {
                let store = ShieldEventsStore.shared
                if let s { store.summary = s }
                if checkDigest, let s { store.maybeSendWeeklyDigest(s) }
            }
        }
    }

    func refreshTimeline() {
        guard !isRefreshing else { return }
        isRefreshing = true
        let since = Int64(Date().addingTimeInterval(-Double(Self.timelineDays) * 86_400).timeIntervalSince1970)
        Task.detached(priority: .userInitiated) {
            let list = CoreWorkerClient.shared.fetchEvents(since: since)
            let s = CoreWorkerClient.shared.fetchWeeklyEventSummary()
            await MainActor.run {
                let store = ShieldEventsStore.shared
                if let list { store.events = list.sorted { $0.ts > $1.ts } }
                if let s { store.summary = s }
                store.hasLoaded = true
                store.isRefreshing = false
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

    nonisolated private static func postNotification(title: String, body: String) {
        func esc(_ s: String) -> String {
            s.replacingOccurrences(of: "\\", with: "\\\\")
                .replacingOccurrences(of: "\"", with: "'")
                .replacingOccurrences(of: "\n", with: " ")
        }
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
        proc.arguments = ["-e", "display notification \"\(esc(body))\" with title \"\(esc(title))\""]
        try? proc.run()
    }
}

// MARK: - Plain-Chinese presentation (never show internal names like `gate_trip`)

extension ShieldEventModel {
    var date: Date { Date(timeIntervalSince1970: TimeInterval(ts)) }

    var title: String {
        switch kind {
        case "gate_trip":
            switch detail {
            case "wake": return "电脑唤醒时自动暂停访问"
            case "drift": return "出口 IP 变化，已自动断开 Claude 流量"
            case "offline": return "代理中断，已自动暂停访问防止裸连"
            default: return "出口无法核验，已自动暂停访问"
            }
        case "gate_restore": return "出口核验通过，已恢复访问"
        case "leak_blocked": return "暂停期间拦截了 \(count) 次连接尝试"
        case "telemetry_blocked": return "拦截了 \(count) 次遥测上报"
        case "purity_change":
            let parts = detail.split(separator: ":")
            if parts.count == 2 { return "出口纯净度 \(parts[0]) → \(parts[1])" }
            return "出口纯净度发生变化"
        case "node_switch": return "已自动切换到同地区的更好节点"
        case "profile_switch": return "已切换身份空间"
        case "patrol_result":
            if detail == "passed" { return "自动巡检通过" }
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
        default: return "checklist"
        }
    }

    var tone: ShieldTone {
        switch kind {
        case "gate_trip", "leak_blocked": return .warn
        case "gate_restore": return .good
        case "telemetry_blocked", "node_switch", "profile_switch": return .info
        case "purity_change":
            let parts = detail.split(separator: ":").compactMap { Int($0) }
            return parts.count == 2 && parts[1] < parts[0] ? .warn : .good
        case "patrol_result": return detail == "passed" ? .good : .warn
        default: return .neutral
        }
    }
}
