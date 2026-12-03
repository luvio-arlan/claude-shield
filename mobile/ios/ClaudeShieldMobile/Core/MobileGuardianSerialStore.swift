import CryptoKit
import Foundation
#if canImport(UIKit)
import UIKit
#endif

private struct MobileGuardianSerialRecord: Codable {
    let serial: Int
    let source: String
    let assigned_at: Int64
}

private struct MobileGuardianWardrobeRecord: Codable {
    let equipped_level: Int
}

private struct MobileGuardianClaimResponse: Codable {
    let serial: Int
    let total: Int
    let created: Bool?
}

/// Zero-PII iOS Guardian Pass serial & cosmetic wardrobe store matching `server/guardian-registry/registry.py`.
/// Only a salted SHA-256 device digest + 16-bit PoW nonce ever leaves the device.
public final class MobileGuardianSerialStore: @unchecked Sendable {
    public static let shared = MobileGuardianSerialStore()
    public static let placeholderSerial = "NO.····"

    /// Origin first, then the Cloudflare relay that proxies `/api/guardian/*` to the same registry
    /// (one serial sequence; the relay never mints serials itself).
    static let registryClaimURLs = [
        "https://claudeshield.cn/api/guardian/claim",
        "https://check.claudeshield.cn/api/guardian/claim",
    ]
    private static let digestSalt = "claude-shield:guardian:v1:"
    private static let sourceRegistry = "guardian_registry"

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
    private var anchorURL: URL { baseDir.appendingPathComponent("guardian-device-anchor") }

    public static func formatSerial(_ serial: Int) -> String {
        serial > 0 ? String(format: "NO.%04d", serial) : placeholderSerial
    }

    public func loadCachedFormattedSerial() -> String {
        guard let rec = loadRecord() else { return Self.placeholderSerial }
        return Self.formatSerial(rec.serial)
    }

    public func isSerialBound() -> Bool {
        guard let rec = loadRecord() else { return false }
        return rec.serial == 1 || rec.source == Self.sourceRegistry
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
        if let cached = loadRecord(), cached.serial == 1 || cached.source == Self.sourceRegistry {
            return Self.formatSerial(cached.serial)
        }
        guard let digest = computeDeviceDigest() else {
            return loadCachedFormattedSerial()
        }
        if let claimed = await claimFromRegistry(deviceHash: digest), claimed.serial >= 1 {
            let finalSerial = max(2, claimed.serial)
            saveRecord(
                MobileGuardianSerialRecord(
                    serial: finalSerial,
                    source: Self.sourceRegistry,
                    assigned_at: Int64(Date().timeIntervalSince1970)
                )
            )
            return Self.formatSerial(finalSerial)
        }
        return loadCachedFormattedSerial()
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

    private func computeDeviceDigest() -> String? {
        let seed: String
        #if canImport(UIKit)
        if let idfv = UIDevice.current.identifierForVendor?.uuidString, !idfv.isEmpty {
            seed = idfv
        } else {
            seed = loadOrCreateAnchor()
        }
        #else
        seed = loadOrCreateAnchor()
        #endif
        guard !seed.isEmpty else { return nil }
        return Self.sha256Hex(Self.digestSalt + seed)
    }

    private func loadOrCreateAnchor() -> String {
        if let existing = try? String(contentsOf: anchorURL, encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines),
           !existing.isEmpty {
            return existing
        }
        let fresh = UUID().uuidString
        try? FileManager.default.createDirectory(at: baseDir, withIntermediateDirectories: true)
        try? Data(fresh.utf8).write(to: anchorURL, options: .atomic)
        return fresh
    }

    private func claimFromRegistry(deviceHash: String) async -> MobileGuardianClaimResponse? {
        let nonce = Self.solvePoW(deviceHash: deviceHash)
        guard let body = try? JSONSerialization.data(withJSONObject: ["h": deviceHash, "n": nonce]) else {
            return nil
        }
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = 6
        cfg.timeoutIntervalForResource = 9
        let session = URLSession(configuration: cfg)
        defer { session.finishTasksAndInvalidate() }

        for raw in Self.registryClaimURLs {
            guard let url = URL(string: raw) else { continue }
            if let claimed = await claim(url: url, body: body, session: session) { return claimed }
        }
        return nil
    }

    private func claim(url: URL, body: Data, session: URLSession) async -> MobileGuardianClaimResponse? {
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.httpBody = body
        req.setValue("application/json; charset=utf-8", forHTTPHeaderField: "Content-Type")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        req.setValue("Claude-Shield/5.0.4 (iOS)", forHTTPHeaderField: "User-Agent")

        guard let (data, resp) = try? await session.data(for: req),
              let http = resp as? HTTPURLResponse,
              (200...299).contains(http.statusCode),
              let decoded = try? JSONDecoder().decode(MobileGuardianClaimResponse.self, from: data),
              decoded.serial >= 1 else {
            return nil
        }
        return decoded
    }

    public static func sha256Hex(_ input: String) -> String {
        SHA256.hash(data: Data(input.utf8)).map { String(format: "%02x", $0) }.joined()
    }

    public static func solvePoW(deviceHash: String) -> UInt64 {
        let prefix = Array((deviceHash + ":").utf8)
        var buf = [UInt8]()
        buf.reserveCapacity(prefix.count + 20)
        var nonce: UInt64 = 0
        while nonce < 1_000_000 {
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
        return 0
    }
}
