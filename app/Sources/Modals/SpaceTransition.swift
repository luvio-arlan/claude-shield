import Cocoa
import SwiftUI

// MARK: - 身份空间 entry: ONE calm transition instead of a burst of alerts
//
// Every way into a space (console card, sidebar menu, Dock launcher, Aegis toolbar) lands here.
// The Rust transaction (core/src/space_switch.rs) pauses the gate, closes the old space's apps,
// selects the bound node and verifies the new exit; if that fails it returns to the previous
// space by itself. While it runs, the radar's breach handling and toasts stay quiet
// (`ShieldViewModel.spaceTransitionActive`) — the gate is paused, so nothing can leak meanwhile.

@MainActor
final class SpaceTransition: ObservableObject {
    static let shared = SpaceTransition()

    enum Phase: Equatable { case idle, entering, verifying, returning, succeeded, failed }
    enum Then: String { case none, desktop, aegis }

    @Published private(set) var phase: Phase = .idle
    @Published private(set) var target: IdentityProfileModel?
    @Published private(set) var fromName = ""
    @Published private(set) var detail = ""
    /// Unix seconds each space last passed the three-point check.
    @Published private(set) var verifiedAt: [String: Int64] = [:]
    @Published private(set) var isMeasuring = false

    private var fromExpectedIP = ""
    private weak var vm: ShieldViewModel?
    private var hud: NSPanel?
    private var hudHost: NSHostingView<SpaceTransitionHUD>?
    private var hideTask: Task<Void, Never>?
    private var quietTransitionCount = 0
    private var transitionGeneration: UInt64 = 0
    private var isFetchingProfiles = false
    private var isAwaitingRecovery = false
    private var recoveryTask: Task<Void, Never>?
    private var pendingMeasure: (port: Int, group: String?, node: String?, editingID: String?, completion: (SpaceExitMeasurementModel?) -> Void)?

    var isBusy: Bool { [.entering, .verifying, .returning].contains(phase) }

    private func beginQuietTransition() {
        quietTransitionCount += 1
        vm?.spaceTransitionActive = true
    }

    private func endQuietTransition() {
        quietTransitionCount = max(0, quietTransitionCount - 1)
        vm?.spaceTransitionActive = quietTransitionCount > 0
    }

    /// Reference-counted quiet window for sibling workflows (e.g. Space Purify) so overlapping
    /// transitions never clear each other's suppression flag early.
    func beginExternalQuietTransition() {
        beginQuietTransition()
    }

    func endExternalQuietTransition() {
        endQuietTransition()
    }

    func attach(vm: ShieldViewModel) {
        self.vm = vm
        reloadVerifiedTimes()
        recoverInterruptedSwitch()
    }

    func reloadVerifiedTimes() {
        Task.detached(priority: .utility) {
            let m = CoreWorkerClient.shared.spaceVerifiedTimes() ?? [:]
            await MainActor.run { SpaceTransition.shared.verifiedAt = m }
        }
    }

    func enter(id: String, then: Then = .none) {
        guard !isBusy, !isMeasuring, !isFetchingProfiles, !isAwaitingRecovery, let vm else { return }
        if let recovery = recoveryTask {
            isAwaitingRecovery = true
            Task { @MainActor in
                await recovery.value
                self.recoveryTask = nil
                self.isAwaitingRecovery = false
                self.enter(id: id, then: then)
            }
            return
        }
        guard let store = vm.profileStore else {
            isFetchingProfiles = true
            Task.detached(priority: .userInitiated) {
                let fetched = CoreWorkerClient.shared.fetchProfiles()
                await MainActor.run {
                    SpaceTransition.shared.isFetchingProfiles = false
                    guard let fetched else {
                        vm.showToast("没有找到这个身份空间，它可能已被删除")
                        return
                    }
                    vm.profileStore = fetched
                    SpaceTransition.shared.enter(id: id, then: then)
                }
            }
            return
        }
        guard let space = store.profiles.first(where: { $0.id == id }) else {
            vm.showToast("没有找到这个身份空间，它可能已被删除")
            return
        }
        if space.id == store.active_profile_id {
            launch(then, verified: false)
            return
        }
        hideTask?.cancel()
        transitionGeneration &+= 1
        target = space
        fromName = store.activeProfile?.name ?? ""
        fromExpectedIP = store.activeProfile?.expected_ip ?? ""
        detail = "暂停 Claude 访问，关闭「\(fromName)」里的 Claude 和 Aegis"
        phase = .entering
        beginQuietTransition()
        showHUD()

        Task.detached(priority: .userInitiated) {
            let begun = CoreWorkerClient.shared.beginSpaceSwitch(id: id)
            await MainActor.run { SpaceTransition.shared.afterBegin(begun, then: then) }
        }
    }

