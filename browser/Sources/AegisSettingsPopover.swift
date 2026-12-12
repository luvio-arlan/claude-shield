import Cocoa
import SwiftUI

// MARK: - Unified Aegis Settings Popover (BoardUI · UI Language · Search · Data · Locked Engine Protection)

struct AegisSettingsToolbarButton: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        let s = settings.strings
        Button(action: {
            model.settingsPanelVisible.toggle()
        }) {
            Image(systemName: "gearshape")
                .font(.system(size: 13.5, weight: .semibold))
                .foregroundColor(
                    model.settingsPanelVisible || hover.value
                        ? palette.inkPrimary
                        : palette.inkPrimary.opacity(0.76)
                )
                .frame(width: 32, height: 32)
                .background(
                    RoundedRectangle(cornerRadius: 8.5, style: .continuous)
                        .fill(
                            model.settingsPanelVisible
                                ? palette.recessedHover
                                : (hover.value ? palette.recessedTray : Color.clear)
                        )
                )
                .contentShape(RoundedRectangle(cornerRadius: 8.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .help(s.settingsTooltip)
        .popover(isPresented: $model.settingsPanelVisible, arrowEdge: .bottom) {
            AegisSettingsPopover(model: model, guardian: guardian, palette: palette)
        }
    }
}

struct AegisSettingsPopover: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    @ObservedObject private var settings = AegisSettings.shared
    @ObservedObject private var store = AegisStore.shared
    let palette: ShieldPalette

    var body: some View {
        let s = settings.strings
        VStack(alignment: .leading, spacing: 14) {
            header(s)
            languageSection(s)
            searchEngineSection(s)
            if store.loadFailed {
                VStack(alignment: .leading, spacing: 7) {
                    Text(s.settingsStoreReadFailed)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.warnAmber)
                        .fixedSize(horizontal: false, vertical: true)
                    ShieldSecondaryButton(
                        title: s.retryNowAction,
                        icon: "arrow.clockwise",
                        fullWidth: true,
                        height: 33,
                        palette: palette
                    ) { store.retryLoad() }
                }
            } else {
                startPageDataSection(s)
            }
            lockedProtectionSection(s)
        }
        .padding(18)
        .frame(width: 364)
    }

    private func header(_ s: AegisStrings) -> some View {
        HStack(spacing: 10) {
            ZStack {
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .fill(palette.recessedTray)
                    .frame(width: 34, height: 34)
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                    .frame(width: 34, height: 34)
                Image(systemName: "gearshape.fill")
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(palette.titaniumAccent)
            }
            VStack(alignment: .leading, spacing: 1.5) {
                Text(s.settingsTitle)
                    .font(ShieldType.headline)
                    .foregroundColor(palette.inkPrimary)
                Text(s.settingsSubtitle)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            ShieldKbd(text: "⌘,", palette: palette)
        }
    }

    private func languageSection(_ s: AegisStrings) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            sectionHeader(s.settingsLanguageSection)
            ShieldSegmentedControl(
                items: AegisUILanguage.allCases.map {
                    ShieldSegmentItem(id: $0, title: $0.displayLabel)
                },
                selection: settings.uiLanguage,
                fullWidth: true,
                height: 30,
                palette: palette
            ) { chosen in
                settings.uiLanguage = chosen
            }

            HStack(alignment: .top, spacing: 7) {
                Image(systemName: "lock.shield.fill")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(palette.safeGreen)
                    .padding(.top, 1.5)
                Text(s.settingsLanguageNotice)
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(2)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .fill(palette.jadePillFill)
            )
            .overlay(
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .strokeBorder(palette.jadePillBorder, lineWidth: 0.75)
            )
        }
    }

    private func searchEngineSection(_ s: AegisStrings) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            sectionHeader(s.settingsSearchEngineSection)
            ShieldSegmentedControl(
                items: AegisSearchEngine.allCases.map {
                    ShieldSegmentItem(id: $0, title: $0.shortLabel, icon: $0.icon)
                },
                selection: store.searchEngine,
                fullWidth: true,
                height: 30,
                palette: palette
            ) { chosen in
                store.setSearchEngine(chosen)
            }
        }
    }

    private func startPageDataSection(_ s: AegisStrings) -> some View {
        let canRestore = store.canRestoreDefaultFavorites
        return VStack(alignment: .leading, spacing: 7) {
            sectionHeader(s.settingsStartPageDataSection)
            VStack(spacing: 7) {
                ShieldSecondaryButton(
                    title: canRestore ? s.settingsRestoreShortcuts : s.settingsShortcutsAlreadyDefault,
                    icon: "arrow.uturn.backward",
                    fullWidth: true,
                    isEnabled: canRestore,
                    height: 33,
                    palette: palette
                ) {
                    store.restoreDefaultFavorites()
                    model.presentToast(s.toastShortcutsRestored)
                }

                ShieldSecondaryButton(
                    title: model.isPrivate ? s.settingsClearHistoryPrivateDisabled : s.settingsClearHistory,
                    icon: model.isPrivate ? "eye.slash" : "trash",
                    tone: model.isPrivate ? .neutral : .danger,
                    fullWidth: true,
                    isEnabled: !model.isPrivate,
                    height: 33,
                    palette: palette
                ) {
                    store.clearHistory()
                    model.presentToast(s.toastHistoryCleared)
                }
            }
        }
    }

    private func lockedProtectionSection(_ s: AegisStrings) -> some View {
        let integrity = guardian.integrity
        let webrtcValue = s.webrtcSummary(integrity)
        let webrtcColor: Color = {
            if integrity.selfTest == nil { return palette.subtleLabelColor }
            return integrity.webrtcVerifiedOff ? palette.safeGreen : palette.warnAmber
        }()
        let proxyPinned = integrity.proxyPinned
        let rulesActive = integrity.localPortScanBlocked && integrity.trackerBlockerActive

        return VStack(alignment: .leading, spacing: 7) {
            sectionHeader(s.settingsProtectedSection)
            VStack(spacing: 0) {
                summaryRow(
                    s.settingsRowEngineLanguage,
                    value: "English (US)",
                    valueColor: palette.safeGreen
                )
                summaryRow(
                    s.settingsRowWebRTC,
                    value: webrtcValue,
                    valueColor: webrtcColor
                )
                summaryRow(
                    s.settingsRowProxyGate,
                    value: proxyPinned ? s.settingsProxyGatePinned : s.settingsProxyGatePending,
                    valueColor: proxyPinned ? palette.safeGreen : palette.warnAmber
                )
                summaryRow(
                    s.settingsRowPortScanTracker,
                    value: rulesActive ? s.settingsPortScanActive : s.settingsPortScanPreparing,
                    valueColor: rulesActive ? palette.safeGreen : palette.warnAmber,
                    last: true
                )
            }
            .background(
                RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous)
                    .fill(palette.recessedTray)
            )
            .overlay(
                RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous)
                    .strokeBorder(palette.cardBorder, lineWidth: 0.75)
            )

            Text(s.settingsProtectedFootnote)
                .font(ShieldType.caption2Medium)
                .foregroundColor(palette.subtleLabelColor)
                .fixedSize(horizontal: false, vertical: true)
                .lineSpacing(1.8)
        }
    }

    private func sectionHeader(_ title: String) -> some View {
        Text(title)
            .font(ShieldType.captionSemibold)
            .foregroundColor(palette.subtleLabelColor)
            .lineLimit(1)
    }

    private func summaryRow(
        _ key: String,
        value: String,
        valueColor: Color,
        last: Bool = false
    ) -> some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Text(key)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
                    .layoutPriority(1)
                Spacer(minLength: 8)
                Text(value)
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(valueColor)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 7.5)
            if !last {
                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(height: 1)
                    .padding(.leading, 12)
            }
        }
    }
}
