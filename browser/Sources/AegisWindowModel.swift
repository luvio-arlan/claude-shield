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
        if hostPart.contains("."), !hostPart.hasPrefix("."), !hostPart.hasSuffix("."),
           let url = URL(string: "https://\(text)"), url.host != nil {
            return url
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

@MainActor
final class AegisWindowModel: ObservableObject, AegisTabHost {
    @Published private(set) var tabs: [AegisTab] = []
    @Published var selectedID: UUID?
    @Published var addressText = ""
    @Published var addressFocusToken = 0
    @Published var findVisible = false
    @Published var findFocusToken = 0
    @Published var findText = ""
    @Published var toast: AegisToast?
    @Published var identityPanelVisible = false

    var isAddressFocused = false
    let guardian: AegisGuard
    weak var window: NSWindow?
    var onEmpty: (() -> Void)?
    var onChange: (() -> Void)?
    private var closedURLs: [URL] = []
    private var cancellables: Set<AnyCancellable> = []
    private var toastTask: Task<Void, Never>?

    init(guardian: AegisGuard, urls: [URL?]) {
        self.guardian = guardian
        let initial = urls.isEmpty ? [nil] : urls
        tabs = initial.map { AegisTab(url: $0, host: nil) }
        tabs.forEach { $0.host = self }
        selectedID = tabs.first?.id
        syncAddress()
        guardian.$phase
            .removeDuplicates()
            .sink { [weak self] phase in
                guard phase == .ready, let self else { return }
                Task { @MainActor in
                    self.tabs.forEach { $0.activatePendingIfReady(); $0.retryAfterRecovery() }
                }
            }
            .store(in: &cancellables)
        tabs.forEach { $0.activatePendingIfReady() }
    }

    var selected: AegisTab? { tabs.first { $0.id == selectedID } ?? tabs.first }
    var hostWindow: NSWindow? { window }
    var guardReady: Bool { guardian.isReady }

    // MARK: AegisTabHost

    @discardableResult
    func openTab(url: URL?, select: Bool = true, after opener: AegisTab? = nil) -> AegisTab {
        let tab = AegisTab(url: nil, host: self)
        insert(tab, after: opener ?? selected)
        if let url { tab.load(url) }
        if select { selectTab(tab.id) }
        onChange?()
        return tab
    }

    func adoptPopup(configuration: WKWebViewConfiguration, opener: AegisTab) -> WKWebView {
        let tab = AegisTab(popupConfiguration: configuration, host: self, opener: opener)
        insert(tab, after: opener)
        selectTab(tab.id)
        onChange?()
        return tab.webView ?? WKWebView(frame: .zero, configuration: configuration)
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
        if let url = tab.sessionURL {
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
        if tab.id == selectedID { window?.title = tab.title }
        onChange?()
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
            if let result {
                if result.ok {
                    let ms = result.elapsed_ms > 0 ? " · \(result.elapsed_ms)ms" : ""
                    self.presentToast("出口检测通过 · \(result.proxy_ip)\(ms)")
                } else {
                    self.presentToast(result.error ?? "当前出口 IP 与绑定节点不一致", isWarning: true)
                }
            } else {
                self.presentToast("暂时无法检测出口，请稍后再试", isWarning: true)
            }
        }
    }

    // MARK: Commands

    func selectTab(_ id: UUID) {
        selectedID = id
        syncAddress()
        if let tab = selected {
            window?.title = tab.title
        }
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

    func reopenClosedTab() {
        guard let url = closedURLs.popLast() else { return }
        openTab(url: url)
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
        guard let tab = selected, !tab.isStartPage, let url = tab.sessionURL else { return }
        let added = AegisStore.shared.toggleBookmark(url: url, title: tab.title)
        presentToast(added ? "已添加到本地书签" : "已从本地书签移除")
    }

    func reloadOrRefreshSelected() {
        guard let tab = selected else { return }
        if tab.isStartPage {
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
        addressFocusToken &+= 1
    }

    func syncAddress() {
        guard let tab = selected else {
            addressText = ""
            return
        }
        addressText = tab.isStartPage ? "" : (tab.sessionURL?.absoluteString ?? "")
    }

    var sessionURLs: [String] {
        tabs.compactMap { $0.sessionURL?.absoluteString }
    }

    func dismissFind() {
        findVisible = false
        selected?.clearFind()
    }

    func tearDownAll() {
        toastTask?.cancel()
        toastTask = nil
        tabs.forEach { $0.tearDown() }
        tabs.removeAll()
        cancellables.removeAll()
    }
}
