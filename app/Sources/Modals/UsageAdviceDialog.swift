import Cocoa
import Combine
import SwiftUI

@MainActor
final class UsageAdviceState: ObservableObject {
    @Published var finding: UsageFindingModel
    @Published var report: UsageReportModel?
    @Published var isBlocking: Bool = false

    init(finding: UsageFindingModel, report: UsageReportModel?) {
        self.finding = finding
        self.report = report
    }
}

private struct UsageAdviceTip: Identifiable {
    let id: String
    let icon: String
    let tone: ShieldTone
    let title: String
    let badge: String?
    let detail: String
}

struct UsageAdviceDialogView: View {
    @ObservedObject var state: UsageAdviceState
    let usesNativeGlass: Bool
    let onClose: () -> Void
    let onAcknowledge: () -> Void
    let onOpenSettings: () -> Void
    let onBlockAI: () -> Void

    @ObservedObject private var glass = ShieldGlassAppearance.shared
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @StateObject private var appeared = LocalState(ShieldSnapshot.isRendering)

    private var isDark: Bool { colorScheme == .dark }
    private var palette: ShieldPalette { glass.palette(isDark: isDark, reduceTransparency: reduceTransparency) }
    private var finding: UsageFindingModel { state.finding }
    private var report: UsageReportModel? { state.report }
    private var accentColor: Color { palette.warnAmber }

    private var headline: String {
        if finding.isAIDriven { return finding.title }
        if report?.isWarmupWindow == true { return "新环境观察期，建议轻度使用" }
        return "放慢一下节奏，先歇口气吧"
    }

    private var badgeText: String {
        if finding.isAIDriven { return "后台调用" }
        if let warmup = report?.warmupBadgeText { return warmup }
        return "近 1 小时偏高"
    }

    private var subtitle: String {
        if finding.isAIDriven {
            return finding.detail
        }
        if report?.isWarmupWindow == true {
            return "环境重置后的前 72 小时处于新环境观察期，建议改用轻量对话与小步改动，留出自然的休息间隔。"
        }
        return "最近一小时使用密度明显高于日常手动节奏。适度停顿、控制频率并及时开新会话，既能让大脑喘口气，也更平稳。"
    }

    private var adviceTips: [UsageAdviceTip] {
        if finding.isAIDriven {
            let driver = finding.driver ?? "外部工具"
            return [
                UsageAdviceTip(
                    id: "api-key",
                    icon: "key.fill",
                    tone: .warn,
                    title: "自动化任务改用按量付费 API Key",
                    badge: "建议优先",
                    detail: "订阅账号更适合本人交互式使用；需要外部工具或脚本持续调用时，为对应环境单独配置 API Key 会更稳妥。"
                ),
                UsageAdviceTip(
                    id: "strict",
                    icon: "hand.raised.fill",
                    tone: .info,
                    title: "一键结束或开启「严格模式」",
                    badge: nil,
                    detail: "可以直接结束当前由 \(driver) 发起的后台调用；若希望以后自动挡住此类代跑，可在用法守则中打开严格模式。"
                ),
                UsageAdviceTip(
                    id: "pace",
                    icon: "cup.and.saucer.fill",
                    tone: .good,
                    title: "减少后台并发，聚焦手头主任务",
                    badge: nil,
                    detail: "避免多个工具与桌面会话同时满负荷运转，按阶段逐步推进更省额度也更容易掌控。"
                ),
            ]
        }

        var tips: [UsageAdviceTip] = [
            UsageAdviceTip(
                id: "rest",
                icon: "cup.and.saucer.fill",
                tone: .good,
                title: report?.isWarmupWindow == true ? "每段对话后歇息 20–30 分钟" : "先歇息 15–30 分钟",
                badge: "最有效",
                detail: "离开屏幕喝杯水、起身走动一下。本地统计按最近 1 小时滚动计算，稍微停顿片刻，峰值密度就会自然回落。"
            )
        ]

        let cacheTip = UsageAdviceTip(
            id: "cache",
            icon: "arrow.triangle.2.circlepath",
            tone: report?.isCacheElevated == true ? .warn : .info,
            title: "新开对话，减少超长上下文缓存",
            badge: report?.isCacheElevated == true ? "本次偏高" : nil,
            detail: "单个长对话会反复触发全量缓存读写与自动压缩。完成阶段目标后顺手开新会话或清理上下文，负载会立刻轻很多。"
        )
        let cadenceTip = UsageAdviceTip(
            id: "cadence",
            icon: "slider.horizontal.3",
            tone: report?.isTurnsElevated == true ? .warn : .info,
            title: "控制提问频率，合并零散指令",
            badge: report?.isTurnsElevated == true ? "本次偏高" : nil,
            detail: "把连续碎问整理成一次清晰的需求再发送，给每轮回复留出阅读与核对间隔，避免高频连发或自动循环重试。"
        )

        if report?.isCacheElevated == true {
            tips.append(cacheTip)
            tips.append(cadenceTip)
        } else {
            tips.append(cadenceTip)
            tips.append(cacheTip)
        }

        let sessions = report?.sessions ?? 0
        if sessions >= 2 {
            tips.append(
                UsageAdviceTip(
                    id: "sessions",
                    icon: "square.stack.3d.up",
                    tone: sessions >= 3 ? .warn : .info,
                    title: "收拢并行会话窗口",
                    badge: "当前 \(sessions) 个",
                    detail: "多个 Claude 会话同时运行会叠加单位小时调用密度，建议先保留 1–2 个主窗口专注推进，其余稍后再继续。"
                )
            )
        }
        return tips
    }

