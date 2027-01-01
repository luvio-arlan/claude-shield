import CryptoKit
import Darwin
import Foundation

/// Release-only code. The client and GitHub Actions only ever need the public key.
@main
struct UpdateSigner {
    private enum Failure: String, Error {
        case key = "Publisher key unavailable, insecure permissions or public key mismatch."
        case input = "Invalid release input or hashes. Refusing to sign."
        case signature = "Release signature is missing or invalid."
        case usage = "Expected check, sign or verify."
    }

    private static func loadKey() throws -> SecureEnclave.P256.Signing.PrivateKey {
        let folder = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/Claude Shield Release")
        let dir = open(folder.path, O_DIRECTORY | O_NOFOLLOW | O_RDONLY | O_CLOEXEC)
        guard dir >= 0 else { throw Failure.key }
        defer { close(dir) }
        var attrs = stat()
        guard fstat(dir, &attrs) == 0, attrs.st_uid == geteuid(), attrs.st_mode & 0o777 == 0o700 else { throw Failure.key }
        let fd = openat(dir, "update-v1.sealed", O_RDONLY | O_NONBLOCK | O_NOFOLLOW | O_CLOEXEC)
        guard fd >= 0 else { throw Failure.key }
        let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        guard fstat(fd, &attrs) == 0, attrs.st_mode & S_IFMT == S_IFREG, attrs.st_nlink == 1,
              attrs.st_uid == geteuid(), attrs.st_mode & 0o777 == 0o600, (1...16384).contains(attrs.st_size),
              let wrapped = try handle.readToEnd(),
              let key = try? SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: wrapped),
              key.publicKey.x963Representation.base64EncodedString() == UpdateStatement.publisherKey else {
            throw Failure.key
        }
        return key
    }

    private static func digest(_ file: URL) throws -> String {
        let input = try FileHandle(forReadingFrom: file)
        defer { try? input.close() }
        var hash = SHA256()
        while let bytes = try input.read(upToCount: 262144), !bytes.isEmpty { hash.update(data: bytes) }
        return hash.finalize().map { String(format: "%02x", $0) }.joined()
    }

    private static func run(_ args: [String]) throws {
        if args == ["check"] {
            let key = try loadKey()
            let data = Data("Claude Shield publisher self-test".utf8)
            let sig = try key.signature(for: data)
            guard key.publicKey.isValidSignature(sig, for: data) else { throw Failure.key }
            print("Secure Enclave signing key matches the app's public key.")
            return
        }
        guard args.count == 4, ["verify", "sign"].contains(args[0]),
              UpdateStatement.version(in: args[1]) != nil else { throw Failure.usage }
        let tag = args[1]
        let folder = URL(fileURLWithPath: args[2], isDirectory: true)
        let notes = try String(contentsOfFile: args[3], encoding: .utf8)
        let zip = folder.appendingPathComponent(UpdateStatement.archiveName(tag))
        let dmg = folder.appendingPathComponent("Claude-Shield-\(tag)-macOS-arm64.dmg")
        let sums = folder.appendingPathComponent("SHA256SUMS.txt")
        let signature = folder.appendingPathComponent(UpdateStatement.signatureName)
        let zipSize = try zip.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0
        for file in [zip, dmg, sums] {
            let attr = try file.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
            guard attr.isRegularFile == true, attr.isSymbolicLink == false else { throw Failure.input }
        }
        let checksums = try Data(contentsOf: sums)
        guard let statement = UpdateStatement(tag: tag, zipSize: zipSize, checksums: checksums, notes: notes),
              !notes.isEmpty, try digest(zip) == statement.zipDigest,
              checksums.starts(with: try digest(dmg).utf8) else { throw Failure.input }
        if args[0] == "sign" {
            let proof = try loadKey().signature(for: statement.message).rawRepresentation
            guard statement.isAuthentic(proof) else { throw Failure.key }
            try proof.write(to: signature, options: .withoutOverwriting)
        }
        guard let bytes = try? Data(contentsOf: signature), statement.isAuthentic(bytes) else { throw Failure.signature }
        print("Verified independent P-256 signature for \(tag), both files and release notes.")
    }

    static func main() {
        do {
            umask(0o077)
            try run(Array(CommandLine.arguments.dropFirst()))
        } catch {
            let message = (error as? Failure)?.rawValue ?? "Signing or verification failed. Check files and the unlocked publisher Mac."
            FileHandle.standardError.write(Data((message + "\n").utf8))
            exit(1)
        }
    }
}
