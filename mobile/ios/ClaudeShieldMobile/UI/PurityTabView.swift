import SwiftUI

public struct PurityTabView: View {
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
                    if let report = viewModel.auditReport {
                        overviewCard(report)
                        fourSourceFraudCard(report)
                        leakAndTimezoneCard(report)
                        riskFactorsCard(report)
                        NetworkOnlyNoticeCard(notice: report.network_only_notice, palette: palette)
                    } else {
                        ShieldCard(palette: palette, padding: 24) {
                            VStack(spacing: 14) {
                                ZStack {
                                    Circle()
                                        .fill(palette.claudeCoral.opacity(palette.isDark ? 0.18 : 0.12))
                                        .frame(width: 56, height: 56)
                                    Image(systemName: "waveform.path.ecg")
                                        .font(.system(size: 24, weight: .semibold))
                                        .foregroundColor(palette.claudeCoral)
                                }
                                Text("尚未运行纯净度体检")
                                    .font(ShieldMobileType.title3)
                                    .foregroundColor(palette.inkPrimary)
                                Text("将并行查询 4 源欺诈分、EDNS/ECS DNS 泄露、IPv6 暴露与系统时区对齐情况。")
                                    .font(ShieldMobileType.captionRegular)
                                    .foregroundColor(palette.labelColor)
                                    .multilineTextAlignment(.center)
                                    .lineSpacing(2)
                                ShieldPrimaryButton(
                                    title: viewModel.isAuditing ? "正在体检…" : "立即开始体检",
                                    icon: "waveform.path.ecg",
                                    loading: viewModel.isAuditing,
                                    palette: palette
                                ) {
                                    Task { await viewModel.runFullAudit() }
                                }
                                .padding(.top, 4)
                            }
                            .frame(maxWidth: .infinity)
                        }
                        NetworkOnlyNoticeCard(palette: palette)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
            }
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationTitle("纯净度体检")
            .navigationBarTitleDisplayMode(.large)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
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
                    .accessibilityLabel("重新体检")
                }
            }
        }
    }

    private func overviewCard(_ report: MobileAuditReport) -> some View {
        let level = report.riskLevel
        return ShieldCard(palette: palette, padding: 18, tintBorder: palette.color(for: level.tone).opacity(0.32)) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 16) {
                    PurityScoreRing(score: Int(report.purity_score), level: level, size: 92, palette: palette)
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 6) {
                            RiskGradeBadge(level: level, palette: palette)
                            if let lat = report.api_latency_ms {
                                ShieldChip(text: "\(lat) ms", icon: "bolt.fill", tone: lat < 600 ? .good : .warn, palette: palette)
                            }
                        }
                        Text(report.exit_ip)
                            .font(ShieldMobileType.monoHero)
                            .foregroundColor(palette.inkPrimary)
                            .lineLimit(1)
                            .minimumScaleFactor(0.78)
                        Text("\(report.country_code) · \(report.city) · \(report.asn)")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(1)
                        Text("检测时间 \(report.checked_at) · \(report.ip_type)")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(palette.subtleLabelColor)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }

                Text(report.risk_headline)
                    .font(ShieldMobileType.subheadRegular)
                    .foregroundColor(palette.inkPrimary)
                    .lineSpacing(2.5)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(
                        RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                            .fill(palette.recessedTray)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                            .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                    )
            }
        }
    }

    private func fourSourceFraudCard(_ report: MobileAuditReport) -> some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Text("4 源欺诈评分融合")
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    if let fused = report.combined_fraud_score {
                        let tone: MobileRiskTone = fused <= 25 ? .good : (fused <= 55 ? .warn : .danger)
                        ShieldChip(text: "综合风险 \(fused)/100", tone: tone, palette: palette)
                    } else {
                        ShieldChip(text: "情报未完全返回", tone: .unknown, palette: palette)
                    }
                }

                LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                    fraudSourceCell(title: "Scamalytics", weight: "权重 35%", score: report.scamalytics_score)
                    fraudSourceCell(title: "ProxyCheck", weight: "权重 25%", score: report.proxycheck_risk)
                    fraudSourceCell(title: "IPQuery", weight: "权重 20%", score: report.ipquery_risk)
                    fraudSourceCell(title: "IPPure", weight: "权重 20%", score: report.ippure_fraud_score)
                }
            }
        }
    }

    private func fraudSourceCell(title: String, weight: String, score: UInt64?) -> some View {
        let tone: MobileRiskTone = {
            guard let score else { return .unknown }
            if score <= 25 { return .good }
            if score <= 55 { return .warn }
            return .danger
        }()
        let progress = score.map { min(1.0, max(0.0, Double($0) / 100.0)) } ?? 0.0

        return VStack(alignment: .leading, spacing: 7) {
            HStack {
                Text(title)
                    .font(ShieldMobileType.captionSemibold)
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                Spacer(minLength: 4)
                Text(weight)
                    .font(.system(size: 10, weight: .medium))
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
            }
            Text(score.map { "\($0) / 100" } ?? "未返回")
                .font(ShieldMobileType.monoBody)
                .foregroundColor(palette.color(for: tone))
                .monospacedDigit()
            ShieldProgressBar(
                progress: progress,
                height: 4,
                tint: palette.color(for: tone),
                palette: palette
            )
        }
        .padding(12)
        .background(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                .fill(palette.recessedTray)
        )
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.75)
        )
    }

    private func leakAndTimezoneCard(_ report: MobileAuditReport) -> some View {
        let dnsTone: MobileRiskTone = report.dns_leak ? .danger : (report.dns_verified ? .good : .unknown)
        let dnsValue = report.dns_leak
            ? (report.dns_ecs_leak ? "发现 EDNS/ECS 泄露" : "发现 DNS 泄露")
            : (report.dns_verified ? (report.dns_geo ?? "未泄露（已验证）") : "未测出解析器（待确认）")

        let ipv6Tone: MobileRiskTone = {
            if report.ipv6_leak || report.ipv6_status == "exposed" { return .danger }
            if report.ipv6_status == "unreachable" { return .good }
            return .warn
        }()
        let ipv6Value: String = {
            if report.ipv6_leak || report.ipv6_status == "exposed" {
                return "暴露 \(report.ipv6_exposed_ip ?? "IPv6")"
            }
            if report.ipv6_status == "unreachable" {
                return "未检测到 IPv6 公网连通"
            }
            return "检测超时/未定论，请重试"
        }()

        let tzKnown = report.ip_timezone != nil && report.device_timezone != nil
        let tzTone: MobileRiskTone = tzKnown ? (report.timezone_aligned ? .good : .warn) : .unknown

        return ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                Text("泄露与时区对齐（如实报告）")
                    .font(ShieldMobileType.headline)
                    .foregroundColor(palette.inkPrimary)

                statusRow(title: "EDNS / ECS DNS", value: dnsValue, tone: dnsTone)
                Divider().background(palette.dividerColor)
                statusRow(title: "IPv6 旁路泄露", value: ipv6Value, tone: ipv6Tone)
                Divider().background(palette.dividerColor)

                // Side-by-side Timezone Alignment Tiles
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text("系统时区对齐")
                            .font(ShieldMobileType.subheadSemibold)
                            .foregroundColor(palette.inkPrimary)
                        Spacer()
                        ShieldChip(
                            text: !tzKnown ? "待确认" : (report.timezone_aligned ? "时区一致" : "时区不一致"),
                            icon: tzTone.iconName,
                            tone: tzTone,
                            palette: palette
                        )
                    }

                    HStack(spacing: 10) {
                        tzTile(title: "手机系统时区", value: report.device_timezone ?? "未知")
                        tzTile(title: "出口所在时区", value: report.ip_timezone ?? "未知")
                    }
                }

                if tzKnown && !report.timezone_aligned {
                    Text("提示：移动端浏览器不注入任何伪造时区的 JS 脚本（避免被 Cloudflare Turnstile 判为篡改）。如需严格对齐，请在 iOS 设置 → 通用 → 日期与时间中手动切换为出口时区。")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .lineSpacing(2)
                        .padding(11)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                .fill(palette.amberBannerBg)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                .strokeBorder(palette.amberBannerBorder, lineWidth: 0.85)
                        )
                }
            }
        }
    }

    private func tzTile(title: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(title)
                .font(.system(size: 11, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)
            Text(value)
                .font(ShieldMobileType.monoCaption)
                .foregroundColor(palette.inkPrimary)
                .lineLimit(1)
                .minimumScaleFactor(0.8)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .background(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                .fill(palette.recessedTray)
        )
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.75)
        )
    }

    private func statusRow(title: String, value: String, tone: MobileRiskTone) -> some View {
        HStack(alignment: .center, spacing: 10) {
            Text(title)
                .font(ShieldMobileType.subheadSemibold)
                .foregroundColor(palette.inkPrimary)
            Spacer()
            HStack(spacing: 5) {
                Image(systemName: tone.iconName)
                    .font(.system(size: 12, weight: .semibold))
                Text(value)
                    .font(ShieldMobileType.captionSemibold)
                    .multilineTextAlignment(.trailing)
                    .lineLimit(2)
            }
            .foregroundColor(palette.color(for: tone))
        }
    }

    private func riskFactorsCard(_ report: MobileAuditReport) -> some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 11) {
                HStack {
                    Text("明细诊断项")
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    ShieldChip(text: "\(report.factors.count) 项", tone: .unknown, palette: palette)
                }

                ForEach(report.factors) { factor in
                    HStack(alignment: .top, spacing: 10) {
                        Image(systemName: factor.tone.iconName)
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(palette.color(for: factor.tone))
                            .padding(.top, 2)
                        VStack(alignment: .leading, spacing: 3) {
                            HStack(spacing: 6) {
                                Text(factor.title)
                                    .font(ShieldMobileType.subheadSemibold)
                                    .foregroundColor(palette.inkPrimary)
                                    .lineLimit(1)
                                Spacer()
                                if factor.penalty != 0 {
                                    Text("\(factor.penalty) 分")
                                        .font(ShieldMobileType.monoCaption)
                                        .foregroundColor(palette.color(for: factor.tone))
                                }
                            }
                            Text(factor.detail)
                                .font(ShieldMobileType.captionRegular)
                                .foregroundColor(palette.labelColor)
                                .fixedSize(horizontal: false, vertical: true)
                                .lineSpacing(2)
                        }
                    }
                    .padding(12)
                    .background(
                        RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                            .fill(palette.recessedTray)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                            .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                    )
                }
            }
        }
    }
}
