import Foundation
import Security
#if canImport(UIKit)
import UIKit
#endif

public struct InstalledIOSProxyApp: Identifiable, Sendable, Equatable {
    public let id: String
    public let displayName: String
    public let scheme: String
    public let ruleClientId: String
    public let importModeLabel: String

    public init(
        id: String,
        displayName: String,
        scheme: String,
        ruleClientId: String,
        importModeLabel: String
    ) {
        self.id = id
        self.displayName = displayName
        self.scheme = scheme
        self.ruleClientId = ruleClientId
        self.importModeLabel = importModeLabel
    }
}

public struct IOSProxyImportResult: Sendable, Equatable {
    public let launched: Bool
    public let message: String
}

/// Ephemeral loopback-only (`127.0.0.1:0`) one-shot POSIX TCP HTTP server for handing off generated
/// anti-leak modules/plugins/rules directly to installed iOS proxy clients (`shadowrocket://`,
/// `surge:///install-module`, `loon://import`, `stash://install-override`, `sing-box://`).
///
/// Security invariants:
/// - Strictly binds to `127.0.0.1` (`INADDR_LOOPBACK`, never LAN/WAN).
/// - Gated by a 128-bit CSPRNG token in the request path.
/// - Serves ONLY `GET` / `HEAD` for the exact sanitized filename; auto-closes after TTL.
public final class LocalRuleHandoffServer: @unchecked Sendable {
    public static let shared = LocalRuleHandoffServer()

    private let lock = NSLock()
    private var activeServerFD: Int32 = -1
    private var activeSessionId: UInt64 = 0
    /// Token paths whose payload a proxy client actually fetched (honest delivery proof).
    private var deliveredPaths: Set<String> = []
    #if canImport(UIKit)
    private var bgTaskId: UIBackgroundTaskIdentifier = .invalid
    #endif

    private init() {}

    public static func sanitizeFilename(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed.count <= 80 else { return "claude-shield-rules.txt" }
        let allowed = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._-")
        guard trimmed.unicodeScalars.allSatisfy({ allowed.contains($0) }) else {
            return "claude-shield-rules.txt"
        }
        return trimmed
    }

