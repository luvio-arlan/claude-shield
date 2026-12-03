import SwiftUI

/// Unified iOS Aegis Settings sheet.
/// Controls UI-only language, default search engine, default home page preset,
/// displays read-only locked engine protections, and provides a safe confirmation-gated Space Purify trigger.
public struct AegisSettingsSheet: View {
    @ObservedObject var settings: AegisMobileSettings
    let spaceName: String
    let spaceColorToken: String
    let isGateOpen: Bool
    let isContentBlockerReady: Bool
    let onRequestPurify: () -> Void

    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }
    private var strings: AegisMobileStrings { settings.strings }

    @MainActor
    public init(
        settings: AegisMobileSettings? = nil,
        spaceName: String,
        spaceColorToken: String,
        isGateOpen: Bool,
        isContentBlockerReady: Bool,
        onRequestPurify: @escaping () -> Void
    ) {
        self.settings = settings ?? AegisMobileSettings.shared
        self.spaceName = spaceName
        self.spaceColorToken = spaceColorToken
        self.isGateOpen = isGateOpen
        self.isContentBlockerReady = isContentBlockerReady
        self.onRequestPurify = onRequestPurify
    }

    public var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    uiLanguageSection
                    searchEngineSection
                    homePageSection
                    lockedProtectionSection
                    spacePurifySection
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 14)
            }
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationTitle(strings.settingsTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(strings.done) {
                        dismiss()
                    }
                    .font(ShieldMobileType.subheadSemibold)
                    .foregroundColor(palette.claudeCoral)
                }
            }
        }
        .presentationDetents([.large])
        .presentationDragIndicator(.visible)
    }

    // MARK: - 1. UI Language + Engine-Lock Notice

    private var uiLanguageSection: some View {
        ShieldCard(palette: palette, padding: 16, radius: ShieldMobileRadius.card) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 8) {
                    Image(systemName: "globe")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(palette.claudeCoral)
                    Text(strings.uiLanguageSectionTitle)
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                }

                Picker(strings.uiLanguageSectionTitle, selection: $settings.uiLanguage) {
                    ForEach(AegisMobileUILanguage.allCases) { lang in
                        Text(lang.displayLabel).tag(lang)
                    }
                }
                .pickerStyle(.segmented)

                HStack(alignment: .top, spacing: 8) {
                    Image(systemName: "lock.shield.fill")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(palette.safeGreen)
                        .padding(.top, 1.5)
                    Text(strings.uiLanguageEngineLockNotice)
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                        .lineSpacing(2)
                }
                .padding(11)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .fill(palette.recessedTray)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                )
            }
        }
    }

    // MARK: - 2. Default Search Engine

    private var searchEngineSection: some View {
        ShieldCard(palette: palette, padding: 16, radius: ShieldMobileRadius.card) {
            VStack(alignment: .leading, spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(strings.searchEngineSectionTitle)
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Text(strings.searchEngineSectionSubtitle)
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                }

                VStack(spacing: 8) {
                    ForEach(AegisMobileSearchEngine.allCases) { engine in
                        let isSelected = settings.searchEngine == engine
                        Button {
                            withAnimation(ShieldMobileMotion.easeOut) {
                                settings.searchEngine = engine
                            }
                        } label: {
                            HStack(spacing: 12) {
                                Image(systemName: engine.iconName)
                                    .font(.system(size: 14, weight: .semibold))
                                    .foregroundColor(isSelected ? palette.safeGreen : palette.labelColor)
                                    .frame(width: 28, height: 28)
                                    .background(
                                        RoundedRectangle(cornerRadius: ShieldMobileRadius.small, style: .continuous)
                                            .fill(isSelected ? palette.safeGreen.opacity(0.14) : palette.cardSurface)
                                    )
                                VStack(alignment: .leading, spacing: 1.5) {
                                    Text(engine.title)
                                        .font(ShieldMobileType.bodyMedium)
                                        .foregroundColor(palette.inkPrimary)
                                    Text(engine.subtitle(for: settings.uiLanguage))
                                        .font(ShieldMobileType.captionRegular)
                                        .foregroundColor(palette.labelColor)
                                        .lineLimit(1)
                                }
                                Spacer(minLength: 8)
                                Image(systemName: isSelected ? "checkmark.circle.fill" : "circle")
                                    .font(.system(size: 18, weight: .semibold))
                                    .foregroundColor(isSelected ? palette.safeGreen : palette.subtleLabelColor.opacity(0.5))
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 10)
                            .background(
                                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                    .fill(isSelected ? palette.safeGreen.opacity(palette.isDark ? 0.12 : 0.08) : palette.recessedTray)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                    .strokeBorder(isSelected ? palette.safeGreen.opacity(0.45) : palette.cardBorder, lineWidth: isSelected ? 1.0 : 0.75)
                            )
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
    }

    // MARK: - 3. Default Home Page Preset

    private var homePageSection: some View {
        ShieldCard(palette: palette, padding: 16, radius: ShieldMobileRadius.card) {
            VStack(alignment: .leading, spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(strings.homePageSectionTitle)
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Text(strings.homePageSectionSubtitle)
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                }

                VStack(spacing: 8) {
                    ForEach(AegisMobileHomePreset.allCases) { preset in
                        let isSelected = settings.homePreset == preset
                        Button {
                            withAnimation(ShieldMobileMotion.easeOut) {
                                settings.homePreset = preset
                            }
                        } label: {
                            HStack(spacing: 12) {
                                Image(systemName: preset.iconName)
                                    .font(.system(size: 14, weight: .semibold))
                                    .foregroundColor(isSelected ? palette.claudeCoral : palette.labelColor)
                                    .frame(width: 28, height: 28)
                                    .background(
                                        RoundedRectangle(cornerRadius: ShieldMobileRadius.small, style: .continuous)
                                            .fill(isSelected ? palette.accentPillBg : palette.cardSurface)
                                    )
                                VStack(alignment: .leading, spacing: 1.5) {
                                    Text(preset.label(for: settings.uiLanguage))
                                        .font(ShieldMobileType.bodyMedium)
                                        .foregroundColor(palette.inkPrimary)
                                    Text(preset.url.absoluteString)
                                        .font(ShieldMobileType.monoCaption)
                                        .foregroundColor(palette.subtleLabelColor)
                                        .lineLimit(1)
                                }
                                Spacer(minLength: 8)
                                Image(systemName: isSelected ? "checkmark.circle.fill" : "circle")
                                    .font(.system(size: 18, weight: .semibold))
                                    .foregroundColor(isSelected ? palette.claudeCoral : palette.subtleLabelColor.opacity(0.5))
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 10)
                            .background(
                                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                    .fill(isSelected ? palette.accentPillBg : palette.recessedTray)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                    .strokeBorder(isSelected ? palette.accentPillBorder : palette.cardBorder, lineWidth: isSelected ? 1.0 : 0.75)
                            )
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
        }
    }

    // MARK: - 4. Locked Engine Protection (Read-Only)

    private var lockedProtectionSection: some View {
        ShieldCard(palette: palette, padding: 16, radius: ShieldMobileRadius.card) {
            VStack(alignment: .leading, spacing: 12) {
                HStack(spacing: 8) {
                    Image(systemName: "checkmark.shield.fill")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(palette.safeGreen)
                    Text(strings.lockedProtectionSectionTitle)
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    ShieldChip(
                        text: strings.lockedProtectionBadge,
                        icon: "lock.fill",
                        tone: .good,
                        palette: palette
                    )
                }

                VStack(spacing: 0) {
                    protectionRow(
                        label: strings.protectionEngineLangLabel,
                        value: strings.protectionEngineLangValue,
                        valueColor: palette.safeGreen
                    )
                    protectionRow(
                        label: strings.protectionGateLabel,
                        value: isGateOpen ? strings.protectionGateOpenValue : strings.protectionGateStandbyValue,
                        valueColor: isGateOpen ? palette.safeGreen : palette.warnAmber
                    )
                    protectionRow(
                        label: strings.protectionStoreLabel,
                        value: strings.protectionStoreValue,
                        valueColor: palette.inkPrimary
                    )
                    protectionRow(
                        label: strings.protectionBlockerLabel,
                        value: isContentBlockerReady ? strings.protectionBlockerReadyValue : strings.protectionBlockerPreparingValue,
                        valueColor: isContentBlockerReady ? palette.safeGreen : palette.labelColor,
                        isLast: true
                    )
                }
                .background(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .fill(palette.recessedTray)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                )

                Text(strings.networkBoundaryNote)
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(2)
            }
        }
    }

    private func protectionRow(
        label: String,
        value: String,
        valueColor: Color,
        isLast: Bool = false
    ) -> some View {
        VStack(spacing: 0) {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(label)
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.labelColor)
                Spacer(minLength: 8)
                Text(value)
                    .font(ShieldMobileType.captionSemibold)
                    .foregroundColor(valueColor)
                    .multilineTextAlignment(.trailing)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 9)

            if !isLast {
                Divider()
                    .background(palette.dividerColor)
                    .padding(.leading, 12)
            }
        }
    }

    // MARK: - 5. Space Purify (Always routes through parent confirmationDialog)

    private var spacePurifySection: some View {
        ShieldCard(palette: palette, padding: 16, radius: ShieldMobileRadius.card) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Circle()
                        .fill(palette.spaceColor(spaceColorToken))
                        .frame(width: 9, height: 9)
                    Text(strings.purifySectionTitle)
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    Text(spaceName)
                        .font(ShieldMobileType.captionSemibold)
                        .foregroundColor(palette.labelColor)
                        .lineLimit(1)
                }

                Text(strings.purifyActionHint)
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(2)

                ShieldSecondaryButton(
                    title: strings.purifyActionTitle,
                    icon: "sparkles",
                    height: 44,
                    tint: palette.claudeCoral,
                    fillColor: palette.claudeCoral.opacity(palette.isDark ? 0.16 : 0.10),
                    borderColor: palette.claudeCoral.opacity(palette.isDark ? 0.36 : 0.28),
                    palette: palette
                ) {
                    dismiss()
                    DispatchQueue.main.async {
                        onRequestPurify()
                    }
                }
            }
        }
    }
}
