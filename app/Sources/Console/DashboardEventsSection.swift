import SwiftUI

struct DashboardEventsSection: View {
    @ObservedObject var store: ShieldEventsStore
    let palette: ShieldPalette
    let wide: Bool
    var gateState: LiveGateState = .unknown
    var profiles: [IdentityProfileModel] = []
    var isVisible: Bool = true
    var onOpenGallery: (() -> Void)? = nil

    @StateObject private var scope = LocalState<EventsTimeScope>(.month)
    @StateObject private var categoryFilter = LocalState<EventsCategoryFilter>(.all)
    @StateObject private var causeFilter = LocalState<String?>(nil)
    @StateObject private var spaceFilter = LocalState<String?>(nil)
    @StateObject private var pulseGranularityOverride = LocalState<EventsPulseGranularity?>(nil)
    @StateObject private var expandedDays = LocalState<Set<Date>>([])

    private static let collapsedDayRowLimit = 12

    var body: some View {
        let snapshot = store.boardSnapshot
        let activePulse = pulseGranularityOverride.value ?? snapshot.recommendedPulse

        VStack(alignment: .leading, spacing: 16) {
            if !store.hasLoaded {
                if store.loadFailed {
                    ShieldCard(palette: palette, padding: 28, radius: 18) {
                        ShieldEmptyState(
                            icon: "clock.badge.exclamationmark",
                            title: "暂时无法读取防护记录",
                            detail: "读取本地安全核心事件失败，点击重新加载即可重试。",
                            actionTitle: "重新加载",
                            actionIcon: "arrow.clockwise",
                            palette: palette
                        ) {
                            store.refreshTimeline()
                        }
                    }
                } else {
                    loadingSkeleton
                }
            } else {
                GuardianHeroBanner(
                    snapshot: snapshot,
                    scope: $scope.value,
                    activeFilter: Binding(
                        get: { categoryFilter.value },
                        set: { next in
                            causeFilter.value = nil
                            categoryFilter.value = next
                        }
                    ),
                    gateState: gateState,
                    isVisible: isVisible,
                    wide: wide,
                    palette: palette
                ) {
                    onOpenGallery?()
                }

                GuardianTrendAreaChartCard(
                    buckets: snapshot.pulse(for: activePulse),
                    granularity: Binding(
                        get: { pulseGranularityOverride.value ?? snapshot.recommendedPulse },
                        set: { pulseGranularityOverride.value = $0 }
                    ),
                    wide: wide,
                    palette: palette
                )

                midBentoRow(snapshot: snapshot)

                GuardianRecoveryPurityCard(
                    recovery: snapshot.deep.recovery(for: scope.value),
                    purityTrend: snapshot.deep.purityTrend,
                    spaces: snapshot.deep.spaces(for: scope.value),
                    profiles: profiles,
                    selectedSpaceID: spaceFilter.value,
                    wide: wide,
                    palette: palette
                ) { spID in
                    withAnimation(ShieldMotion.snappySpring) {
                        spaceFilter.value = (spaceFilter.value == spID) ? nil : spID
                    }
                }

                cleanTimeline(snapshot: snapshot)
            }

            privacyFooter
        }
        // Refresh on appear, then calm 30s cadence while visible (cancelled automatically on hide -> 0% idle CPU).
        .task(id: isVisible) {
            guard isVisible else { return }
            while !Task.isCancelled {
                store.refreshTimeline()
                try? await Task.sleep(nanoseconds: 30_000_000_000)
            }
        }
    }