    public static func generateToken() -> String {
        var bytes = [UInt8](repeating: 0, count: 16)
        let status = SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes)
        if status != errSecSuccess {
            for idx in bytes.indices {
                bytes[idx] = UInt8.random(in: 0...255)
            }
        }
        return bytes.map { String(format: "%02x", $0) }.joined()
    }

    public func publish(
        filename: String,
        mimeType: String,
        content: String,
        ttlSeconds: TimeInterval = 75
    ) -> String? {
        stopActive()

        let fd = socket(AF_INET, SOCK_STREAM, 0)
        guard fd >= 0 else { return nil }

        var yes: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, socklen_t(MemoryLayout<Int32>.size))
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, socklen_t(MemoryLayout<Int32>.size))

        var addr = sockaddr_in()
        addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = 0
        addr.sin_addr = in_addr(s_addr: UInt32(INADDR_LOOPBACK).bigEndian)

        let bindOK = withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                Darwin.bind(fd, sa, socklen_t(MemoryLayout<sockaddr_in>.size)) == 0
            }
        }
        guard bindOK, Darwin.listen(fd, 8) == 0 else {
            Darwin.close(fd)
            return nil
        }

        var boundAddr = sockaddr_in()
        var boundLen = socklen_t(MemoryLayout<sockaddr_in>.size)
        let gotName = withUnsafeMutablePointer(to: &boundAddr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                getsockname(fd, sa, &boundLen) == 0
            }
        }
        let port = UInt16(bigEndian: boundAddr.sin_port)
        guard gotName, port > 0 else {
            Darwin.close(fd)
            return nil
        }

        let safeName = Self.sanitizeFilename(filename)
        let token = Self.generateToken()
        let expectedPath = "/r/\(token)/\(safeName)"
        let payload = Data(content.utf8)
        let cleanMime = mimeType.isEmpty ? "text/plain; charset=utf-8" : mimeType

        lock.lock()
        activeSessionId &+= 1
        let sessionId = activeSessionId
        activeServerFD = fd
        lock.unlock()

        #if canImport(UIKit)
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.beginBackgroundAssertion(sessionId: sessionId)
        }
        #endif

        let clampedTTL = max(10, min(150, ttlSeconds))
        DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + clampedTTL) { [weak self] in
            self?.stopIfSession(sessionId)
        }

        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            self?.serveLoop(
                serverFD: fd,
                sessionId: sessionId,
                expectedPath: expectedPath,
                safeFilename: safeName,
                mimeType: cleanMime,
                payload: payload
            )
        }

        return "http://127.0.0.1:\(port)\(expectedPath)"
    }

    /// `true` only after a client completed a `GET` of this exact handoff URL.
    public func isDelivered(_ handoffURL: String) -> Bool {
        guard let path = URL(string: handoffURL)?.path, !path.isEmpty else { return false }
        lock.lock()
        defer { lock.unlock() }
        return deliveredPaths.contains(path)
    }

    private func markDelivered(_ path: String) {
        lock.lock()
        if deliveredPaths.count > 32 { deliveredPaths.removeAll() }
        deliveredPaths.insert(path)
        lock.unlock()
    }

    public func stopActive() {
        lock.lock()
        let fd = activeServerFD
        activeServerFD = -1
        activeSessionId &+= 1
        lock.unlock()
        if fd >= 0 {
            Darwin.shutdown(fd, SHUT_RDWR)
            Darwin.close(fd)
        }
        #if canImport(UIKit)
        DispatchQueue.main.async { [weak self] in
            self?.endBackgroundAssertion()
        }
        #endif
    }

    private func stopIfSession(_ sessionId: UInt64) {
        lock.lock()
        let matches = (activeSessionId == sessionId)
        let fd = matches ? activeServerFD : -1
        if matches {
            activeServerFD = -1
        }
        lock.unlock()
        if fd >= 0 {
            Darwin.shutdown(fd, SHUT_RDWR)
            Darwin.close(fd)
        }
        if matches {
            #if canImport(UIKit)
            DispatchQueue.main.async { [weak self] in
                self?.endBackgroundAssertion()
            }
            #endif
        }
    }

    #if canImport(UIKit)
    private func beginBackgroundAssertion(sessionId: UInt64) {
        endBackgroundAssertion()
        bgTaskId = UIApplication.shared.beginBackgroundTask(withName: "ClaudeShieldRuleHandoff") { [weak self] in
            self?.stopIfSession(sessionId)
        }
    }

    private func endBackgroundAssertion() {
        if bgTaskId != .invalid {
            let id = bgTaskId
            bgTaskId = .invalid
            UIApplication.shared.endBackgroundTask(id)
        }
    }
    #endif

    private func serveLoop(
        serverFD: Int32,
        sessionId: UInt64,
        expectedPath: String,
        safeFilename: String,
        mimeType: String,
        payload: Data
    ) {
        var served = 0
        while served < 16 {
            var clientAddr = sockaddr_in()
            var clientLen = socklen_t(MemoryLayout<sockaddr_in>.size)
            let clientFD = withUnsafeMutablePointer(to: &clientAddr) { ptr in
                ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                    Darwin.accept(serverFD, sa, &clientLen)
                }
            }
            if clientFD < 0 {
                break
            }
            served += 1
            handleClient(
                clientFD: clientFD,
                expectedPath: expectedPath,
                safeFilename: safeFilename,
                mimeType: mimeType,
                payload: payload
            )
            Darwin.close(clientFD)
        }
        stopIfSession(sessionId)
    }

    private func handleClient(
        clientFD: Int32,
        expectedPath: String,
        safeFilename: String,
        mimeType: String,
        payload: Data
    ) {
        var noSigPipe: Int32 = 1
        setsockopt(clientFD, SOL_SOCKET, SO_NOSIGPIPE, &noSigPipe, socklen_t(MemoryLayout<Int32>.size))
        var tv = timeval(tv_sec: 3, tv_usec: 0)
        setsockopt(clientFD, SOL_SOCKET, SO_RCVTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))
        setsockopt(clientFD, SOL_SOCKET, SO_SNDTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))

        var buf = [UInt8](repeating: 0, count: 2048)
        let n = Darwin.recv(clientFD, &buf, buf.count, 0)
        guard n > 0 else { return }
        let reqText = String(decoding: buf.prefix(n), as: UTF8.self)
        let firstLine = reqText.split(separator: "\r\n", maxSplits: 1).first
            ?? reqText.split(separator: "\n", maxSplits: 1).first
            ?? ""
        let parts = firstLine.split(separator: " ")
        let method = parts.first.map { String($0).uppercased() } ?? ""
        let rawPath = parts.dropFirst().first.map { String($0).split(separator: "?").first.map(String.init) ?? "" } ?? ""

        let response: Data
        if method != "GET" && method != "HEAD" {
            response = Data("HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".utf8)
        } else if rawPath != expectedPath {
            response = Data("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".utf8)
        } else {
            let header = """
            HTTP/1.1 200 OK\r
            Content-Type: \(mimeType)\r
            Content-Disposition: attachment; filename="\(safeFilename)"\r
            Content-Length: \(payload.count)\r
            Cache-Control: no-store\r
            X-Content-Type-Options: nosniff\r
            Connection: close\r
            \r\n
            """
            var out = Data(header.utf8)
            if method == "GET" {
                out.append(payload)
            }
            response = out
        }

        let fullySent: Bool = response.withUnsafeBytes { rawBuf in
            guard let base = rawBuf.baseAddress else { return false }
            var sent = 0
            while sent < rawBuf.count {
                let w = Darwin.send(clientFD, base.advanced(by: sent), rawBuf.count - sent, 0)
                if w <= 0 { break }
                sent += w
            }
            return sent == rawBuf.count
        }
        if fullySent && method == "GET" && rawPath == expectedPath {
            markDelivered(expectedPath)
        }
    }
}

