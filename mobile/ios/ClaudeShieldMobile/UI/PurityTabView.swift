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
                        leakCard(report)
                        timezoneCard(report)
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
                                Text("还没有体检")
                                    .font(ShieldMobileType.title3)
                                    .foregroundColor(palette.inkPrimary)
                                Text("检查出口 IP 是否干净、有没有泄露")
                                    .font(ShieldMobileType.captionRegular)
                                    .foregroundColor(palette.labelColor)
                                    .multilineTextAlignment(.center)
                                    .lineSpacing(2)
                                ShieldPrimaryButton(
                                    title: viewModel.isAuditing ? "正在体检…" : "开始体检",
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
            .navigationTitle("纯净度")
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
        ShieldCard(palette: palette, padding: 18) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("风控评分")
                            .font(ShieldMobileType.title3)
                            .foregroundColor(palette.inkPrimary)
                        Text("越低越干净")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                    Spacer()
                    if let fused = report.combined_fraud_score {
                        ShieldChip(text: "综合 \(fused)", tone: fraudTone(fused), bold: true, palette: palette)
                    } else {
                        ShieldChip(text: "暂不可用", tone: .unknown, palette: palette)
                    }
                }
                LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                    fraudSourceCell(title: "Scamalytics", score: report.scamalytics_score)
                    fraudSourceCell(title: "ProxyCheck", score: report.proxycheck_risk)
                    fraudSourceCell(title: "IPQuery", score: report.ipquery_risk)
                    fraudSourceCell(title: "IPPure", score: report.ippure_fraud_score)
                }
            }
        }
    }

    private func fraudTone(_ score: UInt64) -> MobileRiskTone {
        score <= 25 ? .good : (score <= 55 ? .warn : .danger)
    }

    private func fraudSourceCell(title: String, score: UInt64?) -> some View {
        let tone: MobileRiskTone = score.map { fraudTone($0) } ?? .unknown
        return VStack(alignment: .leading, spacing: 8) {
            Text(title)
                .font(ShieldMobileType.captionSemibold)
                .foregroundColor(palette.labelColor)
                .lineLimit(1)
            HStack(alignment: .firstTextBaseline, spacing: 2) {
                Text(score.map { "\($0)" } ?? "—")
                    .font(ShieldMobileType.kpiMedium)
                    .foregroundColor(score == nil ? palette.subtleLabelColor : palette.color(for: tone))
                    .monospacedDigit()
                if score != nil {
                    Text("/100")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                }
            }
            ShieldProgressBar(
                progress: score.map { min(1.0, Double($0) / 100.0) } ?? 0,
                height: 4,
                tint: palette.color(for: tone),
                palette: palette
            )
        }
        .padding(14)
        .background(RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous).fill(palette.recessedTray))
    }

    private func leakCard(_ report: MobileAuditReport) -> some View {
        let dns: (String, String, MobileRiskTone) = {
            if report.dns_ecs_leak { return ("有泄露", "解析请求带出了真实位置", .danger) }
            if report.dns_leak { return ("有泄露", "解析走了本地网络", .danger) }
            if !report.dns_verified { return ("未完成", "没测完，开启代理后重试", .warn) }
            return ("安全", report.dns_geo ?? report.dns_ip ?? "解析在出口所在地完成", .good)
        }()
        let ipv6: (String, String, MobileRiskTone) = {
            if report.ipv6_leak || report.ipv6_status == "exposed" {
                return ("有泄露", report.ipv6_exposed_ip ?? "检测到 IPv6 直连", .danger)
            }
            if report.ipv6_status == "unreachable" { return ("安全", "没有 IPv6 直连", .good) }
            return ("未完成", "没测完，开启代理后重试", .warn)
        }()
        return ShieldCard(palette: palette, padding: 18) {
            VStack(alignment: .leading, spacing: 12) {
                Text("泄露检测")
                    .font(ShieldMobileType.title3)
                    .foregroundColor(palette.inkPrimary)
                leakRow(icon: "network", title: "DNS 解析", detail: dns.1, status: dns.0, tone: dns.2)
                Divider().background(palette.dividerColor)
                leakRow(icon: "6.circle", title: "IPv6 直连", detail: ipv6.1, status: ipv6.0, tone: ipv6.2)
            }
        }
    }

    private func leakRow(icon: String, title: String, detail: String, status: String, tone: MobileRiskTone) -> some View {
        HStack(spacing: 12) {
            ZStack {
                Circle().fill(palette.color(for: tone).opacity(palette.isDark ? 0.2 : 0.12)).frame(width: 36, height: 36)
                Image(systemName: icon)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(palette.color(for: tone))
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(ShieldMobileType.bodyMedium)
                    .foregroundColor(palette.inkPrimary)
                Text(detail)
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            Spacer(minLength: 8)
            ShieldChip(text: status, tone: tone, palette: palette)
        }
    }

    private func timezoneCard(_ report: MobileAuditReport) -> some View {
        let aligned = report.timezone_aligned
        return ShieldCard(palette: palette, padding: 18) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 8) {
                    Image(systemName: "clock")
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundColor(aligned ? palette.safeGreen : palette.warnAmber)
                    Text("时区")
                        .font(ShieldMobileType.title3)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    ShieldChip(text: aligned ? "一致" : "不一致", tone: aligned ? .good : .warn, palette: palette)
                }
                HStack(spacing: 0) {
                    tzTile(title: "手机", value: timezoneCity(report.device_timezone))
                    Rectangle().fill(palette.dividerColor).frame(width: 1, height: 34)
                    tzTile(title: "出口", value: timezoneCity(report.ip_timezone))
                }
                .padding(.vertical, 14)
                .background(RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous).fill(palette.recessedTray))
                if !aligned {
                    Text("想完全一致，可在系统设置里把时区改成出口所在地。我们不会伪造时区。")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    private func tzTile(title: String, value: String) -> some View {
        VStack(spacing: 4) {
            Text(title)
                .font(ShieldMobileType.captionRegular)
                .foregroundColor(palette.subtleLabelColor)
            Text(value)
                .font(ShieldMobileType.headline)
                .foregroundColor(palette.inkPrimary)
                .lineLimit(1)
                .minimumScaleFactor(0.75)
        }
        .frame(maxWidth: .infinity)
    }

    private func riskFactorsCard(_ report: MobileAuditReport) -> some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 11) {
                HStack {
                    Text("详细说明")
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

/// "Asia/Shanghai" → "上海" (mirrors Android `timezoneCity`).
func timezoneCity(_ tz: String?) -> String {
    let raw = tz?.trimmingCharacters(in: .whitespaces) ?? ""
    guard !raw.isEmpty else { return "未知" }
    let city = raw.components(separatedBy: "/").last ?? raw
    return tzCityCN[city] ?? city.replacingOccurrences(of: "_", with: " ")
}

private let tzCityCN: [String: String] = [
    "Shanghai": "上海", "Chongqing": "重庆", "Hong_Kong": "香港", "Taipei": "台北", "Macau": "澳门",
    "Tokyo": "东京", "Seoul": "首尔", "Singapore": "新加坡", "Kuala_Lumpur": "吉隆坡", "Bangkok": "曼谷",
    "Los_Angeles": "洛杉矶", "New_York": "纽约", "Chicago": "芝加哥", "Denver": "丹佛", "Phoenix": "菲尼克斯",
    "Anchorage": "安克雷奇", "Honolulu": "檀香山", "Toronto": "多伦多", "Vancouver": "温哥华",
    "London": "伦敦", "Paris": "巴黎", "Berlin": "柏林", "Amsterdam": "阿姆斯特丹", "Frankfurt": "法兰克福",
    "Sydney": "悉尼", "Melbourne": "墨尔本", "Auckland": "奥克兰",
]
