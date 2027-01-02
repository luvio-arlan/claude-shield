import Foundation

// Snapshot tests must never invoke the worker, notifications or the user's event store.
final class CoreWorkerClient {
    static let shared = CoreWorkerClient()
    func fetchWeeklyEventSummary() -> ShieldEventsWeeklySummaryModel? { fatalError() }
    func fetchEvents(since: Int64) -> [ShieldEventModel]? { fatalError() }
}

enum PatrolPermissionMonitor {
    static func postNotification(title: String, body: String, sound: String?) { fatalError() }
}

@main struct EventsTests {
    static func main() {
        let cal = Calendar.current
        let now = Date()
        let today = cal.startOfDay(for: now)
        func start(_ offset: Int) -> Int64 {
            let day = cal.date(byAdding: .day, value: offset, to: today)!
            return Int64(cal.startOfDay(for: day).timeIntervalSince1970)
        }
        func event(_ ts: Int64, _ kind: String, _ detail: String = "", _ count: UInt64 = 1, _ space: String = "a") -> ShieldEventModel {
            ShieldEventModel(ts: ts, kind: kind, profile_id: space, detail: detail, count: count)
        }

        let t = start(0)
        let events = [
            event(start(-29), "profile_switch"),
            event(start(-13), "telemetry_blocked", "", 3),
            event(start(-6), "gate_trip", "wake"),
            event(start(-6) + 2, "leak_blocked", "", 11),
            event(start(-6) + 6, "gate_restore"),
            event(t - 1, "telemetry_blocked", "", 2),
            event(t, "gate_trip", "drift"),
            event(t + 6, "gate_restore"),
            event(t + 9, "leak_blocked", "drift", 5),
            event(t + 10, "gate_trip", "future_cause", 1, "b"),
            event(t + 20, "gate_restore", "", 1, "b"),
            // An out-of-order batch must roll the day cursor backwards, then forwards again.
            event(t - 1, "node_switch"),
            event(t + 21, "profile_switch")
        ]
        let snapshot = GuardianBoardSnapshot.build(events: events, summary: nil, now: now)
        let groups = snapshot.filteredGroups(filter: .all, scope: .month, weekStartTs: 0)
        precondition(groups.map(\.rows.count) == [3, 2, 1, 1, 1])
        precondition(groups[0].day == today && groups[0].trips == 2 && groups[0].leaks == 5)
        precondition(groups[0].avgRestoreSeconds == 8 && groups[1].trips == 0)
        precondition(groups[2].sleepPauses == 1 && groups[2].trips == 0 && groups[2].leaks == 0)
        precondition(groups[2].avgRestoreSeconds == nil && groups[2].rows[0].blockedDuringPause == 11)
        precondition(snapshot.tier.power == 2 * 15 + 5 + 5 + 20 + 5 * 12)

        let leaks = snapshot.filteredGroups(filter: .leaks, scope: .week, weekStartTs: t)
        precondition(leaks.count == 1 && leaks[0].rows.count == 1 && leaks[0].leaks == 5)
        precondition(leaks[0].avgRestoreSeconds == 6 && leaks[0].sleepPauses == 0)
        let trips = snapshot.filteredGroups(filter: .trips, scope: .month, weekStartTs: 0, spaceID: "b")
        precondition(trips.count == 1 && trips[0].trips == 1 && trips[0].avgRestoreSeconds == 10)
        let unknown = snapshot.filteredGroups(filter: .trips, scope: .week, weekStartTs: t + 1, causeDetail: "unknown_exit")
        precondition(unknown == trips && snapshot.deep.monthCauses.contains { $0.id == "unknown_exit" })
        precondition(snapshot.filteredGroups(filter: .all, scope: .month, weekStartTs: 0) == groups)

        for buckets in [snapshot.pulse7d, snapshot.pulse14d, snapshot.pulse30d] {
            precondition(buckets[0].id == 0 && buckets.last?.isCurrent == true)
            precondition(buckets.last?.riskCount == 7 && buckets.last?.envOps == 1)
            precondition(buckets[buckets.count - 2].telemetry == 2 && buckets[buckets.count - 2].envOps == 1)
            precondition(buckets[buckets.count - 7].totalCount == 0)
        }
        precondition(snapshot.pulse14d.first?.telemetry == 3)
        precondition(snapshot.pulse30d.first?.envOps == 1)
        print("Events timeline and daily trend tests passed.")
    }
}