/// Detects locally installed iOS proxy apps (declared in `LSApplicationQueriesSchemes`) and launches
/// native 1-tap auto-import via `LocalRuleHandoffServer`.
public enum LocalIOSProxyDetector {
    private static let catalog: [InstalledIOSProxyApp] = [
        InstalledIOSProxyApp(
            id: "shadowrocket",
            displayName: "Shadowrocket (小火箭)",
            scheme: "shadowrocket",
            ruleClientId: "shadowrocket",
            importModeLabel: "一键安装防泄露模块"
        ),
        InstalledIOSProxyApp(
            id: "surge",
            displayName: "Surge",
            scheme: "surge",
            ruleClientId: "surge",
            importModeLabel: "一键安装 Surge 模块"
        ),
        InstalledIOSProxyApp(
            id: "loon",
            displayName: "Loon",
            scheme: "loon",
            ruleClientId: "loon",
            importModeLabel: "一键导入 Loon 插件"
        ),
        InstalledIOSProxyApp(
            id: "stash",
            displayName: "Stash",
            scheme: "stash",
            ruleClientId: "clash",
            importModeLabel: "一键安装覆写配置"
        ),
        InstalledIOSProxyApp(
            id: "singbox",
            displayName: "sing-box",
            scheme: "sing-box",
            ruleClientId: "singbox",
            importModeLabel: "一键导入远端配置"
        ),
        InstalledIOSProxyApp(
            id: "clash",
            displayName: "Clash / Mihomo",
            scheme: "clash",
            ruleClientId: "clash",
            importModeLabel: "一键跳转配置"
        ),
    ]

