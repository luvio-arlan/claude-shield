import CryptoKit
import Foundation
import IOKit

// MARK: - Guardian Pass Serial Number (NO.0001 reserved for creator; unique device-bound NO.0002+ via registry)

private struct GuardianSerialRecord: Codable {
    let serial: Int
    let source: String
    let assigned_at: Int64
}

private struct GuardianClaimResponse: Codable {
    let serial: Int
    let total: Int
    let created: Bool?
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

    nonisolated static let registryClaimURL = "https://claudeshield.cn/api/guardian/claim"
    nonisolated private static let digestSalt = "claude-shield:guardian:v1:"
    private static let sourceRegistry = "guardian_registry"
    private static let sourceFounder = "founder"

    @Published private(set) var serial: Int?
    @Published private(set) var source: String?
    private var isFetching = false
    private var lastFailedAt: Date?
    private static let failureCooldownSeconds: TimeInterval = 600

    private static var recordURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/claude-guard/guardian-serial.json")
    }

    var formattedSerial: String {
        guard let n = serial, n > 0 else { return "NO.····" }
        return String(format: "NO.%04d", n)
    }

    private var isPermanentlyBound: Bool {
        guard let s = serial else { return false }
        return s == 1 || source == Self.sourceFounder || source == Self.sourceRegistry
    }

    private init() {
        loadFromDisk()
    }

    /// Loads persisted serial, or claims a permanent, globally unique sequential ID bound to a local
    /// one-way salted SHA-256 of this Mac's `IOPlatformUUID` (never sends raw UUID, IP, or usage data).
    /// `NO.0001` is strictly reserved for founder builds and is never overwritten once stored.
    /// Legacy `github_releases` records automatically upgrade once to `guardian_registry`.
    func ensureLoaded(proxyPort: Int = 7897) {
        if isPermanentlyBound { return }
        loadFromDisk()
        if isPermanentlyBound || isFetching { return }
        if let failed = lastFailedAt, Date().timeIntervalSince(failed) < Self.failureCooldownSeconds {
            return
        }
        isFetching = true
        let hadFallbackSerial = serial != nil

        Task.detached(priority: .utility) {
            if let claimed = await Self.claimSerialFromRegistry(proxyPort: proxyPort) {
                await MainActor.run {
                    let store = GuardianSerialStore.shared
                    store.isFetching = false
                    store.loadFromDisk()
                    guard !store.isPermanentlyBound else { return }
                    store.lastFailedAt = nil
                    store.persist(serial: max(2, claimed.serial), source: Self.sourceRegistry)
                }
                return
            }

            // Fallback estimate ONLY when no serial is shown yet; future launches retry the registry.
            let fallback: Int? = hadFallbackSerial ? nil : await Self.fetchNextSerialFromGitHub(proxyPort: proxyPort)
            await MainActor.run {
                let store = GuardianSerialStore.shared
                store.isFetching = false
                store.loadFromDisk()
                guard !store.isPermanentlyBound else { return }
                store.lastFailedAt = Date()
                if store.serial == nil, let num = fallback {
                    store.persist(serial: max(2, num), source: "github_releases")
                }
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

    /// Reads macOS hardware `IOPlatformUUID` in-process and immediately returns an irreversible
    /// salted SHA-256 hex digest. The raw platform UUID never leaves this function.
    nonisolated private static func computeDeviceDigest() -> String? {
        let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOPlatformExpertDevice"))
        guard service != 0 else { return nil }
        defer { IOObjectRelease(service) }
        guard let rawProp = IORegistryEntryCreateCFProperty(service, kIOPlatformUUIDKey as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue() as? String else {
            return nil
        }
        let cleaned = rawProp.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty else { return nil }
        let digest = SHA256.hash(data: Data((digestSalt + cleaned).utf8))
        return digest.map { String(format: "%02x", $0) }.joined()
    }

    /// Lightweight 16-bit PoW (`SHA256("<hash>:<nonce>")` starts with `0000`, ~3 ms on Apple Silicon).
    nonisolated private static func solvePoW(deviceHash: String) -> UInt64 {
        let prefix = Array((deviceHash + ":").utf8)
        var buf = [UInt8]()
        buf.reserveCapacity(prefix.count + 20)
        var nonce: UInt64 = 0
        while true {
            buf.removeAll(keepingCapacity: true)
            buf.append(contentsOf: prefix)
            buf.append(contentsOf: String(nonce).utf8)
            let digest = SHA256.hash(data: buf)
            var it = digest.makeIterator()
            if it.next() == 0 && it.next() == 0 {
                return nonce
            }
            nonce &+= 1
        }
    }

    nonisolated private static func makeSession(proxyPort: Int?) -> URLSession {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 8
        cfg.timeoutIntervalForResource = 12
        cfg.requestCachePolicy = .reloadIgnoringLocalCacheData
        if let p = proxyPort, (1...65535).contains(p) {
            cfg.connectionProxyDictionary = [
                kCFNetworkProxiesHTTPEnable as String: 1,
                kCFNetworkProxiesHTTPProxy as String: "127.0.0.1",
                kCFNetworkProxiesHTTPPort as String: p,
                kCFNetworkProxiesHTTPSEnable as String: 1,
                kCFNetworkProxiesHTTPSProxy as String: "127.0.0.1",
                kCFNetworkProxiesHTTPSPort as String: p
            ]
        }
        return URLSession(configuration: cfg)
    }

    nonisolated private static func claimSerialFromRegistry(proxyPort: Int) async -> GuardianClaimResponse? {
        guard let url = URL(string: registryClaimURL),
              let deviceHash = computeDeviceDigest() else {
            return nil
        }
        let nonce = solvePoW(deviceHash: deviceHash)
        guard let body = try? JSONSerialization.data(withJSONObject: ["h": deviceHash, "n": nonce]) else {
            return nil
        }

        func send(port: Int?) async -> GuardianClaimResponse? {
            let session = makeSession(proxyPort: port)
            defer { session.finishTasksAndInvalidate() }
            var req = URLRequest(url: url)
            req.httpMethod = "POST"
            req.httpBody = body
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.setValue("Claude-Shield/\(AppReleaseConfig.currentVersion)", forHTTPHeaderField: "User-Agent")
            guard let (data, resp) = try? await session.data(for: req),
                  let http = resp as? HTTPURLResponse,
                  (200...299).contains(http.statusCode),
                  let decoded = try? JSONDecoder().decode(GuardianClaimResponse.self, from: data),
                  decoded.serial >= 2 else {
                return nil
            }
            return decoded
        }

        if let viaProxy = await send(port: proxyPort) {
            return viaProxy
        }
        return await send(port: nil)
    }

    nonisolated private static func fetchNextSerialFromGitHub(proxyPort: Int) async -> Int? {
        guard let url = URL(string: "https://api.github.com/repos/\(AppReleaseConfig.githubRepo)/releases?per_page=100") else {
            return nil
        }

        func request(port: Int?) async -> Data? {
            let session = makeSession(proxyPort: port)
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

        var totalDownloads = 0
        for rel in releases where rel.draft != true {
            for asset in rel.assets {
                let lower = asset.name.lowercased()
                if lower.hasSuffix(".dmg") || lower.hasSuffix(".zip") {
                    totalDownloads += max(0, asset.download_count ?? 0)
                }
            }
        }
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
