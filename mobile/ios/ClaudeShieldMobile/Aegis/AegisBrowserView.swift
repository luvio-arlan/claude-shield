import SwiftUI
import WebKit

/// Full-screen iOS 17+ Aegis multi-space browser with pre-open fail-closed gate verification,
/// warm mineral amber LaunchGuardBanner interception, space switcher, and 1-tap Space Purify.
public struct AegisBrowserView: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme

    @ObservedObject private var settings = AegisMobileSettings.shared
    @StateObject private var webController = AegisWebController()
    @State private var urlDraft: String = AegisMobileSettings.shared.homePreset.url.absoluteString
    @State private var webConfiguration: WKWebViewConfiguration?
    @State private var configError: String?
    @State private var showPurifyConfirm = false
    @State private var showSpacePicker = false
    @State private var showSettings = false

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }
    private var strings: AegisMobileStrings { AegisMobileStrings.of(settings.uiLanguage) }

    public init(viewModel: ShieldMobileViewModel) {
        self.viewModel = viewModel
    }

    private var isSafeToBrowse: Bool {
        guard viewModel.gateStatus.isOpen else { return false }
        if let check = viewModel.quickCheck, !check.ok {
            return false
        }
        return viewModel.hasQualifyingFullAuditForActiveSpace
    }

    private var guardReasonMessage: String {
        if let err = configError { return err }
        if !viewModel.hasActiveSystemVPN && (viewModel.activeSpace?.upstream_kind ?? "system_tun_direct") == "system_tun_direct" {
            return ShieldMobileViewModel.missingSystemVPNReason
        }
        if let reason = viewModel.quickCheck?.reason, !reason.isEmpty { return reason }
        if let report = viewModel.auditReport {
            let decision = ShieldMobileViewModel.evaluateFullAuditAdmission(
                report: report,
                space: viewModel.activeSpace,
                hasActiveVPN: viewModel.hasActiveSystemVPN
            )
            if !decision.allowed, let msg = decision.userMessage {
                return msg
            }
        }
        if viewModel.gateStatus.mode == "tripped_drift" {
            return strings.guardTrippedDrift
        }
        if !viewModel.hasQualifyingFullAuditForActiveSpace {
            return strings.guardAuditRequired
        }
        return strings.guardUnverifiedFallback
    }

    public var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                topToolbar
                if webController.isLoading {
                    ProgressView(value: max(0.08, webController.estimatedProgress))
                        .tint(palette.safeGreen)
                }

                if !isSafeToBrowse {
                    launchGuardBanner
                        .padding(16)
                    Spacer(minLength: 0)
                } else if let config = webConfiguration {
                    ZStack(alignment: .top) {
                        AegisWebView(
                            configuration: config,
                            initialURL: settings.homePreset.url,
                            controller: webController,
                            isGateOpen: { viewModel.gateStatus.isOpen }
                        )
                        .id("\(viewModel.aegisSession.sessionRevision.uuidString)-\(viewModel.activeSpace?.id ?? "primary")-\(viewModel.gateStatus.port)")

                        if let navErr = webController.lastNavigationError {
                            HStack(spacing: 8) {
                                Image(systemName: "exclamationmark.triangle.fill")
                                    .foregroundColor(palette.warnAmber)
                                Text(navErr)
                                    .font(ShieldMobileType.captionRegular)
                                    .foregroundColor(palette.inkPrimary)
                                    .lineLimit(2)
                                Spacer()
                                Button(strings.dismissError) { webController.lastNavigationError = nil }
                                    .font(ShieldMobileType.captionSemibold)
                                    .foregroundColor(palette.claudeCoral)
                            }
                            .padding(12)
                            .background(palette.amberBannerBg)
                            .overlay(
                                RoundedRectangle(cornerRadius: 12, style: .continuous)
                                    .strokeBorder(palette.amberBannerBorder, lineWidth: 1)
                            )
                            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                            .padding(12)
                        }
                    }
                } else {
                    VStack(spacing: 12) {
                        ProgressView()
                        Text(strings.initializingContainer)
                            .font(ShieldMobileType.subheadRegular)
                            .foregroundColor(palette.labelColor)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }

                bottomNavigationBar
            }
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationBarHidden(true)
            .task {
                await prepareConfiguration()
            }
            .onChange(of: webController.currentURLString) { _, newValue in
                urlDraft = newValue
            }
            .onChange(of: viewModel.aegisSession.sessionRevision) { _, _ in
                Task { await prepareConfiguration() }
            }
            .onChange(of: viewModel.gateStatus.mode) { _, newMode in
                if newMode != "open" {
                    webController.stopImmediately()
                }
            }
            .confirmationDialog(
                strings.purifyConfirmTitle,
                isPresented: $showPurifyConfirm,
                titleVisibility: .visible
            ) {
                Button(strings.purifyConfirmAction, role: .destructive) {
                    guard let space = viewModel.activeSpace else { return }
                    Task {
                        webController.stopImmediately()
                        await viewModel.purifySpace(space)
                        await prepareConfiguration()
                    }
                }
                Button(strings.cancel, role: .cancel) {}
            } message: {
                Text(strings.purifyConfirmMessage)
            }
            .sheet(isPresented: $showSpacePicker) {
                spaceSwitchSheet
            }
            .sheet(isPresented: $showSettings) {
                AegisSettingsSheet(
                    settings: settings,
                    spaceName: viewModel.activeSpace?.name ?? strings.defaultSpaceName,
                    spaceColorToken: viewModel.activeSpace?.color ?? "jade",
                    isGateOpen: viewModel.gateStatus.isOpen,
                    isContentBlockerReady: viewModel.aegisSession.contentBlockerReady,
                    onRequestPurify: {
                        showPurifyConfirm = true
                    }
                )
            }
        }
    }

    private var topToolbar: some View {
        VStack(spacing: 8) {
            HStack(spacing: 10) {
                Button {
                    showSpacePicker = true
                } label: {
                    HStack(spacing: 6) {
                        Circle()
                            .fill(palette.spaceColor(viewModel.activeSpace?.color ?? "jade"))
                            .frame(width: 9, height: 9)
                        Text(viewModel.activeSpace?.name ?? strings.defaultSpaceName)
                            .font(ShieldMobileType.captionSemibold)
                            .foregroundColor(palette.inkPrimary)
                            .lineLimit(1)
                        Image(systemName: "chevron.down")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundColor(palette.subtleLabelColor)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background(Capsule().fill(palette.recessedTray))
                }

                Spacer()

                ShieldChip(
                    text: viewModel.gateStatus.isOpen ? strings.gateOpenChip : strings.gateBlockedChip,
                    icon: viewModel.gateStatus.isOpen ? "lock.shield.fill" : "exclamationmark.shield.fill",
                    tone: viewModel.gateStatus.statusTone,
                    palette: palette
                )

                Button {
                    showSettings = true
                } label: {
                    Image(systemName: "gearshape.fill")
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundColor(palette.labelColor)
                        .frame(width: 30, height: 30)
                        .background(Circle().fill(palette.recessedTray))
                }
                .accessibilityLabel(strings.openSettingsA11y)

                Button {
                    dismiss()
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 22))
                        .foregroundColor(palette.subtleLabelColor)
                }
                .accessibilityLabel(strings.closeBrowserA11y)
            }

            HStack(spacing: 8) {
                Image(systemName: "lock.fill")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(isSafeToBrowse ? palette.safeGreen : palette.warnAmber)
                TextField(strings.addressPlaceholder(for: settings.searchEngine), text: $urlDraft)
                    .font(ShieldMobileType.monoCaption)
                    .foregroundColor(palette.inkPrimary)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled(true)
                    .keyboardType(.URL)
                    .submitLabel(.go)
                    .onSubmit {
                        let resolved = AegisAddressResolver.resolve(
                            urlDraft,
                            engine: settings.searchEngine,
                            homeURL: settings.homePreset.url
                        )
                        urlDraft = resolved
                        if isSafeToBrowse {
                            webController.load(urlString: resolved)
                        }
                    }
                Button {
                    let home = settings.homePreset.url.absoluteString
                    urlDraft = home
                    if isSafeToBrowse {
                        webController.load(urlString: home)
                    }
                } label: {
                    Image(systemName: "house.fill")
                        .font(.system(size: 12))
                        .foregroundColor(palette.subtleLabelColor)
                }
                .accessibilityLabel(strings.goHomeA11y)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(
                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                    .fill(palette.recessedTray)
            )
            .overlay(
                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                    .strokeBorder(palette.cardBorder, lineWidth: 0.75)
            )
        }
        .padding(.horizontal, 14)
        .padding(.top, 10)
        .padding(.bottom, 8)
        .background(palette.cardSurface)
        .overlay(alignment: .bottom) {
            Divider().background(palette.dividerColor)
        }
    }

    private var launchGuardBanner: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 12) {
                ZStack {
                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                        .fill(palette.warnAmber.opacity(0.18))
                        .frame(width: 44, height: 44)
                    Image(systemName: "shield.lefthalf.filled.slash")
                        .font(.system(size: 20, weight: .semibold))
                        .foregroundColor(palette.warnAmber)
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(strings.launchGuardTitle)
                        .font(ShieldMobileType.title3)
                        .foregroundColor(palette.inkPrimary)
                    Text(strings.launchGuardSubtitle)
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                }
            }

            Text(guardReasonMessage)
                .font(ShieldMobileType.bodyRegular)
                .foregroundColor(palette.inkPrimary)
                .lineSpacing(3)

            if let check = viewModel.quickCheck {
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Text(strings.detectedExitLabel)
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                        Spacer()
                        Text("\(check.exit_ip) (\(check.country_code ?? "??"))")
                            .font(ShieldMobileType.monoBody)
                            .foregroundColor(palette.inkPrimary)
                    }
                    if let expected = check.expected_ip, !expected.isEmpty {
                        HStack {
                            Text(strings.spaceAnchorLabel)
                                .font(ShieldMobileType.captionRegular)
                                .foregroundColor(palette.labelColor)
                            Spacer()
                            Text(expected)
                                .font(ShieldMobileType.monoBody)
                                .foregroundColor(palette.labelColor)
                        }
                    }
                }
                .padding(12)
                .background(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(palette.cardSurface.opacity(0.75))
                )
            }

            HStack(spacing: 10) {
                ShieldPrimaryButton(
                    title: viewModel.isCheckingGate ? strings.recheckingExit : strings.recheckExit,
                    icon: "arrow.clockwise",
                    height: 44,
                    loading: viewModel.isCheckingGate,
                    palette: palette
                ) {
                    Task {
                        _ = await viewModel.verifyAndOpenGateForAegis()
                        await prepareConfiguration()
                    }
                }

                ShieldSecondaryButton(
                    title: strings.backToRadar,
                    height: 44,
                    palette: palette
                ) {
                    dismiss()
                }
                .frame(width: 112)
            }
        }
        .padding(18)
        .background(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.card, style: .continuous)
                .fill(palette.amberBannerBg)
        )
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.card, style: .continuous)
                .strokeBorder(palette.amberBannerBorder, lineWidth: 1.1)
        )
    }

    private var bottomNavigationBar: some View {
        HStack {
            Button { webController.goBack() } label: {
                Image(systemName: "chevron.backward")
                    .font(.system(size: 17, weight: .semibold))
                    .frame(width: 40, height: 36)
            }
            .disabled(!webController.canGoBack)
            .accessibilityLabel(strings.backA11y)

            Spacer()

            Button { webController.goForward() } label: {
                Image(systemName: "chevron.forward")
                    .font(.system(size: 17, weight: .semibold))
                    .frame(width: 40, height: 36)
            }
            .disabled(!webController.canGoForward)
            .accessibilityLabel(strings.forwardA11y)

            Spacer()

            Button { webController.reloadOrStop() } label: {
                Image(systemName: webController.isLoading ? "xmark" : "arrow.clockwise")
                    .font(.system(size: 16, weight: .semibold))
                    .frame(width: 40, height: 36)
            }
            .disabled(!isSafeToBrowse)
            .accessibilityLabel(webController.isLoading ? strings.stopA11y : strings.reloadA11y)

            Spacer()

            Button {
                showPurifyConfirm = true
            } label: {
                HStack(spacing: 4) {
                    Image(systemName: "sparkles")
                        .font(.system(size: 13, weight: .semibold))
                    Text(strings.spacePurifyButton)
                        .font(ShieldMobileType.captionSemibold)
                }
                .foregroundColor(palette.claudeCoral)
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                .background(Capsule().fill(palette.claudeCoral.opacity(0.12)))
            }
        }
        .foregroundColor(palette.inkPrimary)
        .padding(.horizontal, 18)
        .padding(.vertical, 8)
        .background(palette.cardSurface)
        .overlay(alignment: .top) {
            Divider().background(palette.dividerColor)
        }
    }

    private var spaceSwitchSheet: some View {
        NavigationStack {
            List {
                ForEach(viewModel.spacesSnapshot.spaces) { space in
                    Button {
                        showSpacePicker = false
                        Task {
                            webController.stopImmediately()
                            await viewModel.switchSpace(to: space)
                            _ = await viewModel.verifyAndOpenGateForAegis()
                            await prepareConfiguration()
                        }
                    } label: {
                        HStack(spacing: 12) {
                            Circle()
                                .fill(palette.spaceColor(space.color))
                                .frame(width: 12, height: 12)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(space.name)
                                    .font(ShieldMobileType.bodyMedium)
                                    .foregroundColor(palette.inkPrimary)
                                Text(strings.spaceSubtitle(expectedIP: space.expected_ip, targetTZ: space.target_tz))
                                    .font(ShieldMobileType.captionRegular)
                                    .foregroundColor(palette.labelColor)
                            }
                            Spacer()
                            if space.id == viewModel.activeSpace?.id {
                                Image(systemName: "checkmark.circle.fill")
                                    .foregroundColor(palette.safeGreen)
                            }
                        }
                    }
                }
            }
            .navigationTitle(strings.switchSpaceTitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(strings.done) { showSpacePicker = false }
                }
            }
        }
        .presentationDetents([.medium])
    }

    private func prepareConfiguration() async {
        configError = nil
        await viewModel.aegisSession.ensureContentBlockerCompiled()
        await viewModel.ensureGateStarted()
        guard let space = viewModel.activeSpace else {
            configError = AegisSessionError.spaceNotFound.localizedDescription
            webConfiguration = nil
            return
        }
        do {
            webConfiguration = try viewModel.aegisSession.makeConfiguration(
                for: space,
                gatePort: viewModel.gateStatus.port
            )
        } catch {
            configError = error.localizedDescription
            webConfiguration = nil
        }
    }
}
