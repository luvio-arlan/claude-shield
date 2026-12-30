import Cocoa
import SwiftUI

struct StatusBarHoverModel: Equatable {
    let tone: ShieldTone
    let badge: String
    let showDot: Bool
    let isSafe: Bool
    let exitIP: String?
    let regionFull: String?
    let spaceName: String?
    let spaceColor: String?
    let apiWarmMs: Int?
    let apiP95Ms: Int?
    let apiJitterMs: Int?
    let purityScore: Int?
    let purityGrade: String?
    let statusDetail: String?
    let usageAlertTitle: String?
    let accessibilitySummary: String

    static let initial = StatusBarHoverModel(
        tone: .info,
        badge: "检测中",
        showDot: true,
        isSafe: false,
        exitIP: nil,
        regionFull: nil,
        spaceName: nil,
        spaceColor: nil,
        apiWarmMs: nil,
        apiP95Ms: nil,
        apiJitterMs: nil,
        purityScore: nil,
        purityGrade: nil,
        statusDetail: "Claude Shield 正在检测网络出口…",
        usageAlertTitle: nil,
        accessibilitySummary: "Claude Shield 正在检测网络出口…"
    )
}

@MainActor
final class StatusBarHoverState: ObservableObject {
    @Published var model: StatusBarHoverModel = .initial
}

struct StatusBarHoverCardView: View {
    @ObservedObject var state: StatusBarHoverState
    let usesNativeGlass: Bool

    @ObservedObject private var glass = ShieldGlassAppearance.shared
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var isDark: Bool { colorScheme == .dark }
    private var palette: ShieldPalette { glass.palette(isDark: isDark, reduceTransparency: reduceTransparency) }
    private var model: StatusBarHoverModel { state.model }
    private var accentColor: Color { palette.color(for: model.tone) }
    private var cornerRadius: CGFloat { 16 }

    private var tileFill: Color {
        if reduceTransparency || !palette.isGlassActive {
            return palette.recessedTray
        }
        return palette.popoverCardSurface
    }

    private var tileStroke: AnyShapeStyle {
        if reduceTransparency || !palette.isGlassActive {
            return AnyShapeStyle(palette.cardBorder)
        }
        return AnyShapeStyle(palette.cardSpecularBorder)
    }

    var body: some View {
        ZStack(alignment: .top) {
            if usesNativeGlass && !reduceTransparency {
                LinearGradient(
                    colors: [
                        accentColor.opacity(isDark ? 0.14 : 0.08),
                        accentColor.opacity(isDark ? 0.035 : 0.02),
                        .clear
                    ],
                    startPoint: .top,
                    endPoint: .bottom
                )
                .frame(height: 82)
                .allowsHitTesting(false)
            }

            VStack(alignment: .leading, spacing: 9) {
                headerRow

                if model.isSafe {
                    exitStrip
                    telemetryGrid
                    if let usageTitle = model.usageAlertTitle {
                        usageAlertRow(usageTitle)
                    }
                } else {
                    if let detail = model.statusDetail, !detail.isEmpty {
                        Text(detail)
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.inkPrimary.opacity(0.88))
                            .lineSpacing(2.5)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if model.exitIP != nil {
                        exitStrip
                    }
                }

                footerHint
            }
            .padding(.horizontal, 13)
            .padding(.top, 12)
            .padding(.bottom, 10)
        }
        .frame(width: 296)
        .fixedSize(horizontal: false, vertical: true)
        .background(fallbackBackground)
        .clipShape(RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
        .overlay(fallbackBorder)
    }

    @ViewBuilder
    private var fallbackBackground: some View {
        ShieldGlassSurfaceBackground(
            role: .hover,
            palette: palette,
            usesNativePanelGlass: usesNativeGlass
        )
    }

    @ViewBuilder
    private var fallbackBorder: some View {
        let shape = RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        if reduceTransparency {
            shape.strokeBorder(palette.cardBorder, lineWidth: 0.9)
        } else if usesNativeGlass {
            EmptyView()
        } else {
            shape.strokeBorder(
                LinearGradient(
                    colors: [
                        Color.white.opacity(isDark ? 0.30 : 0.85),
                        isDark ? Color.white.opacity(0.08) : Color.black.opacity(0.10)
                    ],
                    startPoint: .top,
                    endPoint: .bottom
                ),
                lineWidth: 0.9
            )
        }
    }

    private var headerRow: some View {
        HStack(alignment: .firstTextBaseline, spacing: 7) {
            Text("Claude Shield")
                .font(.system(size: 13.5, weight: .bold, design: .rounded))
                .foregroundColor(palette.inkPrimary)
                .lineLimit(1)

            ShieldTitleBadge(
                text: model.badge,
                tone: model.tone,
                dot: model.showDot,
                palette: palette
            )

            Spacer(minLength: 4)

            if let spaceName = model.spaceName, !spaceName.isEmpty {
                let dotColor = palette.profileColor(model.spaceColor ?? "jade")
                HStack(spacing: 4) {
                    Circle().fill(dotColor).frame(width: 6, height: 6)
                    Text(spaceName)
                        .font(ShieldType.caption2Semibold)
                        .foregroundColor(palette.inkPrimary.opacity(0.88))
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
                .padding(.horizontal, 6.5)
                .padding(.vertical, 2)
                .background(Capsule().fill(tileFill))
                .overlay(Capsule().strokeBorder(tileStroke, lineWidth: 0.6))
                .layoutPriority(-1)
            }
        }
    }

    @ViewBuilder
    private var exitStrip: some View {
        if let ip = model.exitIP, !ip.isEmpty {
            HStack(spacing: 7) {
                Image(systemName: "globe.americas.fill")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(accentColor)
                Text(ip)
                    .font(.system(size: 12.5, weight: .semibold, design: .monospaced))
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                    .contentTransition(.numericText())
                    .animation(reduceMotion ? nil : .easeOut(duration: 0.20), value: ip)
                Spacer(minLength: 6)
                if let region = model.regionFull, !region.isEmpty {
                    Text(region)
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.labelColor)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
            }
            .padding(.horizontal, 9.5)
            .padding(.vertical, 7)
            .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(tileFill))
            .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(tileStroke, lineWidth: 0.65))
        }
    }

