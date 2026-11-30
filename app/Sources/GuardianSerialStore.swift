import Foundation

// MARK: - Guardian Pass Serial Number (NO.0001 reserved for creator; new installs mint from GitHub Releases)

private struct GuardianSerialRecord: Codable {
    let serial: Int
    let source: String
    let assigned_at: Int64
}

private struct GitHubReleaseDownloadItem: Codable {
    struct Asset: Codable {
        let name: String
        let download_count: Int?
    }
    let draft: Bool?
    let assets: [Asset]
}

@MainActor
final class GuardianSerialStore: ObservableObject {
    static let shared = GuardianSerialStore()

    @Published private(set) var serial: Int?
    @Published private(set) var source: String?
    private var isFetching = false
    private var lastFailedAt: Date?
    private static let failureCooldownSeconds: TimeInterval = 300

    private static var recordURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/claude-guard/guardian-serial.json")
    }

    var formattedSerial: String {
        guard let n = serial, n > 0 else { return "NO.····" }
        return String(format: "NO.%04d", n)
    }

    private init() {
        loadFromDisk()
    }

    /// Loads persisted serial, or mints once from GitHub Releases cumulative installer downloads (`max(2, total + 1)`).
    /// `NO.0001` is strictly reserved for founder/local-source installs and is never overwritten once stored.
    func ensureLoaded(proxyPort: Int = 7897) {
        if serial != nil { return }
        loadFromDisk()
        if serial != nil || isFetching { return }
        if let failed = lastFailedAt, Date().timeIntervalSince(failed) < Self.failureCooldownSeconds {
            return
        }
        isFetching = true

        Task.detached(priority: .utility) {
            let assigned = await Self.fetchNextSerialFromGitHub(proxyPort: proxyPort)
            await MainActor.run {
                let store = GuardianSerialStore.shared
                store.isFetching = false
                // Re-check disk in case another process/reload wrote the file while fetching
                store.loadFromDisk()
                guard store.serial == nil else { return }
                guard let num = assigned else {
                    store.lastFailedAt = Date()
                    return
                }
                store.lastFailedAt = nil
                let minted = max(2, num)
                store.persist(serial: minted, source: "github_releases")
            }
        }
    }

    private func loadFromDisk() {
        guard let data = try? Data(contentsOf: Self.recordURL),
              let rec = try? JSONDecoder().decode(GuardianSerialRecord.self, from: data),
              rec.serial >= 1 else {
            return
        }
        serial = rec.serial
        source = rec.source
    }

    private func persist(serial value: Int, source src: String) {
        let rec = GuardianSerialRecord(
            serial: value,
            source: src,
            assigned_at: Int64(Date().timeIntervalSince1970)
        )
        let url = Self.recordURL
        let dir = url.deletingLastPathComponent()
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        if let data = try? JSONEncoder().encode(rec) {
            try? data.write(to: url, options: .atomic)
            try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
        }
        self.serial = value
        self.source = src
    }

    nonisolated private static func fetchNextSerialFromGitHub(proxyPort: Int) async -> Int? {
        guard let url = URL(string: "https://api.github.com/repos/\(AppReleaseConfig.githubRepo)/releases?per_page=100") else {
            return nil
        }

        func request(port: Int?) async -> Data? {
            let cfg = URLSessionConfiguration.ephemeral
            cfg.timeoutIntervalForRequest = 10
            cfg.timeoutIntervalForResource = 15
            cfg.requestCachePolicy = .reloadIgnoringLocalCacheData
            if let p = port, p > 0 {
                cfg.connectionProxyDictionary = [
                    kCFNetworkProxiesHTTPEnable as String: 1,
                    kCFNetworkProxiesHTTPProxy as String: "127.0.0.1",
                    kCFNetworkProxiesHTTPPort as String: p,
                    kCFNetworkProxiesHTTPSEnable as String: 1,
                    kCFNetworkProxiesHTTPSProxy as String: "127.0.0.1",
                    kCFNetworkProxiesHTTPSPort as String: p
                ]
            }
            let session = URLSession(configuration: cfg)
            defer { session.finishTasksAndInvalidate() }
            var req = URLRequest(url: url)
            req.setValue("Claude-Shield/\(AppReleaseConfig.currentVersion)", forHTTPHeaderField: "User-Agent")
            req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
            guard let (data, resp) = try? await session.data(for: req),
                  let http = resp as? HTTPURLResponse,
                  (200...299).contains(http.statusCode) else {
                return nil
            }
            return data
        }

        let data: Data?
        if let proxied = await request(port: proxyPort) {
            data = proxied
        } else {
            data = await request(port: nil)
        }
        guard let payload = data,
              let releases = try? JSONDecoder().decode([GitHubReleaseDownloadItem].self, from: payload) else {
            return nil
        }

        // Count real macOS installer downloads (.dmg / .zip), skipping SHA256SUMS.txt
        var totalDownloads = 0
        for rel in releases where rel.draft != true {
            for asset in rel.assets {
                let lower = asset.name.lowercased()
                if lower.hasSuffix(".dmg") || lower.hasSuffix(".zip") {
                    totalDownloads += max(0, asset.download_count ?? 0)
                }
            }
        }
        // Reserve NO.0001 strictly for founder; first public release downloader starts at NO.0002.
        return max(2, totalDownloads + 1)
    }
}

// MARK: - 佩戴卡面 (Card Wardrobe) — purely cosmetic: level, power and promotion never change.

private struct GuardianCardChoiceRecord: Codable {
    let equipped_level: Int
}

@MainActor
final class GuardianCardWardrobe: ObservableObject {
    static let shared = GuardianCardWardrobe()

    /// `nil` = 跟随当前等级 (default): the pass always shows the newest unlocked card.
    @Published private(set) var equippedLevel: Int?

    private static var recordURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/claude-guard/guardian-card.json")
    }

    private init() {
        guard let data = try? Data(contentsOf: Self.recordURL),
              let rec = try? JSONDecoder().decode(GuardianCardChoiceRecord.self, from: data),
              (1...GuardianRankEdition.all.count).contains(rec.equipped_level) else { return }
        equippedLevel = rec.equipped_level
    }

    /// The card face to show. A choice above the current tier (power fell over the 30-day window)
    /// falls back to the current tier without forgetting the choice.
    func displayEdition(for tier: GuardianTier) -> GuardianRankEdition {
        if let lv = equippedLevel, lv <= tier.level,
           let ed = GuardianRankEdition.all.first(where: { $0.level == lv }) {
            return ed
        }
        return tier.edition
    }

    func isWearing(_ level: Int, tier: GuardianTier) -> Bool {
        displayEdition(for: tier).level == level
    }

    var followsLevel: Bool { equippedLevel == nil }

    /// Wear an unlocked card, or pass `nil` to follow the current tier again.
    func equip(_ level: Int?, tier: GuardianTier) {
        if let lv = level, lv > tier.level { return }
        equippedLevel = level
        let url = Self.recordURL
        guard let lv = level else {
            try? FileManager.default.removeItem(at: url)
            return
        }
        try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        if let data = try? JSONEncoder().encode(GuardianCardChoiceRecord(equipped_level: lv)) {
            try? data.write(to: url, options: .atomic)
            try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
        }
    }
}
