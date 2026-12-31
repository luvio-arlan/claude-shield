import SwiftUI

extension ShieldPopoverView {
    var compactContent: some View {
        VStack(spacing: 0) {
            compactHero
            VStack(spacing: 0) {
                compactSpace
                spaceTray
                Divider().padding(.top, 10)
                compactApplications
                compactPrimaryAction
                Divider().padding(.top, 11)
                compactActions
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 9)
            .background(RoundedRectangle(cornerRadius: 19).fill(isDark || reduceTransparency ? palette.popoverCardSurface : titaniumAccent.opacity(0.09)))
            .padding(.top, -10)
        }
        .frame(width: 366)
        .fixedSize(horizontal: false, vertical: true)
        .background(ShieldGlassSurfaceBackground(role: .popover, palette: palette,
                    accentGlow: palette.topAtmosphereGlow(isSafe: vm.showsSafe), glowHeight: 240).ignoresSafeArea())
        .overlay(alignment: .bottom) {
            if let toast = vm.toastMessage {
                ShieldToastBanner(message: toast, tone: ShieldToastBanner.toastTone(for: toast), palette: palette)
                    .padding(12)
            }
        }
    }

    @ViewBuilder private var compactPrimaryAction: some View {
        if vm.snapshot.unprotectedProcessName != nil {
            ShieldPrimaryButton(title: "查看处理方法", icon: "exclamationmark.shield",
                                fullWidth: true, height: 40, palette: palette) {
                vm.openDashboard(section: .radar, isFirstRun: false)
            }
        } else if vm.canManualVerifyGate {
            ShieldPrimaryButton(title: vm.manualVerificationTitle,
                                icon: "arrow.triangle.2.circlepath", isLoading: vm.liveExit.manualCheckPending,
                                isEnabled: !vm.liveExit.adoptPending, fullWidth: true, height: 40, palette: palette) {
                vm.verifyAndReopenGateNow()
            }
        } else if !vm.exitReady && !vm.snapshot.desktopRunning {
            ShieldPrimaryButton(title: "查看线路状态", icon: "network", fullWidth: true,
                                height: 40, palette: palette) {
                vm.openDashboard(section: .radar, isFirstRun: false)
            }
        } else {
            ShieldPrimaryButton(
                title: vm.isCheckingLaunch ? "检测中…" : (vm.snapshot.desktopRunning ? "切回 Claude" : "启动 Claude"),
                icon: vm.snapshot.desktopRunning ? "macwindow.on.rectangle" : "play.fill",
                isLoading: vm.isCheckingLaunch, isEnabled: true, fullWidth: true,
                height: 40, palette: palette
            ) { vm.launchClaudeSafe() }
        }
    }

    private func compactHint(scene: CityScene) -> (String, String) {
        if let name = vm.snapshot.unprotectedProcessName { return ("exclamationmark.circle.fill", name + " 未受保护") }
        if vm.gateStatus?.mode == "paused" {
            return ("pause.circle.fill", vm.canManualVerifyGate ? "核验出口后可恢复连接" : "等待当前操作完成")
        }
        if vm.canManualVerifyGate { return ("lock.fill", "通过核验后才能恢复连接") }
        if !vm.hasCurrentRoute { return ("network", "等待当前线路核验") }
        if vm.pfStatus?.needsReactivation == true { return ("exclamationmark.triangle", "请重新激活系统防火墙") }
        return ("mappin.and.ellipse", vm.freshPurity?.city == nil
            ? (vm.snapshot.claude_edge.locationLabel ?? "出口位置待核验") : scene.title)
    }