    private var telemetryGrid: some View {
        HStack(spacing: 8) {
            apiMetricTile
            purityMetricTile
        }
        .fixedSize(horizontal: false, vertical: true)
    }

    private var apiMetricTile: some View {
        let warm = model.apiWarmMs
        let tint: Color = warm.map {
            ShieldMetricsStyle.apiLatencyColor($0, jitter: model.apiJitterMs, safe: palette.safeGreen, warn: palette.warnAmber, danger: palette.dangerRed)
        } ?? palette.subtleLabelColor

        return VStack(alignment: .leading, spacing: 3.5) {
            Text("Claude API 延迟")
                .font(ShieldType.caption2Medium)
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)

            if let ms = warm {
                HStack(alignment: .firstTextBaseline, spacing: 2.5) {
                    Text(verbatim: "\(ms)")
                        .font(.system(size: 17, weight: .bold, design: .rounded))
                        .foregroundColor(tint)
                        .monospacedDigit()
                        .contentTransition(.numericText())
                    Text("ms")
                        .font(ShieldType.caption2Semibold)
                        .foregroundColor(tint.opacity(0.85))
                }
                .animation(reduceMotion ? nil : .easeOut(duration: 0.20), value: ms)

                Text(apiSubline)
                    .font(.system(size: 11, weight: .medium))
                    .monospacedDigit()
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
                    .minimumScaleFactor(0.88)
            } else {
                Text(model.isSafe ? "测速中" : "暂无数据")
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(palette.labelColor)
                    .padding(.vertical, 2)
                Text(model.isSafe ? "等待采样" : "等待核验")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(tileFill))
        .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(tileStroke, lineWidth: 0.65))
    }

    private var apiSubline: String {
        var parts: [String] = []
        if let p95 = model.apiP95Ms { parts.append("偏慢 \(p95)") }
        if let jit = model.apiJitterMs { parts.append("±\(jit)ms") }
        return parts.isEmpty ? "链路稳定" : parts.joined(separator: " · ")
    }

    private var purityMetricTile: some View {
        VStack(alignment: .leading, spacing: 3.5) {
            Text("IP 纯净度")
                .font(ShieldType.caption2Medium)
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)

            if let score = model.purityScore, let grade = model.purityGrade {
                let pc = ShieldMetricsStyle.purityColor(score, safe: palette.safeGreen, warn: palette.warnAmber, danger: palette.dangerRed)
                let pTone: ShieldTone = score >= LaunchGuardContext.safePurityThreshold ? .good : (score >= 60 ? .warn : .danger)

                HStack(alignment: .center, spacing: 5) {
                    HStack(alignment: .firstTextBaseline, spacing: 2) {
                        Text(verbatim: "\(score)")
                            .font(.system(size: 17, weight: .bold, design: .rounded))
                            .foregroundColor(pc)
                            .monospacedDigit()
                            .contentTransition(.numericText())
                        Text("分")
                            .font(ShieldType.caption2Semibold)
                            .foregroundColor(pc.opacity(0.85))
                    }
                    Text("\(grade) 级")
                        .font(.system(size: 11, weight: .bold, design: .rounded))
                        .foregroundColor(palette.solidFillForeground(for: pTone))
                        .padding(.horizontal, 5.5)
                        .padding(.vertical, 1.5)
                        .background(Capsule().fill(pc))
                        .fixedSize()
                }
                .animation(reduceMotion ? nil : .easeOut(duration: 0.20), value: score)

                Text(purityTierLabel(score))
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
            } else {
                Text("待体检")
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(palette.labelColor)
                    .padding(.vertical, 2)
                Text("点击查看详情")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(tileFill))
        .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(tileStroke, lineWidth: 0.65))
    }

    private func purityTierLabel(_ score: Int) -> String {
        if score >= 90 { return "出口纯净稳定" }
        if score >= LaunchGuardContext.safePurityThreshold { return "出口质量良好" }
        if score >= 60 { return "出口风险偏高" }
        return "建议更换节点"
    }

    private func usageAlertRow(_ title: String) -> some View {
        HStack(spacing: 6) {
            Image(systemName: "gauge.with.dots.needle.67percent")
                .font(.system(size: 11.5, weight: .semibold))
                .foregroundColor(palette.warnAmber)
            Text(title)
                .font(ShieldType.caption2Semibold)
                .foregroundColor(palette.warnAmber)
                .lineLimit(1)
                .truncationMode(.tail)
            Spacer(minLength: 4)
            Text("点击查看")
                .font(ShieldType.caption2Medium)
                .foregroundColor(palette.labelColor)
        }
        .padding(.horizontal, 9)
        .padding(.vertical, 6)
        .background(
            ZStack {
                RoundedRectangle(cornerRadius: 9, style: .continuous).fill(tileFill)
                RoundedRectangle(cornerRadius: 9, style: .continuous).fill(palette.warnAmber.opacity(isDark ? 0.16 : 0.10))
            }
        )
        .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(palette.warnAmber.opacity(isDark ? 0.34 : 0.24), lineWidth: 0.65))
    }

    private var footerHint: some View {
        VStack(spacing: 6) {
            Rectangle()
                .fill(isDark ? Color.white.opacity(0.10) : Color.black.opacity(0.075))
                .frame(height: 0.6)
            HStack {
                Text(model.isSafe ? "左键打开雷达" : "点击查看详情")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
                Spacer(minLength: 4)
                Text("右键快捷菜单")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
            }
        }
        .padding(.top, 1)
    }
}