    private func afterBegin(_ r: SpaceSwitchOutcomeModel?, then: Then) {
        guard let r else {
            // The reply was lost, but the core may already have paused the gate and written its
            // marker: roll back now instead of leaving Claude paused until the next launch.
            phase = .returning
            detail = "没能确认切换状态，正在回到「\(fromName)」"
            updateHUDLayout()
            Task.detached(priority: .userInitiated) {
                let back = CoreWorkerClient.shared.spaceSwitchInflight() != nil ? CoreWorkerClient.shared.rollbackSpaceSwitch() : nil
                await MainActor.run {
                    SpaceTransition.shared.finish(ok: false, message: "没能开始切换。\(back?.message ?? "请稍后再试")", store: back?.store)
                }
            }
            return
        }
        guard r.ok else {
            finish(ok: false, message: r.message, store: r.store)
            return
        }
        vm?.profileStore = r.store
        if r.stage == "verified" { // already active
            finish(ok: true, message: r.message, store: r.store, thenLaunch: (then, false))
            return
        }
        phase = .verifying
        let sameExit = !fromExpectedIP.isEmpty && fromExpectedIP != "未配置" && fromExpectedIP == target?.expected_ip
        if sameExit {
            detail = "共用出口 \(fromExpectedIP)，正在复核出口并切入独立容器"
        } else {
            detail = target?.mihomo_node.map { "已切到节点「\($0)」，正在核验出口 \(target?.expected_ip ?? "")" }
                ?? "正在核验出口 \(target?.expected_ip ?? "")"
        }
        updateHUDLayout()
        Task.detached(priority: .userInitiated) {
            let v = CoreWorkerClient.shared.verifySpaceSwitch()
            await MainActor.run { SpaceTransition.shared.afterVerify(v, then: then) }
        }
    }

    private func afterVerify(_ v: SpaceSwitchOutcomeModel?, then: Then) {
        if let v, v.ok, v.stage == "verified", v.store.active_profile_id == target?.id {
            finish(ok: true, message: v.message, store: v.store, thenLaunch: (then, true))
            return
        }
        let expected = v?.expected_ip ?? target?.expected_ip ?? ""
        let why: String
        if let seen = v?.observed_ip, !seen.isEmpty, seen != expected {
            why = "检测到的出口是 \(seen)，不是这个空间的 \(expected)"
        } else {
            why = "这个空间的出口 \(expected) 没有连通"
        }
        phase = .returning
        detail = "\(why)。正在自动回到「\(fromName)」"
        updateHUDLayout()
        Task.detached(priority: .userInitiated) {
            let back = CoreWorkerClient.shared.rollbackSpaceSwitch()
            await MainActor.run {
                let t = SpaceTransition.shared
                t.finish(ok: false, message: "没能进入「\(t.target?.name ?? "")」：\(why)。\(back?.message ?? "已保持断开，恢复后自动放行")", store: back?.store)
            }
        }
    }

    private func finish(ok: Bool, message: String, store: ProfileStoreModel?, thenLaunch: (Then, Bool)? = nil) {
        if let store { vm?.profileStore = store }
        let gen = transitionGeneration
        phase = ok ? .succeeded : .failed
        detail = message
        updateHUDLayout()
        let sameExit = !fromExpectedIP.isEmpty && fromExpectedIP != "未配置" && fromExpectedIP == target?.expected_ip
        if ok && !sameExit { vm?.purity = nil }
        var finished = false
        let complete = { @MainActor in
            guard !finished else { return }
            finished = true
            self.endQuietTransition()
            guard self.transitionGeneration == gen else { return }
            if let (thenAction, verified) = thenLaunch {
                self.launch(thenAction, verified: verified)
            }
            self.vm?.refresh(force: true, mode: .full, resetPool: true)
            if ok { self.vm?.refreshPurity(silent: true) }
            self.reloadVerifiedTimes()
            if ok {
                self.hideTask = Task { @MainActor in
                    try? await Task.sleep(nanoseconds: 1_600_000_000)
                    guard !Task.isCancelled, SpaceTransition.shared.transitionGeneration == gen else { return }
                    SpaceTransition.shared.dismiss()
                }
            }
        }
        if let monitor = vm?.mihomoMonitor {
            monitor.adoptCurrentRoute { Task { @MainActor in complete() } }
        } else {
            complete()
        }
    }

