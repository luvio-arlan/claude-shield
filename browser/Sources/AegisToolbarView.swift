import Cocoa
import SwiftUI

// MARK: - Toolbar: back · forward · reload · home · smart omnibox · identity shield

struct AegisToolbarView: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var tab: AegisTab
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette

    var body: some View {
        HStack(spacing: 5) {
            navButton("chevron.left", enabled: tab.canGoBack, help: "后退 (⌘[)") {
                tab.goBack()
            }
            navButton("chevron.right", enabled: tab.canGoForward, help: "前进 (⌘])") {
                tab.goForward()
            }
            navButton(
                tab.isLoading ? "xmark" : "arrow.clockwise",
                enabled: true,
                spinning: tab.isStartPage && guardian.isRefreshing,
                help: tab.isStartPage ? "重新检测出口与身份状态 (⌘R)" : (tab.isLoading ? "停止加载 (⌘.)" : "重新加载页面 (⌘R)")
            ) {
                model.reloadOrRefreshSelected()
            }
            navButton(
                tab.isStartPage ? "house.fill" : "house",
                enabled: true,
                highlighted: tab.isStartPage,
                help: "返回主页 (⇧⌘H)"
            ) {
                model.goHomeSelected()
            }

            AegisOmniboxField(model: model, addressState: model.addressState, tab: tab, guardian: guardian, palette: palette)
                .padding(.horizontal, 6)

            if tab.zoomPercent != 100 && !tab.isStartPage {
                Button(action: { tab.setZoom(nil) }) {
                    Text("\(tab.zoomPercent)%")
                        .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                        .foregroundColor(palette.labelColor)
                        .padding(.horizontal, 8)
                        .frame(height: 28)
                        .background(Capsule().fill(palette.recessedTray))
                }
                .buttonStyle(ShieldTonalPressStyle())
                .help("恢复 100% 缩放 (⌘0)")
            }

            if model.isPrivate {
                AegisPrivateModePill(model: model, guardian: guardian, palette: palette)
            } else {
                navButton("eye.slash", enabled: true, help: "新建无痕窗口 (⇧⌘N)") {
                    (NSApp.delegate as? AegisAppDelegate)?.newPrivateWindow(nil)
                }
            }
            AegisDownloadsToolbarButton(model: model, palette: palette)
            AegisShieldPill(model: model, guardian: guardian, palette: palette)
        }
        .padding(.horizontal, 12)
        .frame(height: 48)
        .background(palette.canvasBg)
        .overlay(alignment: .bottom) { Rectangle().fill(palette.dividerColor).frame(height: 1) }
    }

    private func navButton(
        _ icon: String,
        enabled: Bool,
        highlighted: Bool = false,
        spinning: Bool = false,
        help: String,
        action: @escaping () -> Void
    ) -> some View {
        AegisToolbarIconButton(
            icon: icon,
            enabled: enabled,
            highlighted: highlighted,
            spinning: spinning,
            palette: palette,
            help: help,
            action: action
        )
    }
}

/// Isolated omnibox + dropdown observing `addressState` so typing never re-diffs tabs, nav buttons, or web views.
private struct AegisOmniboxField: View {
    let model: AegisWindowModel
    @ObservedObject var addressState: AegisAddressState
    @ObservedObject var tab: AegisTab
    let guardian: AegisGuard
    @ObservedObject private var store = AegisStore.shared
    let palette: ShieldPalette
    @FocusState private var addressFocused: Bool
    @StateObject private var dropdownVisible = AegisLocal(false)
    @StateObject private var blurHideTask = AegisLocal<Task<Void, Never>?>(nil)
    @StateObject private var selectedSuggestionIdx = AegisLocal(0)
    @StateObject private var engineMenuOpen = AegisLocal(false)

