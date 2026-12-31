import SwiftUI

// MARK: - Studio Console Section: Aegis 浏览器
//
// BoardUI Editorial Layout: Hero · Balanced 2x2 Protection Matrix · Single Login Takeover Switch.

extension ShieldDashboardView {
    func browserSectionContent(wide: Bool) -> some View {
        let aegis = vm.aegisStatus
        return VStack(alignment: .leading, spacing: 20) {
            aegisHeroCard(aegis)
            if let aegis, aegis.configured, aegis.isNonGlobalProxyMode {
                aegisProxyModeBanner(aegis)
            }
            aegisGuaranteesCard(aegis)
            aegisLoginTakeoverCard(aegis)
        }
        .animation(ShieldMotion.decelEase, value: aegis?.isNonGlobalProxyMode)
    }

    private func aegisProxyModeBanner(_ aegis: AegisStatusModel) -> some View {
        let isDirect = aegis.normalizedProxyMode == "direct"
        let chipTone: ShieldTone = isDirect ? .warn : .neutral
        let iconTint = isDirect ? palette.warnAmber : palette.profileColor("slate")
        let iconBg = isDirect ? palette.warnAmber.opacity(palette.isDark ? 0.20 : 0.12) : palette.recessedTray
        let bg = isDirect ? palette.amberBannerBg : palette.cardSurface
        let border = isDirect ? palette.amberBannerBorder : palette.cardBorder

        return HStack(alignment: .center, spacing: 14) {
            ZStack {
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .fill(iconBg)
                    .frame(width: 34, height: 34)
                if !isDirect {
                    RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                        .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                        .frame(width: 34, height: 34)
                }
                Image(systemName: isDirect ? "exclamationmark.triangle.fill" : "globe.americas.fill")
                    .font(.system(size: 14.5, weight: .semibold))
                    .foregroundColor(iconTint)
            }

            VStack(alignment: .leading, spacing: 3) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(isDirect ? "请切为全局模式" : "建议切为全局模式")
                        .font(ShieldType.bodyMedium)
                        .foregroundColor(inkPrimary)
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                    ShieldTitleBadge(
                        text: "当前：\(aegis.proxyModeDisplayName)",
                        tone: chipTone,
                        dot: false,
                        palette: palette
                    )
                }
                Text(isDirect ? "直连会绕过纯净节点，切换后恢复全流量保护" : "防止 Google、Apple 登录及网页分流串区")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(labelColor)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(1.8)
            }

            Spacer(minLength: 12)

