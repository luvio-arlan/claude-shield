import SwiftUI

// MARK: - Studio Console Section: 防护记录 (protection timeline, local-only)

struct DashboardEventsSection: View {
    @ObservedObject var store: ShieldEventsStore
    let palette: ShieldPalette
    let wide: Bool
    /// Live gate truth (nil = unknown). "暂停中" is only shown when the gate really is closed now,
    /// never inferred from the log alone (zero-fake).
    var gatePausedNow: Bool? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            statsGrid
            timeline
            Text("防护记录只保存在这台 Mac 上，只记录事件类别和次数，不记录你访问的网址或内容。")
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.subtleLabelColor)
                .padding(.horizontal, 4)
        }
        // Live while visible: a pause that happens with the Console open shows up within seconds,
        // so no manual refresh button. `.task` is cancelled when the tab/window goes away → 0% idle.
        .task {
            while !Task.isCancelled {
                store.refreshTimeline()
                try? await Task.sleep(nanoseconds: 5_000_000_000)
            }
        }
    }

    private var statsGrid: some View {
        let s = store.summary
        let cols = Array(repeating: GridItem(.flexible(), spacing: 12), count: wide ? 4 : 2)
        return LazyVGrid(columns: cols, spacing: 12) {
            statCard(icon: "bolt.shield.fill", title: "本周自动断流", value: s?.gate_trips, caption: "唤醒、出口变化或断网时自动暂停", tone: .warn)
            statCard(icon: "hand.raised.fill", title: "拦截泄露", value: s?.leaks_blocked, caption: "暂停期间被挡下的连接尝试", tone: .warn)
            statCard(icon: "eye.slash.fill", title: "拦截遥测", value: s?.telemetry_blocked, caption: "已拦截的后台统计与上报", tone: .info)
            statCard(icon: "sparkle.magnifyingglass", title: "纯净度变化", value: s?.purity_changes, caption: "出口分数变化 10 分以上", tone: .info)
        }
    }

    private func statCard(icon: String, title: String, value: UInt64?, caption: String, tone: ShieldTone) -> some View {
        ShieldCard(palette: palette, padding: 16, radius: 16) {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 6) {
                    Image(systemName: icon)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(palette.color(for: tone))
                    Text(title)
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.labelColor)
                }
                Text(value.map { String($0) } ?? "—")
                    .font(ShieldType.title2)
                    .foregroundColor(palette.inkPrimary)
                    .monospacedDigit()
                Text(caption)
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
                    .minimumScaleFactor(0.9)
            }
        }
    }

    @ViewBuilder
    private var timeline: some View {
        if !store.hasLoaded {
            ShieldCard(palette: palette, padding: 20, radius: 18) {
                VStack(alignment: .leading, spacing: 12) {
                    ForEach(0..<3, id: \.self) { _ in ShieldSkeleton(height: 18, palette: palette) }
                }
            }
        } else if store.events.isEmpty {
            ShieldCard(palette: palette, padding: 28, radius: 18) {
                ShieldEmptyState(
                    icon: "clock.arrow.circlepath",
                    title: "最近 \(ShieldEventsStore.timelineDays) 天还没有防护记录",
                    detail: "Shield 在电脑唤醒、出口变化或断网时自动暂停访问后，会在这里留下记录。",
                    palette: palette
                )
                .frame(maxWidth: .infinity)
            }
        } else {
            ForEach(groupedByDay, id: \.day) { group in
                ShieldCard(palette: palette, padding: 0, radius: 18) {
                    VStack(alignment: .leading, spacing: 0) {
                        Text(group.label)
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(palette.labelColor)
                            .padding(.horizontal, 20)
                            .padding(.top, 14)
                            .padding(.bottom, 6)
                        ForEach(Array(group.rows.enumerated()), id: \.element.id) { idx, row in
                            if idx > 0 {
                                Rectangle().fill(palette.dividerColor).frame(height: 1).padding(.leading, 60)
                            }
                            eventRow(row)
                        }
                    }
                    .padding(.bottom, 6)
                }
            }
        }
    }

    private func eventRow(_ row: ShieldTimelineRow) -> some View {
        let ev = row.event
        return HStack(spacing: 12) {
            ZStack {
                Circle().fill(palette.recessedTray).frame(width: 28, height: 28)
                Image(systemName: ev.icon)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(palette.color(for: ev.tone))
            }
            Text(ev.title)
                .font(ShieldType.body2Medium)
                .foregroundColor(palette.inkPrimary)
                .lineLimit(1)
            Spacer(minLength: 12)
            if let restored = row.restoreLabel {
                ShieldChip(text: restored, icon: "checkmark", tone: .good, palette: palette)
            } else if row.id == latestOpenPauseID, gatePausedNow == true {
                ShieldChip(text: "暂停中 · 等待出口核验", icon: "pause.fill", tone: .warn, palette: palette)
            }
            Text(Self.timeFormatter.string(from: ev.date))
                .font(ShieldType.monoCaption)
                .foregroundColor(palette.subtleLabelColor)
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 9)
    }

    /// The newest pause that has no restore yet, and only if no newer restore exists.
    private var latestOpenPauseID: String? {
        let rows = ShieldTimelineRow.build(from: store.events)
        guard let newestGate = rows.first(where: { $0.event.kind == "gate_trip" || $0.event.kind == "gate_restore" }),
              newestGate.event.kind == "gate_trip", newestGate.pausedSeconds == nil else { return nil }
        return newestGate.id
    }

    private struct DayGroup {
        let day: Date
        let label: String
        let rows: [ShieldTimelineRow]
    }

    private var groupedByDay: [DayGroup] {
        let cal = Calendar.current
        let groups = Dictionary(grouping: ShieldTimelineRow.build(from: store.events)) { cal.startOfDay(for: $0.event.date) }
        return groups.keys.sorted(by: >).map { day in
            let label: String
            if cal.isDateInToday(day) {
                label = "今天"
            } else if cal.isDateInYesterday(day) {
                label = "昨天"
            } else {
                label = Self.dayFormatter.string(from: day)
            }
            return DayGroup(day: day, label: label, rows: groups[day] ?? [])
        }
    }

    private static let timeFormatter: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm"
        return f
    }()

    private static let dayFormatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.dateFormat = "M月d日 EEEE"
        return f
    }()
}

// MARK: - Popover radar line: "本周已自动保护 N 次" (>= 11pt)

struct ShieldWeeklyProtectionLine: View {
    @ObservedObject var store: ShieldEventsStore
    let palette: ShieldPalette

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "clock.arrow.circlepath")
                .font(.system(size: 11, weight: .semibold))
            if let s = store.summary {
                Text(s.protections > 0 ? "本周已自动保护 \(s.protections) 次" : "本周暂无需要拦截的风险")
            } else {
                Text("正在读取防护记录…")
            }
            Spacer(minLength: 0)
        }
        .font(ShieldType.caption2Medium)
        .foregroundColor(palette.labelColor)
        .padding(.horizontal, 4)
        .onAppear { store.refreshSummary() }
    }
}
