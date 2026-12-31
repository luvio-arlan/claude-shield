import Cocoa
import SwiftUI

// MARK: - Start page: BoardUI Minimalist Hero · Clean Search · Responsive Favorites · Key-Metric Protection

struct AegisStartPage: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    @ObservedObject private var store = AegisStore.shared
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette
    @StateObject private var query = AegisLocal("")
    @StateObject private var addingFav = AegisLocal(false)
    @StateObject private var enginePickerOpen = AegisLocal(false)
    @StateObject private var newFavTitle = AegisLocal("")
    @StateObject private var newFavURL = AegisLocal("")
    @StateObject private var favError = AegisLocal<String?>(nil)
    @FocusState private var searchFocused: Bool

    var body: some View {
        let s = settings.strings
        GeometryReader { geo in
            ScrollView(.vertical, showsIndicators: false) {
                VStack(spacing: 0) {
                    Spacer(minLength: max(48, (geo.size.height - 540) * 0.42))

                    brandHero(s)

                    searchSurface(s)
                        .padding(.top, 34)

                    if !model.isPrivate {
                        favoritesDock(s)
                            .padding(.top, 30)
                    }

                    if model.isPrivate {
                        privateSharedIPNotice(s)
                            .padding(.top, 26)
                    }

                    AegisProtectionCard(model: model, guardian: guardian, palette: palette)
                        .padding(.top, model.isPrivate ? 16 : 34)

                    Spacer(minLength: 56)
                }
                .frame(maxWidth: 680)
                .frame(maxWidth: .infinity, minHeight: geo.size.height)
                .padding(.horizontal, 36)
            }
        }
        .background(
            ZStack(alignment: .top) {
                palette.canvasBg
                if model.isPrivate && guardian.isReady {
                    LinearGradient(
                        colors: [palette.profileColor("violet").opacity(palette.isDark ? 0.16 : 0.10), Color.clear],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                    .frame(height: 220)
                    .allowsHitTesting(false)
                } else {
                    palette.topAtmosphereGlow(isSafe: guardian.isReady)
                        .frame(height: 220)
                        .allowsHitTesting(false)
                }
            }
        )
    }

    private func brandHero(_ s: AegisStrings) -> some View {
        VStack(spacing: 0) {
            AegisEmblem(size: 62)

            HStack(spacing: 10) {
                Text(model.isPrivate ? s.privateModeTitle : AegisBrand.name)
                    .font(.system(size: 34, weight: .bold, design: .rounded))
                    .tracking(-0.5)
                    .foregroundColor(palette.inkPrimary)
            }
            .padding(.top, 14)

            Text(model.isPrivate ? s.privateModeHeroSubtitle : s.brandSlogan)
                .font(ShieldType.bodyMedium)
                .foregroundColor(palette.labelColor)
                .padding(.top, 6)
        }
    }

    private func privateSharedIPNotice(_ s: AegisStrings) -> some View {
        let exitIP = guardian.exit?.proxy_ip ?? guardian.runtime?.expected_ip ?? s.currentSpaceExitFallback
        // Honest shared-IP notice (共用出口 IP — enforced by garden-guard)
        return HStack(alignment: .top, spacing: 11) {
            Image(systemName: "exclamationmark.shield.fill")
                .font(.system(size: 15, weight: .semibold))
                .foregroundColor(palette.warnAmber)
                .padding(.top, 1.5)
            VStack(alignment: .leading, spacing: 3) {
                Text(s.privateSharedIPTitle(exitIP))
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(palette.inkPrimary)
                Text(s.privateSharedIPDetail)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(2.5)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 13)
        .frame(maxWidth: 660, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.amberBannerBg))
        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.amberBannerBorder, lineWidth: 0.9))
    }

    private func searchSurface(_ s: AegisStrings) -> some View {
        let hasText = !query.value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        return HStack(spacing: 12) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 15, weight: .medium))
                .foregroundColor(searchFocused ? palette.safeGreen : palette.subtleLabelColor)

            TextField(s.omniboxPlaceholder(engineTitle: store.searchEngine.title), text: $query.value)
                .textFieldStyle(.plain)
                .font(.system(size: 15.5, weight: .regular))
                .foregroundColor(palette.inkPrimary)
                .focused($searchFocused)
                .disableAutocorrection(true)
                .onSubmit { submitSearch() }

            if hasText {
                Button(action: submitSearch) {
                    Image(systemName: "arrow.right")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundColor(palette.primaryCTAForeground)
                        .frame(width: 30, height: 30)
                        .background(Circle().fill(palette.primaryCTAGradient))
                        .contentShape(Circle())
                }
                .buttonStyle(ShieldTonalPressStyle())
                .transition(.opacity.combined(with: .scale(scale: 0.88)))
            }

            Button(action: { enginePickerOpen.value.toggle() }) {
                HStack(spacing: 5) {
                    Text(store.searchEngine.title)
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                    Image(systemName: "chevron.down")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(palette.subtleLabelColor)
                }
                .padding(.horizontal, 12)
                .frame(height: 32)
                .background(Capsule().fill(palette.recessedTray))
                .overlay(Capsule().strokeBorder(palette.cardBorder, lineWidth: 0.75))
                .contentShape(Capsule())
            }
            .buttonStyle(ShieldTonalPressStyle())
            .help(s.toolbarSwitchEngineHelp)
            .popover(isPresented: $enginePickerOpen.value, arrowEdge: .bottom) {
                AegisSearchEnginePopover(store: store, palette: palette) {
                    enginePickerOpen.value = false
                }
            }
        }
        .padding(.leading, 18)
        .padding(.trailing, 10)
        .frame(maxWidth: 660)
        .frame(height: 56)
        .background(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(palette.cardSurface)
                .shadow(color: palette.cardShadow, radius: searchFocused ? 12 : 5, y: 2)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(
                    searchFocused ? palette.safeGreen.opacity(0.65) : palette.cardBorder,
                    lineWidth: searchFocused ? 1.3 : 0.9
                )
        )
        .animation(ShieldMotion.hoverEase, value: searchFocused)
        .animation(ShieldMotion.hoverEase, value: hasText)
    }

    private func submitSearch() {
        let trimmed = query.value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        model.navigate(trimmed)
        query.value = ""
    }

    private func favoritesDock(_ s: AegisStrings) -> some View {
        let columns = [GridItem(.adaptive(minimum: 74, maximum: 82), spacing: 14)]
        return LazyVGrid(columns: columns, spacing: 16) {
            ForEach(store.favorites) { fav in
                AegisFavoriteTile(
                    fav: fav,
                    displayTitle: s.builtinFavoriteTitle(fav),
                    strings: s,
                    palette: palette,
                    canRestoreDefaults: store.canRestoreDefaultFavorites,
                    onOpen: {
                        if let url = URL(string: fav.url) { model.selected?.load(url) }
                    },
                    onCopyURL: {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(fav.url, forType: .string)
                        model.presentToast(s.copiedURLToast(fav.url))
                    },
                    onRemove: fav.id != "claude" ? { store.removeFavorite(id: fav.id) } : nil,
                    onRestoreDefaults: { store.restoreDefaultFavorites() }
                )
            }

            if store.favorites.count < 8 {
                AegisAddFavoriteTile(label: s.add, palette: palette) {
                    favError.value = nil
                    addingFav.value = true
                }
                .popover(isPresented: $addingFav.value, arrowEdge: .bottom) {
                    addFavoritePopover(s)
                }
            }
        }
        .frame(maxWidth: 660)
    }

    private func submitNewFavorite(_ s: AegisStrings) {
        switch store.addFavorite(title: newFavTitle.value, rawURL: newFavURL.value) {
        case .added:
            newFavTitle.value = ""
            newFavURL.value = ""
            favError.value = nil
            addingFav.value = false
        case .invalidInput:
            favError.value = s.addShortcutInvalidError
        case .duplicate:
            favError.value = s.addShortcutDuplicateError
        }
    }

    private func addFavoritePopover(_ s: AegisStrings) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(s.addShortcutTitle)
                .font(ShieldType.bodyMedium)
                .foregroundColor(palette.inkPrimary)

            ShieldTextField(placeholder: s.addShortcutNamePlaceholder, text: $newFavTitle.value, isMonospaced: false, height: 34, palette: palette)
                .onSubmit { submitNewFavorite(s) }
            ShieldTextField(placeholder: s.addShortcutURLPlaceholder, text: $newFavURL.value, isMonospaced: true, height: 34, palette: palette)
                .onSubmit { submitNewFavorite(s) }

            if let err = favError.value {
                Text(err)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.dangerRed)
            }

            HStack(spacing: 8) {
                if store.canRestoreDefaultFavorites {
                    Button(action: {
                        store.restoreDefaultFavorites()
                        favError.value = nil
                        addingFav.value = false
                    }) {
                        Text(s.settingsRestoreShortcuts)
                            .font(ShieldType.captionMedium)
                            .foregroundColor(palette.titaniumAccent)
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                    }
                    .buttonStyle(.plain)
                }
                Spacer(minLength: 8)
                ShieldGhostButton(title: s.cancel, palette: palette) {
                    favError.value = nil
                    addingFav.value = false
                }
                ShieldPrimaryButton(title: s.add, height: 34, palette: palette) {
                    submitNewFavorite(s)
                }
            }
        }
        .padding(16)
        .frame(width: 304)
    }
}