            ShieldSecondaryButton(
                title: vm.isCheckingProxyMode ? "检查中…" : "重新检查",
                icon: "arrow.clockwise",
                tone: isDirect ? .warn : .neutral,
                isLoading: vm.isCheckingProxyMode,
                height: 32,
                palette: palette
            ) {
                vm.recheckAegisProxyMode()
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(bg))
        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(border, lineWidth: 0.9))
        .transition(.opacity.combined(with: .move(edge: .top)))
    }

    private struct AegisHeroState {
        let tone: ShieldTone
        let status: String
        let actionTitle: String
        let actionIcon: String
        let actionEnabled: Bool
        let action: Action

        enum Action { case open, setup, install }
    }

    private func aegisHeroState(_ aegis: AegisStatusModel?) -> AegisHeroState {
        guard let aegis else {
            return AegisHeroState(tone: .neutral, status: "正在检查…", actionTitle: "打开 Aegis",
                                  actionIcon: "arrow.up.forward.app", actionEnabled: true, action: .open)
        }
        let identity = "\(aegis.identity.cityName) · en-US"
        if !aegis.configured {
            return AegisHeroState(tone: .warn, status: "完成部署后即可使用", actionTitle: "前往设置",
                                  actionIcon: "gearshape", actionEnabled: true, action: .setup)
        }
        if !aegis.supported {
            return AegisHeroState(tone: .warn, status: "需要 macOS 14 或更高版本", actionTitle: "打开 Aegis",
                                  actionIcon: "arrow.up.forward.app", actionEnabled: false, action: .open)
        }
        if !aegis.installed {
            return AegisHeroState(tone: .info, status: "尚未安装到应用程序", actionTitle: "安装 Aegis",
                                  actionIcon: "square.and.arrow.down", actionEnabled: true, action: .install)
        }
        if aegis.running {
            return AegisHeroState(tone: .good, status: "运行中 · \(identity)", actionTitle: "切换到 Aegis",
                                  actionIcon: "arrow.up.forward.app", actionEnabled: true, action: .open)
        }
        return AegisHeroState(tone: .good, status: "已就绪 · \(identity)", actionTitle: "打开 Aegis",
                              actionIcon: "arrow.up.forward.app", actionEnabled: true, action: .open)
    }

    private func aegisHeroCard(_ aegis: AegisStatusModel?) -> some View {
        let state = aegisHeroState(aegis)
        let profileName = aegis?.identity.profile_name ?? "主力身份"
        return ShieldCard(palette: palette, padding: 24, radius: 18) {
            HStack(alignment: .center, spacing: 20) {
                AegisEmblem(size: 58)
                    .frame(width: 62, height: 62)

                VStack(alignment: .leading, spacing: 6) {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text("Aegis 浏览器")
                            .font(ShieldType.title2)
                            .foregroundColor(inkPrimary)
                            .lineLimit(1)
                            .fixedSize(horizontal: true, vertical: false)
                        ShieldTitleBadge(text: profileName, tone: .neutral, dot: false, palette: palette)
                    }
                    Text(AegisBrand.slogan)
                        .font(ShieldType.bodyRegular)
                        .foregroundColor(labelColor)
                    ShieldStatusLine(tone: state.tone, text: state.status, palette: palette)
                        .padding(.top, 2)
                }

                Spacer(minLength: 16)

                ShieldPrimaryButton(
                    title: vm.isOpeningAegis ? "正在打开…" : state.actionTitle,
                    icon: state.actionIcon,
                    isLoading: vm.isOpeningAegis,
                    isEnabled: state.actionEnabled,
                    palette: palette
                ) {
                    switch state.action {
                    case .open: vm.openAegis()
                    case .install: vm.runAutopilot()
                    case .setup:
                        withAnimation(ShieldMotion.modalEase) {
                            self.state.onboardingStep = 0
                            self.state.setupReport = nil
                            self.state.showOnboarding = true
                        }
                    }
                }
            }
        }
    }

    private func aegisGuaranteesCard(_ aegis: AegisStatusModel?) -> some View {
        let city = aegis?.identity.cityName ?? "出口地区"
        let cols = [
            GridItem(.flexible(), spacing: 14),
            GridItem(.flexible(), spacing: 14)
        ]
        return ShieldCard(palette: palette, padding: 24, radius: 18) {
            VStack(alignment: .leading, spacing: 18) {
                Text("隔离与隐私")
                    .font(ShieldType.title3)
                    .foregroundColor(inkPrimary)

                LazyVGrid(columns: cols, alignment: .leading, spacing: 14) {
                    ShieldFeatureTile(
                        icon: "lock.square.stack.fill",
                        title: "独立存储空间",
                        detail: "每个空间单独存储登录信息和网站数据",
                        palette: palette
                    )
                    ShieldFeatureTile(
                        icon: "person.crop.square.fill",
                        title: "固定身份环境",
                        detail: "使用 \(city) 时区和英语",
                        palette: palette
                    )
                    ShieldFeatureTile(
                        icon: "bolt.shield.fill",
                        title: "断线自动保护",
                        detail: "唤醒或网络变动时，核验出口后再恢复访问",
                        palette: palette
                    )
                    ShieldFeatureTile(
                        icon: "shield.slash.fill",
                        title: "追踪防护",
                        detail: "限制本地端口探测和第三方追踪",
                        palette: palette
                    )
                }
            }
        }
    }

    private func aegisLoginTakeoverCard(_ aegis: AegisStatusModel?) -> some View {
        let isOn = aegis?.oauth_takeover == true
        let login = vm.loginTakeover
        let needsPermission = login == .needsRouter && !vm.isSystemURLRouterActive
        let subtitle: String = {
            switch login {
            case .active: return "登录链接交给 Aegis，其他网页仍在原默认浏览器打开。"
            case .needsRouter: return "允许 Claude Shield 分配链接后，桌面版登录才会进入 Aegis。"
            case .unknown: return "正在读取浏览器与系统授权状态…"
            case .disabled: return "接管已关闭，Shield 不会自动复制登录链接。"
            case .unsupported: return "Aegis 需要 macOS 14 或更高版本。"
            case .missing: return "先安装 Aegis，再授权接管登录链接。"
            case .unconfigured: return "请先在设置中完成部署和出口绑定。"
            case .unlocked: return "本地登录入口尚未接管，请在设置中重新应用配置。"
            }
        }()

        return ShieldCard(palette: palette, padding: 20, radius: 18) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .center, spacing: 14) {
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text("Claude 登录自动在 Aegis 中打开")
                                .font(ShieldType.bodyMedium)
                                .foregroundColor(inkPrimary)
                                .lineLimit(1)
                            if isOn {
                                ShieldTitleBadge(
                                    text: login == .active ? "已生效" : login.rawValue,
                                    tone: login == .active ? .good : .warn,
                                    palette: palette
                                )
                            }
                        }
                        Text(subtitle)
                            .font(ShieldType.captionRegular)
                            .foregroundColor(labelColor)
                            .fixedSize(horizontal: false, vertical: true)
                            .lineSpacing(1.8)
                    }
                    Spacer(minLength: 12)
                    ShieldSwitch(isOn: isOn, palette: palette) {
                        vm.setOAuthTakeover(!isOn)
                    }
                    .disabled(aegis == nil || (login == .unsupported && !isOn))
                }

                if needsPermission {
                    Rectangle()
                        .fill(palette.dividerColor)
                        .frame(height: 1)

                    HStack(alignment: .center, spacing: 10) {
                        Circle()
                            .fill(warnAmber)
                            .frame(width: 6.5, height: 6.5)
                        Text("需确认一次系统授权：弹窗点「使用 Claude Shield」，其他网页仍在你的默认浏览器打开")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(labelColor)
                            .fixedSize(horizontal: false, vertical: true)
                            .lineSpacing(1.8)
                        Spacer(minLength: 8)
                        ShieldGhostButton(title: "系统设置", palette: palette) {
                            SystemURLRouter.openDefaultBrowserSettings()
                        }
                        ShieldPrimaryButton(
                            title: "一键授权",
                            icon: "checkmark.shield.fill",
                            height: 30,
                            palette: palette
                        ) {
                            vm.enableSystemURLRouter()
                        }
                    }
                }
            }
        }
    }
}
