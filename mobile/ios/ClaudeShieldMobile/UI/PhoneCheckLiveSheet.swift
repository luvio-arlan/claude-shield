import SwiftUI

public enum MobilePhoneCheckStage: Sendable, Equatable {
    case probing
    case submitting
    case done
    case failed
}

public struct MobilePhoneCheckLiveState: Identifiable, Sendable, Equatable {
    public let id = UUID()
    public let recipientHost: String
    public let stage: MobilePhoneCheckStage
    public let report: MobileAuditReport?
    public let message: String

    public init(
        recipientHost: String,
        stage: MobilePhoneCheckStage,
        report: MobileAuditReport? = nil,
        message: String = ""
    ) {
        self.recipientHost = recipientHost
        self.stage = stage
        self.report = report
        self.message = message
    }
}

/// Silky Live Phone-Check Progress & Result Sheet shown right after scanning a desktop QR code.
public struct PhoneCheckLiveSheet: View {
    public let liveState: MobilePhoneCheckLiveState
    public let onDismiss: () -> Void

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var sweepAngleBox = ShieldMobileLocal(0.0)

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    public init(liveState: MobilePhoneCheckLiveState, onDismiss: @escaping () -> Void) {
        self.liveState = liveState
        self.onDismiss = onDismiss
    }

    public var body: some View {
        VStack(spacing: 16) {
            Spacer().frame(height: 6)

            if liveState.stage == .done, let report = liveState.report {
                PurityScoreRing(score: Int(report.purity_score), level: report.riskLevel, size: 96, palette: palette)
            } else if liveState.stage == .failed {
                ZStack {
                    Circle()
                        .fill(palette.dangerBannerBg)
                        .frame(width: 72, height: 72)
                    Circle()
                        .strokeBorder(palette.dangerBannerBorder, lineWidth: 1.2)
                        .frame(width: 72, height: 72)
                    Image(systemName: "exclamationmark.triangle.fill")
                        .font(.system(size: 30, weight: .semibold))
                        .foregroundColor(palette.dangerRed)
                }
            } else {
                ZStack {
                    Circle()
                        .fill(palette.claudeCoral.opacity(0.09))
                        .frame(width: 92, height: 92)
                    Circle()
                        .strokeBorder(palette.claudeCoral.opacity(0.24), lineWidth: 1.2)
                        .frame(width: 66, height: 66)
                    Circle()
                        .trim(from: 0, to: 0.30)
                        .stroke(
                            AngularGradient(
                                colors: [.clear, palette.claudeCoral.opacity(0.55), palette.safeGreen],
                                center: .center
                            ),
                            style: StrokeStyle(lineWidth: 3.2, lineCap: .round)
                        )
                        .frame(width: 88, height: 88)
                        .rotationEffect(.degrees(sweepAngleBox.value))
                    AegisEmblemBadge(size: 36)
                }
                .onAppear {
                    guard !reduceMotion else { return }
                    withAnimation(.linear(duration: 1.6).repeatForever(autoreverses: false)) {
                        sweepAngleBox.value = 360
                    }
                }
            }

            VStack(spacing: 4) {
                Text(headlineText)
                    .font(ShieldMobileType.title2)
                    .foregroundColor(palette.inkPrimary)
                Text("桌面接收端：\(liveState.recipientHost)")
                    .font(ShieldMobileType.monoCaption)
                    .foregroundColor(palette.subtleLabelColor)
            }

            VStack(spacing: 10) {
                stepRow(
                    title: "四源 IP 纯净度与 EDNS / IPv6 泄露探测",
                    done: liveState.stage == .submitting || liveState.stage == .done,
                    active: liveState.stage == .probing,
                    failed: liveState.stage == .failed && liveState.report == nil
                )
                stepRow(
                    title: "核对手机系统时区与出口地域一致性",
                    done: liveState.stage == .submitting || liveState.stage == .done,
                    active: liveState.stage == .probing,
                    failed: false
                )
                stepRow(
                    title: "局域网 / 中继加密回传报告（零隐私字段）",
                    done: liveState.stage == .done,
                    active: liveState.stage == .submitting,
                    failed: liveState.stage == .failed && liveState.report != nil
                )
            }
            .padding(14)
            .background(
                RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                    .fill(palette.recessedTray)
            )
            .overlay(
                RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                    .strokeBorder(palette.cardBorder, lineWidth: 0.8)
            )

            if !liveState.message.isEmpty {
                Text(liveState.message)
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(liveState.stage == .failed ? palette.dangerRed : palette.labelColor)
                    .multilineTextAlignment(.center)
                    .lineSpacing(2)
            }

            if liveState.stage == .done || liveState.stage == .failed {
                ShieldPrimaryButton(title: "完成", palette: palette, action: onDismiss)
            }

            Spacer(minLength: 4)
        }
        .padding(.horizontal, 22)
        .padding(.vertical, 14)
        .background(palette.cardSurface.ignoresSafeArea())
        .presentationDetents([.medium])
        .interactiveDismissDisabled(liveState.stage == .probing || liveState.stage == .submitting)
    }

    private var headlineText: String {
        switch liveState.stage {
        case .probing: return "正在执行手机端四源实测…"
        case .submitting: return "实测完成，正在回传桌面端…"
        case .done: return "手机纯净度体检已同步回传"
        case .failed: return "协同体检未能完成"
        }
    }

    private func stepRow(title: String, done: Bool, active: Bool, failed: Bool) -> some View {
        HStack(spacing: 10) {
            ZStack {
                Circle()
                    .fill(
                        done ? palette.safeGreen :
                            (failed ? palette.dangerRed : (active ? palette.accentPillBg : palette.cardSurface))
                    )
                    .frame(width: 20, height: 20)
                if done {
                    Image(systemName: "checkmark")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundColor(.white)
                } else if failed {
                    Image(systemName: "xmark")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundColor(.white)
                } else if active {
                    ProgressView()
                        .scaleEffect(0.65)
                        .tint(palette.claudeCoral)
                }
            }
            Text(title)
                .font(ShieldMobileType.captionRegular)
                .foregroundColor((done || active) ? palette.inkPrimary : palette.subtleLabelColor)
                .lineLimit(1)
            Spacer()
        }
    }
}
