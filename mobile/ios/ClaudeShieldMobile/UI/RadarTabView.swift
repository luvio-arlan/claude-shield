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
                        bannerToast(banner)
                    }

                    heroStatusCard
                    aegisActionDeck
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

    private func bannerToast(_ banner: String) -> some View {
        let toneColor = palette.color(for: viewModel.bannerTone)
        return HStack(spacing: 10) {
            Image(systemName: viewModel.bannerTone.iconName)
                .font(.system(size: 15, weight: .semibold))
                .foregroundColor(toneColor)
            Text(banner)
                .font(ShieldMobileType.captionRegular)
                .foregroundColor(palette.inkPrimary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 4)
            Button {
                withAnimation(ShieldMobileMotion.easeOut) {
                    viewModel.bannerMessage = nil
                }
            } label: {
                Image(systemName: "xmark")
                    .font(.system(size: 11, weight: .bold))
                    .foregroundColor(palette.subtleLabelColor)
                    .frame(width: 24, height: 24)
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .background(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                .fill(palette.cardSurface)
        )
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                .strokeBorder(toneColor.opacity(0.35), lineWidth: 1)
        )
    }

    private var heroStatusCard: some View {
        let report = viewModel.auditReport
        let level = report?.riskLevel ?? MobileRiskScale.unknownLevel
        let score = report.map { Int($0.purity_score) }

        return ShieldCard(palette: palette, padding: 18, tintBorder: palette.color(for: level.tone).opacity(0.30)) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .center, spacing: 16) {
                    PurityScoreRing(score: score, level: level, size: 88, palette: palette)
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
                            .minimumScaleFactor(0.78)
                        Text(heroGeoSubtitle(report))
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(2)
                    }
                    Spacer(minLength: 0)
                }

                // 0ms Local Safety Gate Strip
                HStack(spacing: 10) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("0ms 本地安全闸门")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(palette.subtleLabelColor)
                        HStack(spacing: 6) {
                            Circle()
                                .fill(palette.color(for: viewModel.gateStatus.statusTone))
                                .frame(width: 8, height: 8)
                            Text(viewModel.gateStatus.displayLabel)
                                .font(ShieldMobileType.subheadSemibold)
                                .foregroundColor(palette.inkPrimary)
                                .lineLimit(1)
                        }
                    }
                    Spacer(minLength: 6)
                    if viewModel.gateStatus.isOpen {
                        ShieldPillButton(title: "立即冻结", icon: "snowflake", tone: .warn, palette: palette) {
                            Task { await viewModel.freezeGateManually() }
                        }
                    } else {
                        ShieldPillButton(title: "核验放行", icon: "checkmark.shield", tone: .good, palette: palette) {
                            Task { await viewModel.runFullAudit() }
                        }
                    }
                }
                .padding(.horizontal, 13)
                .padding(.vertical, 11)
                .background(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .fill(palette.recessedTray)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                )

                // VPN Interface Status Row
                HStack(spacing: 8) {
                    Image(systemName: viewModel.networkPath.hasVPNInterface ? "network.badge.shield.half.filled" : "wifi.exclamationmark")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(viewModel.networkPath.hasVPNInterface ? palette.safeGreen : palette.warnAmber)
                    Text(viewModel.networkPath.summaryLabel)
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .lineLimit(1)
                    Spacer()
                    if !viewModel.notificationsEnabled {
                        ShieldPillButton(title: "开启预警", icon: "bell.badge", palette: palette) {
                            Task { await viewModel.requestNotificationPermission() }
                        }
                    }
                }
            }
        }
    }

    private var aegisActionDeck: some View {
        VStack(spacing: 10) {
            Button {
                Task { await viewModel.openAegisBrowser() }
            } label: {
                HStack(spacing: 14) {
                    AegisEmblemBadge(size: 46)
                    VStack(alignment: .leading, spacing: 3) {
                        Text("打开 Aegis 安全浏览器")
                            .font(ShieldMobileType.title3)
                            .foregroundColor(palette.primaryCTAForeground)
                            .lineLimit(1)
                        Text("独立隔离容器 · 强制走 0ms 安全闸门")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.primaryCTAForeground.opacity(0.80))
                            .lineLimit(1)
                    }
                    Spacer(minLength: 4)
                    if viewModel.isCheckingGate {
                        ProgressView().tint(palette.primaryCTAForeground)
                    } else {
                        Image(systemName: "arrow.up.right.circle.fill")
                            .font(.system(size: 24))
                            .foregroundColor(palette.primaryCTAForeground)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 15)
                .frame(maxWidth: .infinity)
                .background(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.card, style: .continuous)
                        .fill(palette.primaryCTAFill)
                )
            }
            .buttonStyle(.plain)
            .disabled(viewModel.isCheckingGate)

            // Equal-width single-line secondary quick actions
            HStack(spacing: 10) {
                ShieldSecondaryButton(
                    title: viewModel.isAuditing ? "正在体检…" : "一键体检",
                    icon: "waveform.path.ecg",
                    height: 44,
                    palette: palette
                ) {
                    Task { await viewModel.runFullAudit() }
                }
                .disabled(viewModel.isAuditing)

                ShieldSecondaryButton(
                    title: "扫码体检协同",
                    icon: "qrcode.viewfinder",
                    height: 44,
                    tint: palette.claudeCoral,
                    borderColor: palette.accentPillBorder,
                    palette: palette
                ) {
                    viewModel.isPresentingQRScanner = true
                }
            }
        }
    }

    private var quickSpaceBar: some View {
        ShieldCard(palette: palette, padding: 15) {
            VStack(alignment: .leading, spacing: 11) {
                HStack {
                    Text("快速切换身份空间")
                        .font(ShieldMobileType.subheadSemibold)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    ShieldPillButton(title: "管理空间", trailingIcon: "chevron.right", palette: palette) {
                        viewModel.selectedTab = .spaces
                    }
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
                                        .lineLimit(1)
                                }
                                .padding(.horizontal, 13)
                                .frame(height: 34)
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
                            .buttonStyle(.plain)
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
                VStack(alignment: .leading, spacing: 6) {
                    Text("推荐用法（先检后开）：快捷指令 App → 新建快捷指令 → 添加「Claude 出行前门禁体检」→ 添加「如果」判断通过 → 仅在通过时「打开 App：Claude」→ 添加到主屏幕。")
                        .font(ShieldMobileType.captionSemibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineSpacing(2)
                    Text("辅助预警（打开时自动化）：自动化 → 新建个人自动化 → 「App：Claude 打开时」→ 运行「Claude 出行前门禁体检」→ 开启「立即运行」。")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .lineSpacing(2)
                }
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .fill(palette.recessedTray)
                )
            }
        }
    }

    private func heroGeoSubtitle(_ report: MobileAuditReport?) -> String {
        guard let report else { return "点按「一键体检」执行 4 源纯净度与泄露检测" }
        if report.grade == "?" {
            return report.risk_headline
        }
        let loc = [report.country_code, report.city].filter { !$0.isEmpty && $0 != "Unknown" }.joined(separator: " · ")
        return "\(loc) · \(report.ip_type) · \(report.isp)"
    }
}
