import Cocoa
import SwiftUI
import WebKit

// MARK: - Browser chrome: tab strip (in the titlebar) · toolbar · content · overlays

struct AegisBrowserView: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    @Environment(\.colorScheme) private var colorScheme

    private var palette: ShieldPalette { ShieldPalette(isDark: colorScheme == .dark) }

    var body: some View {
        VStack(spacing: 0) {
            AegisTabStrip(model: model, palette: palette)
                .frame(height: 40)
            if let tab = model.selected {
                AegisToolbarView(model: model, tab: tab, guardian: guardian, palette: palette)
                AegisContentArea(model: model, tab: tab, guardian: guardian, palette: palette)
            }
        }
        .background(palette.canvasBg)
        .ignoresSafeArea()
        .overlay(alignment: .bottom) {
            if let toast = model.toast {
                AegisToastView(toast: toast, palette: palette) { model.toast = nil }
                    .padding(.bottom, 18)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.easeOut(duration: 0.18), value: model.toast)
    }
}

// MARK: Tab strip

private struct AegisTabStrip: View {
    @ObservedObject var model: AegisWindowModel
    let palette: ShieldPalette

    var body: some View {
        HStack(spacing: 6) {
            Color.clear.frame(width: 76)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 4) {
                    ForEach(model.tabs) { tab in
                        AegisTabItem(tab: tab, isActive: tab.id == model.selectedID, palette: palette,
                                     onSelect: { model.selectTab(tab.id) },
                                     onClose: { model.closeTab(tab) })
                    }
                }
                .padding(.vertical, 5)
            }
            Button(action: { model.openTab(url: nil) }) {
                Image(systemName: "plus")
                    .font(.system(size: 12.5, weight: .semibold))
                    .foregroundColor(palette.labelColor)
                    .frame(width: 28, height: 28)
                    .contentShape(Rectangle())
            }
            .buttonStyle(AegisPressStyle())
            .help("新建标签页 (⌘T)")
            Spacer(minLength: 8)
        }
        .padding(.trailing, 10)
        .background(palette.sidebarBg)
        .overlay(alignment: .bottom) { Rectangle().fill(palette.dividerColor).frame(height: 1) }
    }
}

private struct AegisTabItem: View {
    @ObservedObject var tab: AegisTab
    let isActive: Bool
    let palette: ShieldPalette
    let onSelect: () -> Void
    let onClose: () -> Void
    @StateObject private var hovering = AegisLocal(false)

    var body: some View {
        HStack(spacing: 7) {
            AegisFavicon(tab: tab, palette: palette)
            Text(tab.title)
                .font(.system(size: 12, weight: isActive ? .semibold : .regular))
                .foregroundColor(isActive ? palette.inkPrimary : palette.labelColor)
                .lineLimit(1)
                .truncationMode(.tail)
            Spacer(minLength: 2)
            Button(action: onClose) {
                Image(systemName: "xmark")
                    .font(.system(size: 9, weight: .bold))
                    .foregroundColor(palette.subtleLabelColor)
                    .frame(width: 16, height: 16)
                    .background(Circle().fill(hovering.value ? palette.recessedTray : Color.clear))
            }
            .buttonStyle(AegisPressStyle())
            .opacity(isActive || hovering.value ? 1 : 0)
            .help("关闭标签页 (⌘W)")
        }
        .padding(.leading, 10)
        .padding(.trailing, 6)
        .frame(minWidth: 120, idealWidth: 200, maxWidth: 220, minHeight: 30, maxHeight: 30)
        .background(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .fill(isActive ? palette.cardSurface : (hovering.value ? palette.recessedTray : Color.clear))
                .shadow(color: isActive ? palette.cardShadow : .clear, radius: 3, y: 1)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .strokeBorder(isActive ? palette.cardBorder : Color.clear, lineWidth: 0.75)
        )
        .contentShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
        .onHover { hovering.value = $0 }
        .simultaneousGesture(TapGesture().onEnded(onSelect))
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
                Image(systemName: "shield.lefthalf.filled")
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundColor(palette.safeGreen)
            } else {
                let letter = tab.displayHost.replacingOccurrences(of: "www.", with: "").prefix(1).uppercased()
                RoundedRectangle(cornerRadius: 4, style: .continuous)
                    .fill(palette.titaniumAccent.opacity(0.14))
                Text(letter.isEmpty ? "·" : letter)
                    .font(.system(size: 9.5, weight: .bold, design: .rounded))
                    .foregroundColor(palette.titaniumAccent)
            }
        }
        .frame(width: 16, height: 16)
    }
}