    var body: some View {
        ZStack(alignment: .top) {
            sheetSurface

            LinearGradient(
                colors: [
                    accentColor.opacity(isDark ? 0.14 : 0.085),
                    accentColor.opacity(isDark ? 0.03 : 0.015),
                    .clear
                ],
                startPoint: .top,
                endPoint: .bottom
            )
            .frame(height: 112)
            .allowsHitTesting(false)

            LinearGradient(
                colors: [
                    accentColor.opacity(isDark ? 0.30 : 0.20),
                    accentColor.opacity(isDark ? 0.88 : 0.78),
                    accentColor.opacity(isDark ? 0.30 : 0.20)
                ],
                startPoint: .leading,
                endPoint: .trailing
            )
            .frame(height: 2.5)
            .allowsHitTesting(false)

            VStack(alignment: .leading, spacing: 16) {
                headerSection

                if !finding.isAIDriven, let report, report.hasStructuredHourlyMetrics {
                    metricsOverviewCard(report)
                }

                adviceSection

                HStack(spacing: 6) {
                    Image(systemName: "info.circle")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundColor(palette.subtleLabelColor)
                    Text("以上建议基于本机记录，旨在帮助你保持平稳的使用节奏，无法保证账号不被封禁。")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                        .fixedSize(horizontal: false, vertical: true)
                }

                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(height: 1)

                footerBar
            }
            .padding(22)
        }
        .frame(width: 520)
        .fixedSize(horizontal: false, vertical: true)
        .clipShape(RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous))
        .overlay(sheetBorder)
        .shieldBlurCondense(appeared.value, scale: 0.96, blur: 2.0)
        .onAppear { appeared.value = true }
    }

    @ViewBuilder
    private var sheetSurface: some View {
        ShieldGlassSurfaceBackground(
            role: .dialog,
            palette: palette,
            usesNativePanelGlass: usesNativeGlass
        )
    }

    @ViewBuilder
    private var sheetBorder: some View {
        let shape = RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous)
        if usesNativeGlass && !reduceTransparency {
            shape.strokeBorder(accentColor.opacity(isDark ? 0.24 : 0.18), lineWidth: 0.8)
        } else {
            shape.strokeBorder(
                LinearGradient(
                    colors: [
                        accentColor.opacity(isDark ? 0.32 : 0.22),
                        palette.cardBorder,
                        palette.cardBorder
                    ],
                    startPoint: .top,
                    endPoint: .bottom
                ),
                lineWidth: 1.0
            )
        }
    }

    private var headerSection: some View {
        HStack(alignment: .top, spacing: 13) {
            ZStack {
                RoundedRectangle(cornerRadius: 13, style: .continuous)
                    .fill(accentColor.opacity(isDark ? 0.17 : 0.10))
                    .frame(width: 44, height: 44)
                RoundedRectangle(cornerRadius: 13, style: .continuous)
                    .strokeBorder(accentColor.opacity(isDark ? 0.34 : 0.24), lineWidth: 0.8)
                    .frame(width: 44, height: 44)
                Image(systemName: finding.isAIDriven ? "person.crop.circle.badge.exclamationmark" : "cup.and.saucer.fill")
                    .font(.system(size: 19, weight: .semibold))
                    .foregroundColor(accentColor)
            }

            VStack(alignment: .leading, spacing: 5) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(headline)
                        .font(ShieldType.title3)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                    ShieldTitleBadge(text: badgeText, tone: .warn, dot: true, palette: palette)
                }

                Text(subtitle)
                    .font(ShieldType.body2Regular)
                    .foregroundColor(palette.labelColor)
                    .lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
            }

            Spacer(minLength: 4)

            ShieldCloseButton(size: 26, helpText: "关闭窗口", palette: palette, action: onClose)
        }
    }

    private func metricsOverviewCard(_ report: UsageReportModel) -> some View {
        HStack(spacing: 8) {
            if let tokens = report.hourly_output_tokens {
                usageMeterCell(
                    title: "输出 token",
                    value: UsageReportModel.formatWan(tokens),
                    baseline: "基准 \(UsageReportModel.formatWan(report.outputLimit))",
                    ratio: Double(tokens) / Double(max(1, report.outputLimit)),
                    elevated: report.isOutputElevated
                )
            }
            if let turns = report.hourly_turns, turns > 0 {
                usageMeterCell(
                    title: "模型调用",
                    value: "\(turns) 次",
                    baseline: "基准 \(report.turnsLimit) 次",
                    ratio: Double(turns) / Double(max(1, report.turnsLimit)),
                    elevated: report.isTurnsElevated
                )
            }
            if let cache = report.hourly_cache_tokens, cache > 0 {
                usageMeterCell(
                    title: "缓存读写",
                    value: UsageReportModel.formatWan(cache),
                    baseline: "基准 \(UsageReportModel.formatWan(report.cacheLimit))",
                    ratio: Double(cache) / Double(max(1, report.cacheLimit)),
                    elevated: report.isCacheElevated
                )
            }
            if report.sessions > 0 {
                usageMeterCell(
                    title: "并行会话",
                    value: "\(report.sessions) 个",
                    baseline: report.sessions >= 3 ? "建议 1–2 个" : "运行中",
                    ratio: Double(report.sessions) / 3.0,
                    elevated: report.sessions >= 3
                )
            }
        }
    }

    private func usageMeterCell(title: String, value: String, baseline: String, ratio: Double, elevated: Bool) -> some View {
        let tint = elevated ? palette.warnAmber : palette.titaniumAccent
        return VStack(alignment: .leading, spacing: 5) {
            Text(title)
                .font(ShieldType.captionMedium)
                .foregroundColor(elevated ? palette.warnAmber : palette.subtleLabelColor)
                .lineLimit(1)
            Text(value)
                .font(.system(size: 15, weight: .bold, design: .rounded))
                .foregroundColor(elevated ? palette.warnAmber : palette.inkPrimary)
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.85)
            ShieldMeterBar(value: min(1.0, max(0.06, ratio)), tint: tint, palette: palette, height: 3.5)
            Text(baseline)
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)
                .minimumScaleFactor(0.85)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 9)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            ZStack {
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(palette.dialogCardSurface)
                if elevated {
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .fill(palette.warnAmber.opacity(isDark ? 0.16 : 0.09))
                }
            }
        )
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(elevated ? palette.warnAmber.opacity(isDark ? 0.34 : 0.25) : palette.cardBorder, lineWidth: 0.75)
        )
    }

    private var adviceSection: some View {
        VStack(alignment: .leading, spacing: 9) {
            Text("调节建议")
                .font(ShieldType.captionSemibold)
                .foregroundColor(palette.subtleLabelColor)
                .padding(.leading, 2)

            VStack(spacing: 8) {
                ForEach(adviceTips) { tip in
                    adviceRow(tip)
                }
            }
        }
    }

    private func adviceRow(_ tip: UsageAdviceTip) -> some View {
        let tint = palette.color(for: tip.tone)
        return HStack(alignment: .top, spacing: 11) {
            ZStack {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill(tint.opacity(isDark ? 0.16 : 0.10))
                    .frame(width: 32, height: 32)
                Image(systemName: tip.icon)
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundColor(tint)
            }
            .padding(.top, 1)

            VStack(alignment: .leading, spacing: 3.5) {
                HStack(alignment: .firstTextBaseline, spacing: 7) {
                    Text(tip.title)
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                    if let badge = tip.badge {
                        ShieldTitleBadge(text: badge, tone: tip.tone, dot: false, palette: palette)
                    }
                }
                Text(tip.detail)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .lineSpacing(2.5)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .shieldGlassCard(radius: 12, fill: palette.dialogCardSurface, shadowRadius: 4, shadowY: 1.5, palette: palette)
    }

    private var footerBar: some View {
        HStack(spacing: 10) {
            ShieldGhostButton(title: "用法守则设置", icon: "gearshape", palette: palette, action: onOpenSettings)

            Spacer(minLength: 8)

            if finding.isAIDriven {
                ShieldSecondaryButton(
                    title: "结束这个调用",
                    icon: "stop.circle",
                    tone: .warn,
                    isLoading: state.isBlocking,
                    height: 36,
                    palette: palette,
                    action: onBlockAI
                )
                ShieldPrimaryButton(title: "知道了", height: 36, palette: palette, action: onAcknowledge)
                    .keyboardShortcut(.cancelAction)
            } else {
                ShieldSecondaryButton(title: "稍后再说", tone: .neutral, height: 36, palette: palette, action: onClose)
                    .keyboardShortcut(.cancelAction)
                ShieldPrimaryButton(title: "好的，先歇一会", icon: "checkmark", height: 36, palette: palette, action: onAcknowledge)
            }
        }
    }
}

final class UsageAdvicePanel: NSPanel {
    var onEscape: (() -> Void)?
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }
    override func cancelOperation(_ sender: Any?) {
        onEscape?()
    }
}

