import SwiftUI

// MARK: - Studio Console Section: Aegis 浏览器
//
// Product rule: ONE browser, ONE identity, ONE switch. Engines, fingerprint seeds, gate and
// kernel-shield controls are automatic and intentionally invisible here (see AGENTS.md §3).

extension ShieldDashboardView {
    func browserSectionContent(wide: Bool) -> some View {
        let aegis = vm.aegisStatus
        return VStack(alignment: .leading, spacing: 18) {
            aegisHeroCard(aegis)
            aegisGuaranteesCard(aegis, wide: wide)
            aegisLoginTakeoverCard(aegis)
            aegisFootnote
        }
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
        let identity = "\(aegis.identity.cityName) 时间 · English (US)"
        if !aegis.configured {
            return AegisHeroState(tone: .warn, status: "完成一键部署后即可使用", actionTitle: "去完成部署",
                                  actionIcon: "gearshape", actionEnabled: true, action: .setup)
        }
        if !aegis.supported {
            return AegisHeroState(tone: .warn, status: "需要 macOS 14 或更高版本", actionTitle: "打开 Aegis",
                                  actionIcon: "arrow.up.forward.app", actionEnabled: false, action: .open)
        }
        if !aegis.installed {
            return AegisHeroState(tone: .info, status: "Aegis 尚未安装到「应用程序」", actionTitle: "安装 Aegis",
                                  actionIcon: "square.and.arrow.down", actionEnabled: true, action: .install)
        }
        if aegis.running {
            return AegisHeroState(tone: .good, status: "运行中 · 已受保护 · \(identity)", actionTitle: "切换到 Aegis",
                                  actionIcon: "arrow.up.forward.app", actionEnabled: true, action: .open)
        }
        return AegisHeroState(tone: .good, status: "已就绪 · \(identity)", actionTitle: "打开 Aegis",
                              actionIcon: "arrow.up.forward.app", actionEnabled: true, action: .open)
    }

    private func aegisHeroCard(_ aegis: AegisStatusModel?) -> some View {
        let state = aegisHeroState(aegis)
        return ShieldCard(palette: palette, padding: 24, radius: 18) {
            HStack(alignment: .center, spacing: 20) {
                AegisEmblem(size: 60)
                    .frame(width: 64, height: 64)

                VStack(alignment: .leading, spacing: 7) {
                    Text("Aegis 纯净浏览器")
                        .font(.system(size: 19, weight: .bold, design: .rounded))
                        .foregroundColor(inkPrimary)
                    Text("一个独立、干净的浏览器，专门用来登录和使用 Claude，也能像平常一样浏览任何网站。")
                        .font(.system(size: 12.5))
                        .foregroundColor(labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                    ShieldStatusLine(tone: state.tone, text: state.status, palette: palette)
                        .padding(.top, 2)
                }

                Spacer(minLength: 12)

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
                        withAnimation(.spring(response: 0.26, dampingFraction: 0.86)) {
                            nav.selectedSection = .settings
                        }
                    }
                }
            }
        }
    }

    private func aegisGuaranteesCard(_ aegis: AegisStatusModel?, wide: Bool) -> some View {
        let city = aegis?.identity.cityName ?? "出口地区"
        let cols = Array(repeating: GridItem(.flexible(), spacing: 12), count: wide ? 4 : 2)
        return ShieldCard(palette: palette) {
            VStack(alignment: .leading, spacing: 14) {
                Text("它会自动为你做好这些")
                    .font(.system(size: 14.5, weight: .semibold))
                    .foregroundColor(inkPrimary)
                LazyVGrid(columns: cols, alignment: .leading, spacing: 12) {
                    ShieldFeatureTile(
                        icon: "lock.square.stack.fill",
                        title: "独立身份",
                        detail: "登录状态、Cookie 与缓存单独保存，和日常的 Safari、Chrome 完全互不相通。",
                        palette: palette
                    )
                    ShieldFeatureTile(
                        icon: "person.crop.square.fill",
                        title: "固定身份",
                        detail: "每次打开都是同一台 Mac：\(city) 时间 · 英文环境。保持一致才最安全。",
                        palette: palette
                    )
                    ShieldFeatureTile(
                        icon: "bolt.shield.fill",
                        title: "断线保护",
                        detail: "休眠、切换节点或 IP 变化的瞬间自动断网，恢复并验证后自动继续。",
                        palette: palette
                    )
                    ShieldFeatureTile(
                        icon: "eye.slash.fill",
                        title: "防泄露",
                        detail: "屏蔽 WebRTC 与常见追踪遥测，所有流量只走你的白名单出口。",
                        palette: palette
                    )
                }
            }
        }
    }

    private func aegisLoginTakeoverCard(_ aegis: AegisStatusModel?) -> some View {
        let isOn = aegis?.oauth_takeover ?? true
        return ShieldCard(palette: palette) {
            HStack(alignment: .center, spacing: 14) {
                ZStack {
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill((isOn ? safeGreen : subtleLabelColor).opacity(isDark ? 0.16 : 0.10))
                        .frame(width: 38, height: 38)
                    Image(systemName: "person.badge.key.fill")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(isOn ? safeGreen : subtleLabelColor)
                }
                VStack(alignment: .leading, spacing: 4) {
                    Text("Claude 登录自动在 Aegis 中打开")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(inkPrimary)
                    Text(isOn
                         ? "在终端里登录 Claude Code 时，授权页会直接在 Aegis 中打开，绝不会弹出你的日常浏览器。"
                         : "已关闭：授权链接只会复制到剪贴板，由你粘贴到想用的浏览器中。")
                        .font(.system(size: 12))
                        .foregroundColor(labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 12)
                ShieldSwitch(isOn: isOn, palette: palette) {
                    vm.setOAuthTakeover(!isOn)
                }
            }
        }
    }

    private var aegisFootnote: some View {
        HStack(alignment: .top, spacing: 7) {
            Image(systemName: "info.circle")
                .font(.system(size: 11.5, weight: .medium))
                .foregroundColor(subtleLabelColor)
                .padding(.top, 1)
            Text("Aegis 使用 macOS 原生 WebKit 引擎（与 Safari 同源，随系统自动更新），时区、语言与 WebRTC 在引擎层锁定；打开前会先验证出口 IP，全部流量只经本机断线保护通道。")
                .font(.system(size: 11.5))
                .foregroundColor(subtleLabelColor)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, 4)
    }
}
