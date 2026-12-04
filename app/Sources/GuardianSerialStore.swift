import Foundation

// MARK: - Guardian Pass Serial Number (personal-use build: local only, never touches the network)

private struct GuardianSerialRecord: Codable {
    let serial: Int
    let source: String
    let assigned_at: Int64
}

/// Personal-use build: the online registry is retired. A serial already saved on this Mac is kept
/// as-is; a Mac without one is the owner's, so it is given the founder number `NO.0001` locally.
@MainActor
final class GuardianSerialStore: ObservableObject {
    static let shared = GuardianSerialStore()

    private static let sourceFounder = "founder"

    @Published private(set) var serial: Int?

    private static var recordURL: URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".config/claude-guard/guardian-serial.json")
    }

    var formattedSerial: String {
        guard let n = serial, n > 0 else { return "NO.····" }
        return String(format: "NO.%04d", n)
    }

    private init() {
        ensureLoaded()
    }

    /// Loads the saved serial, or stores the founder number locally the first time.
    func ensureLoaded() {
        if serial != nil { return }
        if let data = try? Data(contentsOf: Self.recordURL),
           let rec = try? JSONDecoder().decode(GuardianSerialRecord.self, from: data),
           rec.serial >= 1 {
            serial = rec.serial
            return
        }
        persistFounder()
    }

    private func persistFounder() {
        let rec = GuardianSerialRecord(serial: 1, source: Self.sourceFounder, assigned_at: Int64(Date().timeIntervalSince1970))
        let url = Self.recordURL
        try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        guard let data = try? JSONEncoder().encode(rec), (try? data.write(to: url, options: .atomic)) != nil else {
            return
        }
        try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
        serial = 1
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
