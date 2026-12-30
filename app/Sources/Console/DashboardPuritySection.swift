import SwiftUI

// MARK: - Studio Console Section 2: 纯净度体检

extension ShieldDashboardView {
    func puritySectionContent(wide: Bool) -> some View {
        let fourCols = Array(repeating: GridItem(.flexible(), spacing: 12), count: wide ? 4 : 2)
        return VStack(alignment: .leading, spacing: 16) {
            if let p = vm.purity {
                let isStaleExit = !vm.snapshot.expected_ip.isEmpty
                    && vm.snapshot.expected_ip != "检测中..."
                    && vm.snapshot.expected_ip != "未配置"
                    && p.exit_ip != vm.snapshot.expected_ip
                if isStaleExit {
                    HStack(spacing: 10) {
                        Image(systemName: "clock.arrow.circlepath")
                            .font(.system(size: 13.5, weight: .semibold))
                            .foregroundColor(warnAmber)
                        Text("当前展示的是旧出口 \(p.exit_ip) 的历史体检记录，点击「重新体检」即可更新当前出口数据。")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(inkPrimary)
                            .lineLimit(2)
                        Spacer(minLength: 8)
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.amberBannerBg))
                    .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.amberBannerBorder, lineWidth: 0.8))
                } else if let votedTZ = p.ip_timezone, !votedTZ.isEmpty, !p.timezone_aligned,
                          p.exit_ip == vm.snapshot.expected_ip {
                    let hasLiveSession = vm.snapshot.anyClaudeRunning || vm.aegisStatus?.running == true
                    HStack(spacing: 10) {
                        Image(systemName: "clock.badge.exclamationmark")
                            .font(.system(size: 13.5, weight: .semibold))
                            .foregroundColor(warnAmber)
                        Text("出口 IP 未变，多源核验时区为 \(votedTZ)（当前配置 \(p.target_timezone)）\(hasLiveSession ? "；对齐后重启运行中的会话生效。" : "。")")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(inkPrimary)
                            .lineLimit(2)
                        Spacer(minLength: 8)
                        ShieldSecondaryButton(
                            title: "一键对齐时区",
                            icon: "clock.arrow.2.circlepath",
                            isLoading: vm.isMutatingProfile,
                            height: 28,
                            palette: palette
                        ) {
                            vm.alignActiveProfileTimezone(to: votedTZ)
                        }
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.amberBannerBg))
                    .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.amberBannerBorder, lineWidth: 0.8))
                }
                HStack(alignment: .center, spacing: 22) {
                    ShieldScoreRing(score: p.purity_score, level: p.riskLevel, size: 96, palette: palette)

                    VStack(alignment: .leading, spacing: 9) {
                        ShieldRiskBadge(level: p.riskLevel, palette: palette)
                        Text(p.risk_headline.flatMap { $0.isEmpty ? nil : $0 } ?? p.verdict)
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(inkPrimary)
                            .lineSpacing(2)
                            .lineLimit(2)
                            .fixedSize(horizontal: false, vertical: true)
                        purityIdentityTags(p)
                        Text([p.exit_ip, p.asn, p.isp].filter { !$0.isEmpty && $0 != "-" }.joined(separator: "  ·  "))
                            .font(ShieldType.monoCaption)
                            .foregroundColor(subtleLabelColor)
                            .lineLimit(1)
                            .truncationMode(.middle)
                            .textSelection(.enabled)
                    }

                    Spacer(minLength: 12)

                    VStack(spacing: 8) {
                        ShieldPrimaryButton(
                            title: vm.isAuditing ? "体检中…" : "重新体检",
                            icon: "sparkle.magnifyingglass",
                            isLoading: vm.isAuditing,
                            fullWidth: true,
                            palette: palette
                        ) {
                            vm.runFullCheckup()
                        }
                        ShieldSecondaryButton(title: "给手机体检", icon: "iphone.gen3", fullWidth: true, palette: palette) {
                            withAnimation(ShieldMotion.modalEase) { phoneCheckOpen.value = true }
                        }
                        .help("在手机上扫码，检查手机出口是否与 Mac 一致、有没有泄露")
                    }
                    .frame(width: 150)
                }
                .padding(22)
                .shieldGlassCard(radius: ShieldRadius.card, palette: palette)

                LazyVGrid(columns: fourCols, spacing: 12) {
                    dashboardLeakCard(title: "Claude 连通", value: p.claude_edge_match ? (p.claude_colo ?? "一致") : "异常", tone: p.claude_edge_match ? .safe : .danger)
                    dashboardLeakCard(title: "DNS 通道", value: p.dnsStatus.dashboardLabel, tone: p.dnsStatus.tone)
                    dashboardLeakCard(title: "IPv6 隔离", value: p.ipv6_leak ? "检测到泄露" : "已封闭", tone: p.ipv6_leak ? .danger : .safe)
                    dashboardLeakCard(title: "时区对齐", value: p.ip_timezone == nil ? "待确认" : (p.timezone_aligned ? "一致" : "存在偏移"), tone: p.ip_timezone == nil ? .warn : (p.timezone_aligned ? .safe : .warn))
                }

                // BoardUI BarListCard: Multi-source Fraud Engine Breakdown (Symmetric Huber Fusion)
                ShieldBarListCard(
                    title: "风控评分明细",
                    subtitle: p.combined_fraud_score.map { score in
                        let n = [p.scamalytics_score, p.proxycheck_risk, p.ipquery_risk, p.ippure_fraud_score].compactMap { $0 }.count
                        return "综合评分 \(score) / 100 · \(n)/4 家已返回"
                    } ?? "风控数据源暂未返回",
                    entries: [
                        // Same weights as `purity_intel::fuse_fraud_scores` (garden-guard FRAUD_WEIGHT_LABELS).
                        .init(id: "scamalytics", name: "Scamalytics", weightLabel: "权重 34%", score: p.scamalytics_score),
                        .init(id: "proxycheck", name: "ProxyCheck", weightLabel: "权重 30%", score: p.proxycheck_risk),
                        .init(id: "ipquery", name: "IPQuery", weightLabel: "权重 21%", score: p.ipquery_risk),
                        .init(id: "ippure", name: "IPPure", weightLabel: "权重 15%", score: p.ippure_fraud_score)
                    ],
                    palette: palette
                )

                // Filterable Audit Factors Ledger
                let warnCount = p.factors.filter { $0.severity != "good" }.count
                let passCount = p.factors.filter { $0.severity == "good" }.count
                let filteredFactors = p.factors.filter { f in
                    switch purityFilter.value {
                    case "warn": return f.severity != "good"
                    case "good": return f.severity == "good"
                    default: return true
                    }
                }

                VStack(alignment: .leading, spacing: 11) {
                    HStack(alignment: .center, spacing: 12) {
                        Text("检测项明细")
                            .font(ShieldType.body2Semibold)
                            .foregroundColor(labelColor)
                        Spacer()
                        ShieldSegmentedControl(
                            items: [
                                .init(id: "all", title: "全部", badge: "\(p.factors.count)"),
                                .init(id: "warn", title: "需关注", badge: "\(warnCount)", badgeColor: warnCount > 0 ? warnAmber : subtleLabelColor),
                                .init(id: "good", title: "已通过", badge: "\(passCount)", badgeColor: safeGreen)
                            ],
                            selection: purityFilter.value,
                            fullWidth: false,
                            height: 28,
                            palette: palette
                        ) { purityFilter.value = $0 }
                    }

                    if filteredFactors.isEmpty {
                        ShieldCard(palette: palette, padding: 20, radius: 14) {
                            let noPasses = purityFilter.value == "good"
                            ShieldEmptyState(
                                icon: noPasses ? "exclamationmark.triangle.fill" : "checkmark.seal.fill",
                                title: noPasses ? "还没有通过的检测项" : "当前筛选下没有异常项",
                                detail: noPasses ? "请先处理「需关注」里的问题，再重新体检。" : "所有已检测指标均符合安全预期。",
                                palette: palette
                            )
                        }
                    } else {
                        VStack(spacing: 0) {
                            ForEach(Array(filteredFactors.enumerated()), id: \.element.id) { idx, f in
                                HStack(alignment: .top, spacing: 11) {
                                    Image(systemName: f.severity == "good" ? "checkmark.circle.fill" : (f.severity == "warn" ? "exclamationmark.triangle.fill" : "xmark.octagon.fill"))
                                        .font(.system(size: 14, weight: .semibold))
                                        .foregroundColor(f.severity == "good" ? safeGreen : (f.severity == "warn" ? warnAmber : dangerRed))
                                        .frame(width: 18)
                                        .padding(.top, 1.5)

                                    VStack(alignment: .leading, spacing: 3) {
                                        Text(f.title)
                                            .font(ShieldType.body2Semibold)
                                            .foregroundColor(inkPrimary)
                                        Text(f.detail)
                                            .font(ShieldType.captionRegular)
                                            .foregroundColor(labelColor)
                                            .fixedSize(horizontal: false, vertical: true)
                                            .lineSpacing(2)
                                    }

                                    Spacer(minLength: 10)

                                    if f.penalty < 0 {
                                        let penColor = f.severity == "good" ? labelColor : (f.severity == "warn" ? warnAmber : dangerRed)
                                        Text("\(f.penalty)")
                                            .font(ShieldType.monoCaption)
                                            .foregroundColor(penColor)
                                            .padding(.horizontal, 8.5)
                                            .padding(.vertical, 3)
                                            .background(Capsule().fill(penColor.opacity(0.12)))
                                    } else {
                                        Text("通过")
                                            .font(ShieldType.captionSemibold)
                                            .foregroundColor(safeGreen.opacity(0.92))
                                            .padding(.horizontal, 8.5)
                                            .padding(.vertical, 3)
                                            .background(Capsule().fill(safeGreen.opacity(isDark ? 0.14 : 0.08)))
                                    }
                                }
                                .padding(.horizontal, 16)
                                .padding(.vertical, 11.5)

                                if idx < filteredFactors.count - 1 {
                                    Divider().overlay(dividerColor).padding(.leading, 45)
                                }
                            }
                        }
                        .shieldGlassCard(radius: 14, shadowRadius: 5, shadowY: 1.5, palette: palette)
                    }
                }
            } else if vm.isAuditing {
                ShieldPuritySkeleton(isActive: vm.isDashboardVisible, palette: palette)
            } else {
                ShieldCard(palette: palette, padding: 24, radius: ShieldRadius.card) {
                    ShieldEmptyState(
                        icon: "sparkle.magnifyingglass",
                        title: "暂未获取网络体检报告",
                        detail: "请确认本地代理已开启，点击下方按钮立即检测多源 IP 纯净度、DNS 与 IPv6 防泄露状态。",
                        actionTitle: "立即开始体检",
                        actionIcon: "sparkle.magnifyingglass",
                        palette: palette
                    ) {
                        vm.runFullCheckup()
                    }
                }
            }
        }
    }

    private func dashboardLeakCard(title: String, value: String, tone: LeakTileTone) -> some View {
        let color: Color
        let iconName: String
        switch tone {
        case .safe:
            color = safeGreen
            iconName = "checkmark.circle.fill"
        case .warn:
            color = warnAmber
            iconName = "exclamationmark.triangle.fill"
        case .danger:
            color = dangerRed
            iconName = "xmark.octagon.fill"
        }
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(title)
                    .font(ShieldType.captionMedium)
                    .foregroundColor(labelColor)
                Spacer()
                Image(systemName: iconName)
                    .font(.system(size: 12.5))
                    .foregroundColor(color)
            }
            Text(value)
                .font(ShieldType.monoBody)
                .foregroundColor(color)
                .lineLimit(1)
        }
        .padding(.horizontal, 15)
        .padding(.vertical, 13)
        .frame(maxWidth: .infinity, alignment: .leading)
        .shieldGlassCard(radius: 14, shadowRadius: 5, shadowY: 1.5, palette: palette)
    }

    /// "家庭宽带 / 机房 IP · 原生静态 ISP · 🇺🇸 美国 · Los Angeles" — what kind of exit this is, at a glance.
    func purityIdentityTags(_ p: PurityReport) -> some View {
        HStack(spacing: 6) {
            if p.is_residential {
                ShieldChip(text: "家庭宽带", icon: "house.fill", tone: .good, bold: true, palette: palette)
                    .help("住宅网络出口：和普通家庭用户一样，最不容易被风控")
            } else if p.is_hosting {
                ShieldChip(text: "机房 IP", icon: "server.rack", tone: .warn, palette: palette)
                    .help("数据中心出口：更容易被识别为代理，建议优先使用家庭宽带或原生 ISP 节点")
            }
            if !p.ip_type.isEmpty && p.ip_type != "离线" {
                ShieldChip(text: p.ip_type, tone: .neutral, palette: palette)
            }
            ShieldChip(text: Self.flagAndPlace(p), tone: p.region_supported ? .neutral : .danger, palette: palette)
        }
    }

    static func flagAndPlace(_ p: PurityReport) -> String {
        let cc = p.country_code.uppercased()
        let isRegionAlpha = cc.count == 2 && cc.unicodeScalars.allSatisfy { (65...90).contains($0.value) }
        let flag = isRegionAlpha ? String(cc.unicodeScalars.compactMap { UnicodeScalar(127397 + $0.value) }.map(Character.init)) : ""
        let city = (p.city.isEmpty || p.city == "Unknown") ? "" : " · \(p.city)"
        return "\(flag) \(cc)\(city)".trimmingCharacters(in: .whitespaces)
    }
}
