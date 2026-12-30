import SwiftUI

// MARK: - Commercial 5-Step First-Run Onboarding Wizard (BoardUI Architectural Aesthetic)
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
    private let stepLabels = ["欢迎", "空间净尘", "出口与身份", "防护策略", "准备就绪"]

    var body: some View {
        ZStack(alignment: .top) {
            Color.clear.ignoresSafeArea()
            palette.topAtmosphereGlow(isSafe: true)
                .frame(height: 240)
                .allowsHitTesting(false)
                .ignoresSafeArea()

            VStack(spacing: 24) {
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
                            isEnabled: !state.isApplying && !purify.isExecuting,
                            palette: palette,
                            action: onFinishToConsole
                        )
                    }
                }
                .padding(.top, 56)

                ShieldStepIndicator(
                    steps: stepLabels,
                    currentIndex: state.onboardingStep,
                    palette: palette,
                    onSelectStep: (state.isApplying || purify.isExecuting) ? nil : { idx in
                        if idx < state.onboardingStep { state.onboardingStep = idx }
                    }
                )

                ScrollView(.vertical, showsIndicators: false) {
                    VStack(alignment: .leading, spacing: 20) {
                        switch state.onboardingStep {
                        case 0: welcomeStep
                        case 1: purifyStep
                        case 2: networkStep
                        case 3: protectionStep
                        default: readyStep
                        }
                    }
                    .padding(.vertical, 6)
                }
            }
            .frame(maxWidth: 720, maxHeight: .infinity)
            .padding(.horizontal, 40)
            .padding(.bottom, 28)

            if confirmingPurify.value {
                PurifyConfirmDialog(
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
        .animation(ShieldMotion.modalEase, value: state.onboardingStep)
        .onAppear {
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

                    Text("不到一分钟即可完成配置，为 Claude 桌面版、终端与网页建立固定身份和全面防泄露保护")
                        .font(ShieldType.bodyRegular)
                        .foregroundColor(palette.labelColor)
                        .multilineTextAlignment(.center)
                }

                HStack(spacing: 0) {
                    welcomePillar(icon: "bolt.shield.fill", title: "断线自动保护", subtitle: "唤醒或切节点瞬间阻断直连")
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
                        ShieldStatusLine(tone: .good, text: "所有本地配置均透明可查，卸载时一键无损还原", palette: palette)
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
                            Text("正在安全净化本机空间，请稍候…")
                                .font(ShieldType.captionMedium)
                                .foregroundColor(palette.subtleLabelColor)
                            Spacer()
                        } else {
                            ShieldSecondaryButton(title: "重新复检", icon: "arrow.clockwise", palette: palette) {
                                purify.stage = .scan
                                purify.runScan(profileID: nil)
                            }
                            Spacer()
                            ShieldPrimaryButton(title: "继续绑定全新出口 IP", icon: "arrow.right", palette: palette) {
                                state.onboardingStep = 2
                                state.runAutoDetect()
                            }
                        }
                    }
                } else if purify.isScanning && purify.scanReport == nil {
                    HStack(spacing: 12) {
                        ProgressView().controlSize(.small)
                        Text("正在静默体检本机历史 Claude 痕迹…")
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
                            Text("未检测到旧 Claude 登录态、缓存或钥匙串残留，可以直接为你绑定稳定出口并开启防线")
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
                        ShieldPrimaryButton(title: "下一步：绑定出口与身份", icon: "arrow.right", palette: palette) {
                            state.onboardingStep = 2
                            state.runAutoDetect()
                        }
                    }
                } else if let scan = purify.scanReport {
                    HStack(alignment: .center, spacing: 16) {
                        PurifyClarityGauge(score: scan.risk_score, grade: scan.risk_grade, palette: palette)
                        VStack(alignment: .leading, spacing: 5) {
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                Text("先帮这台 Mac 拂去旧号痕迹")
                                    .font(ShieldType.title2)
                                    .foregroundColor(palette.inkPrimary)
                                ShieldTitleBadge(text: "按需可选", tone: .neutral, dot: false, palette: palette)
                            }
                            Text("如果你之前的账号曾被封禁或准备启用新账号，建议先净化本机空间再配置出口；若当前账号正常，可直接跳过。")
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
                        ShieldSecondaryButton(title: "当前账号正常，跳过清理", palette: palette) {
                            state.onboardingStep = 2
                            state.runAutoDetect()
                        }
                        ShieldPrimaryButton(title: "先净化本机空间", icon: "sparkles", palette: palette) {
                            confirmingPurify.value = true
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
                                state.runAutoDetect()
                            }
                        }
                    }
                }
            }
        }
    }

    // MARK: Step 2 — Network Detection & Primary Identity

    private var networkStep: some View {
        ShieldCard(palette: palette, padding: 28, radius: ShieldRadius.sheet) {
            VStack(alignment: .leading, spacing: 20) {
                if purify.purifiedInOnboarding {
                    HStack(spacing: 10) {
                        Image(systemName: "checkmark.seal.fill")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(palette.safeGreen)
                        Text("本机空间已净零（新容器 \(purify.executionReport?.shortNewStoreID ?? "")）— 请确认代理已切换到未关联旧号的全新干净节点")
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
                        Text("绑定出口节点与固定身份")
                            .font(ShieldType.title2)
                            .foregroundColor(palette.inkPrimary)
                        Text("自动识别当前稳定出口 IP 及对应地区时区")
                            .font(ShieldType.body2Regular)
                            .foregroundColor(palette.labelColor)
                    }
                    Spacer()
                    ShieldSecondaryButton(
                        title: state.isDetecting ? "检测中…" : "重新检测",
                        icon: "wand.and.stars",
                        isLoading: state.isDetecting,
                        palette: palette
                    ) {
                        state.runAutoDetect()
                    }
                }

                if let info = state.detectedInfo, !info.exit_ip.isEmpty {
                    HStack(spacing: 10) {
                        Circle()
                            .fill(info.tun_matches ? palette.safeGreen : palette.warnAmber)
                            .frame(width: 8, height: 8)
                        Text("\(info.country_code.isEmpty ? "未知地区" : info.country_code) · \(info.city.isEmpty ? "已识别" : info.city)\(info.isp.isEmpty ? "" : " · \(info.isp)")")
                            .font(ShieldType.body2Medium)
                            .foregroundColor(palette.inkPrimary)
                            .lineLimit(1)
                        Spacer()
                        Text(info.tun_matches ? "代理与全局出口一致" : (info.proxy_reachable ? "请检查 TUN 全局模式" : "仅检测到系统出口"))
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(info.tun_matches ? palette.safeGreen : palette.warnAmber)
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
                        guard vpn != (state.proxyPortText == "0") else { return }
                        state.proxyPortText = vpn ? "0" : "7897"
                        state.runAutoDetect()
                    }
                }

                HStack(spacing: 14) {
                    VStack(alignment: .leading, spacing: 7) {
                        Text("绑定出口 IP")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(palette.labelColor)
                        ShieldTextField(placeholder: "例如 45.77.12.34", text: $state.expectedIP, palette: palette)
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

                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text("锁定目标时区")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(palette.labelColor)
                        Spacer()
                        Text("浏览器与桌面版自动锁定英文环境")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                    ShieldTextField(placeholder: "America/Los_Angeles", text: $state.targetTZ, palette: palette)
                    ShieldTimezonePicker(selectedTZ: $state.targetTZ, palette: palette)
                }

                if let err = state.errorMessage {
                    ShieldAnnouncementBanner(
                        icon: "exclamationmark.triangle.fill",
                        title: "请检查网络配置",
                        detail: err,
                        tone: .warn,
                        palette: palette
                    )
                }

                Rectangle().fill(palette.dividerColor).frame(height: 1)

                HStack {
                    ShieldSecondaryButton(title: "上一步", palette: palette) {
                        state.onboardingStep = 1
                    }
                    Spacer()
                    ShieldPrimaryButton(title: "下一步", icon: "arrow.right", palette: palette) {
                        if state.validateNetworkStep() {
                            state.onboardingStep = 3
                        }
                    }
                }
            }
        }
    }

    // MARK: Step 2 — Core Defenses & System-Level Anti-Leak (Default ON)

    private var protectionStep: some View {
        ShieldCard(palette: palette, padding: 28, radius: ShieldRadius.sheet) {
            VStack(alignment: .leading, spacing: 20) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("确认防护策略")
                        .font(ShieldType.title2)
                        .foregroundColor(palette.inkPrimary)
                    Text("已按推荐方案为你勾选，每一项都真实生效并支持随时还原")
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
                            Text("在 macOS 防火墙层拦截 IPv6、QUIC、WebRTC 与直连 DNS 泄露")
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
                        title: "开机静默守护与每日体检",
                        detail: "登录自动启动状态栏雷达，每天定时检查防线状态",
                        isOn: $state.enableAutostart
                    )
                }
                .background(RoundedRectangle(cornerRadius: 15, style: .continuous).fill(palette.recessedTray))
                .overlay(RoundedRectangle(cornerRadius: 15, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))

                if state.isApplying {
                    ShieldTaskProgressCard(
                        heading: "正在为你部署全套安全防线…",
                        steps: [
                            .init(id: "cfg", title: "写入出口绑定与身份配置", detail: "本地隔离目录", isActive: state.applyStage == 0, isDone: state.applyStage > 0),
                            .init(id: "aegis", title: "同步 Aegis 浏览器与断线保护", detail: "自动就绪", isActive: state.applyStage == 0, isDone: state.applyStage > 0),
                            .init(id: "pf", title: state.enableSystemPfGuard ? "激活系统级防火墙防泄露" : "跳过防火墙配置", detail: state.enableSystemPfGuard ? "请在系统弹窗验证授权" : "可随时在设置中开启", isActive: state.applyStage >= 1 && state.enableSystemPfGuard, isDone: state.applyStage >= 2)
                        ],
                        palette: palette
                    )
                }

                if let err = state.errorMessage {
                    ShieldAnnouncementBanner(
                        icon: "exclamationmark.triangle.fill",
                        title: "部署遇到问题",
                        detail: err,
                        tone: .warn,
                        palette: palette
                    )
                }

                Rectangle().fill(palette.dividerColor).frame(height: 1)

                HStack {
                    ShieldSecondaryButton(title: "上一步", isEnabled: !state.isApplying, palette: palette) {
                        state.onboardingStep = 2
                    }
                    Spacer()
                    ShieldPrimaryButton(
                        title: state.isApplying ? "正在部署并验证…" : "一键开启防护",
                        icon: "checkmark.shield.fill",
                        isLoading: state.isApplying,
                        palette: palette
                    ) {
                        state.enableDailyPatrol = state.enableAutostart
                        state.applyOnboarding(vm: vm)
                    }
                }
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

    // MARK: Step 3 — Shared Celebratory Launchpad

    private var readyStep: some View {
        let pfActive = vm.pfStatus?.isVerified ?? state.pfActivatedOK
        let ruleCount = vm.pfStatus?.active_rules_count ?? 0
        let port = Int(state.proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines)) ?? 7897
        let hasDesktop = desktopInstalled.value
        let gateRunning = vm.gateStatus?.running ?? (state.setupReport?.ok == true)
        let aegisReady = vm.aegisStatus?.installed ?? (state.setupReport?.ok == true)

        return VStack(alignment: .leading, spacing: 18) {
            DeploymentCompletionView(
                title: "全套防线已准备就绪",
                subtitle: purify.purifiedInOnboarding
                    ? "本机空间已澄明且全套防护已锁定，启用新号前请核对下方外部风控清单"
                    : "你的 Claude 专属安全环境已锁定，随时开始安心使用",
                expectedIP: state.expectedIP.trimmingCharacters(in: .whitespacesAndNewlines),
                proxyPort: port,
                targetTZ: state.targetTZ.trimmingCharacters(in: .whitespacesAndNewlines),
                actions: state.setupReport?.actions ?? [],
                pfActive: pfActive,
                pfRuleCount: ruleCount,
                pfMessage: state.pfActivationMessage,
                gateRunning: gateRunning,
                aegisReady: aegisReady,
                desktopInstalled: hasDesktop,
                urlRouterActive: (vm.aegisStatus?.oauth_takeover ?? true) ? vm.isSystemURLRouterActive : true,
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
                PurifyHonestChecklist(
                    localVerifiedClean: purify.executionReport?.verified_clean == true,
                    newExitIP: state.expectedIP.trimmingCharacters(in: .whitespacesAndNewlines),
                    checkedNewIP: $purify.checkedNewIP,
                    checkedPayment: $purify.checkedNewPayment,
                    checkedPhoneEmail: $purify.checkedNewPhoneEmail,
                    checkedWarmupPace: $purify.checkedWarmupPace,
                    palette: palette
                )
            }
        }
    }
}
