import SwiftUI

// MARK: - Shared Celebratory Deployment Completion View (Used by Settings & Onboarding)

struct DeploymentCompletionView: View {
    let title: String
    let subtitle: String
    let expectedIP: String
    let proxyPort: Int
    let targetTZ: String
    let actions: [String]
    let pfActive: Bool?
    let pfRuleCount: Int
    let pfMessage: String?
    var gateRunning: Bool = true
    var aegisReady: Bool = true
    var desktopInstalled: Bool = true
    var urlRouterActive: Bool? = nil
    var onAuthorizeURLRouter: (() -> Void)? = nil
    let palette: ShieldPalette
    let onOpenAegis: () -> Void
    let onLaunchClaude: () -> Void
    let onPrimaryFinish: () -> Void
    let primaryFinishTitle: String

    @StateObject private var appeared = LocalState(false)
    @StateObject private var showDetails = LocalState(false)

    private var cityName: String {
        targetTZ
            .split(separator: "/")
            .last
            .map { $0.replacingOccurrences(of: "_", with: " ") } ?? targetTZ
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            ZStack(alignment: .top) {
                RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous)
                    .fill(palette.cardSurface)

                RadialGradient(
                    colors: [
                        palette.safeGreen.opacity(palette.isDark ? 0.22 : 0.12),
                        palette.safeGreen.opacity(palette.isDark ? 0.05 : 0.02),
                        Color.clear
                    ],
                    center: .top,
                    startRadius: 10,
                    endRadius: 270
                )
                .frame(height: 210)
                .allowsHitTesting(false)

                VStack(spacing: 22) {
                    VStack(spacing: 11) {
                        ZStack(alignment: .bottomTrailing) {
                            AegisEmblem(size: 62)
                            ZStack {
                                Circle().fill(palette.cardSurface).frame(width: 24, height: 24)
                                Image(systemName: "checkmark.circle.fill")
                                    .font(.system(size: 20, weight: .bold))
                                    .foregroundColor(palette.safeGreen)
                            }
                            .offset(x: 4, y: 2)
                        }
                        .padding(.top, 6)

                        Text(title)
                            .font(ShieldType.title1)
                            .foregroundColor(palette.inkPrimary)

                        Text(subtitle)
                            .font(ShieldType.bodyRegular)
                            .foregroundColor(palette.labelColor)
                            .multilineTextAlignment(.center)
                    }

                    // Clean 3-Column Identity Summary Strip
                    HStack(spacing: 0) {
                        summaryCell(label: "已绑定出口", value: expectedIP, mono: true)
                        Rectangle().fill(palette.dividerColor).frame(width: 1, height: 32)
                        summaryCell(label: "出口方式", value: proxyPort == 0 ? "系统 VPN" : ":\(String(proxyPort))", mono: true)
                        Rectangle().fill(palette.dividerColor).frame(width: 1, height: 32)
                        summaryCell(label: "固定身份", value: "\(cityName) · en-US", mono: false)
                    }
                    .background(RoundedRectangle(cornerRadius: 13, style: .continuous).fill(palette.recessedTray))
                    .overlay(RoundedRectangle(cornerRadius: 13, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))

                    // Live Verification Strip (rounded pill grid — never clips narrow viewports)
                    if let pfActive {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 138), spacing: 10)], alignment: .leading, spacing: 8) {
                            ShieldStatusLine(tone: gateRunning ? .good : .warn, text: gateRunning ? "断线自动保护" : "保护闸门待启动", palette: palette)
                            ShieldStatusLine(tone: aegisReady ? .good : .warn, text: aegisReady ? "Aegis 浏览器就绪" : "Aegis 待同步", palette: palette)
                            if let urlRouterActive {
                                ShieldStatusLine(
                                    tone: urlRouterActive ? .good : .warn,
                                    text: urlRouterActive ? "登录路由已接管" : "登录路由待确认",
                                    palette: palette
                                )
                            }
                            ShieldStatusLine(
                                tone: pfActive ? .good : .warn,
                                text: pfActive ? "防火墙已生效\(pfRuleCount > 0 ? "（\(pfRuleCount) 条）" : "")" : "系统级防泄露待开启",
                                palette: palette
                            )
                        }
                        .padding(.horizontal, 16)
                        .padding(.vertical, 11)
                        .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.recessedTray))
                        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))

                        if urlRouterActive == false, let onAuthorizeURLRouter {
                            HStack(alignment: .center, spacing: 12) {
                                ZStack {
                                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                                        .fill(palette.warnAmber.opacity(palette.isDark ? 0.18 : 0.12))
                                        .frame(width: 32, height: 32)
                                    Image(systemName: "person.badge.key.fill")
                                        .font(.system(size: 13.5, weight: .semibold))
                                        .foregroundColor(palette.warnAmber)
                                }
                                VStack(alignment: .leading, spacing: 2) {
                                    Text("待系统授权接管登录")
                                        .font(ShieldType.body2Semibold)
                                        .foregroundColor(palette.inkPrimary)
                                    Text("弹窗点「使用 Claude Shield」，其他网页仍在你的默认浏览器打开")
                                        .font(ShieldType.captionRegular)
                                        .foregroundColor(palette.labelColor)
                                        .lineLimit(1)
                                }
                                Spacer(minLength: 8)
                                ShieldPrimaryButton(
                                    title: "一键授权",
                                    icon: "checkmark.shield.fill",
                                    height: 32,
                                    palette: palette,
                                    action: onAuthorizeURLRouter
                                )
                            }
                            .padding(.horizontal, 14)
                            .padding(.vertical, 11)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.amberBannerBg))
                            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(palette.amberBannerBorder, lineWidth: 0.85))
                        }

                        if let pfMessage, !pfActive {
                            ShieldAnnouncementBanner(
                                icon: "info.circle.fill",
                                title: "系统级防泄露未激活",
                                detail: pfMessage,
                                tone: .warn,
                                palette: palette
                            )
                        }
                    }

                    // 2 Primary Launchpad Tiles with smooth hover states
                    HStack(spacing: 14) {
                        CompletionLaunchpadTile(
                            title: "打开 Aegis 浏览器",
                            subtitle: "独立身份访问 claude.ai，零串号风险",
                            useEmblem: true,
                            icon: nil,
                            palette: palette,
                            action: onOpenAegis
                        )
                        if desktopInstalled {
                            CompletionLaunchpadTile(
                                title: "安全启动 Claude 桌面版",
                                subtitle: "自动绑定代理、锁定英文与异常拦截",
                                useEmblem: false,
                                icon: "play.circle.fill",
                                palette: palette,
                                action: onLaunchClaude
                            )
                        }
                    }

                    if !actions.isEmpty {
                        VStack(alignment: .leading, spacing: 10) {
                            Button(action: {
                                withAnimation(ShieldMotion.modalEase) { showDetails.value.toggle() }
                            }) {
                                HStack(spacing: 6) {
                                    Image(systemName: showDetails.value ? "chevron.down" : "chevron.right")
                                        .font(.system(size: 11, weight: .bold))
                                    Text("查看全部 \(actions.count) 项生效明细")
                                        .font(ShieldType.captionSemibold)
                                    Spacer()
                                }
                                .foregroundColor(palette.subtleLabelColor)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)

                            if showDetails.value {
                                VStack(alignment: .leading, spacing: 8) {
                                    ForEach(actions, id: \.self) { item in
                                        HStack(alignment: .top, spacing: 8) {
                                            Image(systemName: "checkmark.circle.fill")
                                                .font(.system(size: 12))
                                                .foregroundColor(palette.safeGreen)
                                                .padding(.top, 2)
                                            Text(item)
                                                .font(ShieldType.captionRegular)
                                                .foregroundColor(palette.labelColor)
                                                .fixedSize(horizontal: false, vertical: true)
                                        }
                                    }
                                }
                                .padding(14)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.recessedTray))
                                .transition(.opacity.combined(with: .scale(scale: 0.98, anchor: .top)))
                            }
                        }
                    }
                }
                .padding(28)
            }
            .clipShape(RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: ShieldRadius.sheet, style: .continuous)
                    .strokeBorder(palette.safeGreen.opacity(palette.isDark ? 0.30 : 0.22), lineWidth: 1)
            )
            .shadow(color: palette.cardShadow, radius: 10, y: 3)

            HStack(spacing: 10) {
                Spacer(minLength: 10)
                ShieldSecondaryButton(title: primaryFinishTitle, icon: "macwindow", palette: palette, action: onPrimaryFinish)
            }
        }
        .shieldBlurCondense(appeared.value, scale: 0.97, blur: 2.5)
        .onAppear { appeared.value = true }
    }

    private func summaryCell(label: String, value: String, mono: Bool) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(label)
                .font(ShieldType.captionMedium)
                .foregroundColor(palette.subtleLabelColor)
            Text(value)
                .font(mono ? ShieldType.monoBody : ShieldType.body2Semibold)
                .foregroundColor(palette.inkPrimary)
                .lineLimit(1)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 13)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private struct CompletionLaunchpadTile: View {
    let title: String
    let subtitle: String
    let useEmblem: Bool
    let icon: String?
    let palette: ShieldPalette
    let action: () -> Void
    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button(action: action) {
            HStack(spacing: 14) {
                if useEmblem {
                    AegisEmblem(size: 38)
                } else if let icon {
                    ZStack {
                        RoundedRectangle(cornerRadius: 11, style: .continuous)
                            .fill(palette.cardSurface)
                            .frame(width: 40, height: 40)
                        RoundedRectangle(cornerRadius: 11, style: .continuous)
                            .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                            .frame(width: 40, height: 40)
                        Image(systemName: icon)
                            .font(.system(size: 19, weight: .semibold))
                            .foregroundColor(palette.safeGreen)
                    }
                }

                VStack(alignment: .leading, spacing: 3) {
                    Text(title)
                        .font(ShieldType.bodyMedium)
                        .foregroundColor(palette.inkPrimary)
                    Text(subtitle)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .lineLimit(1)
                }

                Spacer(minLength: 4)

                Image(systemName: "arrow.up.right")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(hover.value ? palette.inkPrimary : palette.subtleLabelColor)
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 15, style: .continuous).fill(hover.value ? palette.recessedHover : palette.recessedTray))
            .overlay(RoundedRectangle(cornerRadius: 15, style: .continuous).strokeBorder(hover.value ? palette.borderHover : palette.cardBorder, lineWidth: 0.85))
            .contentShape(RoundedRectangle(cornerRadius: 15, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