    var body: some View {
        let currentSuggestions = dropdownVisible.value ? store.suggestions(for: addressState.text, openTabs: model.tabs) : []
        let dropdownShowing = dropdownVisible.value && !currentSuggestions.isEmpty
        let bookmarked = store.isBookmarked(tab.sessionURL)
        let showEnginePicker = tab.isStartPage || addressFocused || engineMenuOpen.value

        HStack(spacing: 8) {
            Button(action: {
                if showEnginePicker {
                    engineMenuOpen.value.toggle()
                } else {
                    guardian.reloadProfiles()
                    model.identityPanelVisible.toggle()
                }
            }) {
                HStack(spacing: 4) {
                    Image(systemName: lockIcon)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(lockTint)
                    if showEnginePicker {
                        Text(store.searchEngine.shortLabel)
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                    }
                }
                .padding(.horizontal, 6)
                .frame(height: 24)
                .background(
                    RoundedRectangle(cornerRadius: 6.5, style: .continuous)
                        .fill(showEnginePicker ? palette.recessedTray : Color.clear)
                )
            }
            .buttonStyle(ShieldTonalPressStyle())
            .help(showEnginePicker ? "切换默认搜索引擎" : "查看连接安全与隔离身份")
            .popover(isPresented: $engineMenuOpen.value, arrowEdge: .bottom) {
                AegisSearchEnginePopover(store: store, palette: palette) {
                    engineMenuOpen.value = false
                }
            }

            TextField("用 \(store.searchEngine.title) 搜索，或输入网址", text: $addressState.text)
                .textFieldStyle(.plain)
                .font(ShieldType.body2Regular)
                .foregroundColor(palette.inkPrimary)
                .focused($addressFocused)
                .onKeyPress(.downArrow) {
                    guard !currentSuggestions.isEmpty else { return .ignored }
                    selectedSuggestionIdx.value = (selectedSuggestionIdx.value + 1) % currentSuggestions.count
                    return .handled
                }
                .onKeyPress(.upArrow) {
                    guard !currentSuggestions.isEmpty else { return .ignored }
                    selectedSuggestionIdx.value = (selectedSuggestionIdx.value - 1 + currentSuggestions.count) % currentSuggestions.count
                    return .handled
                }
                .onSubmit {
                    if let chosen = currentSuggestions.indices.contains(selectedSuggestionIdx.value) ? currentSuggestions[selectedSuggestionIdx.value] : nil,
                       !addressState.text.isEmpty {
                        model.applySuggestion(chosen)
                    } else {
                        model.navigate(addressState.text)
                    }
                    addressFocused = false
                }
                .onExitCommand {
                    addressFocused = false
                    model.syncAddress()
                }
                .disableAutocorrection(true)

            if !addressState.text.isEmpty && dropdownVisible.value {
                Button(action: {
                    blurHideTask.value?.cancel()
                    addressState.text = ""
                    addressFocused = true
                }) {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 12.5))
                        .foregroundColor(palette.subtleLabelColor)
                }
                .buttonStyle(ShieldTonalPressStyle())
                .help("清空")
            } else if !tab.isStartPage && tab.sessionURL != nil {
                Button(action: { model.toggleBookmarkForSelected() }) {
                    Image(systemName: bookmarked ? "star.fill" : "star")
                        .font(.system(size: 12.5, weight: .medium))
                        .foregroundColor(bookmarked ? palette.warnAmber : palette.subtleLabelColor)
                        .frame(width: 24, height: 24)
                }
                .buttonStyle(ShieldTonalPressStyle())
                .help(bookmarked ? "移除本地书签 (⌘D)" : "加入本地书签 (⌘D)")
            }
        }
        .padding(.horizontal, 10)
        .frame(height: 34)
        .frame(maxWidth: 780)
        .background(
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(addressFocused ? palette.cardSurface : palette.recessedTray)
                .shadow(color: addressFocused ? palette.cardShadow : .clear, radius: 6, y: 1.5)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .strokeBorder(addressFocused ? palette.safeGreen.opacity(0.62) : palette.cardBorder.opacity(0.75), lineWidth: addressFocused ? 1.3 : 0.75)
        )
        .frame(maxWidth: .infinity)
        .animation(ShieldMotion.hoverEase, value: addressFocused)
        .onChange(of: addressState.focusToken) { _, _ in addressFocused = true }
        .onChange(of: addressState.text) { _, _ in selectedSuggestionIdx.value = 0 }
        .onChange(of: addressFocused) { _, focused in
            model.isAddressFocused = focused
            blurHideTask.value?.cancel()
            if focused {
                dropdownVisible.value = true
            } else {
                blurHideTask.value = Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 140_000_000)
                    guard !Task.isCancelled, !model.isAddressFocused else { return }
                    dropdownVisible.value = false
                    model.syncAddress()
                }
            }
        }
        .overlay(alignment: .top) {
            if dropdownShowing {
                AegisOmniboxDropdown(
                    suggestions: currentSuggestions,
                    selectedIndex: selectedSuggestionIdx.value,
                    palette: palette,
                    onSelect: { item in
                        blurHideTask.value?.cancel()
                        dropdownVisible.value = false
                        addressFocused = false
                        model.isAddressFocused = false
                        model.applySuggestion(item)
                    }
                )
                .padding(.top, 40)
                .zIndex(99)
                .transition(.opacity.combined(with: .scale(scale: 0.97, anchor: .top)))
            }
        }
        .animation(.easeOut(duration: ShieldMotion.hover), value: dropdownShowing)
    }

    private var lockIcon: String {
        if tab.isStartPage || tab.url == nil { return "magnifyingglass" }
        if tab.url?.scheme == "https" {
            return tab.isLoading || tab.hasOnlySecureContent ? "lock.fill" : "exclamationmark.triangle.fill"
        }
        return "exclamationmark.triangle.fill"
    }

    private var lockTint: Color {
        if tab.isStartPage || tab.url == nil { return palette.subtleLabelColor }
        if tab.url?.scheme == "https" && (tab.isLoading || tab.hasOnlySecureContent) {
            return palette.safeGreen
        }
        return palette.warnAmber
    }
}