private struct AegisAddFavoriteTile: View {
    let label: String
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        Button(action: action) {
            VStack(spacing: 9) {
                ZStack {
                    RoundedRectangle(cornerRadius: 15, style: .continuous)
                        .fill(hover.value ? palette.recessedHover : palette.recessedTray)
                    RoundedRectangle(cornerRadius: 15, style: .continuous)
                        .strokeBorder(
                            hover.value ? palette.borderHover : palette.cardBorder,
                            style: StrokeStyle(lineWidth: 1, dash: [4, 3])
                        )
                    Image(systemName: "plus")
                        .font(.system(size: 17, weight: .medium))
                        .foregroundColor(hover.value ? palette.inkPrimary : palette.labelColor)
                }
                .frame(width: 58, height: 58)

                Text(label)
                    .font(ShieldType.captionMedium)
                    .foregroundColor(palette.subtleLabelColor)
            }
            .frame(width: 72)
            .contentShape(Rectangle())
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}

private struct AegisFavoriteTile: View {
    let fav: AegisFavorite
    let displayTitle: String
    let strings: AegisStrings
    let palette: ShieldPalette
    let canRestoreDefaults: Bool
    let onOpen: () -> Void
    let onCopyURL: () -> Void
    let onRemove: (() -> Void)?
    let onRestoreDefaults: () -> Void
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        ZStack(alignment: .topTrailing) {
            Button(action: onOpen) {
                VStack(spacing: 9) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 15, style: .continuous)
                            .fill(hover.value ? palette.cardSurfaceHover : palette.cardSurface)
                            .shadow(color: palette.cardShadow, radius: hover.value ? 8 : 3, y: hover.value ? 3 : 1.5)
                        RoundedRectangle(cornerRadius: 15, style: .continuous)
                            .strokeBorder(hover.value ? palette.borderHover : palette.cardBorder, lineWidth: 0.9)
                        Image(systemName: fav.symbol)
                            .font(.system(size: 19, weight: .semibold))
                            .foregroundColor(fav.id == "claude" ? palette.claudeSpark : palette.inkPrimary.opacity(0.84))
                    }
                    .frame(width: 58, height: 58)

