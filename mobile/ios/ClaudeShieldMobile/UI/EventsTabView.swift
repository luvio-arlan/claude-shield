import SwiftUI

/// Placeholder `NO.····` is never shown as if it were a number (mirrors Android `guardianSerialLabel`).
public func guardianSerialLabel(_ serial: String, syncing: Bool) -> String {
    if serial != MobileGuardianSerialStore.placeholderSerial { return serial }
    return syncing ? "编号领取中" : "编号待领取"
}

public struct EventsTabView: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    @Environment(\.colorScheme) private var colorScheme

    @State private var showGallery = false
    @State private var galleryInitialLevel: Int = 1

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    public init(viewModel: ShieldMobileViewModel) {
        self.viewModel = viewModel
    }

    private func openGallery(_ level: Int) {
        galleryInitialLevel = level
        showGallery = true
    }

    public var body: some View {
        let resolved = viewModel.resolvedGuardianRank
        let displayed = viewModel.displayedGuardianEdition
        let serialBound = viewModel.guardianSerial != MobileGuardianSerialStore.placeholderSerial

        NavigationStack {
            ScrollView {
                VStack(spacing: 16) {
                    MobileGuardianIdCardView(
                        edition: displayed,
                        serialText: guardianSerialLabel(viewModel.guardianSerial, syncing: viewModel.guardianSerialSyncing),
                        holderLabel: "已守护 \(viewModel.eventsSummary.guarded_days) 天",
                        holderLevel: resolved.rank.level,
                        isLocked: false,
                        interactiveTilt: true,
                        onTap: { openGallery(displayed.level) }
                    )

                    if !serialBound && !viewModel.guardianSerialSyncing {
                        serialUnavailableRow
                    }

                    rankProgressCard(rank: resolved.rank, power: resolved.power, next: resolved.next)
                    statsGrid
                    timelineCard

                    Label("所有记录只保存在这台手机上", systemImage: "lock.fill")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                        .padding(.top, 2)
                }
                .padding(.horizontal, 16)
                .padding(.top, 4)
                .padding(.bottom, 24)
            }
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationTitle("守护记录")
            .navigationBarTitleDisplayMode(.large)
            .refreshable { await viewModel.refreshEvents() }
            .sheet(isPresented: $showGallery) {
                MobileGuardianGallerySheet(
                    currentRank: resolved.rank,
                    power: resolved.power,
                    serialText: guardianSerialLabel(viewModel.guardianSerial, syncing: viewModel.guardianSerialSyncing),
                    guardedDays: viewModel.eventsSummary.guarded_days,
                    equippedLevel: viewModel.equippedGuardianLevel,
                    initialLevel: galleryInitialLevel,
                    onEquipLevel: { level in viewModel.equipGuardianCard(level) }
                )
            }
        }
    }

    // MARK: - Serial

    private var serialUnavailableRow: some View {
        HStack(spacing: 12) {
            Image(systemName: "icloud.slash")
                .font(.system(size: 16, weight: .semibold))
                .foregroundColor(palette.warnAmber)
            VStack(alignment: .leading, spacing: 2) {
                Text("编号服务暂时连不上")
                    .font(ShieldMobileType.subheadSemibold)
                    .foregroundColor(palette.inkPrimary)
                Text("防护不受影响，联网后会自动领取")
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.labelColor)
            }
            Spacer(minLength: 8)
            ShieldPillButton(title: "重试", icon: "arrow.clockwise", tone: .warn, palette: palette) {
                Task { await viewModel.refreshGuardianSerial() }
            }
        }
        .padding(14)
        .background(RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous).fill(palette.amberBannerBg))
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                .strokeBorder(palette.amberBannerBorder, lineWidth: 0.85)
        )
    }

    // MARK: - Rank progress

    private func rankProgressCard(rank: MobileGuardianRank, power: Int, next: MobileGuardianRank?) -> some View {
        let progress: Double = {
            guard let next, next.minPower > rank.minPower else { return 1 }
            return Double(power - rank.minPower) / Double(next.minPower - rank.minPower)
        }()
        return ShieldCard(palette: palette, padding: 18) {
            VStack(alignment: .leading, spacing: 14) {
                Button { openGallery(rank.level) } label: {
                    HStack(spacing: 12) {
                        ZStack {
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .fill(LinearGradient(
                                    colors: [palette.claudeCoral, palette.claudeCoral.opacity(0.78)],
                                    startPoint: .topLeading,
                                    endPoint: .bottomTrailing
                                ))
                                .frame(width: 46, height: 46)
                            Text(rank.sealGlyph)
                                .font(.system(size: 20, weight: .bold, design: .serif))
                                .foregroundColor(Color(red: 0.99, green: 0.95, blue: 0.90))
                        }
                        VStack(alignment: .leading, spacing: 2) {
                            Text(rank.title)
                                .font(ShieldMobileType.title3)
                                .foregroundColor(palette.inkPrimary)
                            Text(rank.realmName)
                                .font(ShieldMobileType.captionRegular)
                                .foregroundColor(palette.subtleLabelColor)
                        }
                        Spacer()
                        HStack(spacing: 3) {
                            Text("卡册")
                            Image(systemName: "chevron.right").font(.system(size: 11, weight: .bold))
                        }
                        .font(ShieldMobileType.subheadSemibold)
                        .foregroundColor(palette.claudeCoral)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                ShieldProgressBar(progress: progress, height: 8, tint: palette.claudeCoral, palette: palette)

                HStack {
                    Text("守护值 \(power)")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .monospacedDigit()
                    Spacer()
                    if let next {
                        Text("再 \(max(0, next.minPower - power)) 升「\(next.title)」")
                            .font(ShieldMobileType.captionSemibold)
                            .foregroundColor(palette.inkPrimary)
                            .monospacedDigit()
                    }
                }
            }
        }
    }

    // MARK: - Weekly stats

    private var statsGrid: some View {
        let s = viewModel.eventsSummary
        return VStack(alignment: .leading, spacing: 10) {
            Text("本周")
                .font(ShieldMobileType.title3)
                .foregroundColor(palette.inkPrimary)
            LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                statTile("主动守护", s.protections, "checkmark.shield.fill", palette.safeGreen)
                statTile("闸门拦截", s.gate_trips, "bolt.fill", palette.warnAmber)
                statTile("遥测拦截", s.telemetry_blocked, "eye.slash.fill", palette.claudeCoral)
                statTile("泄露拦截", s.leaks_blocked, "hand.raised.fill", palette.dangerRed)
            }
        }
    }

    private func statTile(_ label: String, _ value: UInt64, _ icon: String, _ accent: Color) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            ZStack {
                Circle().fill(accent.opacity(palette.isDark ? 0.2 : 0.12)).frame(width: 30, height: 30)
                Image(systemName: icon)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(accent)
            }
            Text("\(value)")
                .font(ShieldMobileType.kpiLarge)
                .foregroundColor(palette.inkPrimary)
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.6)
            Text(label)
                .font(ShieldMobileType.captionRegular)
                .foregroundColor(palette.labelColor)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .background(RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous).fill(palette.cardSurface))
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.75)
        )
    }

    // MARK: - Timeline

    private var timelineCard: some View {
        let events = Array(viewModel.events.prefix(40))
        let grouped = Dictionary(grouping: events, by: { dayLabel($0.ts) })
        let order = events.map { dayLabel($0.ts) }.reduce(into: [String]()) { acc, d in
            if !acc.contains(d) { acc.append(d) }
        }
        return ShieldCard(palette: palette, padding: 18) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Text("最近事件")
                        .font(ShieldMobileType.title3)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    if !events.isEmpty {
                        Text("\(viewModel.events.count) 条")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                }
                if events.isEmpty {
                    VStack(spacing: 10) {
                        ShieldBrandMark(size: 48)
                        Text("还没有记录")
                            .font(ShieldMobileType.subheadSemibold)
                            .foregroundColor(palette.inkPrimary)
                        Text("体检、切换空间或拦截后会出现在这里")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 20)
                } else {
                    ForEach(order, id: \.self) { day in
                        Text(day)
                            .font(ShieldMobileType.captionSemibold)
                            .foregroundColor(palette.subtleLabelColor)
                            .padding(.top, 4)
                        ForEach(grouped[day] ?? []) { event in
                            eventRow(event)
                        }
                    }
                }
            }
        }
    }

    private func eventRow(_ event: ShieldEventModel) -> some View {
        let info = describeEvent(event)
        return HStack(spacing: 12) {
            ZStack {
                Circle().fill(info.tint.opacity(palette.isDark ? 0.2 : 0.12)).frame(width: 34, height: 34)
                Image(systemName: info.icon)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(info.tint)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(info.title)
                    .font(ShieldMobileType.bodyMedium)
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                if !info.subtitle.isEmpty {
                    Text(info.subtitle)
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                }
            }
            Spacer(minLength: 6)
            Text(timeLabel(event.ts))
                .font(ShieldMobileType.captionRegular)
                .foregroundColor(palette.subtleLabelColor)
                .monospacedDigit()
        }
        .padding(.vertical, 2)
    }

    private func describeEvent(_ event: ShieldEventModel) -> (title: String, subtitle: String, icon: String, tint: Color) {
        switch event.kind {
        case "gate_trip":
            let reason: String
            switch event.detail {
            case "drift": reason = "出口 IP 变了"
            case "offline": reason = "代理断开"
            case "wake": reason = "唤醒后复核"
            default: reason = "出口未确认"
            }
            return ("闸门拦截流量", reason, "bolt.fill", palette.warnAmber)
        case "gate_restore":
            return ("恢复放行", "出口已重新确认", "checkmark.shield.fill", palette.safeGreen)
        case "leak_blocked":
            return ("拦截直连请求", "\(event.count) 次", "hand.raised.fill", palette.dangerRed)
        case "telemetry_blocked":
            return ("拦截遥测", "\(event.count) 次", "eye.slash.fill", palette.claudeCoral)
        case "purity_change":
            return ("纯净度变化", event.detail, "sparkles", palette.warnAmber)
        case "profile_switch":
            return ("切换空间", "", "square.stack.3d.up.fill", palette.safeGreen)
        case "space_purify":
            return ("空间净尘", "已换新容器", "wind", palette.safeGreen)
        default:
            return ("防护事件", event.detail, "shield.fill", palette.subtleLabelColor)
        }
    }

    private func dayLabel(_ ts: Int64) -> String {
        guard ts > 0 else { return "更早" }
        let date = Date(timeIntervalSince1970: TimeInterval(ts))
        let cal = Calendar.current
        if cal.isDateInToday(date) { return "今天" }
        if cal.isDateInYesterday(date) { return "昨天" }
        return Self.dayFormatter.string(from: date)
    }

    private func timeLabel(_ ts: Int64) -> String {
        guard ts > 0 else { return "--" }
        return Self.timeFormatter.string(from: Date(timeIntervalSince1970: TimeInterval(ts)))
    }

    private static let dayFormatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.dateFormat = "M月d日"
        return f
    }()

    private static let timeFormatter: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm"
        return f
    }()
}
