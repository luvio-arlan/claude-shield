import SwiftUI

/// What one-tap setup actually did, step by step (mirrors Android `OneTapSetupSheet.kt`).
/// A step only turns green after it is confirmed: delivery = the client downloaded the profile,
/// verification = a fresh audit with a supported exit and no DNS / IPv6 leak.
public struct OneTapSetupSheet: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    let state: OneTapSetupState
    @Environment(\.colorScheme) private var colorScheme

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    private enum StepStatus { case pending, running, done, failed }

    public init(viewModel: ShieldMobileViewModel, state: OneTapSetupState) {
        self.viewModel = viewModel
        self.state = state
    }

    private var generated: Bool {
        (state.stage != .preparing && state.stage != .failed) || (state.stage == .failed && state.rulesCount > 0)
    }
    private var received: Bool { state.stage == .received }
    private var verified: Bool { state.verify == .passed }

    private var headline: (String, String) {
        if verified { return ("全部完成", "Claude 已在防护下运行") }
        switch state.stage {
        case .preparing: return ("正在生成配置", "马上就好")
        case .waitingClient: return ("请在 \(state.appName) 里点「确定」", "导入后回到这里")
        case .received: return ("\(state.appName) 已收到配置", "在 \(state.appName) 里启动代理，再回来检测")
        case .notConfirmed: return ("没有完成导入", state.message)
        case .failed: return ("配置没有完成", state.message)
        }
    }

    private var heroStatus: StepStatus {
        if verified { return .done }
        if state.verify == .failed || state.stage == .failed || state.stage == .notConfirmed { return .failed }
        if received && state.verify == .idle { return .done }
        return .running
    }

    public var body: some View {
        VStack(spacing: 0) {
            hero
                .padding(.top, 28)
                .padding(.bottom, 22)
            VStack(spacing: 10) {
                stepRow("生成防护配置",
                        state.rulesCount > 0 ? "\(state.rulesCount) 条防泄露规则 · Claude 独立出口" : "",
                        state.stage == .preparing ? .running : (state.stage == .failed && !generated ? .failed : (generated ? .done : .pending)))
                stepRow("保留你的节点",
                        state.airportHost.isEmpty ? "" : "来自 \(state.airportHost) · 自动更新",
                        generated ? .done : .pending)
                stepRow("写入 \(state.appName)", deliveryDetail, deliveryStatus)
                stepRow("验证出口", verifyDetail, verifyStatus)
            }
            .padding(.horizontal, 20)
            Spacer(minLength: 16)
            actions
                .padding(.horizontal, 20)
                .padding(.bottom, 20)
        }
        .background(palette.canvasBg.ignoresSafeArea())
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .interactiveDismissDisabled(state.stage == .preparing)
    }

    private var hero: some View {
        let (title, sub) = headline
        let tint: Color = {
            switch heroStatus {
            case .done: return palette.safeGreen
            case .failed: return palette.warnAmber
            default: return palette.claudeCoral
            }
        }()
        return VStack(spacing: 12) {
            ZStack {
                Circle().fill(tint.opacity(palette.isDark ? 0.22 : 0.14)).frame(width: 76, height: 76)
                switch heroStatus {
                case .done:
                    Image(systemName: "checkmark")
                        .font(.system(size: 30, weight: .bold))
                        .foregroundColor(tint)
                        .transition(.scale.combined(with: .opacity))
                case .failed:
                    Image(systemName: "exclamationmark")
                        .font(.system(size: 30, weight: .bold))
                        .foregroundColor(tint)
                default:
                    ShieldBrandMark(size: 44)
                }
            }
            .animation(ShieldMobileMotion.snappySpring, value: verified)
            Text(title)
                .font(ShieldMobileType.title2)
                .foregroundColor(palette.inkPrimary)
                .multilineTextAlignment(.center)
            if !sub.isEmpty {
                Text(sub)
                    .font(ShieldMobileType.subheadRegular)
                    .foregroundColor(palette.labelColor)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.horizontal, 24)
    }

    private var deliveryDetail: String {
        switch state.stage {
        case .waitingClient: return "等待导入…"
        case .received: return "已导入「Claude Shield 防护版」"
        case .notConfirmed: return "未收到导入请求"
        default: return ""
        }
    }

    private var deliveryStatus: StepStatus {
        switch state.stage {
        case .received: return .done
        case .waitingClient: return .running
        case .notConfirmed: return .failed
        case .failed: return generated ? .failed : .pending
        case .preparing: return .pending
        }
    }

    private var verifyDetail: String {
        switch state.verify {
        case .idle: return received ? "启动代理后点下方按钮" : ""
        case .running: return "正在检测出口与泄露…"
        case .passed, .failed: return state.verifyDetail
        }
    }

    private var verifyStatus: StepStatus {
        switch state.verify {
        case .idle: return .pending
        case .running: return .running
        case .passed: return .done
        case .failed: return .failed
        }
    }

    private func stepRow(_ title: String, _ detail: String, _ status: StepStatus) -> some View {
        HStack(alignment: .center, spacing: 12) {
            ZStack {
                Circle()
                    .fill(statusFill(status))
                    .frame(width: 28, height: 28)
                switch status {
                case .done:
                    Image(systemName: "checkmark").font(.system(size: 12, weight: .bold)).foregroundColor(.white)
                case .failed:
                    Image(systemName: "exclamationmark").font(.system(size: 12, weight: .bold)).foregroundColor(.white)
                case .running:
                    ProgressView().controlSize(.small).tint(palette.claudeCoral)
                case .pending:
                    Circle().fill(palette.subtleLabelColor.opacity(0.5)).frame(width: 6, height: 6)
                }
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(ShieldMobileType.subheadSemibold)
                    .foregroundColor(status == .pending ? palette.subtleLabelColor : palette.inkPrimary)
                if !detail.isEmpty {
                    Text(detail)
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(status == .failed ? palette.warnAmber : palette.labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .background(RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous).fill(palette.cardSurface))
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.75)
        )
        .animation(ShieldMobileMotion.easeOut, value: status)
    }

    private func statusFill(_ status: StepStatus) -> Color {
        switch status {
        case .done: return palette.safeGreen
        case .failed: return palette.warnAmber
        case .running: return palette.claudeCoral.opacity(0.14)
        case .pending: return palette.recessedTray
        }
    }

    @ViewBuilder
    private var actions: some View {
        VStack(spacing: 10) {
            if verified {
                ShieldPrimaryButton(title: "完成", height: 50, accentFill: palette.safeGreen, palette: palette) {
                    viewModel.dismissOneTapSetup()
                }
            } else if received {
                ShieldPrimaryButton(
                    title: state.verify == .failed ? "重新检测" : "检测是否生效",
                    icon: "checkmark.shield",
                    height: 50,
                    accentFill: palette.claudeCoral,
                    loading: state.verify == .running,
                    palette: palette
                ) {
                    Task { await viewModel.verifyOneTapSetup() }
                }
                ShieldSecondaryButton(title: "稍后再说", height: 46, palette: palette) {
                    viewModel.dismissOneTapSetup()
                }
            } else if state.stage == .failed || state.stage == .notConfirmed {
                ShieldPrimaryButton(title: "再试一次", icon: "arrow.clockwise", height: 50, accentFill: palette.claudeCoral, palette: palette) {
                    viewModel.retryOneTapSetup()
                }
                ShieldSecondaryButton(title: "关闭", height: 46, palette: palette) {
                    viewModel.dismissOneTapSetup()
                }
            } else {
                ShieldSecondaryButton(title: "关闭", height: 46, palette: palette) {
                    viewModel.dismissOneTapSetup()
                }
            }
        }
    }
}
