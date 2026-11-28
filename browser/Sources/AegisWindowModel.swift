import Cocoa
import Combine
import WebKit

// MARK: - Window model: tabs, selection, address bar, closed-tab stack, toasts

struct AegisToast: Equatable, Identifiable {
    let id = UUID()
    let text: String
    let fileURL: URL?
}

enum AegisAddress {
    /// Typed text → URL: explicit http(s), bare host names / IPs / localhost, otherwise a search.
    static func resolve(_ raw: String) -> URL? {
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return nil }
        let lower = text.lowercased()
        if lower.hasPrefix("http://") || lower.hasPrefix("https://") {
            return URL(string: text)
        }
        let hasSpace = text.contains(" ")
        if !hasSpace {
            if lower.hasPrefix("localhost") || lower.hasPrefix("127.0.0.1") {
                return URL(string: "http://\(text)")
            }
            let hostPart = text.split(separator: "/", maxSplits: 1).first.map(String.init) ?? text
            if hostPart.contains("."), !hostPart.hasPrefix("."), !hostPart.hasSuffix("."),
               let url = URL(string: "https://\(text)"), url.host != nil {
                return url
            }
        }
        var comps = URLComponents(string: "https://www.google.com/search")
        comps?.queryItems = [URLQueryItem(name: "q", value: text)]
        return comps?.url
    }
}

@MainActor
final class AegisWindowModel: ObservableObject, AegisTabHost {
    @Published private(set) var tabs: [AegisTab] = []
    @Published var selectedID: UUID?
    @Published var addressText = ""
    @Published var addressFocusToken = 0
    @Published var findVisible = false
    @Published var findText = ""
    @Published var toast: AegisToast?
    @Published var identityPanelVisible = false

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
        // Tabs were created before `host` was set; activate whatever is already allowed.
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
        let tab = AegisTab(popupConfiguration: configuration, host: self)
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
        tab.tearDown()
        tabs.remove(at: idx)
        if tabs.isEmpty {
            onEmpty?()
            return
        }
        if wasSelected {
            selectTab(tabs[min(idx, tabs.count - 1)].id)
        }
        onChange?()
    }

    func tabDidChange(_ tab: AegisTab) {
        if tab.id == selectedID { syncAddress() }
        if tab.id == selectedID { window?.title = tab.title }
        onChange?()
    }

    func pageLoadFailed(_ tab: AegisTab) {
        guardian.pageLoadFailed()
    }

    func presentToast(_ text: String, fileURL: URL?) {
        toastTask?.cancel()
        toast = AegisToast(text: text, fileURL: fileURL)
        toastTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 4_000_000_000)
            guard let self, !Task.isCancelled else { return }
            self.toast = nil
        }
    }

    // MARK: Commands

    func selectTab(_ id: UUID) {
        selectedID = id
        syncAddress()
        if let tab = selected {
            window?.title = tab.title
            if tab.isStartPage { focusAddressBar() }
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
        guard let url = AegisAddress.resolve(input) else { return }
        if let tab = selected {
            tab.load(url)
        } else {
            openTab(url: url)
        }
        window?.makeFirstResponder(selected?.webView)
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

    func tearDownAll() {
        tabs.forEach { $0.tearDown() }
        tabs.removeAll()
        cancellables.removeAll()
    }
}
