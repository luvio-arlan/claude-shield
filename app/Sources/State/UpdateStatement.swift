import CryptoKit
import Foundation

/// Shared by the Mac app and the release signer. Only the public key is compiled into the app.
/// The exact two-line manifest also binds both filenames, the OS, architecture and both hashes.
struct UpdateStatement: Equatable, Sendable {
    static let publisherKey = "BPALtJ6NY98s1CxTEQN7XkzcRIEjUAZzMckk1DdgRNZ2IHmmM6sQiW0pCnS7XKCw7lzmawBzIuFW1dKL/GdOXZ8="
    static let signatureName = "SHA256SUMS.txt.sig"
    static let signatureLength = 64
    static let checksumLimit = 65_536
    static let archiveLimit = 64 * 1024 * 1024

    let tag: String
    let zipSize: Int
    let zipDigest: String
    let message: Data

    static func version(in tag: String) -> String? {
        guard tag.utf8.count <= 60, tag.first == "v" else { return nil }
        let version = tag.dropFirst()
        let parts = version.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 3, parts.allSatisfy({ part in
            guard let n = Int(part), n >= 0 else { return false }
            return String(n) == part
        }) else { return nil }
        return String(version)
    }

    static func archiveName(_ tag: String) -> String {
        "Claude-Shield-\(tag)-macOS-arm64.zip"
    }

    init?(tag: String, zipSize: Int, checksums: Data, notes: String) {
        guard Self.version(in: tag) != nil, (1...Self.archiveLimit).contains(zipSize),
              (1...Self.checksumLimit).contains(checksums.count),
              let text = String(data: checksums, encoding: .ascii) else { return nil }
        let rows = text.split(separator: "\n", omittingEmptySubsequences: false)
        guard rows.count == 3, rows[2].isEmpty else { return nil }
        func digest(_ row: Substring, file: String) -> String? {
            let hex = row.prefix(64)
            guard hex.count == 64, hex.allSatisfy({ $0.isHexDigit && !$0.isUppercase }),
                  row.dropFirst(64) == "  " + file else { return nil }
            return String(hex)
        }
        guard digest(rows[0], file: "Claude-Shield-\(tag)-macOS-arm64.dmg") != nil,
              let zipDigest = digest(rows[1], file: Self.archiveName(tag)) else { return nil }
        // GitHub's API can change newline style at the Markdown boundary.
        let normalized = notes.replacingOccurrences(of: "\r\n", with: "\n").trimmingCharacters(in: .newlines)
        let noteHash = Data(SHA256.hash(data: Data(normalized.utf8))).base64EncodedString()
        let context = "com.local.claude.shield/update/v1\nluvio-arlan/claude-shield\nmacOS-arm64\n"
        self.message = Data("\(context)\(tag)\n\(zipSize)\n\(noteHash)\n".utf8) + checksums
        self.tag = tag
        self.zipSize = zipSize
        self.zipDigest = zipDigest
    }

    func matches(_ bytes: Data, key: P256.Signing.PublicKey) -> Bool {
        guard bytes.count == Self.signatureLength,
              let signature = try? P256.Signing.ECDSASignature(rawRepresentation: bytes) else { return false }
        return key.isValidSignature(signature, for: message)
    }

    func isAuthentic(_ signature: Data) -> Bool {
        guard let raw = Data(base64Encoded: Self.publisherKey),
              let pinned = try? P256.Signing.PublicKey(x963Representation: raw) else { return false }
        return matches(signature, key: pinned)
    }
}