@MainActor
final class UsageAdviceWindowController {
    private var panel: UsageAdvicePanel?
    private var state: UsageAdviceState?
    private var hostingView: NSHostingView<UsageAdviceDialogView>?

    func show(finding: UsageFindingModel, viewModel: ShieldViewModel, userInitiated: Bool) {
        if let existing = panel, let existingState = state {
            existingState.finding = finding
            existingState.report = viewModel.usageReport
            existingState.isBlocking = viewModel.usageBlockingIDs.contains(finding.id)
            resize(existing, recenter: false)
            if userInitiated {
                existing.makeKeyAndOrderFront(nil)
                NSApp.activate(ignoringOtherApps: true)
            } else {
                existing.orderFrontRegardless()
            }
            return
        }

        let adviceState = UsageAdviceState(finding: finding, report: viewModel.usageReport)
        adviceState.isBlocking = viewModel.usageBlockingIDs.contains(finding.id)
        self.state = adviceState

        let useNativeGlass = ShieldGlassPanelHost.supportsNativePanelGlass

        let view = UsageAdviceDialogView(
            state: adviceState,
            usesNativeGlass: useNativeGlass,
            onClose: { [weak self] in
                self?.dismiss()
            },
            onAcknowledge: { [weak self, weak viewModel, weak adviceState] in
                if let f = adviceState?.finding {
                    viewModel?.dismissUsageFinding(f)
                }
                self?.dismiss()
            },
            onOpenSettings: { [weak self, weak viewModel] in
                self?.dismiss()
                viewModel?.openDashboard(section: .settings, isFirstRun: false)
            },
            onBlockAI: { [weak self, weak viewModel, weak adviceState] in
                guard let f = adviceState?.finding else { return }
                adviceState?.isBlocking = true
                viewModel?.blockAIDrivenClaude(f)
                self?.dismiss()
            }
        )

        let styleMask: NSWindow.StyleMask = userInitiated
            ? [.borderless, .fullSizeContentView]
            : [.nonactivatingPanel, .borderless, .fullSizeContentView]
        let p = UsageAdvicePanel(
            contentRect: NSRect(x: 0, y: 0, width: 520, height: 420),
            styleMask: styleMask,
            backing: .buffered,
            defer: false
        )
        p.isFloatingPanel = true
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = true
        p.level = .floating
        p.isMovableByWindowBackground = true
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        p.hidesOnDeactivate = false
        p.onEscape = { [weak self] in self?.dismiss() }

        let host = NSHostingView(rootView: view)
        self.hostingView = host
        ShieldGlassPanelHost.install(hostingView: host, in: p, cornerRadius: ShieldRadius.sheet)

        self.panel = p
        resize(p, recenter: true)
        ShieldSoundEngine.shared.play(.sheetOpen)
        if userInitiated {
            p.makeKeyAndOrderFront(nil)
            NSApp.activate(ignoringOtherApps: true)
        } else {
            p.orderFrontRegardless()
        }
    }

