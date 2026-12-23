import Cocoa
import Combine
import SwiftUI

// MARK: - Launch Guard Interception Modal (640pt Wide · Ivory Porcelain & Brushed Titanium)

@MainActor
final class LaunchGuardState: ObservableObject {
    @Published var context: LaunchGuardContext
    @Published var isRechecking: Bool = false
    @Published var passedAndLaunching: Bool = false

    init(context: LaunchGuardContext) {
        self.context = context
    }
}

struct LaunchGuardView: View {
    @ObservedObject var state: LaunchGuardState
    var usesNativeGlass: Bool = false
    let onCancel: () -> Void
    let onRecheck: () -> Void
    let onForceLaunch: () -> Void
    var onAdoptExit: (() -> Void)? = nil

    @ObservedObject private var glass = ShieldGlassAppearance.shared
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @StateObject private var appeared = LocalState(false)

    private var isDark: Bool { colorScheme == .dark }
    private var palette: ShieldPalette { glass.palette(isDark: isDark, reduceTransparency: reduceTransparency) }
    private var ctx: LaunchGuardContext { state.context }

    private var accentColor: Color {
        if state.passedAndLaunching { return palette.safeGreen }
        return ctx.isCritical ? palette.dangerRed : palette.warnAmber
    }

    private func purityColor(_ score: Int) -> Color {
        ShieldMetricsStyle.purityColor(score, safe: palette.safeGreen, warn: palette.warnAmber, danger: palette.dangerRed)
    }