    public static func buildDeepLinkURL(
        appId: String,
        localHttpURL: String,
        profileName: String = "Claude Shield"
    ) -> URL? {
        var allowed = CharacterSet.urlQueryAllowed
        allowed.remove(charactersIn: ":/?#[]@!$&'()*+,;=")
        guard let encURL = localHttpURL.addingPercentEncoding(withAllowedCharacters: allowed),
              let encName = profileName.addingPercentEncoding(withAllowedCharacters: allowed) else {
            return nil
        }
        let raw: String
        switch appId {
        case "shadowrocket":
            raw = "shadowrocket://install?module=\(encURL)"
        case "surge":
            raw = "surge:///install-module?url=\(encURL)"
        case "loon":
            raw = "loon://import?plugin=\(encURL)"
        case "stash":
            raw = "stash://install-override?url=\(encURL)"
        case "singbox":
            raw = "sing-box://import-remote-profile?url=\(encURL)#\(encName)"
        case "clash":
            raw = "clash://install-config?url=\(encURL)&name=\(encName)"
        default:
            return nil
        }
        return URL(string: raw)
    }

    public static func exportTempRuleFileURL(for bundle: MobileRuleBundle) -> URL? {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("claude-shield-rules", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let safeName = LocalRuleHandoffServer.sanitizeFilename(bundle.filename)
        let fileURL = dir.appendingPathComponent(safeName)
        do {
            try Data(bundle.content.utf8).write(to: fileURL, options: .atomic)
            return fileURL
        } catch {
            return nil
        }
    }

    #if canImport(UIKit)
    @MainActor
    public static func detectInstalled() -> [InstalledIOSProxyApp] {
        catalog.filter { app in
            if let url = URL(string: "\(app.scheme)://"), UIApplication.shared.canOpenURL(url) {
                return true
            }
            if app.id == "surge",
               let surge3 = URL(string: "surge3://"),
               UIApplication.shared.canOpenURL(surge3) {
                return true
            }
            return false
        }
    }

    /// Clients that run mihomo and accept a complete profile with `proxy-providers`.
    public static let managedProfileAppIds: Set<String> = ["stash", "clash"]

    /// One-tap setup: serve the complete profile on loopback and deep-link the client to install it.
    /// Returns the handoff URL so the caller can poll `isDelivered` instead of guessing success.
    @MainActor
    public static func launchManagedImport(
        app: InstalledIOSProxyApp,
        bundle: MobileRuleBundle
    ) async -> String? {
        guard managedProfileAppIds.contains(app.id),
              let handoffURL = LocalRuleHandoffServer.shared.publish(
                  filename: bundle.filename,
                  mimeType: bundle.mime_type,
                  content: bundle.content,
                  ttlSeconds: 150
              ) else { return nil }
        let link: URL?
        if app.id == "stash" {
            var allowed = CharacterSet.urlQueryAllowed
            allowed.remove(charactersIn: ":/?#[]@!$&'()*+,;=")
            link = handoffURL.addingPercentEncoding(withAllowedCharacters: allowed)
                .flatMap { URL(string: "stash://install-config?url=\($0)") }
        } else {
            link = buildDeepLinkURL(appId: app.id, localHttpURL: handoffURL, profileName: bundle.display_name)
        }
        guard let link, await UIApplication.shared.open(link) else {
            LocalRuleHandoffServer.shared.stopActive()
            return nil
        }
        return handoffURL
    }

    @MainActor
    public static func launchDirectImport(
        app: InstalledIOSProxyApp,
        bundle: MobileRuleBundle
    ) async -> IOSProxyImportResult {
        UIPasteboard.general.string = bundle.content
        guard let handoffURL = LocalRuleHandoffServer.shared.publish(
            filename: bundle.filename,
            mimeType: bundle.mime_type,
            content: bundle.content
        ),
        let deepLink = buildDeepLinkURL(appId: app.id, localHttpURL: handoffURL) else {
            return IOSProxyImportResult(
                launched: false,
                message: "规则已复制，请打开 \(app.displayName) 手动导入"
            )
        }
        let opened = await UIApplication.shared.open(deepLink)
        if opened {
            return IOSProxyImportResult(
                launched: true,
                message: "已打开 \(app.displayName)，在弹窗里点「安装」即可"
            )
        }
        return IOSProxyImportResult(
            launched: false,
            message: "没能打开 \(app.displayName)，规则已复制，可手动粘贴"
        )
    }
    #endif
}
