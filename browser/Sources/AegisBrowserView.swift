import Cocoa
import SwiftUI
import WebKit

// MARK: - Browser chrome: unclipped 42pt tab strip · toolbar · content · refined amber drift guard

struct AegisBrowserView: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    @Environment(\.colorScheme) private var colorScheme

    private var palette: ShieldPalette { ShieldPalette(isDark: colorScheme == .dark) }

    var body: some View {
        VStack(spacing: 0) {
            AegisTabStrip(model: model, palette: palette)
                .frame(height: 42)
            if let tab = model.selected {
                AegisToolbarView(model: model, tab: tab, guardian: guardian, palette: palette)
                    .zIndex(20)
                AegisContentArea(model: model, tab: tab, guardian: guardian, palette: palette)
                    .zIndex(10)
            }
        }
        .background(palette.canvasBg)
        .ignoresSafeArea()
        .overlay(alignment: .bottom) {
            if let toast = model.toast {
                AegisToastView(toast: toast, palette: palette) { model.toast = nil }
                    .padding(.bottom, 20)
                    .transition(.opacity.combined(with: .scale(scale: 0.94)))
            }
        }
        .animation(ShieldMotion.modalEase, value: model.toast)
    }
}

// MARK: Tab strip (flush top, explicit 82pt clearance for macOS traffic lights)

private struct AegisTabStrip: View {
    @ObservedObject var model: AegisWindowModel
    let palette: ShieldPalette

    var body: some View {
        HStack(spacing: 6) {
            Color.clear.frame(width: 82)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 5) {
                    ForEach(model.tabs) { tab in
                        AegisTabItem(
                            tab: tab,
                            isActive: tab.id == model.selectedID,
                            palette: palette,
                            onSelect: { model.selectTab(tab.id) },
                            onClose: { model.closeTab(tab) }
                        )
                    }
                }
                .padding(.vertical, 5)
            }
            AegisNewTabButton(palette: palette) { model.openTab(url: nil) }
            AegisWindowDragArea()
                .frame(minWidth: 24, maxWidth: .infinity, maxHeight: .infinity)
        }
        .padding(.trailing, 10)
        .background(palette.sidebarBg)
        .overlay(alignment: .bottom) { Rectangle().fill(palette.dividerColor).frame(height: 1) }
    }
}

private struct AegisNewTabButton: View {
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        Button(action: action) {
            Image(systemName: "plus")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(hover.value ? palette.inkPrimary : palette.labelColor)
                .frame(width: 30, height: 30)
                .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(hover.value ? palette.recessedTray : Color.clear))
                .contentShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .help("新建标签页 (⌘T)")
    }
}

/// Dedicated titlebar drag surface so dragging empty tab-strip chrome moves the window cleanly
/// without enabling global `isMovableByWindowBackground` (which swallows SwiftUI button clicks).
private struct AegisWindowDragArea: NSViewRepresentable {
    final class DragView: NSView {
        override var mouseDownCanMoveWindow: Bool { true }
        override func mouseDown(with event: NSEvent) {
            window?.performDrag(with: event)
        }
    }

    func makeNSView(context: Context) -> DragView { DragView() }
    func updateNSView(_ nsView: DragView, context: Context) {}
}

private struct AegisTabItem: View {
    @ObservedObject var tab: AegisTab
    let isActive: Bool
    let palette: ShieldPalette
    let onSelect: () -> Void
    let onClose: () -> Void
    @StateObject private var hovering = AegisLocal(false)