    @ViewBuilder
    private func midBentoRow(snapshot: GuardianBoardSnapshot) -> some View {
        let donut = GuardianCauseDonutCard(
            causes: snapshot.deep.causes(for: scope.value),
            composition: snapshot.deep.composition(for: scope.value),
            selectedCause: causeFilter.value,
            palette: palette
        ) { slice, isCauseMode in
            withAnimation(ShieldMotion.snappySpring) {
                if isCauseMode {
                    if causeFilter.value == slice.id {
                        causeFilter.value = nil
                    } else {
                        causeFilter.value = slice.id
                        categoryFilter.value = .trips
                    }
                } else {
                    causeFilter.value = nil
                    categoryFilter.value = (categoryFilter.value == slice.category) ? .all : slice.category
                }
            }
        }

        let heatmap = GuardianRhythmHeatmapCard(
            dailyHeat: snapshot.deep.dailyHeat30d,
            quietDays: snapshot.deep.quietDays30d,
            hourlySlots: snapshot.deep.hourlyRhythm24h,
            peakHour: snapshot.deep.peakHourSlot,
            palette: palette
        )

        if wide {
            HStack(alignment: .top, spacing: 14) {
                donut.frame(maxWidth: .infinity, maxHeight: .infinity)
                heatmap.frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .fixedSize(horizontal: false, vertical: true)
        } else {
            VStack(spacing: 14) {
                donut
                heatmap
            }
        }
    }

    private func cleanTimeline(snapshot: GuardianBoardSnapshot) -> some View {
        let weekStart = store.summary?.week_start_ts ?? GuardianBoardSnapshot.mondayStartTimestamp(for: Date(), calendar: Calendar.current)
        let groups = snapshot.filteredGroups(
            filter: categoryFilter.value,
            scope: scope.value,
            weekStartTs: weekStart,
            causeDetail: causeFilter.value,
            spaceID: spaceFilter.value
        )
        let filteredCount = groups.reduce(0) { $0 + $1.rows.count }
        let openPauseID = snapshot.latestOpenPauseID()
        let profileLookup = Dictionary(profiles.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })

        let timelineTitleAndChips = HStack(alignment: .center, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text("事件明细")
                    .font(ShieldType.headline)
                    .foregroundColor(palette.inkPrimary)
                Text("\(filteredCount) 条")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
                    .monospacedDigit()
            }
            .fixedSize()

            if let cause = causeFilter.value {
                activeSubFilterChip(label: causeDisplayName(cause)) {
                    withAnimation(ShieldMotion.snappySpring) { causeFilter.value = nil }
                }
            }
            if let spID = spaceFilter.value {
                let name = profileLookup[spID]?.name ?? "已移除空间"
                activeSubFilterChip(label: "空间 · \(name)") {
                    withAnimation(ShieldMotion.snappySpring) { spaceFilter.value = nil }
                }
            }
        }

        let categoryControl = ShieldSegmentedControl(
            items: EventsCategoryFilter.allCases.map { .init(id: $0, title: $0.title) },
            selection: categoryFilter.value,
            fullWidth: false,
            height: 26,
            palette: palette
        ) { next in
            causeFilter.value = nil
            categoryFilter.value = next
        }
        .fixedSize(horizontal: true, vertical: false)