@MainActor
final class StatusBarHoverController: NSResponder {
    private let state = StatusBarHoverState()
    private var latestModel: StatusBarHoverModel = .initial
    private weak var statusButton: NSStatusBarButton?
    private var trackingArea: NSTrackingArea?
    private var panel: NSPanel?
    private var hostingView: NSHostingView<StatusBarHoverCardView>?
    private var pendingShow: DispatchWorkItem?
    private var globalMonitor: Any?
    private var localMonitor: Any?
    private var showGeneration: UInt64 = 0

    var isSuppressed: () -> Bool = { false }

    func attach(to button: NSStatusBarButton) {
        if let existing = trackingArea, let prev = statusButton {
            prev.removeTrackingArea(existing)
        }
        statusButton = button
        button.toolTip = nil
        let area = NSTrackingArea(
            rect: .zero,
            options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        button.addTrackingArea(area)
        trackingArea = area
    }

    func update(_ model: StatusBarHoverModel) {
        guard latestModel != model else { return }
        latestModel = model
        statusButton?.toolTip = nil
        statusButton?.setAccessibilityHelp(model.accessibilitySummary)
        guard panel != nil else { return }
        state.model = model
        DispatchQueue.main.async { [weak self] in
            self?.layoutPanel()
        }
    }

    override func mouseEntered(with event: NSEvent) {
        guard !isSuppressed() else { return }
        scheduleShow()
    }

    override func mouseExited(with event: NSEvent) {
        hide(animated: true)
    }

    func hide(animated: Bool) {
        pendingShow?.cancel()
        pendingShow = nil
        removeMonitors()
        guard let panel else { return }
        showGeneration &+= 1
        let gen = showGeneration
        let reduceMotion = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        if !animated || reduceMotion {
            teardownPanel(panel)
            return
        }
        NSAnimationContext.runAnimationGroup({ ctx in
            ctx.duration = 0.10
            ctx.timingFunction = CAMediaTimingFunction(name: .easeOut)
            panel.animator().alphaValue = 0
        }, completionHandler: { [weak self] in
            Task { @MainActor [weak self] in
                guard let self, self.showGeneration == gen, self.panel === panel else { return }
                self.teardownPanel(panel)
            }
        })
    }

    private func scheduleShow() {
        pendingShow?.cancel()
        let work = DispatchWorkItem { [weak self] in
            self?.showIfStillHovered()
        }
        pendingShow = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.26, execute: work)
    }

