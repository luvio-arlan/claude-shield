import Cocoa
import Combine
import WebKit

// MARK: - Window model: tabs, selection, omnibox, closed-tab stack, toasts

struct AegisToast: Equatable, Identifiable {
    let id = UUID()
    let text: String
    let fileURL: URL?
    var isWarning: Bool = false
}

enum AegisAddress {
    static func directURLIfHostLike(_ raw: String) -> URL? {
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return nil }
        let lower = text.lowercased()
        if lower.hasPrefix("http://") || lower.hasPrefix("https://") {
            return URL(string: text)
        }
        guard !text.contains(" ") else { return nil }
        let hostPart = text.split(separator: "/", maxSplits: 1).first.map(String.init) ?? text
        let lowerHost = hostPart.lowercased()
        if lowerHost == "localhost" || lowerHost.hasPrefix("localhost:")
            || lowerHost == "127.0.0.1" || lowerHost.hasPrefix("127.0.0.1:")
            || lowerHost == "[::1]" || lowerHost.hasPrefix("[::1]:") {
            return URL(string: "http://\(text)")
        }
        if hostPart.contains("."), !hostPart.hasPrefix("."), !hostPart.hasSuffix(".") {
            let bareHost = hostPart.split(separator: ":", maxSplits: 1).first.map(String.init) ?? hostPart
            let isIPv4 = bareHost.split(separator: ".").count == 4
                && bareHost.split(separator: ".").allSatisfy { UInt8($0) != nil }
            if isIPv4 {
                let scheme = AegisTab.isPrivateOrLoopbackHost(bareHost) ? "http" : "https"
                return URL(string: "\(scheme)://\(text)")
            }
            if let tld = bareHost.split(separator: ".").last,
               tld.count >= 2,
               tld.allSatisfy({ $0.isASCII && $0.isLetter }),
               let url = URL(string: "https://\(text)"),
               url.host != nil {
                return url
            }
        }
        return nil
    }

    /// Typed text → URL: explicit http(s), bare host names / IPs / localhost, or active search engine.
    static func resolve(_ raw: String, engine: AegisSearchEngine = .google) -> URL? {
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return nil }
        if let direct = directURLIfHostLike(text) {
            return direct
        }
        return engine.searchURL(for: text)
    }
}

/// Isolated omnibox text/focus state so keystrokes redraw ONLY the address bar & dropdown.
@MainActor
final class AegisAddressState: ObservableObject {
    @Published var text = ""
    @Published var focusToken = 0
}

/// Separate hit-test state so typing in the omnibox never invalidates `AegisContentArea` / `AegisStartPage`.
@MainActor
final class AegisDropdownState: ObservableObject {
    @Published var isOpen = false
}

/// Isolated find-in-page state so typing in ⌘F never invalidates the toolbar, tab strip, or web view.
@MainActor
final class AegisFindState: ObservableObject {
    @Published var visible = false
    @Published var focusToken = 0
    @Published var text = ""
    @Published var matchFound: Bool? = nil
}

@MainActor
final class AegisWindowModel: ObservableObject, AegisTabHost {
    private static let maxLiveTabsBeforeHibernation = 8
    private static let idleHibernationSeconds: TimeInterval = 15 * 60

    @Published private(set) var tabs: [AegisTab] = []
    @Published var selectedID: UUID?
    @Published var toast: AegisToast?
    @Published var identityPanelVisible = false {
        didSet { if identityPanelVisible { downloadsPanelVisible = false; settingsPanelVisible = false } }
    }
    @Published var downloadsPanelVisible = false {
        didSet { if downloadsPanelVisible { identityPanelVisible = false; settingsPanelVisible = false } }
    }
    @Published var settingsPanelVisible = false {
        didSet { if settingsPanelVisible { identityPanelVisible = false; downloadsPanelVisible = false } }
    }

    let addressState = AegisAddressState()
    let dropdownState = AegisDropdownState()
    let findState = AegisFindState()

    var addressText: String {
        get { addressState.text }
        set { if addressState.text != newValue { addressState.text = newValue } }
    }
    var findVisible: Bool {
        get { findState.visible }
        set { if findState.visible != newValue { findState.visible = newValue } }
    }
    var findFocusToken: Int {
        get { findState.focusToken }
        set { findState.focusToken = newValue }
    }
    var findText: String {
        get { findState.text }
        set { if findState.text != newValue { findState.text = newValue } }
    }

    var isAddressFocused = false
    let isPrivate: Bool
    let guardian: AegisGuard
    weak var window: NSWindow?
    var onEmpty: (() -> Void)?
    var onChange: (() -> Void)?
    private var privateDataStore: WKWebsiteDataStore?
    private var privateProcessPool: NSObject?
    private var closedURLs: [URL] = []
    private var cancellables: Set<AnyCancellable> = []
    private var toastTask: Task<Void, Never>?
    private var hibernationTask: Task<Void, Never>?

