import Cocoa
import SwiftUI

// MARK: - Identity Shield Pill + Inspector + Profile Switcher (Extracted from AegisToolbarView)

struct AegisShieldPill: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    @ObservedObject private var settings = AegisSettings.shared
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

    private func label(_ s: AegisStrings) -> String {
        guard guardian.isReady else { return guardian.statusTitle }
        let prof = guardian.identity?.profile_name ?? ""
        if !prof.isEmpty { return prof }
        let tz = guardian.identity?.timezone ?? ""
        let city = tz.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") } ?? ""
        return city.isEmpty ? s.statusReady : "\(city) · EN"
    }

    var body: some View {
        let s = settings.strings
        Button(action: {
            guardian.reloadProfiles()
            model.identityPanelVisible.toggle()
        }) {
            HStack(spacing: 6) {
                Image(systemName: guardian.isReady ? "checkmark.shield.fill" : "shield.lefthalf.filled")
                    .font(.system(size: 12.5, weight: .semibold))
                Text(label(s))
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
        .help(s.toolbarShieldHelp)
        .popover(isPresented: $model.identityPanelVisible, arrowEdge: .bottom) {
            AegisIdentityPanel(model: model, guardian: guardian, palette: palette)
        }
    }
}

struct AegisIdentityPanel: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette

    var body: some View {
        let s = settings.strings
        let id = guardian.identity
        let integrity = guardian.integrity
        let expectedTZ = id?.timezone ?? ""
        let coherent = integrity.isCoherent(expectedTimezone: expectedTZ)

        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                AegisEmblem(size: 36)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(id?.profile_name ?? s.defaultIdentityName)
                            .font(ShieldType.headline)
                            .foregroundColor(palette.inkPrimary)
                        if model.isPrivate {
                            Text(s.privateModeBadge)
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
                    row(s.rowSessionContainer, s.rowSessionContainerPrivate, valueColor: palette.profileColor("violet"))
                }
                row(s.rowExitNode, guardian.isReady ? guardian.statusDetail : "—")
                if let modeLabel = guardian.proxyModeLabel {
                    row(s.rowProxyMode, modeLabel, valueColor: guardian.isGlobalProxyMode ? palette.safeGreen : palette.warnAmber)
                }
                row(s.rowTimezone, expectedTZ.isEmpty ? "—" : expectedTZ)
                row(s.rowBrowserLanguage, "English (US)")
                row(s.rowWebRTC, s.webrtcSummary(integrity))
                row(s.rowLocalPortScan, integrity.localPortScanBlocked ? s.valueBlocked : s.valuePreparing)
                row(s.rowTrackerBlock, integrity.trackerBlockerActive ? s.valueEnabled : s.valuePreparing)
                row(s.rowHTTPSFirst, integrity.httpsFirstEnabled ? s.valueHTTPSFirstOn : s.valueOff)
                row(s.rowCoherence, integrity.selfTest == nil ? s.checkingEllipsis : (coherent ? s.valueCoherent : s.valueIncoherent), last: true)
            }
            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.recessedTray))
            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))

            if model.isPrivate {
                let sharedIP = guardian.exit?.proxy_ip ?? guardian.runtime?.expected_ip ?? s.currentSpaceExitFallback
                HStack(alignment: .top, spacing: 8) {
                    Image(systemName: "exclamationmark.shield.fill")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(palette.warnAmber)
                        .padding(.top, 1.5)
                    Text(s.privateSharedIPCompact(sharedIP))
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
                    Text(isDirect ? s.proxyDirectWarning : s.proxyRuleWarning)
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
                Text(s.proxyGlobalHint)
                    .font(.system(size: 11))
                    .foregroundColor(palette.subtleLabelColor)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(2)
            }

            if guardian.profiles.count > 1 {
                VStack(alignment: .leading, spacing: 6) {
                    Text(s.switchIdentitySpace)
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
                    title: s.closePrivateWindow,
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
                    title: guardian.isRefreshing ? s.checkingShort : s.recheck,
                    icon: "arrow.clockwise",
                    isLoading: guardian.isRefreshing,
                    fullWidth: true,
                    height: 34,
                    palette: palette
                ) {
                    model.recheckExit()
                }

                ShieldPrimaryButton(title: s.openConsole, height: 34, palette: palette) {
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
