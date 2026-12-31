import Cocoa
import Combine

// MARK: - Aegis app lifecycle: windows · URL inbox (kqueue) · sleep/wake · session

@MainActor
final class AegisAppDelegate: NSObject, NSApplicationDelegate {
    let guardian = AegisGuard()
    private(set) var controllers: [AegisWindowController] = []
    private var inboxSource: DispatchSourceFileSystemObject?
    private var workspaceObservers: [NSObjectProtocol] = []
    private var sessionSaveTask: Task<Void, Never>?
    private var cancellables: Set<AnyCancellable> = []
    private var radarEnsured = false
    private var purgeDrained = false
    private var sessionRestoreStarted = false
    private var sessionRestored = false
    private var sessionOwner: AegisIdentityModel?
    private var inboxReady = false
    private var inboxDrainInFlight = false
    private var inboxDrainPending = false

    private var termSource: DispatchSourceSignal?

    static var hasOpenBrowserWindows: Bool {
        guard let delegate = NSApp.delegate as? AegisAppDelegate else { return false }
        return !delegate.controllers.isEmpty
    }

    static var hasVisibleBrowserWindows: Bool {
        guard let delegate = NSApp.delegate as? AegisAppDelegate else { return false }
        return delegate.controllers.contains { $0.window?.isVisible == true && $0.window?.isMiniaturized == false }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        if let purgeUUID = AegisPurge.requestedHeadlessUUID {
            AegisPurge.runHeadlessPurge(uuid: purgeUUID)
            return
        }

        NSApp.mainMenu = AegisMenu.build(target: self, language: AegisSettings.shared.uiLanguage)
        AegisSettings.shared.$uiLanguage
            .dropFirst()
            .removeDuplicates()
            .sink { [weak self] lang in
                guard let self else { return }
                NSApp.mainMenu = AegisMenu.build(target: self, language: lang)
                for ctrl in self.controllers {
                    if let tab = ctrl.model.selected {
                        let tabLabel = tab.isStartPage ? AegisStrings.of(lang).newTabTitle : tab.title
                        ctrl.window?.title = ctrl.model.windowTitle(for: tabLabel)
                    }
                }
            }
            .store(in: &cancellables)
        installGracefulTermination()

        if AegisSmokeTest.isActive {
            let controller = openWindow(urls: [nil], isPrivate: AegisSmokeTest.isPrivate)
            guardian.start()
            AegisSmokeTest.run(model: controller.model, guardian: guardian)
            return
        }

        let launchPrivate = CommandLine.arguments.contains("--private")
        Task.detached(priority: .utility) { AegisCore.markRunning(true) }
        // Start runtime + verified-exit lease hydration BEFORE opening the window so the first frame
        // renders "已受保护" immediately with zero spinner when Shield's radar has a fresh lease.
        guardian.start()
        // Open an empty start page immediately; hydrate per-profile session ONLY after runtime resolves profile_id
        // so Account A's URLs never load under Account B's isolated container/IP.
        openWindow(urls: [nil], isPrivate: launchPrivate)

        guardian.$runtime
            .compactMap { $0 }
            .sink { [weak self] rt in
                guard let self, rt.configured else { return }
                if !self.radarEnsured {
                    self.radarEnsured = true
                    AegisShell.ensureShieldRadarRunning()
                }
                if !self.purgeDrained {
                    self.purgeDrained = true
                    AegisPurge.drainPendingQueue(excluding: rt.identity.store_uuid)
                }
                if launchPrivate {
                    if !self.inboxReady {
                        self.inboxReady = true
                        // @Published sends the new runtime before the property changes.
                        Task { @MainActor in self.openInboxURLs() }
                    }
                } else if !self.sessionRestoreStarted {
                    self.beginNormalSessionRestore(profileID: rt.identity.profile_id)
                }
            }
            .store(in: &cancellables)
        guardian.$phase
            .removeDuplicates()
            .sink { [weak self] phase in
                guard let self else { return }
                if case .profileChanged = phase {
                    self.inboxSource?.cancel()
                    self.inboxSource = nil
                }
            }
            .store(in: &cancellables)
        startInboxWatcher()
        observeWorkspace()
        NSApp.activate(ignoringOtherApps: true)
    }