    init(guardian: AegisGuard, urls: [URL?], deferBackgroundTabs: Bool = false, isPrivate: Bool = false) {
        self.guardian = guardian
        self.isPrivate = isPrivate
        let initial = urls.isEmpty ? [nil] : urls
        tabs = initial.enumerated().map { idx, url in
            AegisTab(url: url, host: nil, deferred: deferBackgroundTabs && idx > 0)
        }
        tabs.forEach { $0.host = self }
        selectedID = tabs.first?.id
        syncAddress()
        guardian.$phase
            .removeDuplicates()
            .sink { [weak self] phase in
                guard let self else { return }
                switch phase {
                case .ready:
                    // @Published emits before storing .ready. Resume on the next actor
                    // turn only if no intervening cut invalidated the transition.
                    Task { @MainActor [weak self] in
                        guard let self, self.guardian.isReady else { return }
                        self.tabs.forEach { $0.resumeAfterCut(); $0.activatePendingIfReady(); $0.retryAfterRecovery() }
                    }
                case .profileChanged:
                    AegisDownloads.shared.cancelDownloads(for: self)
                    self.tabs.forEach { $0.tearDown() }
                case .paused, .reconnecting:
                    AegisDownloads.shared.cancelDownloads(for: self)
                    self.tabs.forEach { $0.suspendForCut() }
                case .preparing, .verifying, .notConfigured:
                    break
                }
            }
            .store(in: &cancellables)
        tabs.forEach { $0.activatePendingIfReady() }
        ensureHibernationLoopIfNeeded()
    }

    var selected: AegisTab? { tabs.first { $0.id == selectedID } ?? tabs.first }
    var hostWindow: NSWindow? { window }
    var guardReady: Bool { guardian.isReady }
    var contentFrame: NSRect {
        let rect = window?.contentLayoutRect ?? NSRect(x: 0, y: 0, width: 1280, height: 820)
        return NSRect(x: 0, y: 0, width: max(720, rect.width), height: max(390, rect.height - 90))
    }

    func resolvePrivateDataStore() -> WKWebsiteDataStore? {
        guard isPrivate else { return nil }
        if let existing = privateDataStore { return existing }
        let created = AegisEngine.shared.makePrivateDataStore()
        privateDataStore = created
        return created
    }

    func resolvePrivateProcessPool() -> NSObject? {
        guard isPrivate else { return nil }
        if let existing = privateProcessPool { return existing }
        let created = AegisEngine.shared.makePrivateProcessPool()
        privateProcessPool = created
        return created
    }

    func windowTitle(for tabTitle: String) -> String {
        let s = AegisStrings.current
        return isPrivate ? "\(s.privateShort) · \(tabTitle)" : tabTitle
    }

    // MARK: AegisTabHost

    func isSelectedTab(_ tab: AegisTab) -> Bool {
        selected?.id == tab.id
    }

    @discardableResult
    func openTab(url: URL?, select: Bool = true, after opener: AegisTab? = nil, userInitiated: Bool = true) -> AegisTab {
        let tab = AegisTab(url: nil, host: self)
        insert(tab, after: opener ?? selected)
        if let url { tab.load(url, userInitiated: userInitiated) }
        if select { selectTab(tab.id) }
        ensureHibernationLoopIfNeeded()
        onChange?()
        return tab
    }

    /// Add a lazily restored background tab (0 WebContent XPC until clicked).
    @discardableResult
    func openDeferredTab(url: URL) -> AegisTab {
        let tab = AegisTab(url: url, host: self, deferred: true)
        tabs.append(tab)
        return tab
    }