    private var compactHero: some View {
        let status = vm.statusPresentation
        let scene = CityScene.resolve(vm.freshPurity?.city)
        let hint = compactHint(scene: scene)
        let heroPalette = ShieldPalette(isDark: false)
        let color = status.accentColor(in: heroPalette)
        let title = status.tone == .good ? "防护正常" : (status.title.contains("冷却") ? "冷却中" : status.title)
        return ZStack(alignment: .topTrailing) {
            if let image = CityPanorama.image(scene.index) ?? CityPanorama.image(0) {
                Image(decorative: image, scale: 2)
                    .resizable().interpolation(.high)
                    .frame(width: 366, height: 157)
            }
            LinearGradient(colors: [.white.opacity(0.36), .white.opacity(0.14), .clear],
                           startPoint: .topLeading, endPoint: .center)
            LinearGradient(colors: [.clear, palette.popoverCardSurface], startPoint: .top, endPoint: .bottom)
                .frame(height: 24).frame(maxHeight: .infinity, alignment: .bottom)
            HStack(spacing: 10) {
                Image(systemName: status.tone == .good ? "checkmark.shield.fill" :
                        (status.tone == .info ? "shield.fill" : "exclamationmark.shield.fill"))
                    .font(.system(size: 34)).foregroundColor(color)
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).font(.system(size: 21, weight: .bold))
                        .foregroundColor(heroPalette.inkPrimary)
                        .lineLimit(1).minimumScaleFactor(0.7)
                    HStack(spacing: 5) {
                        Image(systemName: hint.0).foregroundColor(color)
                        Text(hint.1).minimumScaleFactor(0.88)
                    }
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(heroPalette.inkPrimary.opacity(0.8)).lineLimit(1)
                }
                Spacer(minLength: 0)
            }
            .padding(.leading, 28).padding(.trailing, 60).padding(.bottom, 31)
            .frame(height: 157)
            compactMenu
                .frame(width: 32, height: 24)
                .background(Capsule().fill(.white.opacity(0.66)))
                .overlay(alignment: .topTrailing) {
                    if vm.availableUpdate != nil || !vm.visibleUsageFindings.isEmpty {
                        Circle().fill(warnAmber).frame(width: 7, height: 7)
                    }
                }
                .padding(.top, 20).padding(.trailing, 16)
        }
        .frame(width: 366, height: 157)
        .background(Color.white)
        .clipped()
    }

    private var compactMenu: some View {
        Menu {
            Button("切换到标准版") {
                showSpaceSwitcher.value = false
                standardPopover = true
            }
            Button("网络体检") { vm.openDashboard(section: .purity, isFirstRun: false) }
            Button("复制诊断信息") { vm.copyDiagnostics() }
            if !vm.visibleUsageFindings.isEmpty {
                Button("查看用量提醒") {
                    vm.selectedTab = .radar
                    standardPopover = true
                }
            }
            if vm.availableUpdate != nil {
                Button("查看更新") { standardPopover = true }
            }
            if vm.snapshot.anyClaudeRunning {
                Divider()
                Button("急停 Claude", role: .destructive) { vm.emergencyKillClaude(includeCLI: true) }
            }
        } label: {
            Image(systemName: "ellipsis")
        }
        .menuStyle(.borderlessButton).menuIndicator(.hidden).frame(width: 32, height: 24).contentShape(Capsule())
        .accessibilityLabel("更多操作")
    }

    private var compactSpace: some View {
        Button {
            if let store = vm.profileStore, store.profiles.count > 1, store.activeProfile != nil {
                showSpaceSwitcher.value.toggle()
            } else {
                vm.openDashboard(section: .spaces, isFirstRun: false)
            }
        } label: {
            HStack(spacing: 9) {
                Image(systemName: "square.3.layers.3d").foregroundColor(titaniumAccent).font(.system(size: 17))
                Text("身份空间").foregroundColor(labelColor).fixedSize()
                Spacer(minLength: 6)
                Text(vm.profileStore?.activeProfile?.name ?? "管理").lineLimit(1)
                Image(systemName: "chevron.up.chevron.down").foregroundColor(labelColor).font(ShieldType.caption2Semibold)
            }
            .font(.system(size: 14, weight: .semibold))
            .foregroundColor(inkPrimary).padding(.horizontal, 14).frame(height: 44)
            .background(RoundedRectangle(cornerRadius: 12).fill(cardSurface))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(cardBorder))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .disabled(vm.isMutatingProfile)
    }

    private var compactApplications: some View {
        let ready = vm.showsSafe && vm.statusPresentation.tone == .good
        return HStack(spacing: 0) {
            appIndicator("Claude", "desktopcomputer", .desktop(vm.snapshot, networkReady: ready))
            appIndicator("Claude Code", "terminal", .code(vm.snapshot, networkReady: ready))
            appIndicator("Aegis", "safari", .aegis(vm.aegisStatus, networkReady: ready,
                         profileID: vm.profileStore?.activeProfile?.id, gatePort: vm.gateStatus?.gate_port))
        }
        .frame(height: 82)
    }

    private func appIndicator(_ name: String, _ icon: String, _ protection: ApplicationProtection) -> some View {
        let state: (String, ShieldTone)
        switch protection {
        case .ready: state = ("防护就绪", .good)
        case .protecting: state = ("防护中", .good)
        case .unprotected: state = ("未保护", .danger)
        case .pending: state = ("待核验", .info)
        case .needsSetup: state = ("待配置", .warn)
        case .unavailable: state = ("未安装", .neutral)
        case .unsupported: state = ("不支持", .neutral)
        case .network:
            // A process-specific warning belongs only to the affected application.
            if vm.snapshot.desktopUnprotected || vm.snapshot.hasUnprotectedCLI {
                state = ("待核验", .neutral)
            } else {
                state = (vm.statusPresentation.badge, vm.statusPresentation.tone)
            }
        }
        return VStack(spacing: 2) {
            Image(systemName: icon).font(.system(size: 19, weight: .medium)).frame(height: 22)
            Text(name).font(ShieldType.captionSemibold).foregroundColor(labelColor)
            Text(state.0).font(ShieldType.caption2Medium)
        }
        .foregroundColor(palette.color(for: state.1))
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .combine)
    }

    private var compactActions: some View {
        HStack(spacing: 0) {
            Button { vm.openAegis(url: "https://claude.ai/") } label: {
                Label(vm.isOpeningAegis ? "打开中" : "Aegis", systemImage: "safari").frame(maxWidth: .infinity)
            }.disabled(vm.isOpeningAegis)
            Divider().frame(height: 20)
            Button { vm.refresh(force: true, mode: .full, userInitiated: true) } label: {
                Label(vm.isRefreshing ? "检测中" : "重新检测", systemImage: "arrow.clockwise").frame(maxWidth: .infinity)
            }.disabled(vm.isRefreshing)
            Divider().frame(height: 20)
            Button { vm.openDashboard(section: .radar, isFirstRun: false) } label: {
                Label("控制台", systemImage: "macwindow").frame(maxWidth: .infinity)
            }
        }
        .buttonStyle(ShieldTonalPressStyle())
        .font(.system(size: 13, weight: .semibold)).foregroundColor(labelColor)
        .frame(height: 40)
    }
}
