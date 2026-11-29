import Cocoa
import SwiftUI

// MARK: - Launch Guard Interception Modal (640pt Wide · Refined Mineral Amber / Coral Warning)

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
    let onCancel: () -> Void
    let onRecheck: () -> Void
    let onForceLaunch: () -> Void

    @Environment(\.colorScheme) private var colorScheme
    @StateObject private var appeared = LocalState(false)

    private var isDark: Bool { colorScheme == .dark }
    private var palette: ShieldPalette { ShieldPalette(isDark: isDark) }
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
            palette.canvasBg

            (state.passedAndLaunching
                ? palette.topAtmosphereGlow(isSafe: true)
                : palette.warningAtmosphereGlow(critical: ctx.isCritical))
                .frame(height: 170)
                .allowsHitTesting(false)

            VStack(alignment: .leading, spacing: 18) {
                headerSection

                if let p = ctx.purity {
                    HStack(alignment: .top, spacing: 14) {
                        ipComparisonCard
                            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                        puritySummaryCard(p)
                            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                } else {
                    ipComparisonCard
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
        .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 20, style: .continuous)
                .strokeBorder(
                    LinearGradient(
                        colors: [
                            accentColor.opacity(isDark ? 0.50 : 0.36),
                            palette.cardBorder
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    ),
                    lineWidth: 1.0
                )
        )
        .shadow(color: Color.black.opacity(isDark ? 0.58 : 0.24), radius: 30, y: 14)
        .shieldBlurCondense(appeared.value, scale: 0.94, blur: 3)
        .onAppear { appeared.value = true }
    }

    // MARK: Header

    private var headerSection: some View {
        HStack(alignment: .top, spacing: 14) {
            ZStack {
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .fill(accentColor.opacity(isDark ? 0.18 : 0.12))
                    .frame(width: 48, height: 48)
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .strokeBorder(accentColor.opacity(isDark ? 0.38 : 0.26), lineWidth: 1)
                    .frame(width: 48, height: 48)
                Image(systemName: state.passedAndLaunching
                      ? "checkmark.shield.fill"
                      : (ctx.isCritical ? "exclamationmark.shield.fill" : "shield.lefthalf.filled"))
                    .font(.system(size: 22, weight: .semibold))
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

    // MARK: Left Column — IP Drift & Channel Comparison

    private var ipComparisonCard: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 7) {
                Image(systemName: "arrow.left.arrow.right.circle.fill")
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundColor(accentColor)
                Text(ctx.ipChangedFromLast ? "出口 IP 变化记录" : "出口通道核对")
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(palette.inkPrimary)
                Spacer()
                if let loc = ctx.claudeLoc, !loc.isEmpty {
                    Text("节点 · \(loc)")
                        .font(ShieldType.monoCaption)
                        .foregroundColor(palette.subtleLabelColor)
                }
            }

            if ctx.ipChangedFromLast, let lastIP = ctx.lastLaunchIP {
                VStack(spacing: 8) {
                    ipRowBox(label: "上次安全启动 IP", value: lastIP, tint: palette.labelColor, highlighted: false)
                    HStack {
                        Spacer()
                        Image(systemName: "arrow.down")
                            .font(.system(size: 11, weight: .bold))
                            .foregroundColor(accentColor)
                        Spacer()
                    }
                    ipRowBox(label: "当前实际出口 IP", value: ctx.currentIP, tint: accentColor, highlighted: true)
                }
            } else {
                ipRowBox(
                    label: "当前出口 IP",
                    value: ctx.currentIP,
                    tint: ctx.gateOK ? palette.safeGreen : accentColor,
                    highlighted: !ctx.gateOK
                )
            }

            VStack(alignment: .leading, spacing: 7) {
                Text("三项通道对比")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.subtleLabelColor)

                HStack(spacing: 8) {
                    let expectedValid = !ctx.expectedIP.isEmpty && ctx.expectedIP != "未配置" && ctx.expectedIP != "检测中..."
                    channelTile(label: "绑定节点", value: ctx.expectedIP, ok: expectedValid)
                    channelTile(label: "代理出口", value: ctx.currentIP, ok: expectedValid && ctx.currentIP == ctx.expectedIP)
                    channelTile(label: "全局出口", value: ctx.tunIP, ok: expectedValid && ctx.tunIP == ctx.expectedIP)
                }
            }
        }
        .padding(16)
        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(palette.cardSurface))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.85))
    }

    private func ipRowBox(label: String, value: String, tint: Color, highlighted: Bool) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 3) {
                Text(label)
                    .font(ShieldType.captionMedium)
                    .foregroundColor(palette.subtleLabelColor)
                Text(value)
                    .font(ShieldType.monoHeadline)
                    .foregroundColor(highlighted ? tint : palette.inkPrimary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
            Spacer()
            if highlighted {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.system(size: 14))
                    .foregroundColor(tint)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(highlighted ? tint.opacity(isDark ? 0.16 : 0.09) : palette.recessedTray)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(highlighted ? tint.opacity(0.36) : Color.clear, lineWidth: 0.8)
        )
    }

    private func channelTile(label: String, value: String, ok: Bool) -> some View {
        let color = ok ? palette.safeGreen : palette.dangerRed
        return VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 4.5) {
                Circle().fill(color).frame(width: 6, height: 6)
                Text(label)
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(palette.labelColor)
            }
            Text(value)
                .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                .foregroundColor(ok ? palette.inkPrimary : palette.dangerRed)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 9)
        .padding(.vertical, 8)
        .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(color.opacity(isDark ? 0.11 : 0.065)))
        .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(color.opacity(0.24), lineWidth: 0.7))
    }

    // MARK: Right Column — Purity Gauge & Risk Breakdown

    private func puritySummaryCard(_ p: PurityReport) -> some View {
        let pc = purityColor(p.purity_score)
        let riskFactors = p.factors
            .filter { $0.severity != "good" }
            .sorted { $0.penalty < $1.penalty }
            .prefix(3)

        return VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 14) {
                ZStack {
                    Circle()
                        .stroke(pc.opacity(isDark ? 0.22 : 0.15), lineWidth: 5.5)
                    Circle()
                        .trim(from: 0, to: CGFloat(max(0, min(100, p.purity_score))) / 100.0)
                        .stroke(pc, style: StrokeStyle(lineWidth: 5.5, lineCap: .round))
                        .rotationEffect(.degrees(-90))
                        .animation(ShieldMotion.decelEase, value: p.purity_score)
                    VStack(spacing: 0) {
                        Text("\(p.purity_score)")
                            .font(.system(size: 18, weight: .bold, design: .rounded))
                            .foregroundColor(pc)
                        Text("\(p.grade) 级")
                            .font(ShieldType.caption2Semibold)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                }
                .frame(width: 58, height: 58)

                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 6) {
                        Text("纯净度评估")
                            .font(ShieldType.body2Semibold)
                            .foregroundColor(palette.inkPrimary)
                        Text("安全线 ≥ \(ctx.threshold)")
                            .font(.system(size: 11, weight: .semibold, design: .monospaced))
                            .foregroundColor(p.purity_score >= ctx.threshold ? palette.safeGreen : pc)
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .background(Capsule().fill((p.purity_score >= ctx.threshold ? palette.safeGreen : pc).opacity(isDark ? 0.18 : 0.10)))
                    }
                    Text(p.verdict)
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.inkPrimary.opacity(0.86))
                        .lineLimit(1)
                    Text("\(p.ip_type) · \(p.country_code) · \(p.city)")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                }
                Spacer(minLength: 0)
            }

            if !riskFactors.isEmpty {
                Rectangle().fill(palette.dividerColor).frame(height: 1)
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
                                    .lineLimit(2)
                            }
                            Spacer(minLength: 4)
                            if f.penalty < 0 {
                                Text("\(f.penalty)")
                                    .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                                    .foregroundColor(fc)
                                    .padding(.horizontal, 6)
                                    .padding(.vertical, 2)
                                    .background(RoundedRectangle(cornerRadius: 5, style: .continuous).fill(fc.opacity(isDark ? 0.18 : 0.10)))
                            }
                        }
                    }
                }
            } else {
                HStack(spacing: 7) {
                    Image(systemName: "checkmark.circle.fill")
                        .foregroundColor(palette.safeGreen)
                    Text(ctx.ipChangedFromLast ? "IP 纯净度表现良好，本次拦截仅因出口 IP 变动" : "IP 纯净度表现良好，本次拦截因出口通道校验未通过")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.labelColor)
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.safeGreen.opacity(isDark ? 0.12 : 0.07)))
            }
        }
        .padding(16)
        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(palette.cardSurface))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.85))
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

            ShieldGhostButton(
                title: "忽略风险强制启动",
                icon: "exclamationmark.triangle",
                tone: ctx.isCritical ? .danger : .warn,
                isEnabled: !state.isRechecking && !state.passedAndLaunching,
                palette: palette,
                action: onForceLaunch
            )
            .help("忽略本次拦截，仍通过代理保护启动 Claude 桌面版")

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

        let view = LaunchGuardView(
            state: guardState,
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
                guard self?.state?.passedAndLaunching != true else { return }
                let ip = guardState?.context.currentIP
                self?.dismiss()
                viewModel?.executeDesktopLaunch(force: true, recordIP: ip)
            }
        )

        let hc = NSHostingController(rootView: view)
        let panel = LaunchGuardPanel(
            contentRect: NSRect(x: 0, y: 0, width: 640, height: 390),
            styleMask: [.borderless, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        panel.contentViewController = hc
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
        guard let panel = panel, let contentView = panel.contentView else { return }
        contentView.layoutSubtreeIfNeeded()
        let fitting = contentView.fittingSize
        if fitting.width > 0 && fitting.height > 0 {
            panel.setContentSize(NSSize(width: 640, height: ceil(fitting.height)))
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
        recheckTask?.cancel()
        recheckTask = nil
        panel?.orderOut(nil)
        panel?.close()
        panel = nil
        state = nil
    }
}