private struct AegisToolbarIconButton: View {
    let icon: String
    let enabled: Bool
    var highlighted: Bool = false
    var spinning: Bool = false
    let palette: ShieldPalette
    let help: String
    let action: () -> Void
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        Button(action: action) {
            ZStack {
                if spinning {
                    ProgressView().controlSize(.mini).scaleEffect(0.78)
                } else {
                    Image(systemName: icon)
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(
                            !enabled
                                ? palette.subtleLabelColor.opacity(0.42)
                                : (highlighted ? palette.safeGreen : palette.inkPrimary.opacity(0.84))
                        )
                }
            }
            .frame(width: 32, height: 32)
            .background(
                RoundedRectangle(cornerRadius: 8.5, style: .continuous)
                    .fill(
                        highlighted
                            ? palette.safeGreen.opacity(palette.isDark ? 0.16 : 0.10)
                            : (hover.value && enabled ? palette.recessedTray : Color.clear)
                    )
            )
            .contentShape(RoundedRectangle(cornerRadius: 8.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .disabled(!enabled)
        .help(help)
    }
}

// MARK: Local-Only Omnibox Dropdown (Zero Keystroke Leakage)

private struct AegisOmniboxDropdown: View {
    let suggestions: [AegisSuggestion]
    let selectedIndex: Int
    let palette: ShieldPalette
    let onSelect: (AegisSuggestion) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(suggestions.enumerated()), id: \.element.id) { idx, item in
                AegisSuggestionRow(
                    item: item,
                    highlighted: idx == selectedIndex,
                    palette: palette,
                    action: { onSelect(item) }
                )
            }
        }
        .padding(.vertical, 6)
        .frame(maxWidth: 680)
        .background(
            RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous)
                .fill(palette.cardSurface)
                .shadow(color: Color.black.opacity(palette.isDark ? 0.45 : 0.12), radius: 18, y: 8)
        )
        .overlay(
            RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.9)
        )
        .clipShape(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous))
    }
}

private struct AegisSuggestionRow: View {
    let item: AegisSuggestion
    let highlighted: Bool
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: item.icon)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(iconTint)
                    .frame(width: 24, height: 24)
                    .background(RoundedRectangle(cornerRadius: 6.5, style: .continuous).fill(iconTint.opacity(0.12)))
                VStack(alignment: .leading, spacing: 1.5) {
                    Text(item.title)
                        .font(ShieldType.body2Medium)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                    Text(item.subtitle)
                        .font(.system(size: 11.5))
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                Spacer(minLength: 8)
                if highlighted {
                    ShieldKbd(text: "↵", palette: palette)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            .background(
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill(hover.value || highlighted ? palette.recessedTray : Color.clear)
            )
            .padding(.horizontal, 6)
        }
        .buttonStyle(.plain)
        .onHover { hover.value = $0 }
    }

    private var iconTint: Color {
        switch item.kind {
        case .bookmark: return palette.warnAmber
        case .openTab: return palette.safeGreen
        case .directURL: return palette.titaniumAccent
        default: return palette.labelColor
        }
    }
}

