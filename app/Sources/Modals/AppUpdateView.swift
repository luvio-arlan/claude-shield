import SwiftUI

// MARK: - App Update Overlay State & Immersive Full-Canvas Update Screen

@MainActor
final class AppUpdateOverlayState: ObservableObject {
    static let shared = AppUpdateOverlayState()

    @Published var isPresented: Bool = false
    @Published var previewPhase: AppUpdatePhase? = nil

    private var previewTask: Task<Void, Never>?

    private init() {}

    func present() {
        stopPreview()
        withAnimation(ShieldMotion.modalEase) {
            isPresented = true
        }
    }

    func dismiss() {
        stopPreview()
        withAnimation(ShieldMotion.modalEase) {
            isPresented = false
        }
    }

    func startPreview() {
        stopPreview()
        let nextTag = Self.previewNextTag()
        let fallbackURL = URL(string: "https://github.com/\(AppReleaseConfig.githubRepo)/releases/latest")
            ?? URL(fileURLWithPath: "/")
        let previewInfo = AppUpdateInfo(
            version: AppReleaseConfig.normalizedVersion(nextTag),
            tagName: nextTag,
            title: "Claude Shield \(nextTag)",
            notesSummary: "包含最新安全防护优化与流光体验升级",
            highlights: [
                AppUpdateHighlight(title: "优化本地防护网关与唤醒恢复速度", detail: "缩短休眠唤醒后的网络校准等待时间"),
                AppUpdateHighlight(title: "改进应用内自动更新与更新说明排版", detail: "分条展示核心改动，检查状态实时同步")
            ],
            htmlURL: fallbackURL,
            zipDownloadURL: nil,
            zipAssetName: nil,
            zipSize: 0,
            checksumURL: nil
        )
        previewPhase = .downloading(previewInfo, 0.12)
        withAnimation(ShieldMotion.modalEase) {
            isPresented = true
        }

        previewTask = Task { @MainActor [weak self] in
            var progress = 0.12
            while !Task.isCancelled {
                while !Task.isCancelled && progress < 1.0 {
                    self?.previewPhase = .downloading(previewInfo, min(1.0, progress))
                    let step = progress < 0.55 ? 0.024 : (progress < 0.85 ? 0.018 : 0.022)
                    progress += step
                    try? await Task.sleep(nanoseconds: 90_000_000)
                }
                guard !Task.isCancelled else { break }
                self?.previewPhase = .downloading(previewInfo, 1.0)
                try? await Task.sleep(nanoseconds: 380_000_000)
                guard !Task.isCancelled else { break }
                self?.previewPhase = .installing(previewInfo, "正在校验安装包完整性...")
                try? await Task.sleep(nanoseconds: 2_100_000_000)
                guard !Task.isCancelled else { break }
                self?.previewPhase = .installing(previewInfo, "正在解压新版本...")
                try? await Task.sleep(nanoseconds: 1_400_000_000)
                guard !Task.isCancelled else { break }
                progress = 0.12
            }
        }
    }

    func stopPreview() {
        previewTask?.cancel()
        previewTask = nil
        previewPhase = nil
    }

    private static func previewNextTag() -> String {
        let parts = AppReleaseConfig.normalizedVersion(AppReleaseConfig.currentVersion)
            .split(separator: ".")
            .compactMap { Int($0) }
        guard parts.count >= 3 else { return "v5.0.9" }
        return "v\(parts[0]).\(parts[1]).\(parts[2] + 1)"
    }
}

struct AppUpdateView: View {
    @ObservedObject var vm: ShieldViewModel
    @ObservedObject var overlay = AppUpdateOverlayState.shared
    let palette: ShieldPalette
    let onDismiss: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var entered = ShieldLocal(false)
    @StateObject private var linkHover = ShieldLocal(false)
    @StateObject private var bgBtnHover = ShieldLocal(false)

    private var effectivePhase: AppUpdatePhase {
        overlay.previewPhase ?? vm.updatePhase
    }

    private var isPreview: Bool { overlay.previewPhase != nil }

    private var isBusyFlow: Bool {
        switch effectivePhase {
        case .checking, .downloading, .installing: return true
        default: return false
        }
    }

    private var orbitalState: ShieldOrbitalState {
        switch effectivePhase {
        case .checking, .downloading, .idle, .available: return .running
        case .installing: return .verifying
        case .upToDate: return .complete
        case .failed: return .failed
        }
    }

    private var headlineText: String {
        switch effectivePhase {
        case .checking: return "正在检查 Claude Shield 更新"
        case .downloading, .idle: return "正在更新 Claude Shield"
        case .installing: return "正在安全安装 Claude Shield"
        case .upToDate: return "Claude Shield 已是最新版本"
        case .failed: return "更新暂未完成"
        case .available: return "正在准备更新 Claude Shield"
        }
    }

