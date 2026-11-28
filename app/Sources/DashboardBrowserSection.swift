import SwiftUI

// MARK: - Studio Console Section: 隔离浏览器（纯净指纹舱 & OAuth 接管）

extension ShieldDashboardView {
    func browserSectionContent(wide: Bool) -> some View {
        let capsule = vm.browserCapsule
        let activeEngine = capsule?.engines.first(where: { $0.id == capsule?.active_engine })
        let twoEqualCols = [
            GridItem(.flexible(), spacing: 14),
            GridItem(.flexible(), spacing: 14)
        ]

        return VStack(alignment: .leading, spacing: 18) {
            browserHeroCard(capsule: capsule, activeEngine: activeEngine)

            browserEngineListCard(capsule: capsule)

            if let fp = capsule?.fingerprint {
                browserFingerprintCard(fp: fp, profileDir: capsule?.profile_dir ?? "", wide: wide)
            }

            LazyVGrid(columns: wide ? twoEqualCols : [GridItem(.flexible())], spacing: 14) {
                oauthModeCard(mode: capsule?.oauth_browser_mode ?? "capsule")
                gateAndPfQuickCard
            }
        }
    }

    private func browserHeroCard(
        capsule: BrowserCapsuleSnapshotModel?,
        activeEngine: BrowserEngineInfoModel?
    ) -> some View {
        let gateOpen = vm.gateStatus?.isOpen ?? false
        let gatePort = capsule?.gate_port ?? vm.snapshot.proxy_port
        let statusTint: Color = (activeEngine?.installed ?? false) ? safeGreen : warnAmber

        return HStack(spacing: 16) {
            ZStack {
                RoundedRectangle(cornerRadius: 13, style: .continuous)
                    .fill(titaniumAccent.opacity(isDark ? 0.18 : 0.11))
                    .frame(width: 48, height: 48)
                Image(systemName: "safari.fill")
                    .font(.system(size: 22, weight: .semibold))
                    .foregroundColor(titaniumAccent)
            }

            VStack(alignment: .leading, spacing: 5) {
                HStack(spacing: 8) {
                    Text("纯净隔离浏览器舱")
                        .font(.system(size: 18, weight: .bold, design: .rounded))
                        .foregroundColor(inkPrimary)

                    Text(activeEngine?.tier ?? "引擎探测中")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(statusTint)
                        .padding(.horizontal, 9)
                        .padding(.vertical, 3)
                        .background(Capsule().fill(statusTint.opacity(isDark ? 0.18 : 0.10)))
                }

                HStack(spacing: 8) {
                    Text(activeEngine?.name ?? "正在检测本机浏览器引擎…")
                        .font(.system(size: 13, weight: .medium))
                        .foregroundColor(labelColor)
                        .lineLimit(1)

                    Text("·")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundColor(subtleLabelColor)

                    Text(gateOpen ? "0ms 闸门 :\(gatePort)" : "代理端口 :\(gatePort)")
                        .font(.system(size: 12, weight: .semibold, design: .monospaced))
                        .foregroundColor(gateOpen ? safeGreen : labelColor)
                }
            }

            Spacer(minLength: 10)

            Button(action: { vm.launchShieldBrowser() }) {
                HStack(spacing: 6) {
                    if vm.isLaunchingBrowser {
                        ProgressView()
                            .controlSize(.mini)
                            .scaleEffect(0.78)
                    } else {
                        Image(systemName: "arrow.up.right.square.fill")
                            .font(.system(size: 12.5, weight: .semibold))
                    }
                    Text(vm.isLaunchingBrowser ? "启动中..." : "安全打开 Claude 网页")
                        .font(.system(size: 13, weight: .semibold))
                }
                .foregroundColor(palette.primaryCTAForeground)
                .padding(.horizontal, 16)
                .frame(height: 38)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.primaryCTAGradient))
                .shadow(color: cardShadow, radius: 6, y: 2)
            }
            .buttonStyle(SnappyButtonStyle(scale: 0.97))
            .disabled(vm.isLaunchingBrowser)
        }
        .padding(.horizontal, 22)
        .padding(.vertical, 20)
        .background(RoundedRectangle(cornerRadius: 16, style: .continuous).fill(cardSurface))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(palette.cardSpecularBorder, lineWidth: 0.85)
        )
        .shadow(color: cardShadow, radius: 8, y: 2)
    }

    private func browserEngineListCard(capsule: BrowserCapsuleSnapshotModel?) -> some View {
        let engines = capsule?.engines ?? []
        let activeID = capsule?.active_engine ?? ""

        return VStack(alignment: .leading, spacing: 12) {
            HStack {
                HStack(spacing: 7) {
                    Image(systemName: "cpu.fill")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(titaniumAccent)
                    Text("三级浏览器隔离内核")
                        .font(.system(size: 14.5, weight: .bold))
                        .foregroundColor(inkPrimary)
                }

                Spacer()

                Button(action: { vm.selectBrowserEngine("auto") }) {
                    let isAuto = capsule?.configured_engine == "auto"
                    Text(isAuto ? "当前：自动择优" : "恢复自动择优")
                        .font(.system(size: 11.5, weight: .semibold))
                        .foregroundColor(isAuto ? safeGreen : titaniumAccent)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 4)
                        .background(
                            Capsule().fill((isAuto ? safeGreen : titaniumAccent).opacity(isDark ? 0.16 : 0.10))
                        )
                }
                .buttonStyle(SnappyButtonStyle(scale: 0.96))
            }

            VStack(spacing: 10) {
                ForEach(engines) { eng in
                    browserEngineRow(eng, isActive: eng.id == activeID, isConfigured: capsule?.configured_engine == eng.id)
                }
            }
        }
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 15, style: .continuous).fill(cardSurface))
        .overlay(RoundedRectangle(cornerRadius: 15, style: .continuous).strokeBorder(palette.cardSpecularBorder, lineWidth: 0.85))
        .shadow(color: cardShadow, radius: 7, y: 2)
    }

    private func browserEngineRow(
        _ eng: BrowserEngineInfoModel,
        isActive: Bool,
        isConfigured: Bool
    ) -> some View {
        let isHighlighted = isActive || isConfigured
        let statusColor: Color = eng.installed ? (isActive ? safeGreen : labelColor) : warnAmber

        return Button(action: {
            if eng.installed || eng.id == "external_clipboard" {
                vm.selectBrowserEngine(eng.id)
            } else {
                vm.showToast("未检测到 \(eng.name)，请安装至 ~/.local/share/claude-shield/engines/ 或 /Applications")
            }
        }) {
            HStack(alignment: .top, spacing: 12) {
                ZStack {
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .fill((isHighlighted ? safeGreen : titaniumAccent).opacity(isDark ? 0.16 : 0.10))
                        .frame(width: 34, height: 34)
                    Image(systemName: isActive ? "checkmark.shield.fill" : (eng.installed ? "globe" : "arrow.down.circle"))
                        .font(.system(size: 14.5, weight: .semibold))
                        .foregroundColor(isHighlighted ? safeGreen : (eng.installed ? titaniumAccent : labelColor))
                }

                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 7) {
                        Text(eng.name)
                            .font(.system(size: 13.5, weight: .semibold))
                            .foregroundColor(inkPrimary)

                        Text(eng.tier)
                            .font(.system(size: 10.5, weight: .semibold))
                            .foregroundColor(titaniumAccent)
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .background(Capsule().fill(titaniumAccent.opacity(isDark ? 0.16 : 0.10)))

                        if eng.hardware_spoof && eng.id != "external_clipboard" {
                            Text("硬件指纹隔离")
                                .font(.system(size: 10.5, weight: .semibold))
                                .foregroundColor(safeGreen)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(Capsule().fill(safeGreen.opacity(isDark ? 0.16 : 0.09)))
                        }

                        Spacer(minLength: 6)

                        Text(isActive ? "生效中" : (eng.installed ? "已就绪" : "未安装"))
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(statusColor)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 2.5)
                            .background(Capsule().fill(statusColor.opacity(isDark ? 0.16 : 0.10)))
                    }

                    Text(eng.summary)
                        .font(.system(size: 12, weight: .regular))
                        .foregroundColor(labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                        .multilineTextAlignment(.leading)

                    if let bin = eng.binary_path, !bin.isEmpty {
                        Text(bin)
                            .font(.system(size: 11, weight: .regular, design: .monospaced))
                            .foregroundColor(subtleLabelColor)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(isHighlighted ? safeGreen.opacity(isDark ? 0.08 : 0.045) : palette.recessedTray)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(
                        isHighlighted ? safeGreen.opacity(isDark ? 0.35 : 0.25) : cardBorder,
                        lineWidth: isHighlighted ? 1.0 : 0.75
                    )
            )
        }
        .buttonStyle(SnappyButtonStyle(scale: 0.99))
    }

    private func browserFingerprintCard(
        fp: BrowserFingerprintModel,
        profileDir: String,
        wide: Bool
    ) -> some View {
        let cols = Array(repeating: GridItem(.flexible(), spacing: 12), count: wide ? 3 : 2)

        return VStack(alignment: .leading, spacing: 12) {
            HStack {
                HStack(spacing: 7) {
                    Image(systemName: "touchid")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(safeGreen)
                    Text("本机一致确定性指纹")
                        .font(.system(size: 14.5, weight: .bold))
                        .foregroundColor(inkPrimary)
                    Text("#\(fp.seed)")
                        .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                        .foregroundColor(titaniumAccent)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 2)
                        .background(Capsule().fill(titaniumAccent.opacity(isDark ? 0.16 : 0.10)))
                }

                Spacer()

                Button(action: { vm.regenerateBrowserFingerprint() }) {
                    HStack(spacing: 5) {
                        Image(systemName: "arrow.triangle.2.circlepath")
                            .font(.system(size: 11, weight: .semibold))
                        Text("刷新指纹种子")
                            .font(.system(size: 12, weight: .semibold))
                    }
                    .foregroundColor(titaniumAccent)
                    .padding(.horizontal, 11)
                    .padding(.vertical, 5)
                    .background(Capsule().fill(titaniumAccent.opacity(isDark ? 0.16 : 0.10)))
                }
                .buttonStyle(SnappyButtonStyle(scale: 0.96))
            }

            LazyVGrid(columns: cols, spacing: 10) {
                fpMetricCell(label: "系统与架构", value: "\(fp.platform) \(fp.platform_version) · \(fp.arch)")
                fpMetricCell(label: "视口与色深", value: "\(fp.screen_width)×\(fp.screen_height) · \(fp.color_depth)bit")
                fpMetricCell(label: "逻辑核心", value: "\(fp.hardware_concurrency) Cores")
                fpMetricCell(label: "时区锁定", value: fp.timezone)
                fpMetricCell(label: "语言头", value: fp.accept_lang)
                fpMetricCell(label: "WebRTC 策略", value: fp.webrtc_policy)
            }

            if !profileDir.isEmpty {
                HStack(spacing: 6) {
                    Image(systemName: "folder.fill")
                        .font(.system(size: 11))
                        .foregroundColor(subtleLabelColor)
                    Text("独立隔离仓：\(profileDir)")
                        .font(.system(size: 11, weight: .regular, design: .monospaced))
                        .foregroundColor(subtleLabelColor)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            }
        }
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 15, style: .continuous).fill(cardSurface))
        .overlay(RoundedRectangle(cornerRadius: 15, style: .continuous).strokeBorder(palette.cardSpecularBorder, lineWidth: 0.85))
        .shadow(color: cardShadow, radius: 7, y: 2)
    }

    private func fpMetricCell(label: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(label)
                .font(.system(size: 11, weight: .medium))
                .foregroundColor(subtleLabelColor)
            Text(value)
                .font(.system(size: 12.5, weight: .semibold, design: .monospaced))
                .foregroundColor(inkPrimary)
                .lineLimit(1)
                .minimumScaleFactor(0.85)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.recessedTray))
    }

    private func oauthModeCard(mode: String) -> some View {
        let isCapsule = mode == "capsule"
        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 7) {
                Image(systemName: "lock.shield.fill")
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundColor(safeGreen)
                Text("OAuth 授权接管模式")
                    .font(.system(size: 14, weight: .bold))
                    .foregroundColor(inkPrimary)
            }

            Text("拦截 Claude Code CLI 的系统浏览器跳转，杜绝误用日常 Safari/Chrome 导致风控关联。")
                .font(.system(size: 12, weight: .regular))
                .foregroundColor(labelColor)
                .fixedSize(horizontal: false, vertical: true)

            HStack(spacing: 8) {
                oauthModePill(
                    title: "纯净舱自动打开",
                    selected: isCapsule
                ) {
                    vm.setOAuthBrowserMode("capsule")
                }

                oauthModePill(
                    title: "仅复制链接（AdsPower）",
                    selected: !isCapsule
                ) {
                    vm.setOAuthBrowserMode("clipboard")
                }
            }
        }
        .padding(18)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 15, style: .continuous).fill(cardSurface))
        .overlay(RoundedRectangle(cornerRadius: 15, style: .continuous).strokeBorder(palette.cardSpecularBorder, lineWidth: 0.85))
        .shadow(color: cardShadow, radius: 7, y: 2)
    }

    private func oauthModePill(title: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 12, weight: selected ? .semibold : .medium))
                .foregroundColor(selected ? palette.primaryCTAForeground : inkPrimary.opacity(0.78))
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                .frame(maxWidth: .infinity)
                .background(
                    RoundedRectangle(cornerRadius: 9, style: .continuous).fill(
                        selected ? AnyShapeStyle(palette.primaryCTAGradient) : AnyShapeStyle(palette.recessedTray)
                    )
                )
        }
        .buttonStyle(SnappyButtonStyle(scale: 0.97))
    }

    private var gateAndPfQuickCard: some View {
        let gate = vm.gateStatus
        let pf = vm.pfStatus
        let gateRunning = gate?.running ?? false
        let gateOpen = gate?.isOpen ?? false
        let pfActive = pf?.active ?? false

        return VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 7) {
                Image(systemName: "bolt.horizontal.circle.fill")
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundColor(gateOpen ? safeGreen : warnAmber)
                Text("0ms 安全闸门 & 内核护盾")
                    .font(.system(size: 14, weight: .bold))
                    .foregroundColor(inkPrimary)
                Spacer()
                Text(gate?.modeDisplayText ?? "未启动")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(gateOpen ? safeGreen : warnAmber)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 2.5)
                    .background(Capsule().fill((gateOpen ? safeGreen : warnAmber).opacity(isDark ? 0.16 : 0.10)))
            }

            Text(
                gateRunning
                    ? "活跃隧道 \(gate?.active_tunnels ?? 0) · 放行 \(gate?.total_allowed ?? 0) · 已拦遥测 \(gate?.blocked_telemetry ?? 0) · PF \(pfActive ? "已激活" : "未启")"
                    : "隔离浏览器启动时将自动拉起 0ms 本地安全闸门，休眠或 IP 漂移瞬间 0ms 物理断流。"
            )
            .font(.system(size: 12, weight: .regular))
            .foregroundColor(labelColor)
            .fixedSize(horizontal: false, vertical: true)

            HStack(spacing: 8) {
                Button(action: {
                    if gateOpen {
                        vm.controlGateDaemon(action: "pause", reason: "manual_pause", toast: "0ms 安全闸门已手动阻断")
                    } else {
                        vm.controlGateDaemon(action: "open", reason: nil, toast: "0ms 安全闸门已恢复放行")
                    }
                }) {
                    Text(gateOpen ? "手动阻断闸门" : "放行 / 启动闸门")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(gateOpen ? dangerRed : safeGreen)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .frame(maxWidth: .infinity)
                        .background(
                            RoundedRectangle(cornerRadius: 9, style: .continuous)
                                .fill((gateOpen ? dangerRed : safeGreen).opacity(isDark ? 0.16 : 0.10))
                        )
                }
                .buttonStyle(SnappyButtonStyle(scale: 0.97))

                Button(action: { vm.togglePfGuard(enable: !pfActive) }) {
                    HStack(spacing: 5) {
                        if vm.isTogglingPf {
                            ProgressView().controlSize(.mini).scaleEffect(0.75)
                        }
                        Text(pfActive ? "关闭 PF 护盾" : "开启 PF 护盾")
                            .font(.system(size: 12, weight: .semibold))
                    }
                    .foregroundColor(pfActive ? warnAmber : titaniumAccent)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 7)
                    .frame(maxWidth: .infinity)
                    .background(
                        RoundedRectangle(cornerRadius: 9, style: .continuous)
                            .fill((pfActive ? warnAmber : titaniumAccent).opacity(isDark ? 0.16 : 0.10))
                    )
                }
                .buttonStyle(SnappyButtonStyle(scale: 0.97))
                .disabled(vm.isTogglingPf)
            }
        }
        .padding(18)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 15, style: .continuous).fill(cardSurface))
        .overlay(RoundedRectangle(cornerRadius: 15, style: .continuous).strokeBorder(palette.cardSpecularBorder, lineWidth: 0.85))
        .shadow(color: cardShadow, radius: 7, y: 2)
    }
}
