import SwiftUI

public struct RadarTabView: View {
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
                    if let banner = viewModel.bannerMessage {
                        HStack(spacing: 10) {
                            Image(systemName: viewModel.bannerTone.iconName)
                                .foregroundColor(palette.color(for: viewModel.bannerTone))
                            Text(banner)
                                .font(ShieldMobileType.captionRegular)
                                .foregroundColor(palette.inkPrimary)
                                .fixedSize(horizontal: false, vertical: true)
                            Spacer()
                            Button {
                                viewModel.bannerMessage = nil
                            } label: {
                                Image(systemName: "xmark")
                                    .font(.system(size: 11, weight: .bold))
                                    .foregroundColor(palette.subtleLabelColor)
                            }
                        }
                        .padding(12)
                        .background(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                                .fill(palette.cardSurface)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                                .strokeBorder(palette.color(for: viewModel.bannerTone).opacity(0.35), lineWidth: 1)
                        )
                    }

                    heroStatusCard
                    aegisLaunchCTA
                    quickSpaceBar
                    shortcutsGuideCard
                    if !SharedWidgetSnapshotStore.isAppGroupSharedAvailable {
                        NetworkOnlyNoticeCard(
                            notice: SharedWidgetSnapshot.unsignedAppGroupNotice,
                            palette: palette
                        )
                    }
                    NetworkOnlyNoticeCard(palette: palette)
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
            }
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationTitle("安全雷达")
            .navigationBarTitleDisplayMode(.large)
            .toolbar {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    Button {
                        viewModel.isPresentingQRScanner = true
                    } label: {
                        Image(systemName: "qrcode.viewfinder")
                            .foregroundColor(palette.inkPrimary)
                    }
                    .accessibilityLabel("扫码协同")

                    Button {
                        Task { await viewModel.runFullAudit() }
                    } label: {
                        if viewModel.isAuditing {
                            ProgressView()
                        } else {
                            Image(systemName: "arrow.clockwise")
                                .foregroundColor(palette.inkPrimary)
                        }
                    }
                    .disabled(viewModel.isAuditing)
                    .accessibilityLabel("一键体检")
                }
            }
        }
    }

    private var heroStatusCard: some View {
        let report = viewModel.auditReport
        let level = report?.riskLevel ?? MobileRiskScale.unknownLevel
        let score = report.map { Int($0.purity_score) }

        return ShieldCard(palette: palette, padding: 18, tintBorder: palette.color(for: level.tone).opacity(0.30)) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .center, spacing: 14) {
                    PurityScoreRing(score: score, level: level, size: 84, palette: palette)
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 6) {
                            RiskGradeBadge(level: level, palette: palette)
                            if let lat = report?.api_latency_ms {
                                ShieldChip(text: "\(lat) ms", icon: "bolt.fill", tone: lat < 600 ? .good : .warn, palette: palette)
                            }
                        }
                        Text(report?.exit_ip ?? "等待检测出口 IP")
                            .font(ShieldMobileType.monoHero)
                            .foregroundColor(palette.inkPrimary)
                            .lineLimit(1)
                            .minimumScaleFactor(0.8)
                        Text(heroGeoSubtitle(report))
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(2)
                    }
                    Spacer(minLength: 0)
                }

                Divider().background(palette.dividerColor)

                HStack {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("0ms 本地安全闸门")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                        HStack(spacing: 6) {
                            Circle()
                                .fill(palette.color(for: viewModel.gateStatus.statusTone))
                                .frame(width: 8, height: 8)
                            Text(viewModel.gateStatus.displayLabel)
                                .font(ShieldMobileType.subheadSemibold)
                                .foregroundColor(palette.inkPrimary)
                        }
                    }
                    Spacer()
                    if viewModel.gateStatus.isOpen {
                        Button("立即冻结") {
                            Task { await viewModel.freezeGateManually() }
                        }
                        .font(ShieldMobileType.captionSemibold)
                        .foregroundColor(palette.warnAmber)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .background(Capsule().fill(palette.warnAmber.opacity(0.14)))
                    } else {
                        Button("核验并放行") {
                            Task { await viewModel.runFullAudit() }
                        }
                        .font(ShieldMobileType.captionSemibold)
                        .foregroundColor(palette.safeGreen)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .background(Capsule().fill(palette.safeGreen.opacity(0.14)))
                    }
                }

                HStack(spacing: 8) {
                    Image(systemName: viewModel.networkPath.hasVPNInterface ? "network.badge.shield.half.filled" : "wifi.exclamationmark")
                        .font(.system(size: 13))
                        .foregroundColor(viewModel.networkPath.hasVPNInterface ? palette.safeGreen : palette.warnAmber)
                    Text(viewModel.networkPath.summaryLabel)
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                    Spacer()
                    if !viewModel.notificationsEnabled {
                        Button("开启切网预警") {
                            Task { await viewModel.requestNotificationPermission() }
                        }
                        .font(ShieldMobileType.captionSemibold)
                        .foregroundColor(palette.claudeCoral)
                    }
                }
            }
        }
    }

    private var aegisLaunchCTA: some View {
        Button {
            Task { await viewModel.openAegisBrowser() }
        } label: {
            HStack(spacing: 14) {
                AegisEmblemBadge(size: 46)
                VStack(alignment: .leading, spacing: 3) {
                    Text("打开 Aegis 安全浏览器")
                        .font(ShieldMobileType.title3)
                        .foregroundColor(palette.primaryCTAForeground)
                    Text("物理隔离多空间容器 · 强制走 0ms 本地闸门防 QUIC 泄露")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.primaryCTAForeground.opacity(0.82))
                        .lineLimit(1)
                }
                Spacer()
                if viewModel.isCheckingGate {
                    ProgressView().tint(palette.primaryCTAForeground)
                } else {
                    Image(systemName: "arrow.up.right.circle.fill")
                        .font(.system(size: 24))
                        .foregroundColor(palette.primaryCTAForeground)
                }
            }
            .padding(16)
            .frame(maxWidth: .infinity)
            .background(
                RoundedRectangle(cornerRadius: ShieldMobileRadius.card, style: .continuous)
                    .fill(palette.primaryCTAFill)
            )
            .shadow(color: palette.cardShadow, radius: 10, y: 4)
        }
        .disabled(viewModel.isCheckingGate)
    }

    private var quickSpaceBar: some View {
        ShieldCard(palette: palette, padding: 14) {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text("快速切换身份空间")
                        .font(ShieldMobileType.subheadSemibold)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    Button("管理空间") {
                        viewModel.selectedTab = .spaces
                    }
                    .font(ShieldMobileType.captionSemibold)
                    .foregroundColor(palette.claudeCoral)
                }

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(viewModel.spacesSnapshot.spaces) { space in
                            let isActive = space.id == viewModel.activeSpace?.id
                            Button {
                                guard !isActive else { return }
                                Task { await viewModel.switchSpace(to: space) }
                            } label: {
                                HStack(spacing: 6) {
                                    Circle()
                                        .fill(palette.spaceColor(space.color))
                                        .frame(width: 8, height: 8)
                                    Text(space.name)
                                        .font(ShieldMobileType.captionSemibold)
                                        .foregroundColor(isActive ? palette.inkPrimary : palette.labelColor)
                                }
                                .padding(.horizontal, 12)
                                .padding(.vertical, 8)
                                .background(
                                    Capsule().fill(isActive ? palette.recessedTray : Color.clear)
                                )
                                .overlay(
                                    Capsule().strokeBorder(
                                        isActive ? palette.spaceColor(space.color).opacity(0.65) : palette.cardBorder,
                                        lineWidth: isActive ? 1.2 : 0.8
                                    )
                                )
                            }
                        }
                    }
                }
            }
        }
    }

    private var shortcutsGuideCard: some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Image(systemName: "bolt.shield.fill")
                        .foregroundColor(palette.claudeCoral)
                    Text("官方 Claude App 出行前快捷门禁")
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                }
                Text("推荐将「Claude 出行前门禁体检」添加到主屏幕作为「先检后开快捷入口」：先核验系统 VPN 与出口 IP，通过后再打开官方 Claude App。若使用 iOS 快捷指令「打开 App 时」自动化，因系统并行拉起应用，该自动化仅作即时预警提醒，无法在系统层阻断首包。")
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .lineSpacing(2.5)
                VStack(alignment: .leading, spacing: 4) {
                    Text("推荐用法（先检后开快捷入口）：快捷指令 App → 新建快捷指令 → 添加「Claude 出行前门禁体检」→ 添加「如果」判断检测结果为真 → 仅在通过时「打开 App：Claude」→ 添加到主屏幕。")
                        .font(ShieldMobileType.captionSemibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineSpacing(2)
                    Text("辅助预警（打开 App 时自动化）：自动化 → 新建个人自动化 → 「App：Claude 打开时」→ 运行「Claude 出行前门禁体检」→ 开启「立即运行」。")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .lineSpacing(2)
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(palette.recessedTray)
                )
            }
        }
    }

    private func heroGeoSubtitle(_ report: MobileAuditReport?) -> String {
        guard let report else { return "点击右上角刷新执行 4 源纯净度与泄露检测" }
        if report.grade == "?" {
            return report.risk_headline
        }
        let loc = [report.country_code, report.city].filter { !$0.isEmpty && $0 != "Unknown" }.joined(separator: " · ")
        return "\(loc) · \(report.ip_type) · \(report.isp)"
    }
}
