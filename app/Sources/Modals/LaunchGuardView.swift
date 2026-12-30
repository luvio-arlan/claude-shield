import Cocoa
import Combine
import SwiftUI

// MARK: - Launch Guard Interception Modal (640pt Wide · Ivory Porcelain & Brushed Titanium)

@MainActor
final class LaunchGuardState: ObservableObject {
    @Published var context: LaunchGuardContext
    @Published var isRechecking: Bool = false
    @Published var failure: String?
    @Published var passedAndLaunching: Bool = false

    @Published var revision: LaunchCheckRevision?
    init(context: LaunchGuardContext, revision: LaunchCheckRevision) {
        self.context = context
        self.revision = revision
    }
}

struct LaunchGuardView: View {
    @ObservedObject var state: LaunchGuardState
    var usesNativeGlass: Bool = false
    let onCancel: () -> Void
    let onRecheck: (Bool) -> Void
    let onEditPort: () -> Void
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
                    Text(state.passedAndLaunching ? "正在确认保护状态" : (state.failure == nil ? ctx.headline : "启动已暂停"))
                        .font(ShieldType.title2)
                        .foregroundColor(palette.inkPrimary)

                    ShieldChip(
                        text: state.passedAndLaunching ? "正在启动" : (state.failure == nil ? ctx.badgeText : "请检查"),
                        tone: state.passedAndLaunching ? .good : (ctx.isCritical ? .danger : .warn),
                        palette: palette
                    )
                }

                Text(state.passedAndLaunching
                     ? "保护闸门放行后将启动 Claude 桌面版。"
                     : state.failure ?? ctx.subtitle)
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
        let apiOK = expectedValid && ctx.apiIP == ctx.expectedIP
        let anomalyCount = [expectedValid, proxyOK, tunOK, apiOK].filter { !$0 }.count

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

            VStack(spacing: 0) {
                channelLedgerRow(
                    label: "绑定节点",
                    ip: ctx.expectedIP,
                    badge: expectedValid ? "基准" : "未配置",
                    tone: expectedValid ? .neutral : .danger,
                    highlightAnomaly: !expectedValid
                )
                Rectangle().fill(palette.dividerColor).frame(height: 1)
                channelLedgerRow(
                    label: "Claude 网页",
                    ip: ctx.currentIP,
                    badge: proxyOK ? "一致" : "偏离",
                    tone: proxyOK ? .good : .danger,
                    highlightAnomaly: !proxyOK
                )
                Rectangle().fill(palette.dividerColor).frame(height: 1)
                channelLedgerRow(
                    label: "Claude API", ip: ctx.apiIP ?? "—",
                    badge: apiOK ? "一致" : (ctx.apiIP == nil || ctx.apiIP == "无法连通" ? "未核验" : "偏离"),
                    tone: apiOK ? .good : .warn, highlightAnomaly: !apiOK)
                Rectangle().fill(palette.dividerColor).frame(height: 1)
                channelLedgerRow(
                    label: "系统核验",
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
                         ? "请核对绑定地址和网页、API 分流规则，再重新检测"
                         : "出口通道一致。请根据上方提示处理后再试。")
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
                    Text(ctx.ipChangedFromLast ? "请确认本次出口 IP 变动。" : "未发现其他评分扣分项。")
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

            let ready = !state.isRechecking && !state.passedAndLaunching
            if !ctx.isCritical && (ctx.ipChangedFromLast || ctx.purityBelowThreshold) {
                ShieldGhostButton(
                    title: "忽略风险启动", icon: "exclamationmark.triangle", tone: .warn,
                    isEnabled: ready, palette: palette, action: { onRecheck(true) }
                )
                .help("忽略本次评分和历史 IP 提示，重新核验出口。保护闸门放行且无高危风险后才会启动。")
            }
            if let onAdoptExit, ctx.canAdoptExit, state.revision != nil {
                ShieldSecondaryButton(title: "采用当前出口并启动", isEnabled: ready, palette: palette, action: onAdoptExit)
                    .help("重新核验并更新当前空间绑定的出口 IP")
            } else if !ctx.gateOK || state.failure != nil {
                ShieldSecondaryButton(title: "修改出口方式", isEnabled: ready, palette: palette, action: onEditPort)
            }
            ShieldPrimaryButton(
                title: state.isRechecking ? "正在检测…" : "重新检测并启动", icon: "arrow.clockwise",
                isLoading: state.isRechecking, isEnabled: ready, palette: palette, action: { onRecheck(false) }
            )
            .help("切回已绑定节点后点击重新检测")
        }
    }
}

final class LaunchGuardPanel: NSPanel {
    var onEscape: (() -> Void)?
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }
    override func cancelOperation(_ sender: Any?) { onEscape?() }
}

@MainActor
final class LaunchGuardWindowController {
    private var panel: LaunchGuardPanel?
    private var state: LaunchGuardState?
    private var hostingView: NSHostingView<LaunchGuardView>?
    private var recheckTask: Task<Void, Never>?
    private func invalidate(_ st: LaunchGuardState) {
        st.revision = nil
        st.failure = "当前空间或网络已变更，请重新检测。"
        resizeAndCenter()
    }