    var body: some View {
        HStack(spacing: 4) {
            Button(action: onSelect) {
                HStack(spacing: 7) {
                    AegisFavicon(tab: tab, palette: palette)
                    Text(tab.title)
                        .font(isActive ? ShieldType.captionSemibold : ShieldType.captionMedium)
                        .foregroundColor(isActive ? palette.inkPrimary : palette.labelColor)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    Spacer(minLength: 2)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Button(action: onClose) {
                Image(systemName: "xmark")
                    .font(.system(size: 10.5, weight: .bold))
                    .foregroundColor(palette.subtleLabelColor)
                    .frame(width: 19, height: 19)
                    .background(Circle().fill(hovering.value ? palette.recessedTray : Color.clear))
                    .contentShape(Circle())
            }
            .buttonStyle(ShieldTonalPressStyle())
            .opacity(isActive || hovering.value ? 1 : 0)
            .help("关闭标签页 (⌘W)")
        }
        .padding(.leading, 11)
        .padding(.trailing, 6)
        .frame(minWidth: 132, idealWidth: 204, maxWidth: 230, minHeight: 32, maxHeight: 32)
        .background(
            RoundedRectangle(cornerRadius: 9.5, style: .continuous)
                .fill(isActive ? palette.cardSurface : (hovering.value ? palette.recessedTray : Color.clear))
                .shadow(color: isActive ? palette.cardShadow : .clear, radius: 4, y: 1)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 9.5, style: .continuous)
                .strokeBorder(isActive ? palette.cardBorder : Color.clear, lineWidth: 0.75)
        )
        .contentShape(RoundedRectangle(cornerRadius: 9.5, style: .continuous))
        .onHover { hovering.value = $0 }
        .help(tab.url?.absoluteString ?? tab.title)
    }
}

struct AegisFavicon: View {
    @ObservedObject var tab: AegisTab
    let palette: ShieldPalette

    var body: some View {
        ZStack {
            if tab.isLoading {
                ProgressView().controlSize(.mini).scaleEffect(0.7)
            } else if tab.isStartPage {
                Image(systemName: "checkmark.shield.fill")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(palette.safeGreen)
            } else {
                let letter = tab.displayHost.replacingOccurrences(of: "www.", with: "").prefix(1).uppercased()
                RoundedRectangle(cornerRadius: 4.5, style: .continuous)
                    .fill(palette.titaniumAccent.opacity(0.15))
                Text(letter.isEmpty ? "·" : letter)
                    .font(.system(size: 10, weight: .bold, design: .rounded))
                    .foregroundColor(palette.titaniumAccent)
            }
        }
        .frame(width: 17, height: 17)
    }
}

// MARK: Content + Isolated Loading Bar (zero full-toolbar re-diff during load)

private struct AegisLoadingProgressBar: View {
    @ObservedObject var progress: AegisTabProgress
    let isLoading: Bool
    let isStartPage: Bool
    let palette: ShieldPalette

    var body: some View {
        if isLoading && !isStartPage {
            GeometryReader { geo in
                Rectangle()
                    .fill(palette.safeGreen)
                    .frame(width: max(28, geo.size.width * CGFloat(progress.value)), height: 2.5)
                    .animation(.easeOut(duration: 0.18), value: progress.value)
            }
            .frame(height: 2.5)
        }
    }
}

private struct AegisContentArea: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var tab: AegisTab
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette

    var body: some View {
        ZStack(alignment: .top) {
            if tab.isStartPage {
                AegisStartPage(model: model, guardian: guardian, palette: palette)
            } else {
                AegisWebContainer(webView: tab.webView)
                if let failure = tab.failure, guardian.isReady {
                    AegisNoticePanel(
                        icon: "wifi.exclamationmark",
                        badge: "加载受阻",
                        tint: palette.warnAmber,
                        isCritical: false,
                        title: failure.title,
                        detail: failure.detail,
                        metrics: [
                            ("当前页面", failure.url?.host ?? "—"),
                            ("保护通道", guardian.statusDetail)
                        ],
                        primary: ("重新加载", { tab.reload() }),
                        secondary: ("返回主页", { model.goHomeSelected() }),
                        palette: palette
                    )
                } else if !guardian.isReady {
                    AegisGuardPanel(model: model, guardian: guardian, palette: palette)
                }
            }
            AegisLoadingProgressBar(
                progress: tab.progressModel,
                isLoading: tab.isLoading,
                isStartPage: tab.isStartPage,
                palette: palette
            )
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .overlay(alignment: .topTrailing) {
            if model.findVisible && !tab.isStartPage {
                AegisFindBar(model: model, palette: palette)
                    .padding(.top, 12)
                    .padding(.trailing, 16)
                    .transition(.opacity.combined(with: .scale(scale: 0.95, anchor: .topTrailing)))
            }
        }
        .animation(ShieldMotion.modalEase, value: model.findVisible)
    }
}

/// Hosts the selected tab's live WKWebView without ever recreating it.
struct AegisWebContainer: NSViewRepresentable {
    let webView: WKWebView?

