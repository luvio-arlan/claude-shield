import SwiftUI

public struct EventsTabView: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    @Environment(\.colorScheme) private var colorScheme

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    public init(viewModel: ShieldMobileViewModel) {
        self.viewModel = viewModel
    }

    public var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 14) {
                    GuardianPassCard(summary: viewModel.eventsSummary, palette: palette)
                    weeklyMetricsCard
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
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        Task { await viewModel.refreshEvents() }
                    } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                }
            }
        }
    }

    private var weeklyMetricsCard: some View {
        let s = viewModel.eventsSummary
        return ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                Text("本周本地防护统计")
                    .font(ShieldMobileType.headline)
                    .foregroundColor(palette.inkPrimary)

                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 10) {
                    metricCell(title: "本周主动拦截", value: "\(s.protections)", tone: .good)
                    metricCell(title: "0ms 闸门熔断", value: "\(s.gate_trips)", tone: s.gate_trips > 0 ? .warn : .good)
                    metricCell(title: "阻断遥测请求", value: "\(s.telemetry_blocked)", tone: .good)
                    metricCell(title: "泄露拦截次数", value: "\(s.leaks_blocked)", tone: s.leaks_blocked > 0 ? .warn : .good)
                }
            }
        }
    }

    private func metricCell(title: String, value: String, tone: MobileRiskTone) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title)
                .font(ShieldMobileType.captionRegular)
                .foregroundColor(palette.labelColor)
            Text(value)
                .font(ShieldMobileType.kpiMedium)
                .foregroundColor(palette.color(for: tone))
                .monospacedDigit()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(12)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(palette.recessedTray)
        )
    }

    private var timelineCard: some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Text("近期事件时间线")
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    Text("核心 v\(viewModel.coreVersion)")
                        .font(ShieldMobileType.monoCaption)
                        .foregroundColor(palette.subtleLabelColor)
                }

                if viewModel.events.isEmpty {
                    VStack(spacing: 8) {
                        Image(systemName: "checkmark.shield")
                            .font(.system(size: 26))
                            .foregroundColor(palette.safeGreen)
                        Text("暂无风险拦截记录")
                            .font(ShieldMobileType.subheadSemibold)
                            .foregroundColor(palette.inkPrimary)
                        Text("执行纯净度体检、切换身份空间或触发 0ms 闸门保护后，记录会自动出现在这里。")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .multilineTextAlignment(.center)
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
        return HStack(alignment: .top, spacing: 10) {
            Image(systemName: info.icon)
                .font(.system(size: 14, weight: .semibold))
                .foregroundColor(palette.color(for: info.tone))
                .frame(width: 24, height: 24)
                .background(Circle().fill(palette.color(for: info.tone).opacity(0.14)))

            VStack(alignment: .leading, spacing: 3) {
                HStack {
                    Text(info.title)
                        .font(ShieldMobileType.subheadSemibold)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    Text(formatTimestamp(event.ts))
                        .font(ShieldMobileType.monoCaption)
                        .foregroundColor(palette.subtleLabelColor)
                }
                Text(info.subtitle)
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.labelColor)
            }
        }
        .padding(.vertical, 3)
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