private struct AegisPrivateModePill: View {
    let model: AegisWindowModel
    let guardian: AegisGuard
    let palette: ShieldPalette
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        let tint = palette.profileColor("violet")
        Button(action: {
            guardian.reloadProfiles()
            model.identityPanelVisible.toggle()
        }) {
            HStack(spacing: 5) {
                Image(systemName: "eye.slash.fill")
                    .font(.system(size: 11.5, weight: .semibold))
                Text("无痕")
                    .font(ShieldType.captionSemibold)
                    .lineLimit(1)
            }
            .foregroundColor(tint)
            .padding(.horizontal, 10)
            .frame(height: 32)
            .background(Capsule().fill(tint.opacity(hover.value ? (palette.isDark ? 0.26 : 0.17) : (palette.isDark ? 0.18 : 0.11))))
            .overlay(Capsule().strokeBorder(tint.opacity(hover.value ? 0.45 : 0.30), lineWidth: 0.75))
            .contentShape(Capsule())
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .help("无痕模式：本地数据仅存内存、关窗即毁（共用当前出口 IP）")
    }
}

// MARK: Identity Shield Pill + Inspector + Profile Switcher

struct AegisShieldPill: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette
    @StateObject private var hover = AegisLocal(false)

    private var tint: Color {
        switch guardian.phase {
        case .ready:
            if let col = guardian.identity?.profile_color, !col.isEmpty {
                return palette.profileColor(col)
            }
            return palette.safeGreen
        case .preparing, .verifying, .reconnecting: return palette.titaniumAccent
        case .paused, .profileChanged, .notConfigured: return guardian.isCriticalBlock ? palette.dangerRed : palette.warnAmber
        }
    }

    private var label: String {
        guard guardian.isReady else { return guardian.statusTitle }
        let prof = guardian.identity?.profile_name ?? ""
        if !prof.isEmpty { return prof }
        let tz = guardian.identity?.timezone ?? ""
        let city = tz.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") } ?? ""
        return city.isEmpty ? "已受保护" : "\(city) · EN"
    }

    var body: some View {
        Button(action: {
            guardian.reloadProfiles()
            model.identityPanelVisible.toggle()
        }) {
            HStack(spacing: 6) {
                Image(systemName: guardian.isReady ? "checkmark.shield.fill" : "shield.lefthalf.filled")
                    .font(.system(size: 12.5, weight: .semibold))
                Text(label)
                    .font(ShieldType.captionSemibold)
                    .lineLimit(1)
            }
            .foregroundColor(tint)
            .padding(.horizontal, 12)
            .frame(height: 32)
            .background(Capsule().fill(tint.opacity(hover.value ? (palette.isDark ? 0.25 : 0.16) : (palette.isDark ? 0.18 : 0.11))))
            .overlay(Capsule().strokeBorder(tint.opacity(hover.value ? 0.42 : (palette.isDark ? 0.30 : 0.22)), lineWidth: 0.75))
            .contentShape(Capsule())
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .help("查看身份与隐私防线详情 (⇧⌘I)")
        .popover(isPresented: $model.identityPanelVisible, arrowEdge: .bottom) {
            AegisIdentityPanel(model: model, guardian: guardian, palette: palette)
        }
    }
}