    private var shouldShimmerHeadline: Bool {
        switch effectivePhase {
        case .checking, .downloading, .installing, .available: return true
        default: return false
        }
    }

    private var subtitleText: String {
        switch effectivePhase {
        case .checking, .downloading, .idle: return "更新期间防护网关与规则持续运行，Claude 不会中断"
        case .installing(_, let stage): return stage
        case .upToDate(let v): return "当前版本 \(v) 已为最新正式版"
        case .failed(let message): return message
        case .available(let info): return info.notesSummary
        }
    }

    private var progressValue: Double {
        switch effectivePhase {
        case .downloading(_, let progress): return max(0.0, min(1.0, progress))
        case .installing, .upToDate: return 1.0
        default: return 0.0
        }
    }

    private var isIndeterminateBar: Bool {
        if case .checking = effectivePhase { return true }
        return false
    }

    private var progressCaption: String {
        switch effectivePhase {
        case .checking: return "检查版本中…"
        case .downloading(_, let progress): return "\(Int((max(0.0, min(1.0, progress)) * 100).rounded()))%"
        case .installing, .upToDate: return "100%"
        case .failed: return "已暂停"
        case .available, .idle: return "0%"
        }
    }

    private var releaseURL: URL? {
        effectivePhase.info?.htmlURL
            ?? URL(string: "https://github.com/\(AppReleaseConfig.githubRepo)/releases/latest")
    }