    var body: some View {
        ZStack(alignment: .top) {
            ShieldGlassSurfaceBackground(
                role: .dialog,
                palette: palette,
                usesNativePanelGlass: usesNativeGlass
            )

            // Restrained top atmosphere wash (clean decay, zero muddy pink block)
            LinearGradient(
                colors: [
                    accentColor.opacity(isDark ? 0.12 : 0.068),
                    accentColor.opacity(isDark ? 0.03 : 0.016),
                    Color.clear
                ],
                startPoint: .top,
                endPoint: .bottom
            )
            .frame(height: 104)
            .allowsHitTesting(false)

            // Refined 2.5pt top status accent trim
            LinearGradient(
                colors: [
                    accentColor.opacity(isDark ? 0.32 : 0.22),
                    accentColor.opacity(isDark ? 0.88 : 0.78),
                    accentColor.opacity(isDark ? 0.32 : 0.22)
                ],
                startPoint: .leading,
                endPoint: .trailing
            )
            .frame(height: 2.5)
            .allowsHitTesting(false)

            VStack(alignment: .leading, spacing: 18) {
                headerSection

                if let p = ctx.purity {
                    HStack(alignment: .top, spacing: 14) {
                        ipComparisonCard(stretchHeight: true)
                        puritySummaryCard(p)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                } else {
                    ipComparisonCard(stretchHeight: false)
                }

                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(height: 1)

                footerActionBar
            }
            .padding(24)
        }
        .frame(width: 640)
        .fixedSize(horizontal: false, vertical: true)
        .clipShape(RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous)
                .strokeBorder(
                    LinearGradient(
                        colors: [
                            accentColor.opacity(isDark ? 0.30 : 0.20),
                            palette.cardBorder,
                            palette.cardBorder
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    ),
                    lineWidth: 1.0
                )
        )
        .shadow(color: usesNativeGlass ? .clear : Color.black.opacity(isDark ? 0.56 : 0.20), radius: 28, y: 12)
        .shieldBlurCondense(appeared.value, scale: 0.95, blur: 2.5)
        .onAppear { appeared.value = true }
    }

    // MARK: Header

    private var headerSection: some View {
        HStack(alignment: .top, spacing: 14) {
            ZStack {
                RoundedRectangle(cornerRadius: 13, style: .continuous)
                    .fill(accentColor.opacity(isDark ? 0.15 : 0.095))
                    .frame(width: 46, height: 46)
                RoundedRectangle(cornerRadius: 13, style: .continuous)
                    .strokeBorder(accentColor.opacity(isDark ? 0.36 : 0.24), lineWidth: 1)
                    .frame(width: 46, height: 46)
                RoundedRectangle(cornerRadius: 10.5, style: .continuous)
                    .strokeBorder(accentColor.opacity(isDark ? 0.18 : 0.12), lineWidth: 0.75)
                    .frame(width: 40, height: 40)
                Image(systemName: state.passedAndLaunching
                      ? "checkmark.shield.fill"
                      : (ctx.isCritical ? "exclamationmark.shield.fill" : "shield.lefthalf.filled"))
                    .font(.system(size: 21, weight: .semibold))
                    .foregroundColor(accentColor)
            }

            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 9) {
                    Text(state.passedAndLaunching ? "安全校验已通过" : ctx.headline)
                        .font(ShieldType.title2)
                        .foregroundColor(palette.inkPrimary)

                    ShieldChip(
                        text: state.passedAndLaunching ? "正在启动" : ctx.badgeText,
                        tone: state.passedAndLaunching ? .good : (ctx.isCritical ? .danger : .warn),
                        palette: palette
                    )
                }

                Text(state.passedAndLaunching
                     ? "出口 IP 与纯净度已符合安全标准，正在安全拉起 Claude 桌面版…"
                     : ctx.subtitle)
                    .font(ShieldType.body2Regular)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(2.5)
            }

            Spacer(minLength: 8)

            ShieldCloseButton(size: 28, helpText: "关闭并取消启动 (Esc)", palette: palette) {
                guard !state.passedAndLaunching else { return }
                onCancel()
            }
            .disabled(state.passedAndLaunching)
            .opacity(state.passedAndLaunching ? 0.35 : 1)
        }
    }

    // MARK: Left Column — Tabular Channel Ledger & IP Drift

    private func ipComparisonCard(stretchHeight: Bool) -> some View {
        let expectedValid = !ctx.expectedIP.isEmpty && ctx.expectedIP != "未配置" && ctx.expectedIP != "检测中..."
        let proxyOK = expectedValid && ctx.currentIP == ctx.expectedIP
        let tunOK = expectedValid && ctx.tunIP == ctx.expectedIP
        let anomalyCount = (expectedValid ? 0 : 1) + (proxyOK ? 0 : 1) + (tunOK ? 0 : 1)

        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 6) {
                Image(systemName: "arrow.left.arrow.right.circle.fill")
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundColor(anomalyCount > 0 ? accentColor : palette.safeGreen)
                Text(ctx.ipChangedFromLast ? "出口 IP 变化记录" : "出口通道核对")
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)

                Spacer(minLength: 4)

                if let loc = ctx.claudeLoc, !loc.isEmpty {
                    Text(loc)
                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                        .foregroundColor(palette.subtleLabelColor)
                        .padding(.horizontal, 6.5)
                        .padding(.vertical, 2.5)
                        .background(Capsule().fill(palette.recessedTray))
                }

                let summaryColor = anomalyCount > 0 ? palette.dangerRed : palette.safeGreen
                Text(anomalyCount > 0 ? "\(anomalyCount) 项异常" : "通道一致")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(summaryColor)
                    .padding(.horizontal, 7.5)
                    .padding(.vertical, 2.5)
                    .background(Capsule().fill(summaryColor.opacity(isDark ? 0.18 : 0.10)))
                    .overlay(Capsule().strokeBorder(summaryColor.opacity(isDark ? 0.30 : 0.20), lineWidth: 0.6))
            }

            if ctx.ipChangedFromLast, let lastIP = ctx.lastLaunchIP {
                ipDriftComparisonStrip(lastIP: lastIP, currentIP: ctx.currentIP)
            }

            // Full-width 3-row Tabular Channel Ledger (never truncates full 15-char IPv4)
            VStack(spacing: 0) {
                channelLedgerRow(
                    label: "绑定节点",
                    ip: ctx.expectedIP,
                    badge: expectedValid ? "基准" : "未配置",
                    tone: expectedValid ? .neutral : .danger,
                    highlightAnomaly: !expectedValid
                )
                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(height: 1)
                channelLedgerRow(
                    label: "代理出口",
                    ip: ctx.currentIP,
                    badge: proxyOK ? "一致" : "偏离",
                    tone: proxyOK ? .good : .danger,
                    highlightAnomaly: !proxyOK
                )
                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(height: 1)
                channelLedgerRow(
                    label: "全局出口",
                    ip: ctx.tunIP,
                    badge: tunOK ? "一致" : "偏离",
                    tone: tunOK ? .good : .danger,
                    highlightAnomaly: !tunOK
                )
            }
            .background(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(palette.recessedTray.opacity(isDark ? 0.84 : 0.88))
            )
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(palette.cardBorder, lineWidth: 0.8)
            )

            if !ctx.ipChangedFromLast {
                if stretchHeight {
                    Spacer(minLength: 0)
                }
                HStack(alignment: .top, spacing: 6) {
                    Image(systemName: anomalyCount > 0 ? "arrow.triangle.2.circlepath.circle" : "checkmark.circle")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundColor(anomalyCount > 0 ? palette.subtleLabelColor : palette.safeGreen)
                        .padding(.top, 1)
                    Text(anomalyCount > 0
                         ? "切回已绑定节点并确认全局路由一致后，点击重新检测"
                         : "三项出口通道校验一致，本次拦截源于 IP 纯净度评估")
                        .font(.system(size: 11.5, weight: .regular))
                        .foregroundColor(palette.subtleLabelColor)
                        .fixedSize(horizontal: false, vertical: true)
                        .lineSpacing(1.5)
                }
                .padding(.top, 2)
            } else if stretchHeight {
                Spacer(minLength: 0)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: stretchHeight ? .infinity : nil, alignment: .topLeading)
        .shieldGlassCard(radius: ShieldRadius.subcard, fill: palette.dialogCardSurface, shadowRadius: 5, shadowY: 1.5, palette: palette)
    }

    private func ipDriftComparisonStrip(lastIP: String, currentIP: String) -> some View {
        VStack(spacing: 6) {
            HStack(spacing: 8) {
                Text("上次安全启动")
                    .font(.system(size: 11.5, weight: .medium))
                    .foregroundColor(palette.subtleLabelColor)
                Spacer(minLength: 6)
                Text(lastIP)
                    .font(.system(size: 12.5, weight: .semibold, design: .monospaced))
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                    .textSelection(.enabled)
            }

            HStack(spacing: 6) {
                Rectangle().fill(palette.dividerColor).frame(height: 1)
                Image(systemName: "arrow.down")
                    .font(.system(size: 10, weight: .bold))
                    .foregroundColor(accentColor)
                Rectangle().fill(palette.dividerColor).frame(height: 1)
            }

            HStack(spacing: 8) {
                Text("当前实际出口")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(accentColor)
                Spacer(minLength: 6)
                Text(currentIP)
                    .font(.system(size: 12.5, weight: .bold, design: .monospaced))
                    .foregroundColor(accentColor)
                    .lineLimit(1)
                    .textSelection(.enabled)
            }
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 9)
        .background(
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(accentColor.opacity(isDark ? 0.11 : 0.055))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .strokeBorder(accentColor.opacity(isDark ? 0.28 : 0.20), lineWidth: 0.75)
        )
    }

    private func channelLedgerRow(
        label: String,
        ip: String,
        badge: String,
        tone: ShieldTone,
        highlightAnomaly: Bool
    ) -> some View {
        let badgeColor = palette.color(for: tone)
        return VStack(alignment: .leading, spacing: 3.5) {
            HStack(spacing: 6) {
                Text(label)
                    .font(.system(size: 11.5, weight: highlightAnomaly ? .semibold : .medium))
                    .foregroundColor(highlightAnomaly ? palette.inkPrimary : palette.labelColor)
                    .lineLimit(1)
                Spacer(minLength: 6)
                HStack(spacing: 4) {
                    if tone != .neutral {
                        Circle()
                            .fill(badgeColor)
                            .frame(width: 5, height: 5)
                    }
                    Text(badge)
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(tone == .neutral ? palette.subtleLabelColor : badgeColor)
                }
                .padding(.horizontal, 7)
                .padding(.vertical, 2)
                .background(
                    Capsule().fill(
                        tone == .neutral
                            ? palette.dialogCardSurface
                            : badgeColor.opacity(isDark ? 0.18 : 0.11)
                    )
                )
                .overlay(
                    Capsule().strokeBorder(
                        tone == .neutral
                            ? palette.cardBorder
                            : badgeColor.opacity(isDark ? 0.30 : 0.22),
                        lineWidth: 0.6
                    )
                )
            }

            Text(ip)
                .font(.system(size: 13.5, weight: highlightAnomaly ? .bold : .semibold, design: .monospaced))
                .foregroundColor(highlightAnomaly ? palette.dangerRed : palette.inkPrimary)
                .lineLimit(1)
                .textSelection(.enabled)
        }
        .padding(.leading, 13)
        .padding(.trailing, 11)
        .padding(.vertical, 9)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(highlightAnomaly ? palette.dangerRed.opacity(isDark ? 0.13 : 0.065) : Color.clear)
        .overlay(alignment: .leading) {
            if highlightAnomaly {
                Rectangle()
                    .fill(palette.dangerRed)
                    .frame(width: 3)
            }
        }
    }

    // MARK: Right Column — Purity Gauge & Honest Verification Signals

    private func puritySummaryCard(_ p: PurityReport) -> some View {
        let pc = purityColor(p.purity_score)
        let meetsFloor = p.purity_score >= ctx.threshold
        let floorColor = meetsFloor ? palette.safeGreen : pc
        let riskFactors = p.factors
            .filter { $0.severity != "good" }
            .sorted { $0.penalty < $1.penalty }
            .prefix(3)
        let locationLine = [p.country_code, p.city]
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty && $0 != "Unknown" && $0 != "-" }
            .joined(separator: " · ")

        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 6) {
                Image(systemName: meetsFloor ? "checkmark.seal.fill" : "exclamationmark.shield.fill")
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundColor(pc)
                Text("纯净度评估")
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(palette.inkPrimary)
                Spacer(minLength: 4)
                Text("安全线 ≥ \(ctx.threshold)")
                    .font(.system(size: 11, weight: .semibold, design: .monospaced))
                    .foregroundColor(floorColor)
                    .padding(.horizontal, 7.5)
                    .padding(.vertical, 2.5)
                    .background(Capsule().fill(floorColor.opacity(isDark ? 0.18 : 0.10)))
                    .overlay(Capsule().strokeBorder(floorColor.opacity(isDark ? 0.30 : 0.20), lineWidth: 0.6))
            }

            HStack(alignment: .center, spacing: 11) {
                ShieldScoreRing(score: p.purity_score, level: p.riskLevel, size: 58, palette: palette)

                VStack(alignment: .leading, spacing: 4.5) {
                    Text(p.verdict)
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(2)
                        .minimumScaleFactor(0.92)
                        .fixedSize(horizontal: false, vertical: true)
                        .lineSpacing(1.5)

                    if !p.ip_type.isEmpty {
                        Text(p.ip_type)
                            .font(.system(size: 11.5, weight: .medium))
                            .foregroundColor(palette.labelColor)
                            .lineLimit(1)
                    }

                    if !locationLine.isEmpty {
                        HStack(spacing: 4) {
                            Image(systemName: "globe")
                                .font(.system(size: 11, weight: .medium))
                                .foregroundColor(palette.subtleLabelColor)
                            Text(locationLine)
                                .font(.system(size: 11.5, weight: .regular))
                                .foregroundColor(palette.subtleLabelColor)
                                .lineLimit(2)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                }
                Spacer(minLength: 0)
            }

            Rectangle()
                .fill(palette.dividerColor)
                .frame(height: 1)

            if !riskFactors.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(Array(riskFactors)) { f in
                        let fc = f.severity == "critical" ? palette.dangerRed : palette.warnAmber
                        HStack(alignment: .top, spacing: 8) {
                            Image(systemName: f.severity == "critical" ? "xmark.octagon.fill" : "exclamationmark.triangle.fill")
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundColor(fc)
                                .padding(.top, 2)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(f.title)
                                    .font(ShieldType.captionSemibold)
                                    .foregroundColor(palette.inkPrimary)
                                Text(f.detail)
                                    .font(.system(size: 11.5))
                                    .foregroundColor(palette.labelColor)
                                    .lineLimit(4)
                                    .lineSpacing(2)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            Spacer(minLength: 4)
                            if f.penalty < 0 {
                                Text("\(f.penalty)")
                                    .font(.system(size: 11, weight: .bold, design: .monospaced))
                                    .foregroundColor(fc)
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 2)
                                    .background(RoundedRectangle(cornerRadius: 5, style: .continuous).fill(fc.opacity(isDark ? 0.18 : 0.10)))
                            }
                        }
                    }
                }
                Spacer(minLength: 0)
            } else {
                verifiedSignalsStrip(p)

                Spacer(minLength: 2)

                HStack(alignment: .top, spacing: 7) {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(palette.safeGreen)
                        .padding(.top, 1)
                    Text(ctx.ipChangedFromLast
                         ? "IP 纯净度表现良好，本次拦截仅因出口 IP 变动"
                         : "IP 纯净度表现良好，本次拦截仅因出口通道校验未通过")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                        .lineSpacing(1.8)
                }
                .padding(.horizontal, 11)
                .padding(.vertical, 9.5)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(palette.safeGreen.opacity(isDark ? 0.12 : 0.075))
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .strokeBorder(palette.safeGreen.opacity(isDark ? 0.24 : 0.16), lineWidth: 0.75)
                )
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .shieldGlassCard(radius: ShieldRadius.subcard, fill: palette.dialogCardSurface, shadowRadius: 5, shadowY: 1.5, palette: palette)
    }

    private func verifiedSignalsStrip(_ p: PurityReport) -> some View {
        let dnsInfo: (value: String, tone: ShieldTone) = {
            switch p.dnsStatus {
            case .clean: return ("零泄露", .good)
            case .unverified: return ("待复测", .warn)
            case .leaked: return ("存在泄露", .danger)
            }
        }()
        let ipv6Info: (value: String, tone: ShieldTone) = p.ipv6_leak
            ? ("存在泄露", .danger)
            : ("已封闭", .good)
        let tzInfo: (value: String, tone: ShieldTone) = {
            guard p.ip_timezone != nil else { return ("待确认", .warn) }
            return p.timezone_aligned ? ("已对齐", .good) : ("存在偏移", .warn)
        }()

        return HStack(spacing: 6) {
            verifiedSignalCell(label: "DNS", value: dnsInfo.value, tone: dnsInfo.tone)
            verifiedSignalCell(label: "IPv6", value: ipv6Info.value, tone: ipv6Info.tone)
            verifiedSignalCell(label: "时区", value: tzInfo.value, tone: tzInfo.tone)
        }
    }

    private func verifiedSignalCell(label: String, value: String, tone: ShieldTone) -> some View {
        let color = palette.color(for: tone)
        return VStack(alignment: .leading, spacing: 3.5) {
            Text(label)
                .font(.system(size: 11, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)
            HStack(spacing: 4.5) {
                Circle()
                    .fill(color)
                    .frame(width: 5.5, height: 5.5)
                Text(value)
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(tone == .good ? palette.inkPrimary : color)
                    .lineLimit(1)
                    .minimumScaleFactor(0.88)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 8)
        .padding(.vertical, 7.5)
        .background(
            ZStack {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill(tone == .good ? palette.recessedTray.opacity(isDark ? 0.84 : 0.88) : palette.dialogCardSurface)
                if tone != .good {
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .fill(color.opacity(isDark ? 0.16 : 0.09))
                }
            }
        )
        .overlay(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .strokeBorder(tone == .good ? palette.cardBorder : color.opacity(isDark ? 0.30 : 0.22), lineWidth: 0.7)
        )
    }

    // MARK: Footer Actions

    private var footerActionBar: some View {
        HStack(spacing: 10) {
            ShieldSecondaryButton(
                title: "取消",
                tone: .neutral,
                isEnabled: !state.passedAndLaunching,
                palette: palette,
                action: onCancel
            )
            .keyboardShortcut(.cancelAction)

            Spacer(minLength: 8)

            if ctx.gateOK {
                ShieldGhostButton(
                    title: "忽略告警并复核启动",
                    icon: "exclamationmark.triangle",
                    tone: ctx.isCritical ? .danger : .warn,
                    isEnabled: !state.isRechecking && !state.passedAndLaunching,
                    palette: palette,
                    action: onForceLaunch
                )
                .help("仅忽略本次风险提示，出口复核通过后才会启动")
            }

            if let onAdoptExit,
               !ctx.currentIP.isEmpty, ctx.currentIP != "无法连通",
               ctx.tunIP == ctx.currentIP, ctx.currentIP != ctx.expectedIP,
               ctx.purity?.region_supported != false,
               !(ctx.claudeLoc.map {
                   let code = $0.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
                   return !code.isEmpty && (TelemetrySnapshot.blockedRegions.contains(code) || TelemetrySnapshot.extraUnsupportedRegions.contains(code))
               } ?? false) {
                ShieldSecondaryButton(title: "采用新出口并启动", icon: "checkmark.shield.fill", isEnabled: !state.isRechecking && !state.passedAndLaunching, palette: palette, action: onAdoptExit)
                    .help("双通道新出口一致，更新为当前空间出口并安全启动")
            }

            ShieldPrimaryButton(
                title: state.isRechecking ? "正在检测…" : "重新检测并启动",
                icon: "arrow.clockwise",
                isLoading: state.isRechecking,
                isEnabled: !state.passedAndLaunching,
                palette: palette,
                action: onRecheck
            )
            .help("切回已绑定节点后点击重新检测")
        }
    }
}

final class LaunchGuardPanel: NSPanel {
    var onEscape: (() -> Void)?
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }
    override func cancelOperation(_ sender: Any?) {
        onEscape?()
    }
}