    private func showIfStillHovered() {
        pendingShow = nil
        guard !isSuppressed(), isPointerOverButton() else { return }
        showPanel()
    }

    private func isPointerOverButton() -> Bool {
        guard let btnFrame = statusButton?.window?.frame else { return false }
        return btnFrame.insetBy(dx: -3, dy: -3).contains(NSEvent.mouseLocation)
    }

    private func showPanel() {
        guard let button = statusButton, button.window != nil else { return }
        showGeneration &+= 1
        state.model = latestModel

        let useNativeGlass = ShieldGlassPanelHost.supportsNativePanelGlass

        let targetPanel: NSPanel
        if let existing = panel {
            targetPanel = existing
        } else {
            let p = NSPanel(
                contentRect: NSRect(x: 0, y: 0, width: 296, height: 140),
                styleMask: [.nonactivatingPanel, .borderless],
                backing: .buffered,
                defer: false
            )
            p.isFloatingPanel = true
            p.level = NSWindow.Level(rawValue: NSWindow.Level.statusBar.rawValue + 1)
            p.ignoresMouseEvents = true
            p.isOpaque = false
            p.backgroundColor = .clear
            p.hasShadow = true
            p.hidesOnDeactivate = false
            p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]

            let host = NSHostingView(rootView: StatusBarHoverCardView(state: state, usesNativeGlass: useNativeGlass))
            hostingView = host
            ShieldGlassPanelHost.install(hostingView: host, in: p, cornerRadius: 16)

            panel = p
            targetPanel = p
        }

        layoutPanel()
        installMonitors()

        let reduceMotion = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        if reduceMotion {
            targetPanel.alphaValue = 1
            targetPanel.orderFrontRegardless()
        } else {
            let finalOrigin = targetPanel.frame.origin
            targetPanel.setFrameOrigin(NSPoint(x: finalOrigin.x, y: finalOrigin.y + 4))
            targetPanel.alphaValue = 0
            targetPanel.orderFrontRegardless()
            NSAnimationContext.runAnimationGroup { ctx in
                ctx.duration = 0.15
                ctx.timingFunction = CAMediaTimingFunction(name: .easeOut)
                targetPanel.animator().alphaValue = 1
                targetPanel.animator().setFrameOrigin(finalOrigin)
            }
        }
    }

    private func layoutPanel() {
        guard let panel, let host = hostingView, let btnWindow = statusButton?.window else { return }
        host.frame = NSRect(x: 0, y: 0, width: 296, height: 10)
        host.layoutSubtreeIfNeeded()
        let fitting = host.fittingSize
        let width: CGFloat = 296
        let height = max(84, ceil(fitting.height))
        let contentSize = NSSize(width: width, height: height)
        panel.setContentSize(contentSize)
        panel.contentView?.frame = NSRect(origin: .zero, size: contentSize)
        host.frame = NSRect(origin: .zero, size: contentSize)

        let btnFrame = btnWindow.frame
        let screenFrame = (btnWindow.screen ?? NSScreen.main)?.visibleFrame
            ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let idealX = round(btnFrame.midX - width / 2)
        let clampedX = min(max(idealX, screenFrame.minX + 8), screenFrame.maxX - width - 8)
        let y = round(btnFrame.minY - height - 6)
        panel.setFrameOrigin(NSPoint(x: clampedX, y: y))
    }

    private func installMonitors() {
        removeMonitors()
        globalMonitor = NSEvent.addGlobalMonitorForEvents(
            matching: [.mouseMoved, .leftMouseDown, .rightMouseDown, .otherMouseDown, .scrollWheel]
        ) { [weak self] event in
            Task { @MainActor [weak self] in
                guard let self else { return }
                if event.type == .mouseMoved {
                    if !self.isPointerOverButton() { self.hide(animated: true) }
                } else {
                    self.hide(animated: false)
                }
            }
        }
        localMonitor = NSEvent.addLocalMonitorForEvents(
            matching: [.mouseMoved, .leftMouseDown, .rightMouseDown, .keyDown]
        ) { [weak self] event in
            if event.type == .mouseMoved {
                if self?.isPointerOverButton() == false { self?.hide(animated: true) }
            } else {
                self?.hide(animated: false)
            }
            return event
        }
    }

    private func removeMonitors() {
        if let g = globalMonitor {
            NSEvent.removeMonitor(g)
            globalMonitor = nil
        }
        if let l = localMonitor {
            NSEvent.removeMonitor(l)
            localMonitor = nil
        }
    }

    private func teardownPanel(_ target: NSPanel) {
        target.orderOut(nil)
        target.contentView = nil
        target.close()
        if panel === target {
            panel = nil
            hostingView = nil
        }
    }
}
