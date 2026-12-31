import SwiftUI

// MARK: - First-run setup
// Step 0: Welcome · Step 1: Space Purify · Step 2: Network & Identity · Step 3: Defenses · Step 4: Ready

struct OnboardingWizardView: View {
    @ObservedObject var state: SetupWizardState
    @ObservedObject var vm: ShieldViewModel
    let onFinishToConsole: () -> Void
    let onLaunchClaude: () -> Void

    @ObservedObject private var glass = ShieldGlassAppearance.shared
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @StateObject private var showKernelPaths = LocalState(false)
    @StateObject private var appeared = LocalState(false)
    @StateObject private var purify = SpacePurifyState()
    @StateObject private var confirmingPurify = LocalState(false)
    @StateObject private var canReturnToConsole = LocalState(false)
    @StateObject private var desktopInstalled = LocalState(false)

    private var isDark: Bool { colorScheme == .dark }
    private var palette: ShieldPalette { glass.palette(isDark: isDark, reduceTransparency: reduceTransparency) }
    private let stepLabels = ["欢迎", "本机检查", "网络出口", "防护策略", "核验结果"]

    var body: some View {
        ZStack(alignment: .top) {
            Color.clear.ignoresSafeArea()
            palette.topAtmosphereGlow(isSafe: true)
                .frame(height: 240)
                .allowsHitTesting(false)
                .ignoresSafeArea()

            VStack(spacing: 18) {
                HStack(alignment: .center) {
                    HStack(spacing: 10) {
                        AegisEmblem(size: 30)
                        Text("Claude Shield")
                            .font(ShieldType.title3)
                            .foregroundColor(palette.inkPrimary)
                    }
                    Spacer()
                    if canReturnToConsole.value {
                        ShieldGhostButton(
                            title: "返回控制台",
                            isEnabled: !state.isApplying && !state.isDetecting && !purify.isExecuting,
                            palette: palette,
                            action: onFinishToConsole
                        )
                    }
                }
                .padding(.top, 42)

                ShieldStepIndicator(
                    steps: stepLabels,
                    currentIndex: state.onboardingStep,
                    palette: palette,
                    onSelectStep: (state.isApplying || state.isDetecting || purify.isExecuting || state.onboardingStep >= 4) ? nil : { idx in
                        if idx < state.onboardingStep {
                            state.errorMessage = nil
                            state.onboardingStep = idx
                        }
                    }
                )

                Group {
                    if state.onboardingStep == 2 || state.onboardingStep == 3 {
                        configurationStep
                    } else {
                        ScrollView(.vertical, showsIndicators: true) {
                            VStack(alignment: .leading, spacing: 20) {
                                switch state.onboardingStep {
                                case 0: welcomeStep
                                case 1: purifyStep
                                default: readyStep
                                }
                            }
                            .padding(.vertical, 6)
                        }
                    }
                }
                .id(state.onboardingStep)
            }
            .frame(maxWidth: 720, maxHeight: .infinity)
            .padding(.horizontal, 40)
            .padding(.bottom, 22)
            .disabled(confirmingPurify.value)
            .accessibilityHidden(confirmingPurify.value)

            if confirmingPurify.value {
                PurifyConfirmDialog(
                    spaceName: purify.scanReport?.profile_name,
                    palette: palette,
                    onCancel: { confirmingPurify.value = false },
                    onConfirm: {
                        confirmingPurify.value = false
                        purify.executePurify(vm: vm, reduceMotion: reduceMotion, autoAdvanceToNextStage: false)
                    }
                )
                .zIndex(1)
            }
        }
        .animation(reduceMotion ? nil : ShieldMotion.modalEase, value: state.onboardingStep)
        .onChange(of: vm.profileStore?.activeProfile) { state.bindInitialProfile($0) }
        .onChange(of: purify.isExecuting) { running in
            guard !running, let report = purify.executionReport, let profile = purify.targetProfile,
                  profile.id == report.profile_id, profile.store_uuid == report.new_store_uuid,
                  state.originalProfile?.store_uuid == report.old_store_uuid else { return }
            state.followReviewedReset(profile)
        }
        .onAppear {
            state.bindInitialProfile(vm.profileStore?.activeProfile)
            appeared.value = true
            canReturnToConsole.value = !RustCoreBridge.needsInitialSetup
            desktopInstalled.value = RustCoreBridge.claudeDesktopAppURL() != nil
            if purify.scanReport == nil {
                purify.runScan(profileID: nil)
            }
        }
        .onDisappear {
            purify.refreshAfterPurify(vm: vm)
            purify.cancelTasks()
        }
    }