        return VStack(alignment: .leading, spacing: 12) {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .center, spacing: 10) {
                    timelineTitleAndChips
                    Spacer(minLength: 8)
                    categoryControl
                }
                VStack(alignment: .leading, spacing: 8) {
                    timelineTitleAndChips
                    categoryControl
                }
            }

            if store.events.isEmpty {
                ShieldCard(palette: palette, padding: 26, radius: 18) {
                    ShieldEmptyState(
                        icon: "clock.arrow.circlepath",
                        title: "最近 \(ShieldEventsStore.timelineDays) 天还没有防护事件",
                        detail: "电脑睡眠、出口变化或断网时自动暂停访问后，会在这里留下记录。",
                        palette: palette
                    )
                    .frame(maxWidth: .infinity)
                }
            } else if groups.isEmpty {
                ShieldCard(palette: palette, padding: 22, radius: 18) {
                    VStack(spacing: 10) {
                        ShieldEmptyState(
                            icon: "line.3.horizontal.decrease.circle",
                            title: "当前筛选条件下没有记录",
                            detail: scope.value == .week
                                ? "本周暂无该类别记录，可切换至「近 30 天」或清除筛选条件。"
                                : "近 30 天内没有该类别记录。",
                            palette: palette
                        )
                        HStack(spacing: 10) {
                            if categoryFilter.value != .all || causeFilter.value != nil || spaceFilter.value != nil {
                                ShieldSecondaryButton(title: "查看全部", icon: "arrow.uturn.backward", height: 32, palette: palette) {
                                    withAnimation(ShieldMotion.snappySpring) {
                                        categoryFilter.value = .all
                                        causeFilter.value = nil
                                        spaceFilter.value = nil
                                    }
                                }
                            }
                            if scope.value == .week {
                                ShieldSecondaryButton(title: "切换近 30 天", icon: "calendar", height: 32, palette: palette) {
                                    withAnimation(ShieldMotion.snappySpring) { scope.value = .month }
                                }
                            }
                        }
                    }
                    .frame(maxWidth: .infinity)
                }
            } else {
                LazyVStack(alignment: .leading, spacing: 12) {
                    ForEach(groups) { group in
                        dayGroupCard(group: group, openPauseID: openPauseID, profileLookup: profileLookup)
                    }
                }
            }
        }
    }

    private func activeSubFilterChip(label: String, onClear: @escaping () -> Void) -> some View {
        Button(action: onClear) {
            HStack(spacing: 4) {
                Text(label)
                    .font(ShieldType.caption2Semibold)
                Image(systemName: "xmark")
                    .font(.system(size: 10, weight: .bold))
            }
            .foregroundColor(palette.claudeSpark)
            .padding(.horizontal, 8)
            .frame(height: 22)
            .background(Capsule().fill(palette.claudeSpark.opacity(palette.isDark ? 0.18 : 0.11)))
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
    }

    private func causeDisplayName(_ detail: String) -> String {
        switch detail {
        case "drift": return "出口 IP 变化"
        case "offline": return "代理中断"
        case "route_changed": return "代理路由变化"
        case "upstream_wave_drop": return "上游连接中断"
        case "backend_restart": return "后端中断"
        case "direct_mode": return "直连模式"
        case "utun_changed": return "虚拟网卡变化"
        default: return "出口无法核验"
        }
    }

    private func dayGroupCard(
        group: GuardianDayGroup,
        openPauseID: String?,
        profileLookup: [String: IdentityProfileModel]
    ) -> some View {
        let isExpanded = expandedDays.value.contains(group.day) || group.rows.count <= Self.collapsedDayRowLimit
        let visibleRows = isExpanded ? group.rows : Array(group.rows.prefix(Self.collapsedDayRowLimit))
        let hiddenCount = group.rows.count - visibleRows.count

        let dayStats: String = {
            var parts: [String] = []
            if group.trips > 0 { parts.append("断流 \(group.trips)") }
            if group.leaks > 0 { parts.append("拦停 \(group.leaks) 次") }
            if let avg = group.avgRestoreSeconds { parts.append("均 \(ShieldTimelineRow.durationText(avg))复原") }
            if group.sleepPauses > 0 { parts.append("睡眠暂停 \(group.sleepPauses) 次") }
            return parts.joined(separator: " · ")
        }()

        return ShieldCard(palette: palette, padding: 0, radius: 18) {
            VStack(alignment: .leading, spacing: 0) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(group.label)
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)

                    Spacer(minLength: 8)

                    if !dayStats.isEmpty {
                        Text(dayStats)
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                            .monospacedDigit()
                    }
                }
                .padding(.horizontal, 20)
                .padding(.top, 14)
                .padding(.bottom, 10)

                Rectangle().fill(palette.dividerColor).frame(height: 1)

                LazyVStack(spacing: 0) {
                    ForEach(Array(visibleRows.enumerated()), id: \.element.id) { idx, row in
                        if idx > 0 {
                            Rectangle()
                                .fill(palette.dividerColor)
                                .frame(height: 1)
                                .padding(.leading, 48)
                        }
                        CleanTimelineRow(
                            row: row,
                            isOpenPause: row.id == openPauseID && gateState == .paused,
                            profile: profileLookup[row.event.profile_id],
                            patrol: row.event.kind == "patrol_result" ? store.patrolDetails[row.event.ts] : nil,
                            palette: palette
                        )
                    }
                }
                .padding(.vertical, 4)

                if hiddenCount > 0 {
                    Rectangle().fill(palette.dividerColor).frame(height: 1)
                    Button {
                        withAnimation(ShieldMotion.decelEase) {
                            _ = expandedDays.value.insert(group.day)
                        }
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: "chevron.down")
                                .font(.system(size: 11, weight: .semibold))
                            Text("展开其余 \(hiddenCount) 条")
                                .font(ShieldType.captionSemibold)
                        }
                        .foregroundColor(palette.labelColor)
                        .frame(maxWidth: .infinity)
                        .frame(height: 36)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(ShieldTonalPressStyle())
                }
            }
        }
    }

    private var loadingSkeleton: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 12) {
                ForEach(0..<4, id: \.self) { _ in
                    ShieldCard(palette: palette, padding: 16, radius: 18) {
                        VStack(alignment: .leading, spacing: 10) {
                            ShieldSkeleton(height: 12, radius: 4, isActive: isVisible, palette: palette).frame(width: 72)
                            ShieldSkeleton(height: 28, radius: 6, isActive: isVisible, palette: palette).frame(width: 96)
                            ShieldSkeleton(height: 14, radius: 4, isActive: isVisible, palette: palette)
                        }
                    }
                }
            }
            ShieldCard(palette: palette, padding: 20, radius: 18) {
                ShieldSkeleton(height: 180, radius: 12, isActive: isVisible, palette: palette)
            }
        }
    }

    private var privacyFooter: some View {
        HStack(spacing: 6) {
            Image(systemName: "lock.shield")
                .font(.system(size: 11.5, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
            Text("记录仅存本机，不记录访问网址或内容。")
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.subtleLabelColor)
        }
        .padding(.horizontal, 4)
    }
}