                    Text(displayTitle)
                        .font(ShieldType.captionMedium)
                        .foregroundColor(hover.value ? palette.inkPrimary : palette.labelColor)
                        .lineLimit(1)
                }
                .frame(width: 72)
                .contentShape(Rectangle())
            }
            .buttonStyle(ShieldTonalPressStyle())
            .help(fav.url)

            if let onRemove, hover.value {
                Button(action: onRemove) {
                    Image(systemName: "xmark")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundColor(.white)
                        .frame(width: 19, height: 19)
                        .background(Circle().fill(Color.black.opacity(0.70)))
                        .contentShape(Circle())
                }
                .buttonStyle(.plain)
                .offset(x: -3, y: -4)
                .help(strings.removeShortcutHelp)
            }
        }
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .contextMenu {
            Button(strings.open, action: onOpen)
            Button(strings.copyURL, action: onCopyURL)
            if let onRemove {
                Divider()
                Button(strings.removeShortcutHelp, role: .destructive, action: onRemove)
            }
            if canRestoreDefaults {
                Divider()
                Button(strings.settingsRestoreShortcuts, action: onRestoreDefaults)
            }
        }
    }
}

// MARK: - BoardUI Key-Metric Protection Surface

struct AegisProtectionCard: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette
    @StateObject private var recheckHover = AegisLocal(false)
    @StateObject private var exitHover = AegisLocal(false)
    @StateObject private var shieldHover = AegisLocal(false)

    var body: some View {
        let s = settings.strings
        let tint: Color = guardian.isReady
            ? palette.safeGreen
            : ((guardian.phase == .verifying || guardian.phase == .preparing || { if case .reconnecting = guardian.phase { return true }; return false }()) ? palette.titaniumAccent : (guardian.isCriticalBlock ? palette.dangerRed : palette.warnAmber))
        let profName = guardian.identity?.profile_name ?? s.primaryIdentityFallback
        let city = (guardian.identity?.timezone.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") }) ?? "—"
        let exitIP = guardian.exit?.proxy_ip ?? guardian.runtime?.expected_ip ?? "—"
        let exitTag = [guardian.exit?.claude_loc, guardian.exit?.claude_colo]
            .compactMap { $0 }
            .filter { !$0.isEmpty }
            .joined(separator: " · ")
        let shieldCount = guardian.integrity.activeShieldCount

        VStack(spacing: 0) {
            HStack(spacing: 10) {
                ZStack {
                    Circle().fill(tint.opacity(palette.isDark ? 0.24 : 0.16)).frame(width: 18, height: 18)
                    Circle().fill(tint).frame(width: 8, height: 8)
                }

                Text(guardian.isRefreshing ? s.checkingExit : guardian.statusTitle)
                    .font(ShieldType.bodyMedium)
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)

                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(width: 1, height: 13)

                Text(model.isPrivate ? s.privateTempSessionLabel(profName) : profName)
                    .font(ShieldType.body2Medium)
                    .foregroundColor(model.isPrivate ? palette.profileColor("violet") : palette.labelColor)
                    .lineLimit(1)

                Spacer(minLength: 12)

                Button(action: { model.recheckExit() }) {
                    HStack(spacing: 6) {
                        if guardian.isRefreshing {
                            ProgressView()
                                .controlSize(.mini)
                                .scaleEffect(0.76)
                        } else {
                            Image(systemName: "arrow.clockwise")
                                .font(.system(size: 11.5, weight: .semibold))
                        }
                        Text(guardian.isRefreshing ? s.checkingShort : s.recheck)
                            .font(ShieldType.captionSemibold)
                    }
                    .foregroundColor(palette.inkPrimary)
                    .padding(.horizontal, 13)
                    .frame(height: 30)
                    .background(Capsule().fill(recheckHover.value ? palette.recessedHover : palette.recessedTray))
                    .overlay(Capsule().strokeBorder(recheckHover.value ? palette.borderHover : palette.cardBorder, lineWidth: 0.85))
                    .contentShape(Capsule())
                }
                .buttonStyle(ShieldTonalPressStyle())
                .disabled(guardian.isRefreshing)
                .onHover { h in withAnimation(ShieldMotion.hoverEase) { recheckHover.value = h } }
                .help(s.recheckExitHelp)
            }
            .padding(.horizontal, 22)
            .padding(.vertical, 16)

            Rectangle()
                .fill(palette.dividerColor)
                .frame(height: 1)

            // 3-Column Clean BoardUI Stat Strip (Exit · Identity · Privacy Shield)
            HStack(spacing: 0) {
                Button(action: {
                    guard exitIP != "—" else { return }
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(exitIP, forType: .string)
                    model.presentToast(s.copiedExitIPToast(exitIP))
                }) {
                    metricCell(
                        label: s.rowExitNode,
                        value: exitIP,
                        trailingTag: exitTag.isEmpty ? nil : exitTag,
                        monospaced: true
                    )
                    .background(exitHover.value && exitIP != "—" ? palette.recessedTray.opacity(0.6) : Color.clear)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .onHover { h in withAnimation(ShieldMotion.hoverEase) { exitHover.value = h } }
                .help(s.copyExitIPHelp)

                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(width: 1, height: 34)

                metricCell(
                    label: s.fixedIdentityLabel,
                    value: "\(city) · en-US",
                    trailingTag: nil,
                    monospaced: false
                )

                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(width: 1, height: 34)

                Button(action: {
                    guardian.reloadProfiles()
                    model.identityPanelVisible = true
                }) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(s.privacyShieldLabel)
                            .font(ShieldType.captionMedium)
                            .foregroundColor(palette.subtleLabelColor)
                        HStack(spacing: 5) {
                            // Green only when every protection is really on — never a fixed green tick.
                            Image(systemName: shieldCount == 6 ? "checkmark.shield.fill" : "exclamationmark.shield.fill")
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundColor(shieldCount == 6 ? palette.safeGreen : palette.warnAmber)
                            Text(s.activeShieldsCount(shieldCount))
                                .font(ShieldType.body2Semibold)
                                .foregroundColor(palette.inkPrimary)
                                .lineLimit(1)
                            Image(systemName: "chevron.right")
                                .font(.system(size: 10.5, weight: .semibold))
                                .foregroundColor(palette.subtleLabelColor)
                        }
                    }
                    .padding(.horizontal, 20)
                    .padding(.vertical, 15)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(shieldHover.value ? palette.recessedTray.opacity(0.6) : Color.clear)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .onHover { h in withAnimation(ShieldMotion.hoverEase) { shieldHover.value = h } }
                .help(s.privacyShieldHelp)
            }
        }
        .frame(maxWidth: 660)
        .background(
            RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous)
                .fill(palette.cardSurface)
                .shadow(color: palette.cardShadow, radius: 6, y: 2)
        )
        .overlay(
            RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous)
                .strokeBorder(guardian.isReady ? palette.cardBorder : tint.opacity(0.36), lineWidth: 0.9)
        )
        .clipShape(RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous))
    }

    private func metricCell(label: String, value: String, trailingTag: String?, monospaced: Bool) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Text(label)
                    .font(ShieldType.captionMedium)
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
                    .fixedSize(horizontal: true, vertical: false)
                if let trailingTag {
                    Text(trailingTag)
                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                        .foregroundColor(palette.safeGreen)
                        .lineLimit(1)
                }
            }
            Text(value)
                .font(monospaced ? ShieldType.monoBody : ShieldType.body2Semibold)
                .foregroundColor(palette.inkPrimary)
                .lineLimit(1)
                .minimumScaleFactor(0.85)
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 15)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