    private func beginNormalSessionRestore(profileID: String) {
        guard !sessionRestoreStarted else { return }
        sessionRestoreStarted = true
        Task { @MainActor [weak self] in
            guard let self else { return }
            await self.restoreProfileSession(profileID: profileID)
            self.sessionRestored = true
            self.inboxReady = true
            self.openInboxURLs()
        }
    }

    private func restoreProfileSession(profileID: String) async {
        guard let owner = guardian.runtime?.identity, owner.profile_id == profileID else { return }
        let restored = await Task.detached(priority: .userInitiated) {
            AegisSession.load(profileID: profileID)
        }.value
        guard let restored, !guardian.isProfileChanged, guardian.runtime?.configured == true,
              guardian.runtime?.identity.profile_id == owner.profile_id,
              guardian.runtime?.identity.store_uuid == owner.store_uuid else { return }
        sessionOwner = owner
        guard !restored.isEmpty else { return }
        let normalControllers = controllers.filter { !$0.model.isPrivate }
        if normalControllers.count == 1,
           let first = normalControllers.first,
           first.model.tabs.count == 1,
           first.model.tabs[0].isStartPage,
           first.model.tabs[0].sessionURL == nil,
           let firstWindowURLs = restored.first {
            for (idx, url) in firstWindowURLs.enumerated() {
                if idx == 0 {
                    first.model.tabs[0].load(url)
                } else {
                    // Lazy restore: unselected tabs stay zero-XPC placeholders until clicked.
                    first.model.openDeferredTab(url: url)
                }
            }
            restored.dropFirst().forEach { openWindow(urls: $0, deferBackgroundTabs: true) }
        } else {
            restored.forEach { openWindow(urls: $0, deferBackgroundTabs: true) }
        }
    }

    func flushPersistenceBeforeRelaunch() {
        guard !AegisSmokeTest.isActive else { return }
        saveSessionNow(sync: true)
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag {
            if let mini = controllers.first(where: { $0.window?.isMiniaturized == true })?.window {
                mini.deminiaturize(nil)
            } else if controllers.isEmpty {
                openWindow(urls: [nil])
            }
        }
        openInboxURLs()
        return true
    }