struct AegisIdentityPanel: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette

    var body: some View {
        let id = guardian.identity
        let integrity = guardian.integrity
        let expectedTZ = id?.timezone ?? ""
        let coherent = integrity.isCoherent(expectedTimezone: expectedTZ)

        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                AegisEmblem(size: 36)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(id?.profile_name ?? "Aegis 身份")
                            .font(ShieldType.headline)
                            .foregroundColor(palette.inkPrimary)
                        if model.isPrivate {
                            Text("无痕模式")
                                .font(ShieldType.caption2Semibold)
                                .foregroundColor(palette.profileColor("violet"))
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(Capsule().fill(palette.profileColor("violet").opacity(palette.isDark ? 0.22 : 0.12)))
                        }
                    }
                    HStack(spacing: 6) {
                        Circle()
                            .fill(guardian.isReady ? palette.safeGreen : palette.warnAmber)
                            .frame(width: 6.5, height: 6.5)
                        Text(guardian.statusTitle)
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(guardian.isReady ? palette.safeGreen : palette.warnAmber)
                    }
                }
                Spacer()
            }

            VStack(spacing: 0) {
                if model.isPrivate {
                    row("会话容器", "无痕内存（关窗即毁）", valueColor: palette.profileColor("violet"))
                }
                row("出口节点", guardian.isReady ? guardian.statusDetail : "—")
                if let modeLabel = guardian.proxyModeLabel {
                    row("代理模式", modeLabel, valueColor: guardian.isGlobalProxyMode ? palette.safeGreen : palette.warnAmber)
                }
                row("锁定位置与时区", expectedTZ.isEmpty ? "—" : expectedTZ)
                row("浏览器语言", "English (US)")
                row("真实 IP 防漏", integrity.selfTest == nil ? "检测中…" : (!integrity.webrtcVerifiedOff ? "未能关闭 WebRTC" : (integrity.webrtcDisabled ? "已关闭 WebRTC" : "脚本拦截")))
                row("本地防探测", integrity.localPortScanBlocked ? "已拦截" : "准备中")
                row("追踪器拦截", integrity.trackerBlockerActive ? "已开启" : "准备中")
                row("安全连接", integrity.httpsFirstEnabled ? "HTTPS 优先（兼容旧站回落）" : "关闭")
                row("环境一致性", integrity.selfTest == nil ? "检测中…" : (coherent ? "页面与后台一致" : "检测未通过"), last: true)
            }
            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.recessedTray))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))

            if model.isPrivate {
                let sharedIP = guardian.exit?.proxy_ip ?? guardian.runtime?.expected_ip ?? "当前空间出口"
                HStack(alignment: .top, spacing: 8) {
                    Image(systemName: "exclamationmark.shield.fill")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(palette.warnAmber)
                        .padding(.top, 1.5)
                    Text("与主力空间共用出口 IP（\(sharedIP)）：仅隔离本地 Cookie、缓存与历史，不会更换出口 IP。如需隔离高危号请新建独立空间。")
                        .font(.system(size: 11))
                        .foregroundColor(palette.inkPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                        .lineSpacing(2)
                }
                .padding(.horizontal, 11)
                .padding(.vertical, 9)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.amberBannerBg))
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.amberBannerBorder, lineWidth: 0.8))
            }

            if guardian.isNonGlobalProxyMode {
                let isDirect = guardian.normalizedProxyMode == "direct"
                HStack(alignment: .top, spacing: 8) {
                    Image(systemName: isDirect ? "exclamationmark.triangle.fill" : "globe.americas.fill")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(palette.warnAmber)
                        .padding(.top, 1.5)
                    Text(isDirect
                         ? "当前为直连模式，请切为全局模式以恢复纯净节点全流量保护。"
                         : "当前为规则分流，建议切为全局模式，防止第三方登录或网页串区。")
                        .font(.system(size: 11))
                        .foregroundColor(palette.inkPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                        .lineSpacing(2)
                }
                .padding(.horizontal, 11)
                .padding(.vertical, 9)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.amberBannerBg))
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.amberBannerBorder, lineWidth: 0.8))
            } else if !guardian.isGlobalProxyMode {
                Text("建议在代理软件中开启全局模式，防止第三方登录或网页分流串区。")
                    .font(.system(size: 11))
                    .foregroundColor(palette.subtleLabelColor)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(2)
            }

            if guardian.profiles.count > 1 {
                VStack(alignment: .leading, spacing: 6) {
                    Text("切换身份空间")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.subtleLabelColor)
                    if guardian.profiles.count > 4 {
                        ScrollView(.vertical, showsIndicators: true) {
                            profileOptionList(activeID: id?.profile_id)
                        }
                        .frame(height: 184)
                    } else {
                        profileOptionList(activeID: id?.profile_id)
                    }
                }
            }

            if model.isPrivate {
                ShieldSecondaryButton(
                    title: "关闭并销毁无痕窗口",
                    icon: "trash",
                    fullWidth: true,
                    height: 34,
                    palette: palette
                ) {
                    model.identityPanelVisible = false
                    model.window?.performClose(nil)
                }
            }

            HStack(spacing: 8) {
                ShieldSecondaryButton(
                    title: guardian.isRefreshing ? "检测中" : "重新检测",
                    icon: "arrow.clockwise",
                    isLoading: guardian.isRefreshing,
                    fullWidth: true,
                    height: 34,
                    palette: palette
                ) {
                    model.recheckExit()
                }

                ShieldPrimaryButton(title: "打开控制台", height: 34, palette: palette) {
                    AegisShell.openShield(radarOnly: false)
                }
            }
        }
        .padding(18)
        .frame(width: 348)
        .onAppear { guardian.refreshProxyMode() }
    }

    private func profileOptionList(activeID: String?) -> some View {
        VStack(spacing: 6) {
            ForEach(guardian.profiles) { prof in
                AegisProfileOptionRow(
                    profile: prof,
                    active: prof.id == activeID,
                    palette: palette
                ) {
                    model.identityPanelVisible = false
                    guardian.switchProfileAndRelaunch(id: prof.id)
                }
            }
        }
    }

    private func row(_ key: String, _ value: String, valueColor: Color? = nil, last: Bool = false) -> some View {
        VStack(spacing: 0) {
            HStack {
                Text(key)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                    .layoutPriority(1)
                Spacer(minLength: 12)
                Text(value)
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(valueColor ?? palette.inkPrimary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 7.5)
            if !last {
                Rectangle().fill(palette.dividerColor).frame(height: 1).padding(.leading, 12)
            }
        }
    }
}