    /// Measure the exit a new space would get (core/src/space_exit.rs). Probing a node on the
    /// shared port pauses the gate for a few seconds, so the radar stays quiet meanwhile.
    /// If another probe is already running, coalesce to the latest requested target cleanly.
    func measure(port: Int, group: String?, node: String?, editingID: String?, completion: @escaping (SpaceExitMeasurementModel?) -> Void) {
        guard !isBusy else {
            completion(nil)
            return
        }
        if isMeasuring {
            pendingMeasure?.completion(nil)
            pendingMeasure = (port, group, node, editingID, completion)
            return
        }
        isMeasuring = true
        let routes = node != nil
        if routes { beginQuietTransition() }
        Task.detached(priority: .userInitiated) {
            let m = CoreWorkerClient.shared.measureSpaceExit(port: port, group: group, node: node, editingID: editingID)
            await MainActor.run {
                let t = SpaceTransition.shared
                t.isMeasuring = false
                if routes {
                    t.endQuietTransition()
                    if t.pendingMeasure == nil {
                        t.vm?.refresh(force: true, mode: .full, resetPool: true)
                    }
                }
                completion(m)
                if let queued = t.pendingMeasure {
                    t.pendingMeasure = nil
                    t.measure(
                        port: queued.port,
                        group: queued.group,
                        node: queued.node,
                        editingID: queued.editingID,
                        completion: queued.completion
                    )
                }
            }
        }
    }

    func openSettings() {
        NSApp.activate(ignoringOtherApps: true)
        vm?.openDashboard(section: .spaces)
    }

    func dismiss() {
        hideTask?.cancel()
        hideTask = nil
        hud?.orderOut(nil)
        hud?.contentView = nil
        hud?.close()
        hud = nil
        hudHost = nil
        if !isBusy { phase = .idle }
    }

    /// `verified`: the transaction itself just passed the three-point check; otherwise Desktop
    /// goes through the normal launch guard (never skip the gate on a stale verification).
    private func launch(_ then: Then, verified: Bool) {
        switch then {
        case .none: break
        case .desktop where !verified: vm?.launchClaudeSafe()
        case .desktop: vm?.executeDesktopLaunch(verifiedIP: vm?.profileStore?.activeProfile?.expected_ip)
        case .aegis: vm?.openAegis()
        }
    }

    /// App quit or crashed mid-switch: return to the space we came from (fail closed meanwhile).
    private func recoverInterruptedSwitch() {
        recoveryTask = Task.detached(priority: .utility) {
            defer { Task { @MainActor in SpaceTransition.shared.recoveryTask = nil } }
            guard CoreWorkerClient.shared.spaceSwitchInflight() != nil else { return }
            await MainActor.run { SpaceTransition.shared.beginQuietTransition() }
            let back = CoreWorkerClient.shared.rollbackSpaceSwitch()
            await MainActor.run {
                let t = SpaceTransition.shared
                t.endQuietTransition()
                if let store = back?.store { t.vm?.profileStore = store }
                if let msg = back?.message { t.vm?.showToast("上次切换身份空间被中断。\(msg)") }
                t.vm?.refresh(force: true, mode: .full, resetPool: true)
            }
        }
    }

    // MARK: HUD

    private func showHUD() {
        if let hud {
            updateHUDLayout()
            hud.orderFrontRegardless()
            return
        }
        let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 400, height: 250), styleMask: [.nonactivatingPanel, .borderless], backing: .buffered, defer: false)
        panel.isFloatingPanel = true
        panel.level = .floating
        panel.backgroundColor = .clear
        panel.isOpaque = false
        panel.hasShadow = true
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        let useNativeGlass = ShieldGlassPanelHost.supportsNativePanelGlass
        let host = NSHostingView(rootView: SpaceTransitionHUD(transition: self, usesNativeGlass: useNativeGlass))
        host.frame = panel.contentRect(forFrameRect: panel.frame)
        ShieldGlassPanelHost.install(hostingView: host, in: panel, cornerRadius: 20)
        if let screen = NSScreen.main?.visibleFrame {
            panel.setFrameOrigin(NSPoint(x: screen.midX - 200, y: screen.midY - 60))
        }
        hud = panel
        hudHost = host
        updateHUDLayout()
        panel.orderFrontRegardless()
    }

    private func updateHUDLayout() {
        guard let hud, let hudHost else { return }
        hudHost.frame = NSRect(x: 0, y: 0, width: 400, height: 10)
        hudHost.layoutSubtreeIfNeeded()
        let h = max(250, ceil(hudHost.fittingSize.height))
        let oldFrame = hud.frame
        let newSize = NSSize(width: 400, height: h)
        if abs(oldFrame.height - h) >= 1 {
            let midY = oldFrame.midY
            hud.setContentSize(newSize)
            hud.contentView?.frame = NSRect(origin: .zero, size: newSize)
            hud.setFrameOrigin(NSPoint(x: oldFrame.origin.x, y: midY - h * 0.5))
        }
        hudHost.frame = NSRect(origin: .zero, size: newSize)
    }
}

// MARK: - Space glyph (HUD, console cards, generated Dock icons)

struct SpaceGlyph: View {
    let colorToken: String
    let name: String
    let isPrimary: Bool
    var size: CGFloat = 56

    private static let spark: NSImage? = Bundle.main.url(forResource: "claude-spark-template", withExtension: "png").flatMap { NSImage(contentsOf: $0) }

