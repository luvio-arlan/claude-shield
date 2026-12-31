import Foundation

// MARK: - Local-Only Store: Search Engine · Customizable Favorites · Bookmarks · History
// Strictly local to this Mac & profile: zero keystroke leakage to external search APIs.

enum AegisSearchEngine: String, CaseIterable, Identifiable, Codable {
    case google
    case bing
    case perplexity

    var id: String { rawValue }

    init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        let raw = (try? container.decode(String.self)) ?? ""
        self = AegisSearchEngine(rawValue: raw) ?? .google
    }

    var title: String {
        switch self {
        case .google: return "Google"
        case .bing: return "Bing"
        case .perplexity: return "Perplexity"
        }
    }

    var icon: String {
        switch self {
        case .google: return "magnifyingglass"
        case .bing: return "globe"
        case .perplexity: return "sparkles"
        }
    }

    func searchURL(for query: String) -> URL? {
        let base: String
        let param: String
        switch self {
        case .google:
            base = "https://www.google.com/search"
            param = "q"
        case .bing:
            base = "https://www.bing.com/search"
            param = "q"
        case .perplexity:
            base = "https://www.perplexity.ai/search"
            param = "q"
        }
        var comps = URLComponents(string: base)
        comps?.queryItems = [URLQueryItem(name: param, value: query)]
        return comps?.url
    }
}

enum AddFavoriteResult: Equatable {
    case added
    case invalidInput
    case duplicate
}

struct AegisFavorite: Codable, Equatable, Identifiable {
    let id: String
    var title: String
    var url: String
    var symbol: String
    var isBuiltin: Bool
}

struct AegisHistoryEntry: Codable, Equatable, Identifiable {
    var id: String { url }
    let url: String
    var title: String
    var visitCount: Int
    var lastVisited: Date
}

struct AegisBookmark: Codable, Equatable, Identifiable {
    var id: String { url }
    let url: String
    var title: String
    let addedAt: Date
}

struct AegisSuggestion: Identifiable, Equatable {
    enum Kind: Equatable {
        case openTab(UUID)
        case bookmark
        case favorite
        case history
        case directURL
        case search(AegisSearchEngine)
    }

    let id: String
    let title: String
    let subtitle: String
    let icon: String
    let targetURL: URL?
    let kind: Kind
}

@MainActor
final class AegisStore: ObservableObject {
    static let shared = AegisStore()

    @Published var searchEngine: AegisSearchEngine = .google
    @Published var favorites: [AegisFavorite] = AegisStore.defaultFavorites
    @Published var bookmarks: [AegisBookmark] = []
    private var bookmarkURLs: Set<String> = []
    private(set) var history: [AegisHistoryEntry] = []

    private var profileID: String = "primary"
    private var saveTask: Task<Void, Never>?
    private let ioQueue = DispatchQueue(label: "com.claudeshield.aegis.store.io", qos: .utility)
    private var loadedProfileID: String?
    private var pendingRead: PendingRead?
    @Published private(set) var loadFailed = false
    private var searchChangedBeforeLoad = false
    private var favoritesChangedBeforeLoad = false
    private var isLoaded: Bool { loadedProfileID == profileID }
    private var changedBeforeLoad = false
    private var clearedHistoryBeforeLoad = false

    private enum ReadResult: Sendable {
        case missing
        case loaded(Snapshot)
        case failed
    }

    // Only ioQueue accesses result. Exit and the normal completion must observe the same read.
    private final class PendingRead: @unchecked Sendable {
        let url: URL
        lazy var result = AegisStore.read(from: url)
        init(_ url: URL) { self.url = url }
    }

    private struct Snapshot: Codable, Sendable {
        var searchEngine: AegisSearchEngine
        var favorites: [AegisFavorite]
        var bookmarks: [AegisBookmark]
        var history: [AegisHistoryEntry]
    }

    static let defaultFavorites: [AegisFavorite] = [
        AegisFavorite(id: "claude", title: "Claude", url: "https://claude.ai/", symbol: "sparkle", isBuiltin: true),
        AegisFavorite(id: "console", title: "Console", url: "https://console.anthropic.com/", symbol: "terminal", isBuiltin: false),
        AegisFavorite(id: "docs", title: "文档", url: "https://docs.claude.com/", symbol: "book", isBuiltin: false),
        AegisFavorite(id: "status", title: "服务状态", url: "https://status.claude.com/", symbol: "waveform.path.ecg", isBuiltin: false),
        AegisFavorite(id: "google", title: "Google", url: "https://www.google.com/", symbol: "magnifyingglass", isBuiltin: false)
    ]