private struct CleanTimelineRow: View {
    let row: ShieldTimelineRow
    let isOpenPause: Bool
    let profile: IdentityProfileModel?
    let patrol: PatrolDigest?
    let palette: ShieldPalette

    @StateObject private var hover = LocalState(false)
    @StateObject private var expanded = LocalState(false)

    private var patrolLines: [(icon: String, text: String)] {
        guard let p = patrol else { return [] }
        var lines = p.alerts.map { (icon: "exclamationmark.circle", text: $0) }
        if p.offline {
            let note = p.autoHealed.isEmpty
                ? PatrolDigest.offlineNote
                : "巡检时连不上网络（电脑在睡眠或代理没开），这次其实没能检测；旧版本当时把它误判成了异常，并做了下面的处理"
            lines.insert((icon: "wifi.slash", text: note), at: 0)
        }
        lines += p.autoHealed.map { (icon: "wrench.and.screwdriver", text: "已处理：\($0)") }
        return lines
    }

    private var ev: ShieldEventModel { row.event }

    private var iconTint: Color {
        switch ev.kind {
        case "gate_trip": return palette.warnAmber
        case "leak_blocked": return palette.claudeSpark
        case "gate_restore", "usage_blocked": return palette.safeGreen
        case "usage_alert": return palette.warnAmber
        case "purity_change":
            if let p = ev.purityDelta { return p.to >= p.from ? palette.safeGreen : palette.warnAmber }
            return palette.subtleLabelColor
        default:
            return palette.subtleLabelColor
        }
    }