    var body: some View {
        ZStack {
            palette.canvasBg.ignoresSafeArea()
            ambientGlowLayer
            VStack(spacing: 0) {
                topActionBar
                Spacer(minLength: 24)
                centerStage
                Spacer(minLength: 42)
            }
            .shieldBlurCondense(entered.value, scale: 0.975, blur: 2.2)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .onAppear { entered.value = true }
        .onDisappear {
            entered.value = false
            if isPreview { overlay.stopPreview() }
        }
    }

    private var ambientGlowLayer: some View {
        let activeMotion = vm.isDashboardVisible && !reduceMotion && isBusyFlow
        let tint: Color = {
            switch orbitalState {
            case .verifying, .complete: return palette.safeGreen
            case .failed: return palette.warnAmber
            case .running: return palette.updateProgressStart
            }
        }()
        return Group {
            if activeMotion {
                TimelineView(.animation(minimumInterval: 1.0 / 30.0)) { tl in
                    let wave = 0.5 + 0.5 * sin(tl.date.timeIntervalSinceReferenceDate * 1.15)
                    RadialGradient(
                        colors: [
                            tint.opacity(palette.isDark ? (0.09 + 0.045 * wave) : (0.048 + 0.028 * wave)),
                            Color.clear
                        ],
                        center: UnitPoint(x: 0.5, y: 0.42),
                        startRadius: 24,
                        endRadius: 340
                    )
                }
            } else {
                RadialGradient(
                    colors: [
                        tint.opacity(palette.isDark ? 0.08 : 0.045),
                        Color.clear
                    ],
                    center: UnitPoint(x: 0.5, y: 0.42),
                    startRadius: 24,
                    endRadius: 320
                )
            }
        }
        .ignoresSafeArea()
        .allowsHitTesting(false)
    }

    private var topActionBar: some View {
        HStack {
            if isPreview {
                ShieldChip(text: "更新页预览", icon: "sparkles", tone: .info, palette: palette)
            }
            Spacer(minLength: 12)
            if isBusyFlow && !isPreview {
                Button(action: onDismiss) {
                    HStack(spacing: 5.5) {
                        Image(systemName: "arrow.down.right.and.arrow.up.left")
                            .font(.system(size: 11, weight: .semibold))
                        Text("后台继续")
                            .font(ShieldType.captionSemibold)
                    }
                    .foregroundColor(bgBtnHover.value ? palette.inkPrimary : palette.labelColor)
                    .padding(.horizontal, 12)
                    .frame(height: 30)
                    .background(Capsule().fill(bgBtnHover.value ? palette.recessedHover : palette.recessedTray))
                    .overlay(Capsule().strokeBorder(bgBtnHover.value ? palette.borderHover : palette.cardBorder, lineWidth: 0.8))
                    .contentShape(Capsule())
                }
                .buttonStyle(ShieldTonalPressStyle())
                .keyboardShortcut(.cancelAction)
                .onHover { h in withAnimation(ShieldMotion.hoverEase) { bgBtnHover.value = h } }
                .help("收起更新页面，下载与安装将在后台继续")
            } else {
                ShieldCloseButton(size: 30, helpText: isPreview ? "退出预览" : "关闭", palette: palette, action: onDismiss)
                    .keyboardShortcut(.cancelAction)
            }
        }
        .padding(.horizontal, 26)
        .padding(.top, 30)
    }

    private var centerStage: some View {
        VStack(spacing: 0) {
            ShieldOrbitalSpinner(
                size: 56,
                state: orbitalState,
                isActive: vm.isDashboardVisible,
                palette: palette
            )
            .padding(.bottom, 28)

            ShieldShimmerText(
                text: headlineText,
                font: .system(size: 20, weight: .semibold, design: .rounded),
                isActive: shouldShimmerHeadline && vm.isDashboardVisible,
                period: 2.2,
                palette: palette
            )
            .multilineTextAlignment(.center)
            .padding(.bottom, 10)

            Text(subtitleText)
                .font(.system(size: 13.5, weight: .regular))
                .foregroundColor(palette.labelColor)
                .multilineTextAlignment(.center)
                .lineSpacing(2.2)
                .frame(maxWidth: 420)
                .fixedSize(horizontal: false, vertical: true)

            if let info = effectivePhase.info {
                Text("\(AppReleaseConfig.shortDisplayVersion) → \(info.tagName)")
                    .font(.system(size: 12, weight: .medium, design: .monospaced))
                    .foregroundColor(palette.subtleLabelColor.opacity(0.88))
                    .padding(.top, 7)

                if !info.highlights.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(Array(info.highlights.prefix(3).enumerated()), id: \.offset) { _, item in
                            HStack(alignment: .top, spacing: 8) {
                                Circle()
                                    .fill(palette.titaniumAccent.opacity(0.75))
                                    .frame(width: 4.5, height: 4.5)
                                    .padding(.top, 5.5)
                                Text(item.title)
                                    .font(ShieldType.captionRegular)
                                    .foregroundColor(palette.labelColor)
                                    .multilineTextAlignment(.leading)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                    .frame(maxWidth: 420, alignment: .leading)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 11)
                    .background(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(palette.recessedTray.opacity(palette.isDark ? 0.55 : 0.72))
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                    )
                    .padding(.top, 14)
                }
            }

            if case .failed = effectivePhase {
                HStack(spacing: 10) {
                    ShieldPrimaryButton(
                        title: "重试更新",
                        icon: "arrow.clockwise",
                        height: 36,
                        palette: palette
                    ) {
                        if let info = vm.retryableUpdate {
                            vm.performUpdate(info)
                        } else {
                            vm.checkForUpdates(manual: true)
                        }
                    }
                    ShieldSecondaryButton(
                        title: "稍后再说",
                        height: 36,
                        palette: palette
                    ) {
                        vm.dismissUpdateError()
                        onDismiss()
                    }
                }
                .padding(.top, 28)
            } else {
                progressSection
                    .padding(.top, 26)
            }

            if let url = releaseURL {
                Button {
                    ShieldHapticSound.play?(.softTap)
                    vm.openReleasePage(url)
                } label: {
                    Text("下载最新版本")
                        .font(.system(size: 13.5, weight: .regular))
                        .underline(true, color: (linkHover.value ? palette.inkPrimary : palette.labelColor).opacity(0.85))
                        .foregroundColor(linkHover.value ? palette.inkPrimary : palette.labelColor)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .contentShape(Rectangle())
                }
                .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
                .onHover { h in withAnimation(ShieldMotion.hoverEase) { linkHover.value = h } }
                .padding(.top, 20)
                .help("在浏览器中打开发布页手动下载最新版本")
            }
        }
        .padding(.horizontal, 32)
    }

    private var progressSection: some View {
        let isInstalling: Bool = {
            if case .installing = effectivePhase { return true }
            return false
        }()
        let barStart = isInstalling ? palette.safeGreen : palette.updateProgressStart
        let barEnd = isInstalling ? palette.titaniumAccent : palette.updateProgressEnd

        return VStack(spacing: 14) {
            ShieldMeterBar(
                value: progressValue,
                tint: barStart,
                palette: palette,
                height: 8,
                trailingTint: barEnd,
                shimmer: isBusyFlow,
                indeterminate: isIndeterminateBar,
                glowLeadingEdge: isBusyFlow,
                isActive: vm.isDashboardVisible
            )
            .frame(width: 332)

            Text(progressCaption)
                .font(.system(size: 14.5, weight: .medium).monospacedDigit())
                .foregroundColor(palette.inkPrimary)
                .contentTransition(.numericText())
                .animation(reduceMotion ? nil : .easeOut(duration: 0.18), value: progressCaption)
        }
    }
}