    private init() {}

    private func fileURL(for pid: String) -> URL {
        let safe = pid.filter { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }
        let folder = safe.isEmpty ? "primary" : safe
        return AegisSession.directory
            .appendingPathComponent("profiles", isDirectory: true)
            .appendingPathComponent(folder, isDirectory: true)
            .appendingPathComponent("store.json")
    }

    func load(profileID pid: String) {
        guard loadedProfileID != pid, profileID != pid || pendingRead == nil else { return }
        flushSaveSync()
        profileID = pid
        loadedProfileID = nil
        loadFailed = false
        searchChangedBeforeLoad = false
        favoritesChangedBeforeLoad = false
        changedBeforeLoad = false
        clearedHistoryBeforeLoad = false
        searchEngine = .google
        favorites = Self.defaultFavorites
        bookmarks = []
        bookmarkURLs = []
        history = []
        let read = PendingRead(fileURL(for: pid))
        pendingRead = read
        ioQueue.async {
            let result = read.result
            DispatchQueue.main.async { self.finishLoad(result, for: read) }
        }
    }

    private func finishLoad(_ result: ReadResult, for read: PendingRead) {
        guard pendingRead === read else { return }
        pendingRead = nil
        if case .failed = result {
            loadFailed = true
            return
        }
        loadedProfileID = profileID
        guard case var .loaded(snap) = result else {
            if changedBeforeLoad { scheduleSave() }
            return
        }
        let originalCount = snap.history.count
        snap.history.removeAll { entry in
            guard let url = URL(string: entry.url) else { return true }
            return !Self.canRecord(url)
        }
        defer { if originalCount != snap.history.count { scheduleSave() } }
        if !searchChangedBeforeLoad { searchEngine = snap.searchEngine }
        if !changedBeforeLoad {
            favorites = snap.favorites.isEmpty ? Self.defaultFavorites : snap.favorites
            bookmarks = snap.bookmarks
            bookmarkURLs = Set(snap.bookmarks.map(\.url))
            history = snap.history
            return
        }
        if !clearedHistoryBeforeLoad {
            let earlyHistory = Set(history.map(\.url))
            history = Array((history + snap.history.filter { !earlyHistory.contains($0.url) }).prefix(300))
        }
        let earlyBookmarks = Set(bookmarks.map(\.url))
        bookmarks += snap.bookmarks.filter { !earlyBookmarks.contains($0.url) }
        bookmarkURLs = Set(bookmarks.map(\.url))
        if !favoritesChangedBeforeLoad {
            favorites = snap.favorites.isEmpty ? Self.defaultFavorites : snap.favorites
        } else if !snap.favorites.isEmpty {
            let existing = Set(favorites.map { $0.url.lowercased() })
            favorites.append(contentsOf: snap.favorites.filter { !existing.contains($0.url.lowercased()) })
        }
        scheduleSave()
    }

    func retryLoad() {
        if loadFailed { load(profileID: profileID) }
    }

    func setSearchEngine(_ engine: AegisSearchEngine) {
        if !isLoaded { searchChangedBeforeLoad = true }
        searchEngine = engine
        scheduleSave()
    }

    private static func canRecord(_ url: URL) -> Bool {
        guard url.query == nil, url.fragment == nil, url.user == nil, url.password == nil,
              let host = url.host?.lowercased(), !["localhost", "127.0.0.1", "::1", "[::1]"].contains(host)
        else { return false }
        let path = url.path.lowercased()
        return !["oauth", "authorize", "callback", "login", "token", "signin"].contains(where: path.contains)
    }

    func recordVisit(url: URL, title: String) {
        guard Self.canRecord(url) else { return }
        let abs = url.absoluteString
        guard let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https" else { return }
        let cleanTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let label = cleanTitle.isEmpty ? (url.host ?? abs) : cleanTitle
        if let idx = history.firstIndex(where: { $0.url == abs }) {
            history[idx].title = label
            history[idx].visitCount += 1
            history[idx].lastVisited = Date()
            let item = history.remove(at: idx)
            history.insert(item, at: 0)
        } else {
            history.insert(AegisHistoryEntry(url: abs, title: label, visitCount: 1, lastVisited: Date()), at: 0)
            if history.count > 300 {
                history.removeLast(history.count - 300)
            }
        }
        scheduleSave()
    }