private struct AegisProfileOptionRow: View {
    let profile: AegisProfileSummaryModel
    let active: Bool
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        let dot = palette.profileColor(profile.color)
        Button(action: action) {
            HStack(spacing: 8) {
                Circle().fill(dot).frame(width: 7.5, height: 7.5)
                Text(profile.name)
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                Spacer()
                Text(profile.expected_ip)
                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                if active {
                    Image(systemName: "checkmark")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundColor(palette.safeGreen)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7.5)
            .background(
                RoundedRectangle(cornerRadius: 8.5, style: .continuous)
                    .fill(active ? dot.opacity(0.14) : (hover.value ? palette.recessedHover : palette.recessedTray))
            )
            .contentShape(RoundedRectangle(cornerRadius: 8.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .disabled(active)
    }
}

// MARK: Find in Page (⌘F / ⌘G / ⇧⌘G / Esc)

struct AegisFindBar: View {
    let model: AegisWindowModel
    @ObservedObject var findState: AegisFindState
    let palette: ShieldPalette
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
            TextField("在页面中查找", text: $findState.text)
                .textFieldStyle(.plain)
                .font(ShieldType.body2Regular)
                .frame(width: 196)
                .focused($focused)
                .onSubmit { model.selected?.find(findState.text) }
                .onExitCommand { model.dismissFind() }
            AegisToolbarIconButton(icon: "chevron.up", enabled: true, palette: palette, help: "上一个 (⇧⌘G)") {
                model.selected?.find(findState.text, backwards: true)
            }
            AegisToolbarIconButton(icon: "chevron.down", enabled: true, palette: palette, help: "下一个 (⌘G)") {
                model.selected?.find(findState.text)
            }
            ShieldCloseButton(size: 24, helpText: "关闭查找 (Esc)", palette: palette) {
                model.dismissFind()
            }
        }
        .foregroundColor(palette.labelColor)
        .padding(.horizontal, 12)
        .frame(height: 40)
        .background(
            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(palette.cardSurface)
                .shadow(color: Color.black.opacity(palette.isDark ? 0.42 : 0.14), radius: 12, y: 4)
        )
        .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.85))
        .onAppear { focused = true }
        .onChange(of: findState.focusToken) { _, _ in focused = true }
    }
}