    func refreshIfOpen(viewModel: ShieldViewModel) {
        guard let panel, let state else { return }
        state.report = viewModel.usageReport
        state.isBlocking = viewModel.usageBlockingIDs.contains(state.finding.id)
        if let updated = viewModel.usageReport?.allFindings.first(where: { $0.id == state.finding.id }) {
            state.finding = updated
        }
        resize(panel, recenter: false)
    }

    func dismiss() {
        if panel != nil {
            ShieldSoundEngine.shared.play(.sheetClose)
        }
        panel?.orderOut(nil)
        panel?.contentView = nil
        panel?.close()
        panel = nil
        hostingView = nil
        state = nil
    }

    private func resize(_ panel: UsageAdvicePanel, recenter: Bool) {
        guard let host = hostingView else { return }
        let oldFrame = panel.frame
        host.frame = NSRect(x: 0, y: 0, width: 520, height: 10)
        host.layoutSubtreeIfNeeded()
        let fitting = host.fittingSize
        let size = NSSize(width: 520, height: max(260, ceil(fitting.height)))
        if !recenter && abs(oldFrame.size.height - size.height) < 1 {
            // Always restore host.frame after height-10 measurement so the dialog never collapses to 10px.
            host.frame = NSRect(origin: .zero, size: oldFrame.size)
            return
        }
        panel.setContentSize(size)
        panel.contentView?.frame = NSRect(origin: .zero, size: size)
        host.frame = NSRect(origin: .zero, size: size)

        if recenter {
            if let screen = NSScreen.main ?? NSScreen.screens.first {
                let vf = screen.visibleFrame
                let origin = NSPoint(
                    x: round(vf.midX - size.width / 2),
                    y: round(vf.midY - size.height / 2 + 20)
                )
                panel.setFrameOrigin(origin)
            } else {
                panel.center()
            }
        } else {
            let newY = oldFrame.maxY - size.height
            panel.setFrameOrigin(NSPoint(x: oldFrame.origin.x, y: newY))
        }
    }
}
