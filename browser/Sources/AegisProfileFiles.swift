import Darwin
import Foundation

/// Profile metadata is small, private, and never read through links. Keep the
/// directory descriptor pinned until the atomic replacement is complete.
enum AegisProfileFiles {
    private static let limit = 16 * 1024 * 1024

    static func validID(_ id: String) -> Bool {
        !id.isEmpty && id.utf8.count <= 64 && id.allSatisfy {
            $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_")
        }
    }

    static func file(_ name: String, profileID: String) -> URL {
        AegisSession.directory
            .appendingPathComponent("profiles", isDirectory: true)
            .appendingPathComponent(validID(profileID) ? profileID : ".invalid", isDirectory: true)
            .appendingPathComponent(name)
    }

    private static func failure() -> CocoaError {
        CocoaError(errno == ENOENT ? .fileReadNoSuchFile : .fileReadUnknown)
    }

    private static func withParent<T>(_ url: URL, create: Bool, body: (Int32, String) throws -> T) throws -> T {
        let root = AegisSession.directory
        let base = root.pathComponents
        let parts = Array(url.pathComponents.dropFirst(base.count))
        let legacy = parts == ["session.json"]
        guard url.isFileURL, url.pathComponents.starts(with: base),
              legacy || (parts.count == 3 && parts[0] == "profiles" && validID(parts[1])
                         && ["session.json", "store.json", "downloads.json"].contains(parts[2])),
              let name = parts.last else { throw CocoaError(.fileReadInvalidFileName) }
        if create {
            try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true,
                                                    attributes: [.posixPermissions: 0o700])
        }
        let flags = O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW
        func secure(_ descriptor: Int32) throws {
            var info = stat()
            guard fstat(descriptor, &info) == 0, info.st_uid == geteuid(),
                  info.st_mode & 0o077 == 0 || fchmod(descriptor, 0o700) == 0 else {
                throw CocoaError(.fileReadNoPermission)
            }
        }
        var fd = open(root.path, flags)
        guard fd >= 0 else { throw failure() }
        defer { close(fd) }
        try secure(fd)
        for part in parts.dropLast() {
            if create && mkdirat(fd, part, 0o700) != 0 && errno != EEXIST { throw failure() }
            let next = openat(fd, part, flags)
            guard next >= 0 else { throw failure() }
            close(fd)
            fd = next
            try secure(fd)
        }
        return try body(fd, name)
    }

    static func read(_ url: URL) throws -> Data {
        try withParent(url, create: false) { dir, name in
            let file = openat(dir, name, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
            guard file >= 0 else { throw failure() }
            let handle = FileHandle(fileDescriptor: file, closeOnDealloc: true)
            defer { try? handle.close() }
            var info = stat()
            guard fstat(file, &info) == 0, (info.st_mode & S_IFMT) == S_IFREG,
                  info.st_nlink == 1, info.st_uid == geteuid(), info.st_size <= limit,
                  info.st_mode & 0o077 == 0 || fchmod(file, 0o600) == 0,
                  let data = try handle.read(upToCount: Int(info.st_size) + 1),
                  data.count == info.st_size else { throw CocoaError(.fileReadCorruptFile) }
            return data
        }
    }

    static func write(_ data: Data, to url: URL) throws {
        guard data.count <= limit else { throw CocoaError(.fileWriteInvalidFileName) }
        try withParent(url, create: true) { dir, name in
            var info = stat()
            if fstatat(dir, name, &info, AT_SYMLINK_NOFOLLOW) == 0 {
                guard (info.st_mode & S_IFMT) == S_IFREG, info.st_nlink == 1,
                      info.st_uid == geteuid() else { throw CocoaError(.fileWriteNoPermission) }
            } else if errno != ENOENT {
                throw CocoaError(.fileWriteNoPermission)
            }
            let temp = ".\(name).\(UUID().uuidString).tmp"
            let file = openat(dir, temp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0o600)
            guard file >= 0 else { throw CocoaError(.fileWriteUnknown) }
            let handle = FileHandle(fileDescriptor: file, closeOnDealloc: true)
            defer { try? handle.close(); unlinkat(dir, temp, 0) }
            try handle.write(contentsOf: data)
            try handle.synchronize()
            guard renameat(dir, temp, dir, name) == 0 else { throw CocoaError(.fileWriteUnknown) }
        }
    }
}
