import SwiftUI

// MARK: - Studio Console Section: 防护记录 (protection timeline, local-only)

struct DashboardEventsSection: View {
    @ObservedObject var store: ShieldEventsStore
    let palette: ShieldPalette
    let wide: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            statsGrid
            timeline
            Text("防护记录只保存在这台 Mac 上，只记录事件类别和次数，不记录你访问的网址或内容。")
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.subtleLabelColor)
                .padding(.horizontal, 4)
        }
        .onAppear { store.refreshTimeline() }
    }

    private var statsGrid: some View {
        let s = store.summary
        let cols = Array(repeating: GridItem(.flexible(), spacing: 12), count: wide ? 4 : 2)
        return LazyVGrid(columns: cols, spacing: 12) {
            statCard(icon: "bolt.shield.fill", title: "本周自动断流", value: s?.gate_trips, tone: .warn)
            statCard(icon: "hand.raised.fill", title: "拦截泄露", value: s?.leaks_blocked, tone: .warn)
            statCard(icon: "eye.slash.fill", title: "拦截遥测", value: s?.telemetry_blocked, tone: .info)
            statCard(icon: "sparkle.magnifyingglass", title: "纯净度变化", value: s?.purity_changes, tone: .info)
        }
    }

    private func statCard(icon: String, title: String, value: UInt64?, tone: ShieldTone) -> some View {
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
            }
        }
    }

    @ViewBuilder
    private var timeline: some View {
        if store.hasLoaded && store.events.isEmpty {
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
                        ForEach(Array(group.events.enumerated()), id: \.offset) { idx, ev in
                            if idx > 0 {
                                Rectangle().fill(palette.dividerColor).frame(height: 1).padding(.leading, 58)
                            }
                            eventRow(ev)
                        }
                    }
                    .padding(.bottom, 6)
                }
            }
        }
    }

    private func eventRow(_ ev: ShieldEventModel) -> some View {
        HStack(spacing: 12) {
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
            Text(Self.timeFormatter.string(from: ev.date))
                .font(ShieldType.monoCaption)
                .foregroundColor(palette.subtleLabelColor)
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 9)
    }

    private struct DayGroup {
        let day: Date
        let label: String
        let events: [ShieldEventModel]
    }

    private var groupedByDay: [DayGroup] {
        let cal = Calendar.current
        let groups = Dictionary(grouping: store.events) { cal.startOfDay(for: $0.date) }
        return groups.keys.sorted(by: >).map { day in
            let label: String
            if cal.isDateInToday(day) {
                label = "今天"
            } else if cal.isDateInYesterday(day) {
                label = "昨天"
            } else {
                label = Self.dayFormatter.string(from: day)
            }
            return DayGroup(day: day, label: label, events: groups[day] ?? [])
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
