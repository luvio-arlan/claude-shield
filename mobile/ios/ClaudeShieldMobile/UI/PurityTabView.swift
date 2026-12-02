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
                            VStack(spacing: 12) {
                                Image(systemName: "waveform.path.ecg")
                                    .font(.system(size: 32))
                                    .foregroundColor(palette.claudeCoral)
                                Text("尚未运行纯净度体检")
                                    .font(ShieldMobileType.headline)
                                    .foregroundColor(palette.inkPrimary)
                                Text("将并行查询 4 源欺诈分、EDNS/ECS DNS 泄露、IPv6 暴露与系统时区对齐情况。")
                                    .font(ShieldMobileType.captionRegular)
                                    .foregroundColor(palette.labelColor)
                                    .multilineTextAlignment(.center)
                                Button("立即开始体检") {
                                    Task { await viewModel.runFullAudit() }
                                }
                                .font(ShieldMobileType.subheadSemibold)
                                .foregroundColor(palette.primaryCTAForeground)
                                .padding(.horizontal, 18)
                                .padding(.vertical, 10)
                                .background(
                                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                        .fill(palette.primaryCTAFill)
                                )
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
                            Label("重新体检", systemImage: "arrow.clockwise")
                        }
                    }
                    .disabled(viewModel.isAuditing)
                }
            }
        }
    }

    private func overviewCard(_ report: MobileAuditReport) -> some View {
        let level = report.riskLevel
        return ShieldCard(palette: palette, padding: 18, tintBorder: palette.color(for: level.tone).opacity(0.32)) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 16) {
                    PurityScoreRing(score: Int(report.purity_score), level: level, size: 88, palette: palette)
                    VStack(alignment: .leading, spacing: 6) {
                        RiskGradeBadge(level: level, palette: palette)
                        Text(report.exit_ip)
                            .font(ShieldMobileType.monoHero)
                            .foregroundColor(palette.inkPrimary)
                        Text("\(report.country_code) · \(report.city) · \(report.asn)")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                        Text("检测时间：\(report.checked_at)")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                    Spacer(minLength: 0)
                }

                Text(report.risk_headline)
                    .font(ShieldMobileType.subheadRegular)
                    .foregroundColor(palette.inkPrimary)
                    .lineSpacing(2.5)
                    .padding(11)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(palette.recessedTray)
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

                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 10) {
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
        return VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(title)
                    .font(ShieldMobileType.captionSemibold)
                    .foregroundColor(palette.inkPrimary)
                Spacer()
                Text(weight)
                    .font(.system(size: 10.5))
                    .foregroundColor(palette.subtleLabelColor)
            }
            Text(score.map { "\($0) / 100" } ?? "未返回")
                .font(ShieldMobileType.monoBody)
                .foregroundColor(palette.color(for: tone))
        }
        .padding(11)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(palette.recessedTray)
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
        let tzValue: String = {
            if !tzKnown { return "出口或本机时区未知（待确认）" }
            if report.timezone_aligned { return "一致：\(report.device_timezone ?? "")" }
            return "本机 \(report.device_timezone ?? "-") ≠ 出口 \(report.ip_timezone ?? "-")"
        }()

        return ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                Text("泄露与时区对齐（如实报告）")
                    .font(ShieldMobileType.headline)
                    .foregroundColor(palette.inkPrimary)

                statusRow(title: "EDNS / ECS DNS", value: dnsValue, tone: dnsTone)
                Divider().background(palette.dividerColor)
                statusRow(title: "IPv6 旁路泄露", value: ipv6Value, tone: ipv6Tone)
                Divider().background(palette.dividerColor)
                statusRow(title: "系统时区对齐", value: tzValue, tone: tzTone)

                if tzKnown && !report.timezone_aligned {
                    Text("提示：移动端浏览器不注入任何伪造时区的 JS 脚本（避免被 Cloudflare Turnstile 判为篡改）。如需严格对齐，请在 iOS 设置 → 通用 → 日期与时间中手动切换为出口时区。")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .lineSpacing(2)
                }
            }
        }
    }

    private func statusRow(title: String, value: String, tone: MobileRiskTone) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Text(title)
                .font(ShieldMobileType.subheadSemibold)
                .foregroundColor(palette.inkPrimary)
            Spacer()
            HStack(spacing: 5) {
                Image(systemName: tone.iconName)
                    .font(.system(size: 12))
                Text(value)
                    .font(ShieldMobileType.captionSemibold)
                    .multilineTextAlignment(.trailing)
            }
            .foregroundColor(palette.color(for: tone))
        }
    }

    private func riskFactorsCard(_ report: MobileAuditReport) -> some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 10) {
                Text("明细诊断项（\(report.factors.count) 项）")
                    .font(ShieldMobileType.headline)
                    .foregroundColor(palette.inkPrimary)

                ForEach(report.factors) { factor in
                    HStack(alignment: .top, spacing: 10) {
                        Image(systemName: factor.tone.iconName)
                            .foregroundColor(palette.color(for: factor.tone))
                            .padding(.top, 2)
                        VStack(alignment: .leading, spacing: 3) {
                            HStack {
                                Text(factor.title)
                                    .font(ShieldMobileType.subheadSemibold)
                                    .foregroundColor(palette.inkPrimary)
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
                        }
                    }
                    .padding(10)
                    .background(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(palette.recessedTray)
                    )
                }
            }
        }
    }
}