    func show(context: LaunchGuardContext, failure: String?, viewModel: ShieldViewModel, editPort: @escaping () -> Void) {
        dismiss()
        let guardState = LaunchGuardState(context: context, revision: viewModel.launchCheckRevision)
        guardState.failure = failure
        self.state = guardState
        let cancel = { [weak self, weak guardState] in
            guard let self, let guardState, self.state === guardState, !guardState.passedAndLaunching else { return }
            self.dismiss()
        }
        let view = LaunchGuardView(
            state: guardState,
            usesNativeGlass: ShieldGlassPanelHost.supportsNativePanelGlass,
            onCancel: cancel,
            onRecheck: { [weak self, weak viewModel, weak guardState] ignore in
                guard let self, let vm = viewModel, let st = guardState, self.state === st, !st.isRechecking, !st.passedAndLaunching else { return }
                guard vm.desktopLaunchReady else { self.invalidate(st); return }
                let revision = vm.launchCheckRevision
                st.isRechecking = true
                self.recheckTask?.cancel()
                self.recheckTask = Task { @MainActor [weak self, weak vm, weak st] in
                    guard let self, let vm, let st else { return }
                    let fresh = await vm.evaluateLaunchGuardContext(ignoringWarnings: ignore)
                    guard !Task.isCancelled, self.state === st else { return }
                    st.isRechecking = false
                    guard vm.desktopLaunchReady, revision == vm.launchCheckRevision else { self.invalidate(st); return }
                    st.revision = revision
                    st.context = fresh
                    st.failure = nil
                    if let p = fresh.purity { vm.purity = p; vm.onStatusChange?(vm.snapshot, p) }
                    if fresh.allowsLaunch(ignoringWarnings: ignore) {
                        self.launch(vm, st)
                    } else {
                        if ignore {
                            st.failure = fresh.canAdoptExit ? "出口已变更。请选「采用当前出口并启动」或切回已绑定节点。" : "高危风险无法忽略：\(fresh.subtitle)"
                        }
                        self.resizeAndCenter()
                    }
                }
            },
            onEditPort: { [weak self, weak guardState] in
                guard let self, let guardState, self.state === guardState else { return }
                self.dismiss()
                editPort()
            },
            onAdoptExit: { [weak self, weak viewModel, weak guardState] in
                guard let self, let vm = viewModel, let st = guardState, self.state === st,
                      st.context.canAdoptExit, !st.isRechecking, !st.passedAndLaunching else { return }
                let revision = vm.launchCheckRevision
                guard vm.desktopLaunchReady, st.revision == revision else { self.invalidate(st); return }
                let adoptedIP = st.context.currentIP
                st.isRechecking = true
                vm.adoptCurrentExitNow(exit: adoptedIP) { [weak self, weak vm, weak st] ok, message in
                    guard let self, let vm, let st, self.state === st else { return }
                    guard ok else {
                        st.isRechecking = false
                        st.failure = message ?? "暂时无法采用当前出口，请稍后重试。"
                        self.resizeAndCenter()
                        return
                    }
                    let adopted = vm.launchCheckRevision
                    guard vm.desktopLaunchReady, adopted.matchesAdoption(from: revision, exit: adoptedIP) else {
                        st.isRechecking = false; self.invalidate(st); return
                    }
                    self.recheckTask?.cancel()
                    self.recheckTask = Task { @MainActor [weak self, weak vm, weak st] in
                        guard let self, let vm, let st else { return }
                        let fresh = await vm.evaluateLaunchGuardContext(ignoringWarnings: false)
                        guard !Task.isCancelled, self.state === st else { return }
                        st.isRechecking = false
                        guard vm.desktopLaunchReady, vm.launchCheckRevision == adopted else { self.invalidate(st); return }
                        st.revision = adopted
                        st.context = fresh
                        st.failure = nil
                        if let p = fresh.purity { vm.purity = p; vm.onStatusChange?(vm.snapshot, p) }
                        if fresh.allowsLaunch(ignoringWarnings: false) {
                            st.revision = nil
                            self.launch(vm, st)
                        } else {
                            st.failure = "已采用当前出口，但安全复核未通过：\(fresh.subtitle)"
                            self.resizeAndCenter()
                        }
                    }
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
        panel.onEscape = cancel
        self.panel = panel
        resizeAndCenter()
        panel.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    private func launch(_ vm: ShieldViewModel, _ st: LaunchGuardState) {
        st.passedAndLaunching = true
        resizeAndCenter()
        vm.executeDesktopLaunch(context: st.context) { [weak self, weak st] failure in
            guard let self, let st, self.state === st else { return }
            guard let failure else { self.dismiss(); return }
            st.passedAndLaunching = false
            st.failure = failure
            self.resizeAndCenter()
        }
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
            panel.setFrameOrigin(NSPoint(x: vf.midX - panel.frame.width / 2,
                                         y: vf.midY - panel.frame.height / 2 + 24))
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
