import SwiftUI
import ImageIO

// Decode only the selected sheet and retain a single cropped scene.
@MainActor
private enum CityPanorama {
    private static var last: (index: Int, image: CGImage)?
    private static let edges = [
        [0,209,418,627,836,1045,1254],
        [0,209,418,627,836,1045,1254],
        [0,235,470,690,880,1065,1254],
        [0,234,443,651,862,1063,1254],
        [0,234,443,664,861,1061,1254],
        [0,234,448,659,862,1057,1254]
    ]

    static func image(_ index: Int) -> CGImage? {
        if last?.index == index { return last?.image }
        let sheet = index / 12
        let row = (index % 12) / 2
        guard edges.indices.contains(sheet),
              let url = Bundle.main.url(forResource: "city-\(sheet)", withExtension: "heic"),
              let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { return nil }
        let y = edges[sheet][row]
        let rect = CGRect(x: (index % 2) * 627 + 5, y: y + 5,
                          width: 617, height: edges[sheet][row + 1] - y - 10)
        guard let crop = image.cropping(to: rect) else { return nil }
        last = (index, crop)
        return crop
    }
}

extension ShieldPopoverView {
    var compactContent: some View {
        VStack(spacing: 0) {
            compactHero
            VStack(spacing: 0) {
                compactSpace
                spaceTray
                Divider().padding(.top, 10)
                compactApplications
                ShieldPrimaryButton(
                    title: vm.isCheckingLaunch ? "检测中…" : (vm.snapshot.desktopRunning ? "切回 Claude" : "启动 Claude"),
                    icon: vm.snapshot.desktopRunning ? "macwindow.on.rectangle" : "play.fill",
                    isLoading: vm.isCheckingLaunch, isEnabled: true, fullWidth: true,
                    height: 40, palette: palette
                ) { vm.launchClaudeSafe() }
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

    private var compactHero: some View {
        let status = vm.statusPresentation
        let scene = CityScene.resolve(vm.freshPurity?.city)
        let heroPalette = ShieldPalette(isDark: false)
        let color = status.accentColor(in: heroPalette)
        let title = status.tone == .good ? "防护正常" : (status.title.contains("冷却") ? "冷却中" : status.title)
        return ZStack(alignment: .topTrailing) {
            if let image = CityPanorama.image(scene.index) ?? CityPanorama.image(0) {
                Image(decorative: image, scale: 2)
                    .resizable()
                    .frame(width: 366, height: 157)
            }
            LinearGradient(colors: [.white.opacity(0.60), .white.opacity(0.33), .clear],
                           startPoint: .leading, endPoint: .trailing)
            LinearGradient(colors: [.clear, palette.popoverCardSurface], startPoint: .top, endPoint: .bottom)
                .frame(height: 30).frame(maxHeight: .infinity, alignment: .bottom)
            HStack(spacing: 10) {
                Image(systemName: status.tone == .good ? "checkmark.shield.fill" :
                        (status.tone == .info ? "shield.fill" : "exclamationmark.shield.fill"))
                    .font(.system(size: 34)).foregroundColor(color)
                VStack(alignment: .leading, spacing: 3) {
                    Text(title).font(.system(size: 21, weight: .bold))
                        .foregroundColor(heroPalette.inkPrimary)
                        .lineLimit(1).minimumScaleFactor(0.7)
                    Label(scene.title, systemImage: "mappin.circle.fill")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(heroPalette.labelColor).lineLimit(1)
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
                .padding(16)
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
        .menuStyle(.borderlessButton).menuIndicator(.hidden).fixedSize()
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
        let snap = vm.snapshot
        let status = vm.statusPresentation
        let live: (String, ShieldTone) = status.tone == .good ? ("已保护", .good) : (status.badge, status.tone)
        let idle: (String, ShieldTone) = ("未运行", .neutral)
        let risk: (String, ShieldTone) = ("未保护", .danger)
        return HStack(spacing: 0) {
            appIndicator("Claude", "desktopcomputer", snap.desktopUnprotected ? risk : (snap.desktopRunning ? live : idle))
            appIndicator("Claude Code", "terminal", snap.hasUnprotectedCLI ? risk :
                (snap.hasActiveCLI ? (snap.defenses.cli_ready ? live : ("待核验", .warn)) : idle))
            appIndicator("Aegis", "safari", aegisIndicator)
        }
        .frame(height: 82)
    }

    private var aegisIndicator: (String, ShieldTone) {
        guard let app = vm.aegisStatus else { return ("待核验", .neutral) }
        guard app.supported else { return ("不支持", .neutral) }
        guard app.installed else { return ("未安装", .neutral) }
        guard app.running else { return ("未运行", .neutral) }
        let status = vm.statusPresentation
        guard status.tone == .good else { return (status.badge, status.tone) }
        guard app.configured, app.gate_ready, vm.gateStatus?.isOpen == true,
              app.identity.profile_id == vm.profileStore?.activeProfile?.id else { return ("待核验", .warn) }
        return ("已保护", .good)
    }

    private func appIndicator(_ name: String, _ icon: String, _ state: (String, ShieldTone)) -> some View {
        VStack(spacing: 2) {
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
