import SwiftUI
import WebKit

/// Full-screen iOS 17+ Aegis multi-space browser with pre-open fail-closed gate verification,
/// warm mineral amber LaunchGuardBanner interception, space switcher, and 1-tap Space Purify.
public struct AegisBrowserView: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme

    @StateObject private var webController = AegisWebController()
    @State private var urlDraft: String = AegisSpaceSession.defaultClaudeURL.absoluteString
    @State private var webConfiguration: WKWebViewConfiguration?
    @State private var configError: String?
    @State private var showPurifyConfirm = false
    @State private var showSpacePicker = false

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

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
            return "检测到网络切换或出口漂移，0ms 本地闸门已熔断所有连接，请重新复核后再继续。"
        }
        if !viewModel.hasQualifyingFullAuditForActiveSpace {
            return "当前空间或出口尚未通过完整纯净度体检，已阻止加载页面。请点击「重新复核」执行完整核验。"
        }
        return "出口尚未通过完整纯净度复核，已阻止加载页面。请确认代理节点已开启后点击「重新复核」。"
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
                            initialURL: AegisSpaceSession.defaultClaudeURL,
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
                                Button("关闭") { webController.lastNavigationError = nil }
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
                        Text("正在初始化物理隔离容器与 0ms 安全闸门…")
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
                "确认执行空间净尘？",
                isPresented: $showPurifyConfirm,
                titleVisibility: .visible
            ) {
                Button("立即净尘并分配新容器", role: .destructive) {
                    guard let space = viewModel.activeSpace else { return }
                    Task {
                        webController.stopImmediately()
                        await viewModel.purifySpace(space)
                        await prepareConfiguration()
                    }
                }
                Button("取消", role: .cancel) {}
            } message: {
                Text("将彻底销毁当前空间的独立 Cookie、缓存与 IndexedDB，并轮换全新物理容器标识。其他身份空间不受影响。")
            }
            .sheet(isPresented: $showSpacePicker) {
                spaceSwitchSheet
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
                        Text(viewModel.activeSpace?.name ?? "主力身份")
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
                    text: viewModel.gateStatus.isOpen ? "0ms 闸门放行" : "闸门已拦截",
                    icon: viewModel.gateStatus.isOpen ? "lock.shield.fill" : "exclamationmark.shield.fill",
                    tone: viewModel.gateStatus.statusTone,
                    palette: palette
                )

                Button {
                    dismiss()
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 22))
                        .foregroundColor(palette.subtleLabelColor)
                }
                .accessibilityLabel("关闭 Aegis 浏览器")
            }

            HStack(spacing: 8) {
                Image(systemName: "lock.fill")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(isSafeToBrowse ? palette.safeGreen : palette.warnAmber)
                TextField("https://claude.ai/", text: $urlDraft)
                    .font(ShieldMobileType.monoCaption)
                    .foregroundColor(palette.inkPrimary)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled(true)
                    .keyboardType(.URL)
                    .submitLabel(.go)
                    .onSubmit {
                        if isSafeToBrowse {
                            webController.load(urlString: urlDraft)
                        }
                    }
                if !urlDraft.isEmpty {
                    Button {
                        urlDraft = AegisSpaceSession.defaultClaudeURL.absoluteString
                        if isSafeToBrowse {
                            webController.load(urlString: urlDraft)
                        }
                    } label: {
                        Image(systemName: "house.fill")
                            .font(.system(size: 12))
                            .foregroundColor(palette.subtleLabelColor)
                    }
                }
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
                    Text("出行前安全拦截")
                        .font(ShieldMobileType.title3)
                        .foregroundColor(palette.inkPrimary)
                    Text("Aegis 默认安全优先 · 未复核前拒绝发出任何请求")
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
                        Text("当前检测出口")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                        Spacer()
                        Text("\(check.exit_ip) (\(check.country_code ?? "??"))")
                            .font(ShieldMobileType.monoBody)
                            .foregroundColor(palette.inkPrimary)
                    }
                    if let expected = check.expected_ip, !expected.isEmpty {
                        HStack {
                            Text("空间绑定锚点")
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
                Button {
                    Task {
                        _ = await viewModel.verifyAndOpenGateForAegis()
                        await prepareConfiguration()
                    }
                } label: {
                    HStack(spacing: 6) {
                        if viewModel.isCheckingGate {
                            ProgressView().tint(palette.primaryCTAForeground)
                        } else {
                            Image(systemName: "arrow.clockwise")
                        }
                        Text("重新复核出口")
                            .font(ShieldMobileType.subheadSemibold)
                    }
                    .foregroundColor(palette.primaryCTAForeground)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 12)
                    .background(
                        RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                            .fill(palette.primaryCTAFill)
                    )
                }
                .disabled(viewModel.isCheckingGate)

                Button {
                    dismiss()
                } label: {
                    Text("返回雷达")
                        .font(ShieldMobileType.subheadSemibold)
                        .foregroundColor(palette.inkPrimary)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 12)
                        .background(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                .fill(palette.cardSurface)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                .strokeBorder(palette.cardBorder, lineWidth: 0.9)
                        )
                }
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

            Spacer()

            Button { webController.goForward() } label: {
                Image(systemName: "chevron.forward")
                    .font(.system(size: 17, weight: .semibold))
                    .frame(width: 40, height: 36)
            }
            .disabled(!webController.canGoForward)

            Spacer()

            Button { webController.reloadOrStop() } label: {
                Image(systemName: webController.isLoading ? "xmark" : "arrow.clockwise")
                    .font(.system(size: 16, weight: .semibold))
                    .frame(width: 40, height: 36)
            }
            .disabled(!isSafeToBrowse)

            Spacer()

            Button {
                showPurifyConfirm = true
            } label: {
                HStack(spacing: 4) {
                    Image(systemName: "sparkles")
                        .font(.system(size: 13, weight: .semibold))
                    Text("空间净尘")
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
                                Text(space.expected_ip.isEmpty ? "跟随当前代理出口 · \(space.target_tz)" : "锚点 \(space.expected_ip) · \(space.target_tz)")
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
            .navigationTitle("切换独立身份空间")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("完成") { showSpacePicker = false }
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
