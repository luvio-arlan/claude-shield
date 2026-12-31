import Cocoa
import SwiftUI

// MARK: - Toolbar: back · forward · reload · home · smart omnibox · settings · identity shield

struct AegisToolbarView: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var tab: AegisTab
    @ObservedObject var guardian: AegisGuard
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette

    var body: some View {
        let s = settings.strings
        HStack(spacing: 5) {
            navButton("chevron.left", enabled: tab.canGoBack, help: s.toolbarBackHelp) {
                tab.goBack()
            }
            navButton("chevron.right", enabled: tab.canGoForward, help: s.toolbarForwardHelp) {
                tab.goForward()
            }
            navButton(
                tab.isLoading ? "xmark" : "arrow.clockwise",
                enabled: !guardian.isProfileChanged,
                spinning: (tab.isStartPage || !guardian.isReady) && guardian.isRefreshing,
                help: (tab.isStartPage || !guardian.isReady) ? s.toolbarRecheckHelp : (tab.isLoading ? s.toolbarStopHelp : s.toolbarReloadHelp)
            ) {
                model.reloadOrRefreshSelected()
            }
            navButton(
                tab.isStartPage ? "house.fill" : "house",
                enabled: true,
                highlighted: tab.isStartPage,
                help: s.toolbarHomeHelp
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
                .help(s.toolbarResetZoomHelp)
            }

            if model.isPrivate {
                AegisPrivateModePill(model: model, guardian: guardian, palette: palette)
            } else {
                navButton("eye.slash", enabled: true, help: s.toolbarNewPrivateHelp) {
                    (NSApp.delegate as? AegisAppDelegate)?.newPrivateWindow(nil)
                }
            }
            AegisDownloadsToolbarButton(model: model, palette: palette)
            AegisSettingsToolbarButton(model: model, guardian: guardian, palette: palette)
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
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette
    @FocusState private var addressFocused: Bool
    @StateObject private var dropdownVisible = AegisLocal(false)
    @StateObject private var blurHideTask = AegisLocal<Task<Void, Never>?>(nil)
    @StateObject private var selectedSuggestionIdx = AegisLocal(0)
    @StateObject private var engineMenuOpen = AegisLocal(false)
    @StateObject private var cachedSuggestions = AegisLocal<[AegisSuggestion]>([])

    var body: some View {
        let s = settings.strings
        let currentSuggestions = dropdownVisible.value ? cachedSuggestions.value : []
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
                    Image(systemName: showEnginePicker ? "magnifyingglass" : lockIcon)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(showEnginePicker ? palette.subtleLabelColor : lockTint)
                    if showEnginePicker {
                        Text(store.searchEngine.title)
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
            .help(showEnginePicker ? s.toolbarSwitchEngineHelp : s.toolbarSecurityIdentityHelp)
            .popover(isPresented: $engineMenuOpen.value, arrowEdge: .bottom) {
                AegisSearchEnginePopover(store: store, palette: palette) {
                    engineMenuOpen.value = false
                }
            }

            TextField(s.omniboxPlaceholder(engineTitle: store.searchEngine.title), text: $addressState.text)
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

            if !addressState.text.isEmpty && (addressFocused || dropdownVisible.value) {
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
                .help(s.toolbarClearInputHelp)
            } else if !model.isPrivate && !tab.isStartPage && tab.sessionURL != nil {
                Button(action: { model.toggleBookmarkForSelected() }) {
                    Image(systemName: bookmarked ? "star.fill" : "star")
                        .font(.system(size: 12.5, weight: .medium))
                        .foregroundColor(bookmarked ? palette.warnAmber : palette.subtleLabelColor)
                        .frame(width: 24, height: 24)
                }
                .buttonStyle(ShieldTonalPressStyle())
                .help(bookmarked ? s.toolbarRemoveBookmarkHelp : s.toolbarAddBookmarkHelp)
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
        .onChange(of: addressState.focusToken) { _, _ in
            addressFocused = true
            DispatchQueue.main.async {
                if NSApp.keyWindow?.firstResponder is NSTextView {
                    NSApp.sendAction(#selector(NSText.selectAll(_:)), to: nil, from: nil)
                }
            }
        }
        .onChange(of: addressState.text) { _, next in
            selectedSuggestionIdx.value = 0
            if addressFocused {
                dropdownVisible.value = true
                cachedSuggestions.value = store.suggestions(for: next, openTabs: model.tabs, includeSaved: !model.isPrivate)
            }
        }
        .onChange(of: addressFocused) { _, focused in
            model.isAddressFocused = focused
            blurHideTask.value?.cancel()
            if focused {
                if tab.isStartPage || addressState.text.isEmpty {
                    cachedSuggestions.value = store.suggestions(for: addressState.text, openTabs: model.tabs, includeSaved: !model.isPrivate)
                    dropdownVisible.value = true
                }
            } else {
                blurHideTask.value = Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 140_000_000)
                    guard !Task.isCancelled, !model.isAddressFocused else { return }
                    dropdownVisible.value = false
                    cachedSuggestions.value = []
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
        .onChange(of: dropdownShowing) { _, open in
            if model.dropdownState.isOpen != open { model.dropdownState.isOpen = open }
        }
        .onDisappear {
            if model.dropdownState.isOpen { model.dropdownState.isOpen = false }
        }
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
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        let s = settings.strings
        let tint = palette.profileColor("violet")
        Button(action: {
            guardian.reloadProfiles()
            model.identityPanelVisible.toggle()
        }) {
            HStack(spacing: 5) {
                Image(systemName: "eye.slash.fill")
                    .font(.system(size: 11.5, weight: .semibold))
                Text(s.privateShort)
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
        .help(s.privateModeHelp)
    }
}

// MARK: Find in Page (⌘F / ⌘G / ⇧⌘G / Esc)

struct AegisFindBar: View {
    let model: AegisWindowModel
    @ObservedObject var findState: AegisFindState
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette
    @FocusState private var focused: Bool

    var body: some View {
        let s = settings.strings
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
            TextField(s.findPlaceholder, text: $findState.text)
                .textFieldStyle(.plain)
                .font(ShieldType.body2Regular)
                .frame(width: 196)
                .focused($focused)
                .onSubmit {
                    model.selected?.find(findState.text) { found in findState.matchFound = found }
                }
                .onChange(of: findState.text) { _, next in
                    if next.isEmpty {
                        findState.matchFound = nil
                        model.selected?.clearFind()
                    } else {
                        model.selected?.find(next) { found in findState.matchFound = found }
                    }
                }
                .onExitCommand { model.dismissFind() }
            if findState.matchFound == false && !findState.text.isEmpty {
                Text("0")
                    .font(ShieldType.monoCaption)
                    .foregroundColor(palette.dangerRed)
                    .padding(.horizontal, 5)
            }
            AegisToolbarIconButton(icon: "chevron.up", enabled: !findState.text.isEmpty, palette: palette, help: s.findPreviousHelp) {
                model.selected?.find(findState.text, backwards: true) { found in findState.matchFound = found }
            }
            AegisToolbarIconButton(icon: "chevron.down", enabled: !findState.text.isEmpty, palette: palette, help: s.findNextHelp) {
                model.selected?.find(findState.text) { found in findState.matchFound = found }
            }
            ShieldCloseButton(size: 24, helpText: s.findCloseHelp, palette: palette) {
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