    func clearHistory() {
        if !isLoaded { clearedHistoryBeforeLoad = true }
        history.removeAll()
        scheduleSave()
    }

    func isBookmarked(_ url: URL?) -> Bool {
        guard let abs = url?.absoluteString else { return false }
        return bookmarkURLs.contains(abs)
    }

    @discardableResult
    func toggleBookmark(url: URL, title: String) -> Bool {
        let abs = url.absoluteString
        if let idx = bookmarks.firstIndex(where: { $0.url == abs }) {
            bookmarks.remove(at: idx)
            bookmarkURLs.remove(abs)
            scheduleSave()
            return false
        }
        let cleanTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        bookmarks.insert(
            AegisBookmark(url: abs, title: cleanTitle.isEmpty ? (url.host ?? abs) : cleanTitle, addedAt: Date()),
            at: 0
        )
        bookmarkURLs.insert(abs)
        scheduleSave()
        return true
    }

    var canRestoreDefaultFavorites: Bool {
        let existingIDs = Set(favorites.map(\.id))
        return Self.defaultFavorites.contains { !existingIDs.contains($0.id) }
    }

    private static func normalizedFavoriteKey(for url: URL) -> String {
        guard var comps = URLComponents(url: url, resolvingAgainstBaseURL: false) else {
            return url.absoluteString.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        }
        comps.scheme = comps.scheme?.lowercased()
        comps.host = comps.host?.lowercased()
        while comps.path.hasSuffix("/") {
            comps.path.removeLast()
        }
        return comps.string ?? url.absoluteString.lowercased()
    }

    func addFavorite(title: String, rawURL: String) -> AddFavoriteResult {
        let cleanTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanTitle.isEmpty,
              let resolved = AegisAddress.directURLIfHostLike(rawURL),
              let scheme = resolved.scheme?.lowercased(),
              scheme == "http" || scheme == "https" else {
            return .invalidInput
        }
        let targetKey = Self.normalizedFavoriteKey(for: resolved)
        let isDuplicate = favorites.contains { fav in
            guard let existingURL = URL(string: fav.url) else { return false }
            return Self.normalizedFavoriteKey(for: existingURL) == targetKey
        }
        if isDuplicate {
            return .duplicate
        }
        let fav = AegisFavorite(
            id: UUID().uuidString,
            title: cleanTitle,
            url: resolved.absoluteString,
            symbol: "globe",
            isBuiltin: false
        )
        if !isLoaded { favoritesChangedBeforeLoad = true }
        favorites.append(fav)
        scheduleSave()
        return .added
    }

    func removeFavorite(id: String) {
        guard id != "claude" else { return }
        if !isLoaded { favoritesChangedBeforeLoad = true }
        favorites.removeAll { $0.id == id }
        if favorites.isEmpty {
            favorites = Self.defaultFavorites
        }
        scheduleSave()
    }

    func restoreDefaultFavorites() {
        if !isLoaded { favoritesChangedBeforeLoad = true }
        let defaultIDs = Set(Self.defaultFavorites.map(\.id))
        let existingByID = Dictionary(uniqueKeysWithValues: favorites.map { ($0.id, $0) })
        let defaultsInOrder = Self.defaultFavorites.map { existingByID[$0.id] ?? $0 }
        let custom = favorites.filter { !defaultIDs.contains($0.id) }
        favorites = Array((defaultsInOrder + custom).prefix(8))
        scheduleSave()
    }

    /// Instant local-only autocomplete: open tabs → bookmarks → favorites → history → direct/search.
    func suggestions(for raw: String, openTabs: [AegisTab]) -> [AegisSuggestion] {
        let q = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return [] }
        let lower = q.lowercased()
        var out: [AegisSuggestion] = []
        var seenURLs = Set<String>()

        // 1. Direct URL or Search primary action
        let s = AegisStrings.current
        if let direct = AegisAddress.directURLIfHostLike(q) {
            out.append(AegisSuggestion(
                id: "direct:\(direct.absoluteString)",
                title: direct.host ?? q,
                subtitle: s.suggestionDirectURL(direct.absoluteString),
                icon: "arrow.up.forward.circle.fill",
                targetURL: direct,
                kind: .directURL
            ))
            seenURLs.insert(direct.absoluteString)
        } else {
            out.append(AegisSuggestion(
                id: "search:\(searchEngine.rawValue):\(q)",
                title: q,
                subtitle: s.suggestionSearchWith(searchEngine.title),
                icon: "magnifyingglass",
                targetURL: searchEngine.searchURL(for: q),
                kind: .search(searchEngine)
            ))
        }

