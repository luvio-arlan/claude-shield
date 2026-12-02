import SwiftUI

public struct EventsTabView: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    @Environment(\.colorScheme) private var colorScheme

    @State private var showGallery = false
    @State private var galleryInitialLevel: Int = 1

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    public init(viewModel: ShieldMobileViewModel) {
        self.viewModel = viewModel
    }

    public var body: some View {
        let resolved = viewModel.resolvedGuardianRank
        let displayed = viewModel.displayedGuardianEdition
        let serialBound = viewModel.guardianSerial != MobileGuardianSerialStore.placeholderSerial

        NavigationStack {
            ScrollView {
                VStack(spacing: 14) {
                    // 1. Floating 3D Song Dynasty Collector Guardian Pass Card
                    VStack(spacing: 10) {
                        MobileGuardianIdCardView(
                            edition: displayed,
                            serialText: viewModel.guardianSerial,
                            holderLabel: "累计守护 \(viewModel.eventsSummary.guarded_days) 天",
                            holderLevel: resolved.rank.level,
                            isLocked: false,
                            interactiveTilt: true,
                            onTap: {
                                galleryInitialLevel = displayed.level
                                showGallery = true
                            }
                        )

                        HStack(spacing: 8) {
                            Button {
                                galleryInitialLevel = displayed.level
                                showGallery = true
                            } label: {
                                HStack(spacing: 5) {
                                    Image(systemName: "sparkles")
                                        .font(.system(size: 11, weight: .semibold))
                                        .foregroundColor(palette.claudeCoral)
                                    Text(
                                        viewModel.equippedGuardianLevel != nil
                                            ? "已佩戴「\(displayed.editionName)」· 打开九品卡册"
                                            : "\(displayed.lightName) · 点击打开九品卡册"
                                    )
                                    .font(.system(size: 11.5, weight: .semibold))
                                    .foregroundColor(palette.labelColor)
                                    .lineLimit(1)
                                    Image(systemName: "chevron.right")
                                        .font(.system(size: 10, weight: .bold))
                                        .foregroundColor(palette.subtleLabelColor)
                                }
                                .padding(.horizontal, 12)
                                .frame(height: 30)
                                .background(Capsule().fill(palette.cardSurface))
                                .overlay(Capsule().strokeBorder(palette.cardBorder, lineWidth: 0.85))
                            }
                            .buttonStyle(.plain)

                            if !serialBound {
                                ShieldPillButton(
                                    title: viewModel.guardianSerialSyncing ? "同步中…" : "获取编号",
                                    icon: "arrow.triangle.2.circlepath",
                                    tone: .warn,
                                    palette: palette
                                ) {
                                    Task { await viewModel.refreshGuardianSerial() }
                                }
                            }
                        }
                    }

                    // 2. Interactive 9-Node Promotion Road
                    ShieldCard(palette: palette, padding: 16) {
                        MobileGuardianPromotionRoadView(
                            currentRank: resolved.rank,
                            power: resolved.power,
                            palette: palette,
                            onSelectRank: { level in
                                galleryInitialLevel = level
                                showGallery = true
                            },
                            onOpenGallery: {
                                galleryInitialLevel = displayed.level
                                showGallery = true
                            }
                        )
                    }

                    // 3. Weekly Local Protection Metrics
                    weeklyMetricsCard

                    // 4. Local Event Timeline
                    timelineCard

                    if !SharedWidgetSnapshotStore.isAppGroupSharedAvailable {
                        NetworkOnlyNoticeCard(
                            notice: SharedWidgetSnapshot.unsignedAppGroupNotice,
                            palette: palette
                        )
                    }
                    NetworkOnlyNoticeCard(
                        notice: "所有防护记录仅保存在本机私有目录，只记录事件类型与次数，不收集访问网址、对话内容或任何个人身份信息。",
                        palette: palette
                    )
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
            }
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationTitle("防护记录")
            .navigationBarTitleDisplayMode(.large)
            .toolbar {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    Button {
                        galleryInitialLevel = displayed.level
                        showGallery = true
                    } label: {
                        Image(systemName: "rectangle.stack")
                            .foregroundColor(palette.inkPrimary)
                    }
                    .accessibilityLabel("打开九品卡册")

                    Button {
                        Task { await viewModel.refreshEvents() }
                    } label: {
                        Image(systemName: "arrow.clockwise")
                            .foregroundColor(palette.inkPrimary)
                    }
                    .accessibilityLabel("刷新记录")
                }
            }
            .sheet(isPresented: $showGallery) {
                MobileGuardianGallerySheet(
                    currentRank: resolved.rank,
                    power: resolved.power,
                    serialText: viewModel.guardianSerial,
                    guardedDays: viewModel.eventsSummary.guarded_days,
                    equippedLevel: viewModel.equippedGuardianLevel,
                    initialLevel: galleryInitialLevel,
                    onEquipLevel: { level in
                        viewModel.equipGuardianCard(level)
                    }
                )
            }
        }
    }

    private var weeklyMetricsCard: some View {
        let s = viewModel.eventsSummary
        return ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Text("本周本地防护统计")
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    ShieldChip(text: "近 7 天", tone: .unknown, palette: palette)
                }

                LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                    metricCell(title: "主动守护拦截", value: "\(s.protections)", tone: .good)
                    metricCell(title: "0ms 闸门熔断", value: "\(s.gate_trips)", tone: s.gate_trips > 0 ? .warn : .good)
                    metricCell(title: "屏蔽遥测请求", value: "\(s.telemetry_blocked)", tone: .good)
                    metricCell(title: "泄露风险阻断", value: "\(s.leaks_blocked)", tone: s.leaks_blocked > 0 ? .warn : .good)
                }
            }
        }
    }

    private func metricCell(title: String, value: String, tone: MobileRiskTone) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(title)
                .font(ShieldMobileType.captionRegular)
                .foregroundColor(palette.labelColor)
                .lineLimit(1)
            Text(value)
                .font(ShieldMobileType.kpiMedium)
                .foregroundColor(palette.color(for: tone))
                .monospacedDigit()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 13)
        .padding(.vertical, 12)
        .background(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                .fill(palette.recessedTray)
        )
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.75)
        )
    }

    private var timelineCard: some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 8) {
                    Text("近期本地事件")
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    ShieldChip(text: "\(viewModel.events.count) 条", tone: .unknown, palette: palette)
                    Spacer()
                    Text("v\(viewModel.coreVersion)")
                        .font(ShieldMobileType.monoCaption)
                        .foregroundColor(palette.subtleLabelColor)
                }

                if viewModel.events.isEmpty {
                    VStack(spacing: 8) {
                        ZStack {
                            Circle()
                                .fill(palette.safeGreen.opacity(palette.isDark ? 0.16 : 0.10))
                                .frame(width: 44, height: 44)
                            Image(systemName: "checkmark.shield.fill")
                                .font(.system(size: 20, weight: .semibold))
                                .foregroundColor(palette.safeGreen)
                        }
                        Text("暂无异常拦截记录")
                            .font(ShieldMobileType.subheadSemibold)
                            .foregroundColor(palette.inkPrimary)
                        Text("执行纯净度体检、切换身份空间、触发 0ms 闸门或空间净尘后，防护事件会按时间沉淀于此。")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .multilineTextAlignment(.center)
                            .lineSpacing(2)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 18)
                } else {
                    ForEach(Array(viewModel.events.prefix(40))) { event in
                        eventRow(event)
                        if event.id != viewModel.events.prefix(40).last?.id {
                            Divider().background(palette.dividerColor)
                        }
                    }
                }
            }
        }
    }

    private func eventRow(_ event: ShieldEventModel) -> some View {
        let info = describeEvent(event)
        return HStack(alignment: .top, spacing: 11) {
            ZStack {
                Circle()
                    .fill(palette.color(for: info.tone).opacity(palette.isDark ? 0.18 : 0.12))
                    .frame(width: 28, height: 28)
                Image(systemName: info.icon)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(palette.color(for: info.tone))
            }

            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(info.title)
                        .font(ShieldMobileType.subheadSemibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                    Spacer()
                    Text(formatTimestamp(event.ts))
                        .font(ShieldMobileType.monoCaption)
                        .foregroundColor(palette.subtleLabelColor)
                        .monospacedDigit()
                }
                Text(info.subtitle)
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.vertical, 4)
    }

    private func describeEvent(_ event: ShieldEventModel) -> (title: String, subtitle: String, icon: String, tone: MobileRiskTone) {
        switch event.kind {
        case "gate_trip":
            return ("0ms 闸门触发拦截", "原因：\(event.detail.isEmpty ? "出口未复核或网络变动" : event.detail)", "bolt.shield.fill", .danger)
        case "gate_restore":
            return ("0ms 闸门恢复放行", "出口已复核通过", "checkmark.shield.fill", .good)
        case "leak_blocked":
            return ("拦截潜在直连泄露", "共阻断 \(event.count) 次异常连接", "hand.raised.fill", .warn)
        case "telemetry_blocked":
            return ("屏蔽遥测上报", "已拦截 \(event.count) 次遥测请求", "eye.slash.fill", .good)
        case "purity_change":
            return ("纯净度体检完成", event.detail.isEmpty ? "已完成一轮 4 源纯净度评估" : "评级变化：\(event.detail)", "waveform.path.ecg", .good)
        case "profile_switch":
            return ("切换身份空间", "已原子重置活跃通道并切换物理容器", "person.2.fill", .good)
        case "space_purify":
            return ("空间净尘完成", "已销毁旧容器并轮换全新 UUID", "sparkles", .good)
        default:
            return ("防护事件（\(event.kind)）", event.detail.isEmpty ? "次数：\(event.count)" : event.detail, "shield.fill", .unknown)
        }
    }

    private func formatTimestamp(_ ts: Int64) -> String {
        guard ts > 0 else { return "--" }
        let date = Date(timeIntervalSince1970: TimeInterval(ts))
        let formatter = DateFormatter()
        formatter.dateFormat = "MM-dd HH:mm"
        return formatter.string(from: date)
    }
}