    func makeNSView(context: Context) -> NSView {
        let container = NSView()
        container.wantsLayer = true
        return container
    }

    func updateNSView(_ container: NSView, context: Context) {
        guard let webView else {
            container.subviews.forEach { $0.removeFromSuperview() }
            return
        }
        if webView.superview !== container {
            container.subviews.forEach { $0.removeFromSuperview() }
            webView.frame = container.bounds
            webView.autoresizingMask = [.width, .height]
            container.addSubview(webView)
        }
    }
}

// MARK: Shared Local State + Wide Warm Mineral Amber Interception Panel

typealias AegisLocal = ShieldLocal

struct AegisNoticePanel: View {
    let icon: String
    let badge: String
    let tint: Color
    let isCritical: Bool
    let title: String
    let detail: String
    let metrics: [(String, String)]
    let primary: (String, () -> Void)?
    let secondary: (String, () -> Void)?
    let palette: ShieldPalette
    @StateObject private var appeared = AegisLocal(false)

    var body: some View {
        ZStack {
            palette.canvasBg
            VStack(spacing: 0) {
                palette.warningAtmosphereGlow(critical: isCritical)
                    .frame(height: 240)
                Spacer()
            }
            .allowsHitTesting(false)

            VStack(alignment: .leading, spacing: 22) {
                HStack(alignment: .top, spacing: 16) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 14, style: .continuous)
                            .fill(tint.opacity(palette.isDark ? 0.16 : 0.10))
                            .frame(width: 48, height: 48)
                        RoundedRectangle(cornerRadius: 14, style: .continuous)
                            .strokeBorder(tint.opacity(0.28), lineWidth: 0.9)
                            .frame(width: 48, height: 48)
                        Image(systemName: icon)
                            .font(.system(size: 21, weight: .semibold))
                            .foregroundColor(tint)
                    }

                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 8) {
                            Text(title)
                                .font(ShieldType.title2)
                                .foregroundColor(palette.inkPrimary)
                            Text(badge)
                                .font(ShieldType.captionSemibold)
                                .foregroundColor(tint)
                                .padding(.horizontal, 9)
                                .frame(height: 23)
                                .background(Capsule().fill(tint.opacity(palette.isDark ? 0.18 : 0.10)))
                        }
                        Text(detail)
                            .font(ShieldType.bodyRegular)
                            .foregroundColor(palette.labelColor)
                            .fixedSize(horizontal: false, vertical: true)
                            .lineSpacing(3)
                    }
                    Spacer(minLength: 0)
                }

                if !metrics.isEmpty {
                    HStack(spacing: 0) {
                        ForEach(Array(metrics.enumerated()), id: \.offset) { idx, pair in
                            if idx > 0 {
                                Rectangle()
                                    .fill(palette.dividerColor)
                                    .frame(width: 1, height: 32)
                            }
                            VStack(alignment: .leading, spacing: 4) {
                                Text(pair.0)
                                    .font(ShieldType.captionMedium)
                                    .foregroundColor(palette.subtleLabelColor)
                                Text(pair.1)
                                    .font(ShieldType.monoBody)
                                    .foregroundColor(palette.inkPrimary)
                                    .lineLimit(1)
                                    .truncationMode(.middle)
                            }
                            .padding(.horizontal, 16)
                            .padding(.vertical, 12)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                    .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.recessedTray))
                    .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))
                }

                Rectangle().fill(palette.dividerColor).frame(height: 1)

                HStack(spacing: 12) {
                    if let secondary {
                        ShieldSecondaryButton(title: secondary.0, height: 38, palette: palette, action: secondary.1)
                    }
                    Spacer()
                    if let primary {
                        ShieldPrimaryButton(title: primary.0, height: 38, palette: palette, action: primary.1)
                    }
                }
            }
            .padding(28)
            .frame(maxWidth: 640)
            .background(
                RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous)
                    .fill(palette.cardSurface)
                    .shadow(color: Color.black.opacity(palette.isDark ? 0.42 : 0.08), radius: 20, y: 8)
            )
            .overlay(
                RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous)
                    .strokeBorder(tint.opacity(palette.isDark ? 0.34 : 0.24), lineWidth: 1)
            )
            .padding(32)
            .shieldBlurCondense(appeared.value, scale: 0.96, blur: 3)
            .onAppear { appeared.value = true }
        }
    }
}

