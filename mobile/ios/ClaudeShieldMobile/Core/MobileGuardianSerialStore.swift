import Foundation

private struct MobileGuardianSerialRecord: Codable {
    let serial: Int
    let source: String
    let assigned_at: Int64
}

private struct MobileGuardianWardrobeRecord: Codable {
    let equipped_level: Int
}

/// Local-only iOS Guardian Pass serial & cosmetic wardrobe store (defaults to founder NO.0001).
public final class MobileGuardianSerialStore: @unchecked Sendable {
    public static let shared = MobileGuardianSerialStore()
    public static let placeholderSerial = "NO.····"
    private static let sourceFounder = "founder"

    private let baseDir: URL

    public init(baseDir: URL? = nil) {
        if let baseDir {
            self.baseDir = baseDir
        } else {
            let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
                ?? FileManager.default.temporaryDirectory
            self.baseDir = appSupport.appendingPathComponent("ClaudeShieldMobile", isDirectory: true)
        }
    }

    private var recordURL: URL { baseDir.appendingPathComponent("guardian-serial.json") }
    private var wardrobeURL: URL { baseDir.appendingPathComponent("guardian-card.json") }

    public static func formatSerial(_ serial: Int) -> String {
        serial > 0 ? String(format: "NO.%04d", serial) : placeholderSerial
    }

    public func loadCachedFormattedSerial() -> String {
        guard let rec = loadRecord() else { return Self.placeholderSerial }
        return Self.formatSerial(rec.serial)
    }

    public func isSerialBound() -> Bool {
        guard let rec = loadRecord() else { return false }
        return rec.serial >= 1
    }

    public func loadEquippedLevel() -> Int? {
        guard let data = try? Data(contentsOf: wardrobeURL),
              let rec = try? JSONDecoder().decode(MobileGuardianWardrobeRecord.self, from: data),
              (1...9).contains(rec.equipped_level) else {
            return nil
        }
        return rec.equipped_level
    }

    public func saveEquippedLevel(_ level: Int?) {
        guard let level else {
            try? FileManager.default.removeItem(at: wardrobeURL)
            return
        }
        guard (1...9).contains(level) else { return }
        try? FileManager.default.createDirectory(at: baseDir, withIntermediateDirectories: true)
        if let data = try? JSONEncoder().encode(MobileGuardianWardrobeRecord(equipped_level: level)) {
            try? data.write(to: wardrobeURL, options: .atomic)
        }
    }

    public func ensureSerialFormatted() async -> String {
        if let cached = loadRecord(), cached.serial >= 1 {
            return Self.formatSerial(cached.serial)
        }
        let founder = MobileGuardianSerialRecord(
            serial: 1,
            source: Self.sourceFounder,
            assigned_at: Int64(Date().timeIntervalSince1970)
        )
        saveRecord(founder)
        return Self.formatSerial(founder.serial)
    }

    private func loadRecord() -> MobileGuardianSerialRecord? {
        guard let data = try? Data(contentsOf: recordURL),
              let rec = try? JSONDecoder().decode(MobileGuardianSerialRecord.self, from: data),
              rec.serial >= 1 else {
            return nil
        }
        return rec
    }

    private func saveRecord(_ rec: MobileGuardianSerialRecord) {
        try? FileManager.default.createDirectory(at: baseDir, withIntermediateDirectories: true)
        if let data = try? JSONEncoder().encode(rec) {
            try? data.write(to: recordURL, options: .atomic)
        }
    }
}
