import Cocoa
import SwiftUI

// MARK: - Toolbar: navigation · address field · identity shield

struct AegisToolbarView: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var tab: AegisTab
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette
    @FocusState private var addressFocused: Bool

    var body: some View {
        HStack(spacing: 6) {
            navButton("chevron.left", enabled: tab.canGoBack, help: "后退 (⌘[)") { tab.goBack() }
            navButton("chevron.right", enabled: tab.canGoForward, help: "前进 (⌘])") { tab.goForward() }
            navButton(tab.isLoading ? "xmark" : "arrow.clockwise", enabled: !tab.isStartPage,
                      help: tab.isLoading ? "停止 (⌘.)" : "重新加载 (⌘R)") {
                tab.isLoading ? tab.stop() : tab.reload()
            }
            addressField
            AegisShieldPill(model: model, guardian: guardian, palette: palette)
        }
        .padding(.horizontal, 12)
        .frame(height: 46)
        .background(palette.canvasBg)
        .overlay(alignment: .bottom) { Rectangle().fill(palette.dividerColor).frame(height: 1) }
        .onChange(of: model.addressFocusToken) { _, _ in addressFocused = true }
        .onChange(of: addressFocused) { _, focused in
            if !focused { model.syncAddress() }
        }
    }

    private func navButton(_ icon: String, enabled: Bool, help: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(enabled ? palette.inkPrimary.opacity(0.78) : palette.subtleLabelColor.opacity(0.55))
                .frame(width: 30, height: 30)
                .contentShape(Rectangle())
        }
        .buttonStyle(AegisPressStyle())
        .disabled(!enabled)
        .help(help)
    }

    private var addressField: some View {
        HStack(spacing: 8) {
            Image(systemName: lockIcon)
                .font(.system(size: 11.5, weight: .semibold))
                .foregroundColor(lockTint)
                .frame(width: 14)
            TextField("搜索或输入网址", text: $model.addressText)
                .textFieldStyle(.plain)
                .font(.system(size: 13.5))
                .foregroundColor(palette.inkPrimary)
                .focused($addressFocused)
                .onSubmit {
                    model.navigate(model.addressText)
                    addressFocused = false
                }
                .disableAutocorrection(true)
        }
        .padding(.horizontal, 12)
        .frame(height: 32)
        .frame(maxWidth: 760)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(addressFocused ? palette.cardSurface : palette.recessedTray)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(addressFocused ? palette.safeGreen.opacity(0.55) : Color.clear, lineWidth: 1.2)
        )
        .frame(maxWidth: .infinity)
    }

    private var lockIcon: String {
        if tab.isStartPage || tab.url == nil { return "magnifyingglass" }
        return tab.url?.scheme == "https" ? "lock.fill" : "exclamationmark.triangle.fill"
    }

    private var lockTint: Color {
        if tab.isStartPage || tab.url == nil { return palette.subtleLabelColor }
        return tab.url?.scheme == "https" ? palette.labelColor : palette.warnAmber
    }
}

// MARK: Identity shield pill + panel

struct AegisShieldPill: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette

    private var tint: Color {
        switch guardian.phase {
        case .ready: return palette.safeGreen
        case .preparing, .verifying: return palette.titaniumAccent
        case .paused, .notConfigured: return palette.warnAmber
        }
    }

    private var label: String {
        guard guardian.isReady else { return guardian.statusTitle }
        let tz = guardian.identity?.timezone ?? ""
        let city = tz.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") } ?? ""
        return city.isEmpty ? "已受保护" : "\(city) · EN"
    }

    var body: some View {
        Button(action: { model.identityPanelVisible.toggle() }) {
            HStack(spacing: 6) {
                Image(systemName: guardian.isReady ? "checkmark.shield.fill" : "shield.lefthalf.filled")
                    .font(.system(size: 12, weight: .semibold))
                Text(label)
                    .font(.system(size: 12, weight: .semibold))
                    .lineLimit(1)
            }
            .foregroundColor(tint)
            .padding(.horizontal, 11)
            .frame(height: 30)
            .background(Capsule().fill(tint.opacity(0.11)))
        }
        .buttonStyle(AegisPressStyle())
        .help("查看 Aegis 身份与保护状态")
        .popover(isPresented: $model.identityPanelVisible, arrowEdge: .bottom) {
            AegisIdentityPanel(guardian: guardian, palette: palette)
        }
    }
}