    // MARK: Step 0 — Editorial Centered Welcome

    private var welcomeStep: some View {
        ZStack(alignment: .top) {
            RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous)
                .fill(palette.cardSurface)

            RadialGradient(
                colors: [
                    palette.safeGreen.opacity(isDark ? 0.18 : 0.10),
                    Color.clear
                ],
                center: .top,
                startRadius: 10,
                endRadius: 240
            )
            .frame(height: 200)
            .allowsHitTesting(false)

            VStack(spacing: 28) {
                VStack(spacing: 12) {
                    AegisEmblem(size: 68)
                        .padding(.top, 6)

                    Text("欢迎使用 Claude Shield")
                        .font(.system(size: 26, weight: .bold, design: .rounded))
                        .tracking(-0.3)
                        .foregroundColor(palette.inkPrimary)

                    Text("为桌面版、终端和 Aegis 设置固定出口，线路变化时暂停受保护的连接")
                        .font(ShieldType.bodyRegular)
                        .foregroundColor(palette.labelColor)
                        .multilineTextAlignment(.center)
                }

                HStack(spacing: 0) {
                    welcomePillar(icon: "bolt.shield.fill", title: "断线自动保护", subtitle: "唤醒或换线后重新核验出口")
                    Rectangle().fill(palette.dividerColor).frame(width: 1, height: 48)
                    welcomePillar(icon: "globe", title: "Aegis 专属浏览器", subtitle: "独立容器固定时区与语言")
                    Rectangle().fill(palette.dividerColor).frame(width: 1, height: 48)
                    welcomePillar(icon: "lock.shield.fill", title: "系统级防泄露", subtitle: "防火墙拦截 IPv6 与 QUIC 旁路")
                }
                .padding(.vertical, 16)
                .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray))
                .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))

                HStack {
                    if let scan = purify.scanReport, scan.hasManagedTraces {
                        ShieldStatusLine(
                            tone: .warn,
                            text: "检出本机存在 \(scan.total_items) 项历史 Claude 痕迹，下一步可一键净尘",
                            palette: palette
                        )
                    } else {
                        ShieldStatusLine(tone: .good, text: "本机清理可跳过，网络检测由你发起", palette: palette)
                    }
                    Spacer()
                    ShieldPrimaryButton(title: "开始配置", icon: "arrow.right", palette: palette) {
                        state.onboardingStep = 1
                        if purify.scanReport == nil { purify.runScan(profileID: nil) }
                    }
                }
            }
            .padding(32)
        }
        .clipShape(RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.9))
        .shadow(color: palette.cardShadow, radius: 8, y: 2)
        .shieldBlurCondense(appeared.value, scale: 0.97, blur: 2.5)
    }

    private func welcomePillar(icon: String, title: String, subtitle: String) -> some View {
        VStack(spacing: 7) {
            Image(systemName: icon)
                .font(.system(size: 18, weight: .semibold))
                .foregroundColor(palette.safeGreen)
            Text(title)
                .font(ShieldType.body2Semibold)
                .foregroundColor(palette.inkPrimary)
            Text(subtitle)
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.labelColor)
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 12)
    }

    // MARK: Step 1 — Pre-Setup Space Purification ("先净本机，再护航")

    private var purifyStep: some View {
        ShieldCard(palette: palette, padding: 28, radius: ShieldRadius.sheet) {
            VStack(alignment: .leading, spacing: 18) {
                if purify.stage == .purifying {
                    PurifyChoreographyCard(purify: purify, palette: palette)

                    if let rep = purify.executionReport, !rep.env_warnings.isEmpty {
                        PurifyEnvWarningsCard(warnings: rep.env_warnings, palette: palette)
                    }

                    Rectangle().fill(palette.dividerColor).frame(height: 1)

                    HStack {
                        if purify.isExecuting {
                            Text("正在清理选定的本机数据…")
                                .font(ShieldType.captionMedium)
                                .foregroundColor(palette.subtleLabelColor)
                            Spacer()
                        } else {
                            ShieldSecondaryButton(title: "重新复检", icon: "arrow.clockwise", palette: palette) {
                                purify.stage = .scan
                                purify.runScan(profileID: nil)
                            }
                            Spacer()
                            ShieldPrimaryButton(title: "继续配置网络", icon: "arrow.right", palette: palette) {
                                state.onboardingStep = 2
                            }
                        }
                    }
                } else if purify.isScanning && purify.scanReport == nil {
                    HStack(spacing: 12) {
                        ProgressView().controlSize(.small)
                        Text("正在检查本机的 Claude 会话和缓存…")
                            .font(ShieldType.body2Medium)
                            .foregroundColor(palette.labelColor)
                    }
                    .padding(20)
                } else if let scan = purify.scanReport, !scan.hasManagedTraces && scan.env_warnings.isEmpty {
                    VStack(spacing: 16) {
                        ClawdPixelMascot(level: 3, pixelSize: 3.4, showShadow: true)
                            .frame(width: 68, height: 46)
                        VStack(spacing: 5) {
                            Text("本机空间澄明无尘")
                                .font(ShieldType.title2)
                                .foregroundColor(palette.inkPrimary)
                            Text("本次检查未发现需处理的本地会话或缓存，可以继续配置网络")
                                .font(ShieldType.body2Regular)
                                .foregroundColor(palette.labelColor)
                                .multilineTextAlignment(.center)
                        }
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 18)
                    .padding(.horizontal, 16)
                    .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray))

                    Rectangle().fill(palette.dividerColor).frame(height: 1)

                    HStack {
                        ShieldSecondaryButton(title: "上一步", palette: palette) { state.onboardingStep = 0 }
                        Spacer()
                        ShieldSecondaryButton(title: "重新体检", icon: "arrow.clockwise", palette: palette) {
                            purify.runScan(profileID: nil)
                        }
                        ShieldPrimaryButton(title: "配置网络", icon: "arrow.right", palette: palette) {
                            state.onboardingStep = 2
                        }
                    }
                } else if let scan = purify.scanReport {
                    HStack(alignment: .center, spacing: 16) {
                        PurifyClarityGauge(score: scan.risk_score, grade: scan.risk_grade, palette: palette)
                        VStack(alignment: .leading, spacing: 5) {
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                Text("发现本地会话或缓存")
                                    .font(ShieldType.title2)
                                    .foregroundColor(palette.inkPrimary)
                                ShieldTitleBadge(text: "按需可选", tone: .neutral, dot: false, palette: palette)
                            }
                            Text("日常使用请保留现有数据。仅在需要重置本机环境时清理，清理后需重新登录。")
                                .font(ShieldType.body2Regular)
                                .foregroundColor(palette.labelColor)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }

                    PurifyCategoryGrid(categories: scan.categories, palette: palette)

                    PurifyPreserveOptionsBar(
                        preservableAssets: scan.preservable_assets,
                        bookmarkCount: scan.aegis_bookmark_count,
                        preserveCLIAssets: $purify.preserveCLIAssets,
                        preserveAegisBookmarks: $purify.preserveAegisBookmarks,
                        palette: palette
                    )

                    if !scan.env_warnings.isEmpty {
                        PurifyEnvWarningsCard(warnings: scan.env_warnings, palette: palette)
                    }

                    Rectangle().fill(palette.dividerColor).frame(height: 1)

                    HStack(spacing: 10) {
                        ShieldGhostButton(title: "上一步", palette: palette) { state.onboardingStep = 0 }
                        Spacer()
                        ShieldSecondaryButton(title: "清理本机数据…", tone: .danger, isEnabled: purify.canReset, palette: palette) {
                            confirmingPurify.value = true
                        }
                        ShieldPrimaryButton(title: "保留数据并继续", icon: "arrow.right", palette: palette) {
                            state.onboardingStep = 2
                        }
                    }
                } else {
                    VStack(alignment: .leading, spacing: 12) {
                        HStack(spacing: 8) {
                            Image(systemName: "exclamationmark.triangle.fill")
                                .foregroundColor(palette.warnAmber)
                            Text(purify.errorMessage ?? "暂时无法完成空间体检，你可重试或直接跳过进入网络配置。")
                                .font(ShieldType.body2Medium)
                                .foregroundColor(palette.inkPrimary)
                        }
                        HStack(spacing: 10) {
                            ShieldGhostButton(title: "上一步", palette: palette) { state.onboardingStep = 0 }
                            Spacer()
                            ShieldSecondaryButton(title: "重试检测", icon: "arrow.clockwise", palette: palette) {
                                purify.runScan(profileID: nil)
                            }
                            ShieldPrimaryButton(title: "跳过，直接配置网络", icon: "arrow.right", palette: palette) {
                                state.onboardingStep = 2
                            }
                        }
                    }
                }
            }
        }
    }

    // Keep navigation and validation visible while the fields scroll on a small display.
    private var configurationStep: some View {
        let network = state.onboardingStep == 2
        let busy = state.isApplying || state.isDetecting
        return VStack(spacing: 0) {
            ScrollViewReader { scroll in
                GeometryReader { area in
                    ScrollView(.vertical, showsIndicators: true) {
                        Group {
                            if network { networkStep(compact: area.size.height < 460) }
                            else { protectionStep.disabled(state.isApplying) }
                        }
                        .padding(.horizontal, 26)
                        .padding(.vertical, 18)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                .onChange(of: state.errorMessage) { message in
                    guard network, message != nil, let field = state.invalidField else { return }
                    // Let the banner reserve its space before scrolling the relevant field into view.
                    DispatchQueue.main.async { scroll.scrollTo(field, anchor: .center) }
                }
            }
            if let error = state.errorMessage {
                ShieldAnnouncementBanner(
                    icon: "exclamationmark.triangle.fill",
                    title: network ? "请检查网络配置" : "设置未完成",
                    detail: error,
                    tone: .warn,
                    palette: palette,
                    onDismiss: { state.errorMessage = nil }
                )
                .lineLimit(3)
                .help(error)
                .padding(.horizontal, 20)
                .padding(.vertical, 10)
            }
            Rectangle().fill(palette.dividerColor).frame(height: 1)
            HStack(spacing: 12) {
                ShieldSecondaryButton(title: "上一步", isEnabled: !busy, palette: palette) {
                    state.errorMessage = nil
                    state.onboardingStep -= 1
                }
                Spacer()
                if network {
                    ShieldPrimaryButton(title: "下一步", icon: "arrow.right", isEnabled: !busy, palette: palette) {
                        if state.validateNetworkStep() { state.onboardingStep = 3 }
                    }
                } else {
                    Text(state.enableSystemPfGuard ? "防火墙规则将影响整台 Mac" : "保留现有防火墙设置")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.labelColor)
                        .lineLimit(2)
                    ShieldPrimaryButton(
                        title: state.isApplying ? "正在保存并核验…" : "保存并核验",
                        icon: "checkmark.shield.fill",
                        isLoading: state.isApplying,
                        palette: palette
                    ) {
                        state.applyOnboarding(vm: vm)
                    }
                }
            }
            .padding(.horizontal, 24)
            .padding(.vertical, 14)
        }
        .shieldGlassCard(radius: ShieldRadius.sheet, palette: palette)
        .padding(.vertical, 6)
    }

    // MARK: Step 2 — Network and identity

    private func networkStep(compact: Bool) -> some View {
        VStack(alignment: .leading, spacing: 13) {
            if purify.purifiedInOnboarding {
                HStack(spacing: 10) {
                    Image(systemName: "checkmark.seal.fill")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(palette.safeGreen)
                    Text(purify.executionReport?.verified_clean == true ? "已复查本机清理结果，请核对出口和时区。" : "部分本机数据尚未确认清理，可返回上一步查看。")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.inkPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(palette.jadePillFill))
                .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(palette.jadePillBorder, lineWidth: 0.8))
            }
            HStack(alignment: .center) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("设置网络出口")
                        .font(ShieldType.title2)
                        .foregroundColor(palette.inkPrimary)
                    Text("可手动填写，系统 VPN 需先检测出口")
                        .font(ShieldType.body2Regular)
                        .foregroundColor(palette.labelColor)
                }
                Spacer()
                ShieldSecondaryButton(
                    title: state.isDetecting ? "检测中…" : (state.detectedInfo == nil ? "检测出口" : "重新检测"),
                    icon: "wand.and.stars",
                    isLoading: state.isDetecting,
                    palette: palette
                ) {
                    state.runAutoDetect()
                }
            }

            Text("检测会访问服务和 Cloudflare 比对出口。一致后，通过所选线路向第三方查询该公网 IP 的时区。")
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.labelColor)
                .fixedSize(horizontal: false, vertical: true)

            if let info = state.detectedInfo, !info.exit_ip.isEmpty,
               String(info.proxy_port) == state.proxyPortText, info.exit_ip == state.expectedIP {
                HStack(spacing: 10) {
                    Circle()
                        .fill(info.canSuggestExit ? palette.safeGreen : palette.warnAmber)
                        .frame(width: 8, height: 8)
                    Text("\(info.country_code.isEmpty ? "未知地区" : info.country_code) · \(info.city.isEmpty ? "已识别" : info.city)\(info.isp.isEmpty ? "" : " · \(info.isp)")")
                        .font(ShieldType.body2Medium)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                    Spacer()
                    Text(info.exitCheckLabel)
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(info.canSuggestExit ? palette.safeGreen : palette.warnAmber)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(palette.recessedTray))
            }

            VStack(alignment: .leading, spacing: 7) {
                Text("身份名称")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.labelColor)
                ShieldTextField(placeholder: "例如：主力身份 · 洛杉矶", text: $state.profileName, isMonospaced: false, palette: palette)
            }
            .id(SetupWizardState.Field.name)

            VStack(alignment: .leading, spacing: 7) {
                HStack {
                    Text("出口方式")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.labelColor)
                    Spacer()
                    Text(state.proxyPortText == "0" ? "仅使用当前 IPv4 隧道" : "本地 HTTP 或混合代理端口")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                }
                SpaceExitModeToggle(
                    useVPN: state.proxyPortText == "0",
                    isEnabled: !state.isDetecting,
                    height: 32,
                    palette: palette
                ) { vpn in
                    state.setVPNMode(vpn)
                }
            }

            HStack(spacing: 14) {
                VStack(alignment: .leading, spacing: 7) {
                    Text("绑定出口 IP")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.labelColor)
                    ShieldTextField(placeholder: "例如 192.0.2.2", text: $state.expectedIP, palette: palette)
                }
                if state.proxyPortText != "0" {
                    VStack(alignment: .leading, spacing: 7) {
                        Text("本地代理端口")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(palette.labelColor)
                        ShieldTextField(placeholder: "7897", text: $state.proxyPortText, palette: palette)
                            .frame(width: 140)
                    }
                }
            }
            .id(SetupWizardState.Field.address)

            VStack(alignment: .leading, spacing: 7) {
                HStack {
                    Text("锁定目标时区")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.labelColor)
                    Spacer()
                    Text(state.detectedInfo?.detected_tz.isEmpty == true ? "未检测到时区，请手动确认" : "选择与实际出口相符的时区")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.subtleLabelColor)
                }
                HStack(spacing: 12) {
                    ShieldTextField(placeholder: "America/Los_Angeles", text: $state.targetTZ, palette: palette)
                    if compact {
                        Menu("常用时区") {
                            ForEach(ShieldTimezonePicker.presets, id: \.tz) { preset in
                                Button(preset.label) { state.targetTZ = preset.tz }
                            }
                        }
                        .fixedSize()
                        .accessibilityValue(state.targetTZ)
                    }
                }
                .id(SetupWizardState.Field.timeZone)
                if !compact { ShieldTimezonePicker(selectedTZ: $state.targetTZ, palette: palette) }
            }
        }
    }

    // MARK: Step 3 — System protection

    private var protectionStep: some View {
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 4) {
                Text("确认防护策略")
                    .font(ShieldType.title2)
                    .foregroundColor(palette.inkPrimary)
                Text("确认各项设置后保存。系统授权和核验结果将在下一步显示。")
                    .font(ShieldType.body2Regular)
                    .foregroundColor(palette.labelColor)
            }

            // Highlighted System-Level Anti-Leak card (Default ON)
            VStack(alignment: .leading, spacing: 12) {
                HStack(alignment: .center, spacing: 14) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 11, style: .continuous)
                            .fill(palette.cardSurface)
                            .frame(width: 40, height: 40)
                        RoundedRectangle(cornerRadius: 11, style: .continuous)
                            .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                            .frame(width: 40, height: 40)
                        Image(systemName: "network.badge.shield.half.filled")
                            .font(.system(size: 17, weight: .semibold))
                            .foregroundColor(state.enableSystemPfGuard ? palette.safeGreen : palette.subtleLabelColor)
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text("系统级防泄露")
                                .font(ShieldType.bodyMedium)
                                .foregroundColor(palette.inkPrimary)
                            ShieldTitleBadge(text: "推荐开启", tone: .good, dot: false, palette: palette)
                            Text("需触控 ID / 密码")
                                .font(ShieldType.captionMedium)
                                .foregroundColor(palette.subtleLabelColor)
                        }
                        Text("规则对整台 Mac 生效，限制 IPv6、常见 QUIC、STUN 和直连 DNS，可能影响其他应用。")
                            .font(ShieldType.body2Regular)
                            .foregroundColor(palette.labelColor)
                    }
                    Spacer(minLength: 10)
                    ShieldSwitch(isOn: state.enableSystemPfGuard, palette: palette) {
                        state.enableSystemPfGuard.toggle()
                    }
                }

                Button(action: {
                    withAnimation(ShieldMotion.modalEase) { showKernelPaths.value.toggle() }
                }) {
                    HStack(spacing: 5) {
                        Image(systemName: showKernelPaths.value ? "chevron.down" : "chevron.right")
                            .font(.system(size: 11, weight: .bold))
                        Text("查看涉及的系统文件")
                            .font(ShieldType.captionMedium)
                    }
                    .foregroundColor(palette.subtleLabelColor)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                if showKernelPaths.value {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("• /etc/pf.anchors/com.local.claude.shield")
                        Text("• /etc/pf.conf（仅追加 2 行引用，卸载自动清除）")
                        Text("• /Library/PrivilegedHelperTools/com.local.claude.shield.pf（仅 root 可写）")
                        Text("• /Library/LaunchDaemons/com.local.claude.shield.pf.plist")
                    }
                    .font(.system(size: 11.5, design: .monospaced))
                    .foregroundColor(palette.labelColor)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.cardSurface))
                    .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))
                }
            }
            .padding(18)
            .background(RoundedRectangle(cornerRadius: 15, style: .continuous).fill(palette.recessedTray))
            .overlay(
                RoundedRectangle(cornerRadius: 15, style: .continuous)
                    .strokeBorder(state.enableSystemPfGuard ? palette.safeGreen.opacity(0.32) : palette.cardBorder, lineWidth: 0.9)
            )

            VStack(spacing: 0) {
                optionRow(
                    icon: "eye.slash.fill",
                    title: "隐藏原版 Claude.app",
                    detail: "移入安全隔离目录防误点，卸载时自动恢复原位",
                    isOn: $state.hideOriginal
                )
                Rectangle().fill(palette.dividerColor).frame(height: 1).padding(.leading, 62)
                optionRow(
                    icon: "sunrise.fill",
                    title: "登录时启动",
                    detail: "登录 macOS 后自动运行菜单栏应用",
                    isOn: $state.enableAutostart
                )
                Rectangle().fill(palette.dividerColor).frame(height: 1).padding(.leading, 62)
                optionRow(
                    icon: "calendar.badge.clock",
                    title: "每日自动巡检",
                    detail: "定时联网检查出口与 DNS，并检查本机防护状态",
                    isOn: $state.enableDailyPatrol
                )
            }
            .background(RoundedRectangle(cornerRadius: 15, style: .continuous).fill(palette.recessedTray))
            .overlay(RoundedRectangle(cornerRadius: 15, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))

            if state.isApplying {
                ShieldTaskProgressCard(
                    heading: "正在保存设置并核验状态…",
                    steps: [
                        .init(id: "cfg", title: "写入出口绑定与身份配置", detail: "本地隔离目录", isActive: state.applyStage == 0, isDone: state.applyStage > 0),
                        .init(id: "aegis", title: "同步 Aegis 浏览器与断线保护", detail: "完成后核对状态", isActive: state.applyStage == 0, isDone: state.applyStage > 0),
                        .init(id: "pf", title: state.enableSystemPfGuard ? "激活系统级防火墙防泄露" : "跳过防火墙配置", detail: state.enableSystemPfGuard ? "请在系统弹窗验证授权" : "可随时在设置中开启", isActive: state.applyStage >= 1 && state.enableSystemPfGuard, isDone: state.applyStage >= 2)
                    ],
                    palette: palette
                )
            }
        }
    }

    private func optionRow(icon: String, title: String, detail: String, isOn: Binding<Bool>) -> some View {
        HStack(spacing: 14) {
            ZStack {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill(palette.cardSurface)
                    .frame(width: 34, height: 34)
                Image(systemName: icon)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(isOn.wrappedValue ? palette.safeGreen : palette.subtleLabelColor)
            }
            VStack(alignment: .leading, spacing: 2.5) {
                Text(title).font(ShieldType.body2Semibold).foregroundColor(palette.inkPrimary)
                Text(detail).font(ShieldType.captionRegular).foregroundColor(palette.labelColor)
            }
            Spacer(minLength: 10)
            ShieldSwitch(isOn: isOn.wrappedValue, palette: palette) {
                isOn.wrappedValue.toggle()
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 14)
    }

    // MARK: Step 4 — Verified results

    private var readyStep: some View {
        let pfActive = vm.pfStatus?.isVerified ?? state.pfActivatedOK
        let ruleCount = vm.pfStatus?.active_rules_count ?? 0
        let port = Int(state.proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines)) ?? 7897
        let hasDesktop = desktopInstalled.value
        let gateReady = vm.exitReady && vm.snapshot.proxy_port == port
            && vm.snapshot.expected_ip == state.expectedIP.trimmingCharacters(in: .whitespacesAndNewlines)
        let aegis = vm.aegisStatus
        let aegisReady = gateReady && aegis?.supported == true && aegis?.installed == true
            && aegis?.configured == true && aegis?.gate_ready == true
            && aegis?.gate_port == vm.gateStatus?.gate_port
            && aegis?.identity.profile_id == vm.profileStore?.activeProfile?.id

        return VStack(alignment: .leading, spacing: 18) {
            DeploymentCompletionView(
                title: gateReady ? "出口已核验" : "设置已保存",
                subtitle: gateReady ? "已核对当前线路。可在下方查看各项防护状态。"
                    : "出口尚未放行。请在控制台核对线路，确认后再启动。",
                expectedIP: state.expectedIP.trimmingCharacters(in: .whitespacesAndNewlines),
                proxyPort: port,
                targetTZ: state.targetTZ.trimmingCharacters(in: .whitespacesAndNewlines),
                actions: state.setupReport?.actions ?? [],
                warnings: state.setupReport?.warnings ?? [],
                pfActive: pfActive,
                pfRuleCount: ruleCount,
                pfMessage: state.pfActivationMessage,
                gateReady: gateReady,
                aegisReady: aegisReady,
                desktopInstalled: hasDesktop,
                login: vm.loginTakeover,
                onAuthorizeURLRouter: { vm.enableSystemURLRouter() },
                palette: palette,
                onOpenAegis: {
                    vm.openAegis(url: "https://claude.ai/")
                    onFinishToConsole()
                },
                onLaunchClaude: {
                    onFinishToConsole()
                    onLaunchClaude()
                },
                onPrimaryFinish: onFinishToConsole,
                primaryFinishTitle: "进入控制台"
            )

            if purify.purifiedInOnboarding {
                ResetSummary(
                    localVerifiedClean: purify.executionReport?.verified_clean == true,
                    newExitIP: state.expectedIP.trimmingCharacters(in: .whitespacesAndNewlines),
                    palette: palette
                )
            }
        }
    }
}