    var body: some View {
        let base = ShieldPalette(isDark: false).profileColor(colorToken)
        let initial = String(name.trimmingCharacters(in: .whitespaces).prefix(1))
        ZStack {
            RoundedRectangle(cornerRadius: size * 0.235, style: .continuous)
                .fill(LinearGradient(colors: [base.opacity(0.84), base], startPoint: .topLeading, endPoint: .bottomTrailing))
                .overlay(
                    RoundedRectangle(cornerRadius: size * 0.235, style: .continuous)
                        .strokeBorder(Color.white.opacity(0.22), lineWidth: max(0.75, size * 0.018))
                )
            if let spark = Self.spark {
                Image(nsImage: spark).renderingMode(.template).resizable().scaledToFit()
                    .foregroundColor(.white).frame(width: size * 0.5, height: size * 0.5)
            } else {
                Image(systemName: "sparkle").font(.system(size: size * 0.42, weight: .semibold)).foregroundColor(.white)
            }
            if !isPrimary && !initial.isEmpty {
                Text(initial)
                    .font(.system(size: size * 0.2, weight: .bold, design: .rounded))
                    .foregroundColor(base)
                    .frame(width: size * 0.36, height: size * 0.36)
                    .background(Circle().fill(Color.white))
                    .overlay(Circle().strokeBorder(base.opacity(0.35), lineWidth: max(1, size * 0.02)))
                    .offset(x: size * 0.25, y: size * 0.25)
            } else if isPrimary {
                Image(systemName: "checkmark.shield.fill")
                    .font(.system(size: size * 0.2, weight: .bold))
                    .foregroundColor(.white)
                    .offset(x: size * 0.26, y: size * 0.26)
            }
        }
        .frame(width: size, height: size)
    }
}

struct SpaceTransitionHUD: View {
    @ObservedObject var transition: SpaceTransition
    var usesNativeGlass: Bool = false
    @ObservedObject private var glass = ShieldGlassAppearance.shared
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    var body: some View {
        let palette = glass.palette(isDark: colorScheme == .dark, reduceTransparency: reduceTransparency)
        let t = transition.target
        VStack(spacing: 14) {
            SpaceGlyph(colorToken: t?.color ?? "jade", name: t?.name ?? "", isPrimary: t?.is_primary ?? false, size: 58)
            VStack(spacing: 5) {
                Text(title).font(.system(size: 16, weight: .semibold)).foregroundColor(palette.inkPrimary)
                Text(transition.detail)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundColor(palette.labelColor)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            }
            steps(palette)
            if transition.phase == .failed {
                HStack(spacing: 10) {
                    ShieldSecondaryButton(title: "检查这个空间", tone: .neutral, height: 30, palette: palette) {
                        transition.dismiss()
                        transition.openSettings()
                    }
                    ShieldPrimaryButton(title: "知道了", icon: nil, isLoading: false, height: 30, palette: palette) { transition.dismiss() }
                }
            }
        }
        .padding(22)
        .frame(width: 400)
        .background(
            ShieldGlassSurfaceBackground(
                role: .hud,
                palette: palette,
                usesNativePanelGlass: usesNativeGlass
            )
            .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
        )
        .overlay(RoundedRectangle(cornerRadius: 20, style: .continuous).strokeBorder(palette.cardSpecularBorder, lineWidth: 0.8))
        .animation(ShieldMotion.modalEase, value: transition.phase)
    }

    private var title: String {
        let name = transition.target?.name ?? ""
        switch transition.phase {
        case .entering, .verifying: return "正在进入「\(name)」"
        case .returning: return "正在回到「\(transition.fromName)」"
        case .succeeded: return "已进入「\(name)」"
        case .failed: return "没能进入「\(name)」"
        case .idle: return ""
        }
    }

    private func steps(_ palette: ShieldPalette) -> some View {
        let p = transition.phase
        let items: [(String, Bool, Bool)] = [
            ("暂停访问", p != .entering, p == .entering),
            ("切换节点", [.verifying, .returning, .succeeded, .failed].contains(p), false),
            ("核验出口", p == .succeeded, p == .verifying || p == .returning),
        ]
        return HStack(spacing: 14) {
            ForEach(items, id: \.0) { label, done, active in
                HStack(spacing: 5) {
                    if active {
                        ProgressView().controlSize(.mini)
                    } else {
                        Image(systemName: done ? "checkmark.circle.fill" : (p == .failed && label == "核验出口" ? "xmark.circle.fill" : "circle"))
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(done ? palette.safeGreen : (p == .failed && label == "核验出口" ? palette.warnAmber : palette.subtleLabelColor))
                    }
                    Text(label).font(.system(size: 11.5, weight: .semibold)).foregroundColor(palette.labelColor)
                }
            }
        }
    }
}
