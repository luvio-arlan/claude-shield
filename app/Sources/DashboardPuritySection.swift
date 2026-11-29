import SwiftUI

// MARK: - Studio Console Section 2: 纯净度体检

extension ShieldDashboardView {
    func puritySectionContent(wide: Bool) -> some View {
        let fourCols = Array(repeating: GridItem(.flexible(), spacing: 12), count: wide ? 4 : 2)
        return VStack(alignment: .leading, spacing: 16) {
            if let p = vm.purity {
                let pc = purityColor(p.purity_score)
                HStack(spacing: 18) {
                    ZStack {
                        Circle()
                            .stroke(pc.opacity(0.15), lineWidth: 6.5)
                            .frame(width: 80, height: 80)
                        Circle()
                            .trim(from: 0, to: CGFloat(max(0, min(100, p.purity_score))) / 100.0)
                            .stroke(pc, style: StrokeStyle(lineWidth: 6.5, lineCap: .round))
                            .rotationEffect(.degrees(-90))
                            .frame(width: 80, height: 80)
                            .animation(.spring(response: 0.5, dampingFraction: 0.82), value: p.purity_score)
                        VStack(spacing: 1) {
                            Text("\(p.purity_score)")
                                .font(ShieldType.title1)
                                .foregroundColor(pc)
                                .monospacedDigit()
                                .contentTransition(.numericText())
                            Text("\(p.grade) 级")
                                .font(ShieldType.captionSemibold)
                                .foregroundColor(labelColor)
                        }
                    }

                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 8) {
                            Text(p.ip_type)
                                .font(ShieldType.title3)
                                .foregroundColor(inkPrimary)
                            ShieldChip(
                                text: p.country_code,
                                tone: p.region_supported ? .good : .danger,
                                palette: palette
                            )
                            ShieldChip(
                                text: "综合风险 \(p.combined_fraud_score.map(String.init) ?? "—")",
                                tone: .neutral,
                                palette: palette
                            )
                        }

                        Text(p.verdict)
                            .font(ShieldType.body2Semibold)
                            .foregroundColor(pc)

                        Text("\(p.exit_ip)  ·  \(p.asn) · \(p.city)")
                            .font(ShieldType.monoCaption)
                            .foregroundColor(labelColor)
                            .lineLimit(1)
                            .textSelection(.enabled)
                    }

                    Spacer(minLength: 10)

                    ShieldSecondaryButton(title: "给手机体检", icon: "iphone.gen3", palette: palette) {
                        withAnimation(ShieldMotion.modalEase) { phoneCheckOpen.value = true }
                    }
                    .help("在手机上扫码，检查手机出口是否与 Mac 一致、有没有泄露")

                    ShieldPrimaryButton(
                        title: vm.isAuditing ? "体检中…" : "重新体检",
                        icon: "sparkle.magnifyingglass",
                        isLoading: vm.isAuditing,
                        palette: palette
                    ) {
                        vm.runFullCheckup()
                    }
                }
                .padding(22)
                .background(RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous).fill(cardSurface))
                .overlay(RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous).strokeBorder(cardBorder, lineWidth: 0.9))
                .shadow(color: cardShadow, radius: 5, y: 1.5)

                LazyVGrid(columns: fourCols, spacing: 12) {
                    dashboardLeakCard(title: "Claude 连通", value: p.claude_edge_match ? (p.claude_colo ?? "一致") : "异常", tone: p.claude_edge_match ? .safe : .danger)
                    dashboardLeakCard(title: "DNS 通道", value: p.dnsStatus.dashboardLabel, tone: p.dnsStatus.tone)
                    dashboardLeakCard(title: "IPv6 隔离", value: p.ipv6_leak ? "检测到泄露" : "已封闭", tone: p.ipv6_leak ? .danger : .safe)
                    dashboardLeakCard(title: "时区对齐", value: p.timezone_aligned ? "完全一致" : "存在偏移", tone: p.timezone_aligned ? .safe : .warn)
                }

                // BoardUI BarListCard: Multi-source Fraud Engine Breakdown (Symmetric Huber Fusion)
                ShieldBarListCard(
                    title: "多源风控评分明细",
                    subtitle: "分值越低越纯净（0–100 · 鲁棒加权融合）",
                    entries: [
                        .init(id: "scamalytics", name: "Scamalytics", weightLabel: "权重 34%", score: p.scamalytics_score),
                        .init(id: "ippure", name: "IPPure", weightLabel: "权重 30%", score: p.ippure_fraud_score),
                        .init(id: "proxycheck", name: "ProxyCheck", weightLabel: "权重 21%", score: p.proxycheck_risk),
                        .init(id: "ipquery", name: "IPQuery", weightLabel: "权重 15%", score: p.ipquery_risk)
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
                            ShieldEmptyState(
                                icon: "checkmark.seal.fill",
                                title: "当前筛选下没有异常项",
                                detail: "所有已检测指标均符合安全预期。",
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
                        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(cardSurface))
                        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(cardBorder, lineWidth: 0.75))
                        .shadow(color: cardShadow, radius: 5, y: 1.5)
                    }
                }
            } else {
                ShieldPuritySkeleton(palette: palette)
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
        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(cardSurface))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(cardBorder, lineWidth: 0.85))
        .shadow(color: cardShadow, radius: 4, y: 1.5)
    }
}