        // 2. Open tabs match
        for tab in openTabs {
            guard !tab.isStartPage, let url = tab.sessionURL else { continue }
            if tab.title.lowercased().contains(lower) || url.absoluteString.lowercased().contains(lower) {
                out.append(AegisSuggestion(
                    id: "tab:\(tab.id.uuidString)",
                    title: tab.title,
                    subtitle: s.suggestionSwitchTab(url.host ?? url.absoluteString),
                    icon: "macwindow",
                    targetURL: url,
                    kind: .openTab(tab.id)
                ))
                seenURLs.insert(url.absoluteString)
                if out.count >= 3 { break }
            }
        }

        // 3. Bookmarks match
        for bm in bookmarks where bm.title.lowercased().contains(lower) || bm.url.lowercased().contains(lower) {
            guard !seenURLs.contains(bm.url), let u = URL(string: bm.url) else { continue }
            out.append(AegisSuggestion(
                id: "bm:\(bm.url)",
                title: bm.title,
                subtitle: s.suggestionBookmark(u.host ?? bm.url),
                icon: "star.fill",
                targetURL: u,
                kind: .bookmark
            ))
            seenURLs.insert(bm.url)
            if out.count >= 6 { break }
        }

        // 4. Favorites match
        for fav in favorites where fav.title.lowercased().contains(lower) || fav.url.lowercased().contains(lower) {
            guard !seenURLs.contains(fav.url), let u = URL(string: fav.url) else { continue }
            out.append(AegisSuggestion(
                id: "fav:\(fav.id)",
                title: s.builtinFavoriteTitle(fav),
                subtitle: s.suggestionFavorite(u.host ?? fav.url),
                icon: fav.symbol,
                targetURL: u,
                kind: .favorite
            ))
            seenURLs.insert(fav.url)
            if out.count >= 7 { break }
        }

        // 5. Local history match
        for h in history where h.title.lowercased().contains(lower) || h.url.lowercased().contains(lower) {
            guard !seenURLs.contains(h.url), let u = URL(string: h.url) else { continue }
            out.append(AegisSuggestion(
                id: "hist:\(h.url)",
                title: h.title,
                subtitle: u.host ?? h.url,
                icon: "clock",
                targetURL: u,
                kind: .history
            ))
            seenURLs.insert(h.url)
            if out.count >= 8 { break }
        }

        return out
    }

    func flushSaveSync() {
        if let read = pendingRead, changedBeforeLoad {
            finishLoad(ioQueue.sync { read.result }, for: read)
        }
        guard saveTask != nil else { ioQueue.sync {}; return }
        saveTask?.cancel()
        saveTask = nil
        let snap = snapshot
        let dst = fileURL(for: profileID)
        ioQueue.sync { Self.write(snap, to: dst) }
    }

    private func scheduleSave() {
        saveTask?.cancel()
        guard loadedProfileID == profileID else {
            changedBeforeLoad = true
            saveTask = nil
            return
        }
        let snap = snapshot
        let dst = fileURL(for: profileID)
        saveTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 400_000_000)
            guard let self, !Task.isCancelled else { return }
            self.saveTask = nil
            self.ioQueue.async { Self.write(snap, to: dst) }
        }
    }

    private var snapshot: Snapshot {
        Snapshot(searchEngine: searchEngine, favorites: favorites, bookmarks: bookmarks, history: history)
    }

    private nonisolated static func read(from url: URL) -> ReadResult {
        do {
            let data = try Data(contentsOf: url)
            return .loaded(try JSONDecoder().decode(Snapshot.self, from: data))
        } catch CocoaError.fileReadNoSuchFile {
            var info = stat()
            return lstat(url.path, &info) != 0 && errno == ENOENT ? .missing : .failed
        } catch {
            return .failed
        }
    }

    private nonisolated static func write(_ snapshot: Snapshot, to url: URL) {
        guard let data = try? JSONEncoder().encode(snapshot) else { return }
        let fm = FileManager.default
        try? fm.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try? data.write(to: url, options: .atomic)
        try? fm.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
    }
}