@MainActor
final class LaunchGuardWindowController {
    private var panel: LaunchGuardPanel?
    private var state: LaunchGuardState?
    private var hostingView: NSHostingView<LaunchGuardView>?
    private var recheckTask: Task<Void, Never>?
    private var showGeneration: UInt64 = 0

    func show(
        context: LaunchGuardContext,
        viewModel: ShieldViewModel
    ) {
        dismiss()
        showGeneration &+= 1
        let gen = showGeneration

        let guardState = LaunchGuardState(context: context)
        self.state = guardState

        let useNativeGlass = ShieldGlassPanelHost.supportsNativePanelGlass
        let view = LaunchGuardView(
            state: guardState,
            usesNativeGlass: useNativeGlass,
            onCancel: { [weak self] in
                guard self?.state?.passedAndLaunching != true else { return }
                self?.dismiss()
            },
            onRecheck: { [weak self, weak viewModel, weak guardState] in
                guard let self = self, let vm = viewModel, let st = guardState, !st.isRechecking, !st.passedAndLaunching else { return }
                st.isRechecking = true
                self.recheckTask?.cancel()
                self.recheckTask = Task { @MainActor [weak self, weak vm, weak st] in
                    guard let self, let vm, let st else { return }
                    let fresh = await vm.evaluateLaunchGuardContext()
                    guard !Task.isCancelled, self.showGeneration == gen, self.state === st else { return }
                    st.isRechecking = false
                    st.context = fresh
                    if let p = fresh.purity {
                        vm.purity = p
                        vm.onStatusChange?(vm.snapshot, p)
                    }
                    let stillRisky = !fresh.gateOK || fresh.ipChangedFromLast || fresh.purityBelowThreshold || fresh.isCritical
                    if !stillRisky {
                        st.passedAndLaunching = true
                        try? await Task.sleep(nanoseconds: 650_000_000)
                        guard !Task.isCancelled, self.showGeneration == gen else { return }
                        self.dismiss()
                        vm.executeDesktopLaunch(force: false, recordIP: fresh.currentIP, gateAlreadyPassed: true)
                    } else {
                        self.resizeAndCenter()
                    }
                }
            },
            onForceLaunch: { [weak self, weak viewModel, weak guardState] in
                guard let self, self.showGeneration == gen, let st = guardState,
                      st.context.gateOK, !st.isRechecking, !st.passedAndLaunching else { return }
                self.dismiss()
                viewModel?.executeDesktopLaunch(force: true, recordIP: nil)
            },
            onAdoptExit: { [weak self, weak viewModel, weak guardState] in
                guard let self, let vm = viewModel, let st = guardState, !st.isRechecking, !st.passedAndLaunching else { return }
                st.isRechecking = true
                vm.adoptCurrentExitNow { [weak self, weak vm, weak st] ok, _ in
                    guard let self, let vm, let st, self.showGeneration == gen else { return }
                    st.isRechecking = false
                    guard ok else { return }
                    st.passedAndLaunching = true
                    let targetIP = vm.profileStore?.activeProfile?.expected_ip ?? st.context.currentIP
                    self.dismiss()
                    vm.executeDesktopLaunch(force: false, recordIP: targetIP, gateAlreadyPassed: true)
                }
            }
        )

        let panel = LaunchGuardPanel(
            contentRect: NSRect(x: 0, y: 0, width: 640, height: 420),
            styleMask: [.borderless, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        let host = NSHostingView(rootView: view)
        self.hostingView = host
        ShieldGlassPanelHost.install(hostingView: host, in: panel, cornerRadius: ShieldRadius.sheet)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.level = .floating
        panel.isMovableByWindowBackground = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.hidesOnDeactivate = false
        panel.onEscape = { [weak self] in
            guard self?.state?.passedAndLaunching != true else { return }
            self?.dismiss()
        }

        self.panel = panel
        resizeAndCenter()
        panel.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    private func resizeAndCenter() {
        guard let panel = panel, let host = hostingView else { return }
        host.frame = NSRect(x: 0, y: 0, width: 640, height: 10)
        host.layoutSubtreeIfNeeded()
        let fitting = host.fittingSize
        if fitting.width > 0 && fitting.height > 0 {
            let size = NSSize(width: 640, height: ceil(fitting.height))
            panel.setContentSize(size)
            panel.contentView?.frame = NSRect(origin: .zero, size: size)
            host.frame = NSRect(origin: .zero, size: size)
        }
        if let screen = NSScreen.main ?? NSScreen.screens.first {
            let vf = screen.visibleFrame
            let sz = panel.frame.size
            let origin = NSPoint(
                x: vf.midX - sz.width / 2.0,
                y: vf.midY - sz.height / 2.0 + 24
            )
            panel.setFrameOrigin(origin)
        } else {
            panel.center()
        }
    }

    func dismiss() {
        recheckTask?.cancel(); recheckTask = nil
        panel?.orderOut(nil); panel?.contentView = nil; panel?.close()
        panel = nil; hostingView = nil; state = nil
    }
}