// MARK: - BoardUI Search Engine Popover (Shared by Start Page & Toolbar)

struct AegisSearchEnginePopover: View {
    @ObservedObject var store: AegisStore
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette
    let onDismiss: () -> Void

    var body: some View {
        let s = settings.strings
        VStack(alignment: .leading, spacing: 4) {
            Text(s.selectSearchEngineTitle)
                .font(ShieldType.captionSemibold)
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)
                .padding(.horizontal, 10)
                .padding(.top, 4)
                .padding(.bottom, 4)

            ForEach(AegisSearchEngine.allCases) { engine in
                AegisSearchEngineRow(
                    engine: engine,
                    subtitle: s.searchEngineSubtitle(engine),
                    active: store.searchEngine == engine,
                    palette: palette
                ) {
                    store.setSearchEngine(engine)
                    onDismiss()
                }
            }
        }
        .padding(8)
        .frame(width: 284)
    }
}

private struct AegisSearchEngineRow: View {
    let engine: AegisSearchEngine
    let subtitle: String
    let active: Bool
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                ZStack {
                    RoundedRectangle(cornerRadius: 7.5, style: .continuous)
                        .fill(
                            active
                                ? palette.safeGreen.opacity(palette.isDark ? 0.20 : 0.12)
                                : palette.recessedTray
                        )
                        .frame(width: 28, height: 28)
                    Image(systemName: engine.icon)
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundColor(active ? palette.safeGreen : palette.labelColor)
                }

                VStack(alignment: .leading, spacing: 2) {
                    Text(engine.title)
                        .font(active ? ShieldType.body2Semibold : ShieldType.body2Medium)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)

                    Text(subtitle)
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }

                Spacer(minLength: 8)

                if active {
                    Image(systemName: "checkmark.circle.fill")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(palette.safeGreen)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8.5)
            .background(
                RoundedRectangle(cornerRadius: 9.5, style: .continuous)
                    .fill(
                        active
                            ? palette.safeGreen.opacity(palette.isDark ? 0.14 : 0.08)
                            : (hover.value ? palette.recessedTray.opacity(0.65) : Color.clear)
                    )
            )
            .overlay(
                RoundedRectangle(cornerRadius: 9.5, style: .continuous)
                    .strokeBorder(active ? palette.safeGreen.opacity(0.32) : Color.clear, lineWidth: 0.8)
            )
            .contentShape(RoundedRectangle(cornerRadius: 9.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