private struct AegisGuardPanel: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette

    var body: some View {
        let expected = guardian.runtime?.expected_ip ?? "—"
        let current = guardian.exit?.proxy_ip ?? "检测中"
        let tz = guardian.identity?.timezone ?? "—"

        switch guardian.phase {
        case .preparing, .verifying, .ready:
            AegisNoticePanel(
                icon: "checkmark.shield",
                badge: "出口验证",
                tint: palette.safeGreen,
                isCritical: false,
                title: guardian.statusTitle,
                detail: guardian.statusDetail,
                metrics: [("已绑定节点", expected), ("固定时区", tz)],
                primary: nil,
                secondary: ("返回主页", { model.goHomeSelected() }),
                palette: palette
            )
        case .paused:
            let critical = guardian.isCriticalBlock
            AegisNoticePanel(
                icon: critical ? "exclamationmark.shield.fill" : "pause.circle.fill",
                badge: critical ? "出口变化拦截" : "断线自动保护",
                tint: critical ? palette.dangerRed : palette.warnAmber,
                isCritical: critical,
                title: "已暂停访问，防止暴露真实 IP",
                detail: "\(guardian.statusDetail)。切回已绑定节点并检测通过后，页面会自动继续加载。",
                metrics: [
                    ("绑定节点 IP", expected),
                    ("当前出口", current),
                    ("当前身份", guardian.identity?.profile_name ?? tz)
                ],
                primary: ("重新检测", { model.recheckExit() }),
                secondary: ("打开控制台", { AegisShell.openShield(radarOnly: false) }),
                palette: palette
            )
        case .profileChanged:
            AegisNoticePanel(
                icon: "person.2.badge.key.fill",
                badge: "隔离保护",
                tint: palette.warnAmber,
                isCritical: false,
                title: "身份空间已切换，请重启 Aegis",
                detail: "\(guardian.statusDetail)。为防止跨账号 Cookie 与出口 IP 关联，当前窗口已永久锁定联网。",
                metrics: [
                    ("原空间", guardian.identity?.profile_name ?? "—"),
                    ("原锁定节点", expected)
                ],
                primary: ("重启并进入新空间", { guardian.relaunchForNewSpace() }),
                secondary: ("打开控制台", { AegisShell.openShield(radarOnly: false) }),
                palette: palette
            )
        case .notConfigured:
            AegisNoticePanel(
                icon: "slider.horizontal.3",
                badge: "尚未配置",
                tint: palette.warnAmber,
                isCritical: false,
                title: "请先在 Claude Shield 完成配置",
                detail: "绑定出口节点后，Aegis 会自动为你开启安全访问。",
                metrics: [],
                primary: ("打开 Claude Shield", { AegisShell.openShield(radarOnly: false) }),
                secondary: ("返回主页", { model.goHomeSelected() }),
                palette: palette
            )
        }
    }
}

private struct AegisToastView: View {
    let toast: AegisToast
    let palette: ShieldPalette
    let onDismiss: () -> Void

    var body: some View {
        let dotColor = toast.isWarning ? palette.warnAmber : palette.safeGreen
        HStack(spacing: 10) {
            Circle()
                .fill(dotColor)
                .frame(width: 8, height: 8)
                .shadow(color: dotColor.opacity(0.55), radius: 3)
            Text(toast.text)
                .font(ShieldType.body2Medium)
                .foregroundColor(palette.isDark ? palette.inkPrimary : .white)
                .lineLimit(1)
            if let file = toast.fileURL {
                Button("在访达中显示") {
                    NSWorkspace.shared.activateFileViewerSelecting([file])
                    onDismiss()
                }
                .buttonStyle(ShieldTonalPressStyle())
                .font(ShieldType.captionSemibold)
                .foregroundColor(palette.safeGreen)
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 10)
        .background(Capsule().fill(palette.toastSurface))
        .overlay(Capsule().strokeBorder(Color.white.opacity(palette.isDark ? 0.14 : 0.10), lineWidth: 0.8))
        .shadow(color: .black.opacity(palette.isDark ? 0.42 : 0.22), radius: 12, y: 5)
    }
}
