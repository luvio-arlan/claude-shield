import Darwin
import Foundation

/// Only counts can cross from the scheduled patrol to the lock screen. Older
/// pending files can contain arbitrary alert text, including IPs and process names.
struct PatrolNotice: Decodable, Sendable {
    let unix_ts: Int64
    let alerts: UInt16?
    let repaired: UInt16?

    var title: String { "Claude Shield · 每日巡检" }
    var body: String {
        if let alerts, alerts > 0 { return "发现 \(alerts) 项需要核对的问题，请打开控制台查看。" }
        if let repaired, repaired > 0 { return "已处理 \(repaired) 项设置，请打开控制台查看。" }
        return "巡检有新结果，请打开控制台查看。"
    }
    var sound: String? { (alerts ?? 0) > 0 ? "Sosumi" : nil }

    /// Take a single-use notification without traversing links, waiting on
    /// special files or recursively removing a directory placed at this path.
    static func claim(in directory: URL, now: Date) -> Self? {
        let dir = open(directory.path, O_DIRECTORY | O_RDONLY | O_NOFOLLOW | O_CLOEXEC)
        guard dir >= 0 else { return nil }
        defer { close(dir) }
        let name = "pending_patrol_notify.json"
        var info = stat()
        guard fstat(dir, &info) == 0, info.st_uid == geteuid(), info.st_mode & 0o022 == 0,
              fstatat(dir, name, &info, AT_SYMLINK_NOFOLLOW) == 0,
              (info.st_mode & S_IFMT) == S_IFREG, info.st_uid == geteuid(), info.st_nlink == 1 else { return nil }
        let claimed = ".patrol-\(UUID().uuidString).tmp"
        guard renameatx_np(dir, name, dir, claimed, UInt32(RENAME_EXCL)) == 0 else { return nil }
        defer { _ = unlinkat(dir, claimed, 0) }
        let fd = openat(dir, claimed, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
        guard fd >= 0 else { return nil }
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        defer { try? file.close() }
        var opened = stat()
        guard fstat(fd, &opened) == 0, (opened.st_mode & S_IFMT) == S_IFREG,
              opened.st_ino == info.st_ino, opened.st_dev == info.st_dev, opened.st_nlink == 1,
              opened.st_uid == geteuid(), (1...16384).contains(opened.st_size),
              let data = try? file.read(upToCount: 16_385), data.count == opened.st_size,
              let notice = try? JSONDecoder().decode(Self.self, from: data),
              (0...900).contains(now.timeIntervalSince1970 - Double(notice.unix_ts)) else { return nil }
        return notice
    }
}