    var body: some View {
        if patrolLines.isEmpty {
            rowLine
        } else {
            VStack(alignment: .leading, spacing: 0) {
                Button {
                    withAnimation(ShieldMotion.decelEase) { expanded.value.toggle() }
                } label: {
                    rowLine.contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(expanded.value ? "收起详情" : "查看这次巡检发现了什么")

                if expanded.value {
                    VStack(alignment: .leading, spacing: 7) {
                        ForEach(Array(patrolLines.enumerated()), id: \.offset) { _, line in
                            HStack(alignment: .firstTextBaseline, spacing: 7) {
                                Image(systemName: line.icon)
                                    .font(.system(size: 10.5, weight: .medium))
                                    .foregroundColor(palette.subtleLabelColor)
                                Text(line.text)
                                    .font(ShieldType.captionRegular)
                                    .foregroundColor(palette.labelColor)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                    .padding(.leading, 50)
                    .padding(.trailing, 20)
                    .padding(.bottom, 12)
                }
            }
        }
    }

    private var rowLine: some View {
        HStack(alignment: .center, spacing: 12) {
            Image(systemName: ev.icon)
                .font(.system(size: 13, weight: .medium))
                .foregroundColor(iconTint)
                .frame(width: 18, alignment: .center)

            HStack(spacing: 6) {
                Text(ev.title)
                    .font(ShieldType.body2Medium)
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)

                if ev.kind == "profile_switch", let prof = profile {
                    Text("· \(prof.name)")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                }

                if row.blockedDuringPause > 0 {
                    Text(ev.isSleepRelated ? "· 睡眠期间拦下 \(row.blockedDuringPause) 次后台连接" : "· 期间拦截 \(row.blockedDuringPause) 次连接")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                }
            }

            Spacer(minLength: 12)

            trailingReadout

            Text(Self.timeFormatter.string(from: ev.date))
                .font(ShieldType.monoCaption)
                .foregroundColor(palette.subtleLabelColor)
                .frame(width: 42, alignment: .trailing)
        }
        .padding(.horizontal, 20)
        .frame(height: 42)
        .background(hover.value ? palette.recessedTray.opacity(palette.isDark ? 0.42 : 0.45) : Color.clear)
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }

    @ViewBuilder
    private var trailingReadout: some View {
        if isOpenPause {
            ShieldChip(text: "暂停中", icon: "pause.fill", tone: .warn, palette: palette)
        } else if let sec = row.pausedSeconds {
            HStack(spacing: 4) {
                Image(systemName: "checkmark")
                    .font(.system(size: 10.5, weight: .semibold))
                Text(ev.isSleepRelated ? "唤醒后已恢复" : "已恢复 · \(ShieldTimelineRow.durationText(sec))")
                    .font(ShieldType.captionMedium)
                    .monospacedDigit()
            }
            .foregroundColor(palette.safeGreen.opacity(0.90))
        } else if ev.kind == "leak_blocked" {
            Text("×\(ev.count)")
                .font(ShieldType.monoCaption)
                .foregroundColor(palette.claudeSpark)
                .monospacedDigit()
        } else if ev.kind == "purity_change", let p = ev.purityDelta {
            let d = p.to - p.from
            Text(d >= 0 ? "+\(d)" : "\(d)")
                .font(ShieldType.monoCaption)
                .foregroundColor(d >= 0 ? palette.safeGreen : palette.warnAmber)
                .monospacedDigit()
        } else if ev.kind == "telemetry_blocked" {
            Text("×\(ev.count)")
                .font(ShieldType.monoCaption)
                .foregroundColor(palette.subtleLabelColor)
        } else if ev.kind == "patrol_result" {
            let passed = ev.detail == "passed", offline = ev.detail == "offline"
            HStack(spacing: 4) {
                Text(passed ? "通过" : (offline ? "未检测" : "需关注"))
                    .font(ShieldType.captionMedium)
                    .foregroundColor(passed ? palette.safeGreen : (offline ? palette.subtleLabelColor : palette.warnAmber))
                if !patrolLines.isEmpty {
                    Image(systemName: expanded.value ? "chevron.up" : "chevron.down")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundColor(palette.subtleLabelColor)
                }
            }
        }
    }

    private static let timeFormatter: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm"
        return f
    }()
}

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