struct AegisIdentityPanel: View {
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette

    var body: some View {
        let id = guardian.identity
        let integrity = guardian.integrity
        let expectedTZ = id?.timezone ?? ""
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 10) {
                AegisEmblem(size: 34)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Aegis 专属身份")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(palette.inkPrimary)
                    Text(guardian.statusTitle)
                        .font(.system(size: 12))
                        .foregroundColor(guardian.isReady ? palette.safeGreen : palette.warnAmber)
                }
            }
            VStack(spacing: 0) {
                row("出口", guardian.isReady ? guardian.statusDetail : "—")
                row("时区", expectedTZ.isEmpty ? "—" : expectedTZ)
                row("语言", "English (US)")
                row("WebRTC", integrity.webrtcDisabled ? "已屏蔽" : "已拦截")
                row("数据", "与 Safari / Chrome 完全隔离", last: true)
            }
            .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.recessedTray))
            HStack(spacing: 6) {
                let coherent = integrity.isCoherent(expectedTimezone: expectedTZ)
                Image(systemName: coherent ? "checkmark.seal.fill" : "hourglass")
                    .foregroundColor(coherent ? palette.safeGreen : palette.subtleLabelColor)
                Text(coherent ? "引擎自检通过：时区、语言与 WebRTC 在页面与后台线程中完全一致"
                              : "正在进行引擎自检…")
                    .font(.system(size: 11.5))
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Text("身份保持固定：每次打开都是同一台 Mac。频繁更换指纹反而容易触发风控。")
                .font(.system(size: 11.5))
                .foregroundColor(palette.subtleLabelColor)
                .fixedSize(horizontal: false, vertical: true)
            Button(action: { guardian.verify(resetPool: true) }) {
                Text("重新验证出口")
                    .font(.system(size: 12.5, weight: .semibold))
                    .foregroundColor(palette.inkPrimary)
                    .frame(maxWidth: .infinity)
                    .frame(height: 30)
                    .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(palette.recessedTray))
            }
            .buttonStyle(AegisPressStyle())
        }
        .padding(18)
        .frame(width: 330)
    }

    private func row(_ key: String, _ value: String, last: Bool = false) -> some View {
        VStack(spacing: 0) {
            HStack {
                Text(key)
                    .font(.system(size: 12))
                    .foregroundColor(palette.labelColor)
                Spacer(minLength: 12)
                Text(value)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            if !last {
                Rectangle().fill(palette.dividerColor).frame(height: 1).padding(.leading, 12)
            }
        }
    }
}

// MARK: Find in page (⌘F / ⌘G / ⇧⌘G / Esc)

struct AegisFindBar: View {
    @ObservedObject var model: AegisWindowModel
    let palette: ShieldPalette
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 11.5, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
            TextField("在页面中查找", text: $model.findText)
                .textFieldStyle(.plain)
                .font(.system(size: 12.5))
                .frame(width: 180)
                .focused($focused)
                .onSubmit { model.selected?.find(model.findText) }
                .onExitCommand { model.findVisible = false }
            Button(action: { model.selected?.find(model.findText, backwards: true) }) {
                Image(systemName: "chevron.up").font(.system(size: 11, weight: .semibold)).frame(width: 22, height: 22)
            }
            .buttonStyle(AegisPressStyle())
            Button(action: { model.selected?.find(model.findText) }) {
                Image(systemName: "chevron.down").font(.system(size: 11, weight: .semibold)).frame(width: 22, height: 22)
            }
            .buttonStyle(AegisPressStyle())
            Button(action: { model.findVisible = false }) {
                Image(systemName: "xmark").font(.system(size: 10, weight: .bold)).frame(width: 22, height: 22)
            }
            .buttonStyle(AegisPressStyle())
        }
        .foregroundColor(palette.labelColor)
        .padding(.horizontal, 10)
        .frame(height: 34)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(palette.cardSurface)
                .shadow(color: palette.cardShadow, radius: 8, y: 2)
        )
        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.8))
        .onAppear { focused = true }
    }
}