    private func ensureHibernationLoopIfNeeded() {
        let liveCount = tabs.reduce(0) { $0 + ($1.webView != nil ? 1 : 0) }
        guard liveCount > Self.maxLiveTabsBeforeHibernation else {
            hibernationTask?.cancel()
            hibernationTask = nil
            return
        }
        guard hibernationTask == nil else { return }
        hibernationTask = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 60_000_000_000)
                guard let self, !Task.isCancelled else { return }
                self.hibernateIdleTabsIfNeeded()
            }
        }
    }

    func hibernateIdleTabsIfNeeded() {
        let liveTabs = tabs.filter { $0.webView != nil }
        guard liveTabs.count > Self.maxLiveTabsBeforeHibernation else {
            hibernationTask?.cancel()
            hibernationTask = nil
            return
        }
        let now = Date()
        let activeID = selectedID
        let candidates = liveTabs
            .filter { $0.id != activeID }
            .sorted { $0.lastActiveAt < $1.lastActiveAt }
        var remaining = liveTabs.count
        for tab in candidates where remaining > Self.maxLiveTabsBeforeHibernation {
            if tab.hibernateIfEligible(now: now, idleThreshold: Self.idleHibernationSeconds) {
                remaining -= 1
            }
        }
        ensureHibernationLoopIfNeeded()
    }

    func adoptPopup(configuration: WKWebViewConfiguration, opener: AegisTab) -> WKWebView? {
        // Fail-closed: refuse popups backed by a persistent store in private mode or lacking proxy pinning.
        if (isPrivate && configuration.websiteDataStore.isPersistent)
            || configuration.websiteDataStore.proxyConfigurations.isEmpty {
            return nil
        }
        let tab = AegisTab(popupConfiguration: configuration, host: self, opener: opener)
        insert(tab, after: opener)
        selectTab(tab.id)
        ensureHibernationLoopIfNeeded()
        onChange?()
        return tab.webView
    }

    private func insert(_ tab: AegisTab, after anchor: AegisTab?) {
        if let anchor, let idx = tabs.firstIndex(where: { $0.id == anchor.id }) {
            tabs.insert(tab, at: idx + 1)
        } else {
            tabs.append(tab)
        }
    }

    func closeTab(_ tab: AegisTab) {
        guard let idx = tabs.firstIndex(where: { $0.id == tab.id }) else { return }
        if !isPrivate, let url = tab.sessionURL, AegisTab.canAutoSave(url) {
            closedURLs.append(url)
            if closedURLs.count > 30 { closedURLs.removeFirst() }
        }
        let wasSelected = tab.id == selectedID
        let openerID = tab.opener?.id
        tab.tearDown()
        tabs.remove(at: idx)
        if tabs.isEmpty {
            onEmpty?()
            return
        }
        if wasSelected {
            if let openerID, tabs.contains(where: { $0.id == openerID }) {
                selectTab(openerID)
            } else {
                selectTab(tabs[min(idx, tabs.count - 1)].id)
            }
        }
        onChange?()
    }

    func tabDidChange(_ tab: AegisTab) {
        if tab.id == selectedID && !isAddressFocused { syncAddress() }
        let label = tab.isStartPage ? AegisStrings.current.newTabTitle : tab.title
        let nextTitle = windowTitle(for: label)
        if tab.id == selectedID, window?.title != nextTitle { window?.title = nextTitle }
    }

    func tabSessionDidChange(_ tab: AegisTab) {
        onChange?()
    }

    func tabDidMaterializeWebView() {
        ensureHibernationLoopIfNeeded()
    }

    func pageLoadFailed(_ tab: AegisTab) {
        guardian.pageLoadFailed()
    }

    func presentToast(_ text: String, fileURL: URL? = nil, isWarning: Bool = false) {
        toastTask?.cancel()
        toast = AegisToast(text: text, fileURL: fileURL, isWarning: isWarning)
        toastTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 3_600_000_000)
            guard let self, !Task.isCancelled else { return }
            self.toast = nil
        }
    }

    func presentToast(_ text: String, fileURL: URL?) {
        presentToast(text, fileURL: fileURL, isWarning: false)
    }

    func recheckExit() {
        guardian.verify(resetPool: true, silent: false) { [weak self] result in
            guard let self else { return }
            let s = AegisStrings.current
            if let result {
                if result.ok {
                    self.presentToast(s.toastExitCheckPassed(result.proxy_ip, elapsedMs: result.elapsed_ms))
                } else {
                    self.presentToast(result.error ?? s.toastExitMismatch, isWarning: true)
                }
            } else {
                self.presentToast(s.toastExitUnavailable, isWarning: true)
            }
        }
    }

    // MARK: Commands

    func selectTab(_ id: UUID) {
        let switched = selectedID != id
        selected?.lastActiveAt = Date()
        if switched {
            selectedID = id
            if findState.visible { dismissFind() }
        }
        if let tab = selected {
            tab.activateIfSelected()
            let label = tab.isStartPage ? AegisStrings.current.newTabTitle : tab.title
            let nextTitle = windowTitle(for: label)
            if window?.title != nextTitle { window?.title = nextTitle }
            if !tab.isStartPage && !isAddressFocused, let wv = tab.webView {
                window?.makeFirstResponder(wv)
            }
        }
        syncAddress()
        hibernateIdleTabsIfNeeded()
    }

    func selectTab(index: Int) {
        guard !tabs.isEmpty else { return }
        let i = index < 0 ? tabs.count - 1 : min(index, tabs.count - 1)
        selectTab(tabs[i].id)
    }

    func selectAdjacentTab(_ delta: Int) {
        guard let current = selected, let idx = tabs.firstIndex(where: { $0.id == current.id }), !tabs.isEmpty else { return }
        let next = (idx + delta + tabs.count) % tabs.count
        selectTab(tabs[next].id)
    }

    func closeSelectedTab() {
        if let tab = selected { closeTab(tab) }
    }

    func duplicateTab(_ tab: AegisTab) {
        openTab(url: tab.sessionURL, select: true, after: tab)
    }

    func closeOtherTabs(keeping survivor: AegisTab) {
        let others = tabs.filter { $0.id != survivor.id }
        for tab in others {
            if !isPrivate, let url = tab.sessionURL, AegisTab.canAutoSave(url) {
                closedURLs.append(url)
                if closedURLs.count > 30 { closedURLs.removeFirst() }
            }
            tab.tearDown()
        }
        tabs = tabs.filter { $0.id == survivor.id }
        selectTab(survivor.id)
        onChange?()
    }

    func copyTabURL(_ tab: AegisTab) {
        guard let url = tab.sessionURL else { return }
        let pb = NSPasteboard.general
        if isPrivate || !AegisTab.canAutoSave(url) {
            pb.prepareForNewContents(with: .currentHostOnly)
            let item = NSPasteboardItem()
            item.setString(url.absoluteString, forType: .string)
            item.setData(Data(), forType: NSPasteboard.PasteboardType("org.nspasteboard.TransientType"))
            item.setData(Data(), forType: NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType"))
            pb.writeObjects([item])
        } else {
            pb.clearContents()
            pb.setString(url.absoluteString, forType: .string)
        }
        presentToast(AegisStrings.current.toastCopiedPageURL)
    }

    func reopenClosedTab() {
        guard !isPrivate, let url = closedURLs.popLast() else { return }
        openTab(url: url, userInitiated: false)
    }

    func navigate(_ input: String) {
        guard let url = AegisAddress.resolve(input, engine: AegisStore.shared.searchEngine) else { return }
        if let tab = selected {
            tab.load(url)
        } else {
            openTab(url: url)
        }
        window?.makeFirstResponder(selected?.webView)
    }

    func applySuggestion(_ suggestion: AegisSuggestion) {
        switch suggestion.kind {
        case .openTab(let tabID):
            selectTab(tabID)
        default:
            if let url = suggestion.targetURL {
                if let tab = selected {
                    tab.load(url)
                } else {
                    openTab(url: url)
                }
                window?.makeFirstResponder(selected?.webView)
            }
        }
    }

    func toggleBookmarkForSelected() {
        guard !isPrivate, let tab = selected, !tab.isStartPage, let url = tab.sessionURL else { return }
        let added = AegisStore.shared.toggleBookmark(url: url, title: tab.title)
        let s = AegisStrings.current
        presentToast(added ? s.toastBookmarkAdded : s.toastBookmarkRemoved)
    }

    func reloadOrRefreshSelected() {
        guard let tab = selected else { return }
        if tab.isStartPage || (!guardian.isReady && !guardian.isProfileChanged) {
            recheckExit()
        } else if tab.isLoading {
            tab.stop()
        } else {
            tab.reload()
        }
    }

    func goHomeSelected() {
        selected?.showStartPage()
        syncAddress()
    }

    func focusAddressBar() {
        addressState.focusToken &+= 1
    }

    func syncAddress() {
        let next: String
        if let tab = selected {
            next = tab.isStartPage ? "" : (tab.sessionURL?.absoluteString ?? "")
        } else {
            next = ""
        }
        if addressState.text != next { addressState.text = next }
    }

    var sessionURLs: [String] {
        isPrivate ? [] : tabs.compactMap(\.sessionURL).filter(AegisTab.canAutoSave).map(\.absoluteString)
    }

    func dismissFind() {
        findState.visible = false
        findState.matchFound = nil
        selected?.clearFind()
        if let tab = selected, !tab.isStartPage, let wv = tab.webView {
            window?.makeFirstResponder(wv)
        }
    }

    func tearDownAll() {
        toastTask?.cancel()
        toastTask = nil
        hibernationTask?.cancel()
        hibernationTask = nil
        if isPrivate {
            AegisDownloads.shared.purgePrivateRecords(for: self)
        }
        tabs.forEach { $0.tearDown() }
        tabs.removeAll()
        closedURLs.removeAll()
        cancellables.removeAll()
        privateProcessPool = nil
        if let store = privateDataStore {
            privateDataStore = nil
            store.removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast) {}
        }
    }
}