// MARK: Content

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
                        tint: palette.warnAmber,
                        title: failure.title,
                        detail: failure.detail,
                        primary: ("重新加载", { tab.reload() }),
                        secondary: nil,
                        palette: palette
                    )
                } else if !guardian.isReady {
                    AegisGuardPanel(guardian: guardian, palette: palette)
                }
            }
            if tab.isLoading && !tab.isStartPage {
                GeometryReader { geo in
                    Rectangle()
                        .fill(palette.safeGreen)
                        .frame(width: max(24, geo.size.width * CGFloat(tab.progress)), height: 2)
                        .animation(.easeOut(duration: 0.2), value: tab.progress)
                }
                .frame(height: 2)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .overlay(alignment: .topTrailing) {
            if model.findVisible && !tab.isStartPage {
                AegisFindBar(model: model, palette: palette)
                    .padding(.top, 10)
                    .padding(.trailing, 14)
            }
        }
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

// MARK: Shared panels

/// View-local state without SwiftUI's State macro (its compiler plugin is unavailable to plain `swiftc`).
final class AegisLocal<Value>: ObservableObject {
    @Published var value: Value
    init(_ initial: Value) { value = initial }
}

struct AegisPressStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .opacity(configuration.isPressed ? 0.6 : 1)
            .scaleEffect(configuration.isPressed ? 0.96 : 1)
            .animation(.easeOut(duration: 0.08), value: configuration.isPressed)
    }
}

struct AegisNoticePanel: View {
    let icon: String
    let tint: Color
    let title: String
    let detail: String
    let primary: (String, () -> Void)?
    let secondary: (String, () -> Void)?
    let palette: ShieldPalette

    var body: some View {
        ZStack {
            palette.canvasBg.opacity(0.97)
            VStack(spacing: 14) {
                ZStack {
                    Circle().fill(tint.opacity(0.12)).frame(width: 64, height: 64)
                    Image(systemName: icon)
                        .font(.system(size: 26, weight: .semibold))
                        .foregroundColor(tint)
                }
                Text(title)
                    .font(.system(size: 19, weight: .semibold))
                    .foregroundColor(palette.inkPrimary)
                Text(detail)
                    .font(.system(size: 13))
                    .foregroundColor(palette.labelColor)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: 420)
                HStack(spacing: 10) {
                    if let secondary {
                        Button(action: secondary.1) {
                            Text(secondary.0)
                                .font(.system(size: 13, weight: .medium))
                                .foregroundColor(palette.inkPrimary)
                                .padding(.horizontal, 16)
                                .frame(height: 34)
                                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.recessedTray))
                        }
                        .buttonStyle(AegisPressStyle())
                    }
                    if let primary {
                        Button(action: primary.1) {
                            Text(primary.0)
                                .font(.system(size: 13, weight: .semibold))
                                .foregroundColor(palette.primaryCTAForeground)
                                .padding(.horizontal, 18)
                                .frame(height: 34)
                                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.primaryCTAGradient))
                        }
                        .buttonStyle(AegisPressStyle())
                    }
                }
                .padding(.top, 4)
            }
            .padding(32)
        }
    }
}

private struct AegisGuardPanel: View {
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette

    var body: some View {
        switch guardian.phase {
        case .preparing, .verifying, .ready:
            AegisNoticePanel(icon: "checkmark.shield", tint: palette.safeGreen,
                             title: guardian.statusTitle, detail: guardian.statusDetail,
                             primary: nil, secondary: nil, palette: palette)
        case .paused:
            AegisNoticePanel(icon: "pause.circle", tint: palette.warnAmber,
                             title: "已暂停联网，保护你的真实 IP",
                             detail: "\(guardian.statusDetail)\n网络恢复并验证通过后，页面会自动继续加载。",
                             primary: ("立即重新验证", { guardian.verify(resetPool: true) }),
                             secondary: nil, palette: palette)
        case .notConfigured:
            AegisNoticePanel(icon: "gearshape", tint: palette.titaniumAccent,
                             title: "先完成一次 Claude Shield 部署",
                             detail: "Aegis 依赖 Claude Shield 的出口白名单与断线保护。完成一键部署后即可使用。",
                             primary: ("打开 Claude Shield", { AegisShell.openShield(radarOnly: false) }),
                             secondary: nil, palette: palette)
        }
    }
}

private struct AegisToastView: View {
    let toast: AegisToast
    let palette: ShieldPalette
    let onDismiss: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: toast.fileURL == nil ? "info.circle.fill" : "arrow.down.circle.fill")
                .foregroundColor(.white.opacity(0.9))
            Text(toast.text)
                .font(.system(size: 12.5, weight: .medium))
                .foregroundColor(.white)
                .lineLimit(1)
            if let file = toast.fileURL {
                Button("在访达中显示") {
                    NSWorkspace.shared.activateFileViewerSelecting([file])
                    onDismiss()
                }
                .buttonStyle(AegisPressStyle())
                .font(.system(size: 12, weight: .semibold))
                .foregroundColor(Color(red: 0.55, green: 0.93, blue: 0.75))
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 9)
        .background(Capsule().fill(Color.black.opacity(0.82)))
        .shadow(color: .black.opacity(0.2), radius: 10, y: 4)
    }
}