    func applicationDidBecomeActive(_ notification: Notification) {
        openInboxURLs()
        guardian.refreshIfStale(maxAgeSeconds: 20)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

    func applicationWillTerminate(_ notification: Notification) {
        guard !AegisSmokeTest.isActive else { return }
        saveSessionNow(sync: true)
        AegisStore.shared.flushSaveSync()
        AegisDownloads.shared.flushSaveSync()
        AegisCore.markRunning(false)
        inboxSource?.cancel()
    }

    /// SIGTERM (killall, logout, updater) → normal termination: session saved, pid file cleared.
    private func installGracefulTermination() {
        signal(SIGTERM, SIG_IGN)
        let source = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
        source.setEventHandler { NSApp.terminate(nil) }
        source.resume()
        termSource = source
    }

    // MARK: Windows

    @discardableResult
    func openWindow(urls: [URL?], deferBackgroundTabs: Bool = false, isPrivate: Bool = false) -> AegisWindowController {
        let controller = AegisWindowController(
            guardian: guardian,
            urls: urls,
            cascadeFrom: currentController?.window,
            deferBackgroundTabs: deferBackgroundTabs,
            isPrivate: isPrivate
        )
        controller.onBeforeClose = { [weak self] closing in
            guard let self else { return }
            // Preserve the last NORMAL window's tabs if closed before quitting; never clobber from a private window.
            let normal = self.controllers.filter { !$0.model.isPrivate }
            if !closing.model.isPrivate && normal.count == 1 && normal.first === closing {
                self.saveSessionNow(sync: true)
            }
        }
        controller.onClose = { [weak self] closed in
            guard let self else { return }
            self.controllers.removeAll { $0 === closed }
            if self.controllers.isEmpty {
                AegisEngine.shared.releaseStandbyWebView()
            } else if !closed.model.isPrivate {
                self.scheduleSessionSave()
            }
        }
        if !isPrivate {
            controller.model.onChange = { [weak self] in self?.scheduleSessionSave() }
        }
        controllers.append(controller)
        controller.showWindow(nil)
        controller.window?.makeKeyAndOrderFront(nil)
        if !isPrivate, !sessionRestoreStarted, let rt = guardian.runtime, rt.configured {
            beginNormalSessionRestore(profileID: rt.identity.profile_id)
        }
        return controller
    }

    var currentController: AegisWindowController? {
        (NSApp.keyWindow?.windowController as? AegisWindowController) ?? controllers.last
    }

    var currentModel: AegisWindowModel? { currentController?.model }

    // MARK: URL inbox (Claude Shield / OAuth handoff → new tabs)

    private func openInboxURLs() {
        guard !AegisSmokeTest.isActive, !guardian.isProfileChanged, inboxReady, (!sessionRestoreStarted || sessionRestored) else { return }
        if inboxDrainInFlight {
            inboxDrainPending = true
            return
        }
        guard guardian.runtime?.configured == true, let identity = guardian.runtime?.identity else { return }
        inboxDrainInFlight = true
        Task.detached(priority: .utility) {
            let urls = AegisCore.drainInbox(for: identity).filter { !AegisTab.isPrivateOrLoopbackHost($0.host ?? "") }
            await MainActor.run {
                if !urls.isEmpty, !self.guardian.isProfileChanged,
                   self.guardian.runtime?.identity.profile_id == identity.profile_id,
                   self.guardian.runtime?.identity.store_uuid == identity.store_uuid {
                    // Never route Shield / CLI OAuth inbox links into an ephemeral private window.
                    let preferredNormal = (self.currentController?.model.isPrivate == false ? self.currentController : nil)
                        ?? self.controllers.last(where: { !$0.model.isPrivate })
                    let controller = preferredNormal ?? self.openWindow(urls: [])
                    for url in urls {
                        if let blank = controller.model.selected, blank.isStartPage, blank.sessionURL == nil {
                            blank.load(url, userInitiated: false)
                        } else {
                            controller.model.openTab(url: url, userInitiated: false)
                        }
                    }
                    if controller.window?.isMiniaturized == true {
                        controller.window?.deminiaturize(nil)
                    }
                    controller.window?.makeKeyAndOrderFront(nil)
                    NSApp.activate(ignoringOtherApps: true)
                }
                self.inboxDrainInFlight = false
                if self.inboxDrainPending {
                    self.inboxDrainPending = false
                    self.openInboxURLs()
                }
            }
        }
    }

    private func startInboxWatcher() {
        inboxSource?.cancel()
        inboxSource = nil
        let dir = AegisCore.inboxDirectory
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true,
                                                 attributes: [.posixPermissions: 0o700])
        let fd = open(dir.path, O_EVTONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
        guard fd >= 0 else { return }
        let source = DispatchSource.makeFileSystemObjectSource(
            fileDescriptor: fd,
            eventMask: [.write, .delete, .rename, .revoke],
            queue: .main
        )
        source.setEventHandler { [weak self, weak source] in
            let flags = source?.data ?? []
            Task { @MainActor in
                guard let self else { return }
                if !flags.intersection([.delete, .rename, .revoke]).isEmpty {
                    self.startInboxWatcher()
                }
                self.openInboxURLs()
            }
        }
        source.setCancelHandler { close(fd) }
        source.resume()
        inboxSource = source
    }

    // MARK: Sleep / wake

    private func observeWorkspace() {
        let center = NSWorkspace.shared.notificationCenter
        workspaceObservers.append(center.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.guardian.systemWillSleep() }
        })
        workspaceObservers.append(center.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.guardian.systemDidWake() }
        })
        workspaceObservers.append(NotificationCenter.default.addObserver(forName: NSApplication.didHideNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { AegisEngine.shared.releaseStandbyWebView() }
        })
        workspaceObservers.append(NotificationCenter.default.addObserver(forName: NSApplication.didUnhideNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.guardian.onWindowBecameActive() }
        })
    }

    // MARK: Session

    private func scheduleSessionSave() {
        sessionSaveTask?.cancel()
        sessionSaveTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 800_000_000)
            guard let self, !Task.isCancelled else { return }
            self.saveSessionNow()
        }
    }

    private func saveSessionNow(sync: Bool = false) {
        sessionSaveTask?.cancel()
        sessionSaveTask = nil
        let normalControllers = controllers.filter { !$0.model.isPrivate }
        guard !AegisSmokeTest.isActive, sessionRestored, !normalControllers.isEmpty,
              let owner = sessionOwner, owner.profile_id == guardian.identity?.profile_id,
              owner.store_uuid == guardian.identity?.store_uuid else { return }
        AegisSession.save(normalControllers.map { $0.model.sessionURLs }, profileID: owner.profile_id, sync: sync)
    }

    // MARK: Menu actions (forwarded to the key window)

    @objc func newTab(_ sender: Any?) {
        if let model = currentModel {
            model.openTab(url: nil)
            model.focusAddressBar()
        } else {
            let ctrl = openWindow(urls: [nil])
            ctrl.model.focusAddressBar()
        }
    }
    @objc func newWindow(_ sender: Any?) { openWindow(urls: [nil]) }
    @objc func newPrivateWindow(_ sender: Any?) { openWindow(urls: [nil], isPrivate: true) }
    @objc func openLocation(_ sender: Any?) {
        if currentModel == nil { openWindow(urls: [nil]) }
        currentModel?.focusAddressBar()
    }
    @objc func closeTab(_ sender: Any?) { currentModel?.closeSelectedTab() }
    @objc func closeWindow(_ sender: Any?) { NSApp.keyWindow?.performClose(sender) }
    @objc func reopenClosedTab(_ sender: Any?) { currentModel?.reopenClosedTab() }
    @objc func printPage(_ sender: Any?) { currentModel?.selected?.printPage(in: NSApp.keyWindow) }
    @objc func reloadPage(_ sender: Any?) { currentModel?.reloadOrRefreshSelected() }
    @objc func stopLoading(_ sender: Any?) { currentModel?.selected?.stop() }
    @objc func zoomInPage(_ sender: Any?) { currentModel?.selected?.setZoom(1.1) }
    @objc func zoomOutPage(_ sender: Any?) { currentModel?.selected?.setZoom(1 / 1.1) }
    @objc func actualSizePage(_ sender: Any?) { currentModel?.selected?.setZoom(nil) }
    @objc func goBack(_ sender: Any?) { currentModel?.selected?.goBack() }
    @objc func goForward(_ sender: Any?) { currentModel?.selected?.goForward() }
    @objc func goHome(_ sender: Any?) { currentModel?.goHomeSelected() }
    @objc func toggleBookmark(_ sender: Any?) { currentModel?.toggleBookmarkForSelected() }
    @objc func clearHistory(_ sender: Any?) {
        guard currentModel?.isPrivate != true else {
            currentModel?.presentToast(AegisStrings.current.settingsClearHistoryPrivateDisabled)
            return
        }
        AegisStore.shared.clearHistory()
        currentModel?.presentToast(AegisStrings.current.toastHistoryCleared)
    }
    @objc func nextTab(_ sender: Any?) { currentModel?.selectAdjacentTab(1) }
    @objc func previousTab(_ sender: Any?) { currentModel?.selectAdjacentTab(-1) }
    @objc func selectTabByNumber(_ sender: NSMenuItem) {
        currentModel?.selectTab(index: sender.tag == 9 ? -1 : sender.tag - 1)
    }
    @objc func showFind(_ sender: Any?) {
        guard let m = currentModel, m.selected?.isStartPage == false else { return }
        m.findVisible = true
        m.findFocusToken &+= 1
    }
    @objc func findNext(_ sender: Any?) {
        guard let m = currentModel else { return }
        m.selected?.find(m.findText) { found in m.findState.matchFound = found }
    }
    @objc func findPrevious(_ sender: Any?) {
        guard let m = currentModel else { return }
        m.selected?.find(m.findText, backwards: true) { found in m.findState.matchFound = found }
    }
    @objc func showIdentity(_ sender: Any?) {
        guardian.reloadProfiles()
        currentModel?.identityPanelVisible.toggle()
    }
    @objc func showSettings(_ sender: Any?) {
        if currentModel == nil { openWindow(urls: [nil]) }
        currentModel?.settingsPanelVisible.toggle()
    }
    @objc func showDownloads(_ sender: Any?) {
        AegisDownloads.shared.markRead()
        currentModel?.downloadsPanelVisible.toggle()
    }
    @objc func openShield(_ sender: Any?) { AegisShell.openShield(radarOnly: false) }
}
