import Foundation
import CryptoKit
import Darwin
import Security
import os

// MARK: - GitHub Auto-Updater (Pinned P-256 publisher, gated downloads, SHA-256)

extension AppReleaseConfig {
    static let githubRepo = "luvio-arlan/claude-shield"

    static var currentArch: String {
        #if arch(arm64)
        return "arm64"
        #else
        return "x86_64"
        #endif
    }

    static func normalizedVersion(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let withoutV = trimmed.hasPrefix("v") || trimmed.hasPrefix("V") ? String(trimmed.dropFirst()) : trimmed
        let withoutBuild = withoutV.split(separator: "+", maxSplits: 1).first.map(String.init) ?? withoutV
        return withoutBuild.split(separator: "-", maxSplits: 1).first.map(String.init) ?? withoutBuild
    }

    static func isVersion(_ remote: String, newerThan local: String) -> Bool {
        let rParts = normalizedVersion(remote).split(separator: ".").map { Int($0) ?? 0 }
        let lParts = normalizedVersion(local).split(separator: ".").map { Int($0) ?? 0 }
        for i in 0..<max(rParts.count, lParts.count) {
            let rv = i < rParts.count ? rParts[i] : 0
            let lv = i < lParts.count ? lParts[i] : 0
            if rv != lv { return rv > lv }
        }
        return false
    }
}

struct GitHubReleaseAsset: Codable, Sendable {
    let name: String
    let browser_download_url: String
    let size: Int
}

struct GitHubRelease: Codable, Sendable {
    let tag_name: String
    let name: String?
    let body: String?
    let html_url: String
    let published_at: String?
    let draft: Bool?
    let prerelease: Bool?
    let assets: [GitHubReleaseAsset]
}

struct AppUpdateHighlight: Equatable, Sendable {
    let title: String
    let detail: String?
}

enum AppUpdatePhase: Equatable {
    case idle, checking
    case upToDate(String)
    case available(AppUpdateInfo)
    case downloading(AppUpdateInfo)
    case installing(AppUpdateInfo, String)
    case failed(String)

    var info: AppUpdateInfo? {
        switch self {
        case .available(let i), .downloading(let i), .installing(let i, _): return i
        default: return nil
        }
    }

    var isBusy: Bool {
        switch self {
        case .checking, .downloading, .installing: return true
        default: return false
        }
    }
}

private final class DownloadProgressBridge: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    private let onProgress: @Sendable (Double) -> Void
    private let stateLock = NSLock()
    private var continuation: CheckedContinuation<URL, Error>?
    private var activeTask: URLSessionDownloadTask?
    private var lastReportedPct: Double = -1
    private var lastReportedAt: CFAbsoluteTime = 0

    private let expectedSize: Int
    init(expectedSize: Int, onProgress: @escaping @Sendable (Double) -> Void) {
        self.expectedSize = expectedSize
        self.onProgress = onProgress
    }

    private func takeContinuationOnce() -> CheckedContinuation<URL, Error>? {
        stateLock.lock(); defer { stateLock.unlock() }
        let cont = continuation; continuation = nil; activeTask = nil
        return cont
    }

    func download(url: URL, session: URLSession) async throws -> URL {
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { cont in
                var req = URLRequest(url: url)
                req.setValue("Claude-Shield/\(AppReleaseConfig.currentVersion)", forHTTPHeaderField: "User-Agent")
                stateLock.lock()
                guard !Task.isCancelled else {
                    stateLock.unlock()
                    cont.resume(throwing: CancellationError())
                    return
                }
                let task = session.downloadTask(with: req)
                continuation = cont; activeTask = task
                stateLock.unlock()
                task.resume()
            }
        } onCancel: {
            self.stateLock.lock(); let task = self.activeTask; self.stateLock.unlock()
            task?.cancel()
        }
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64, totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        guard totalBytesWritten <= expectedSize else {
            downloadTask.cancel()
            takeContinuationOnce()?.resume(throwing: GitHubUpdater.UpdateError.invalidResponse)
            return
        }
        // The signed size stays available even for a chunked download.
        let pct = min(1.0, max(0.0, Double(totalBytesWritten) / Double(expectedSize)))
        let now = CFAbsoluteTimeGetCurrent()
        let emitted: Double? = stateLock.withLock {
            let clamped = max(lastReportedPct, pct)
            if clamped < 1.0 && (clamped - lastReportedPct < 0.005) && (now - lastReportedAt < 0.05) { return nil }
            lastReportedPct = clamped; lastReportedAt = now
            return clamped
        }
        if let emitted { onProgress(emitted) }
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        guard let cont = takeContinuationOnce() else { return }
        guard let http = downloadTask.response as? HTTPURLResponse, http.statusCode == 200,
              (try? location.resourceValues(forKeys: [.fileSizeKey]).fileSize) == expectedSize else {
            cont.resume(throwing: GitHubUpdater.UpdateError.invalidResponse)
            return
        }
        let tempCopy = FileManager.default.temporaryDirectory.appendingPathComponent("claude-shield-dl-\(UUID().uuidString).zip")
        do { try FileManager.default.moveItem(at: location, to: tempCopy); cont.resume(returning: tempCopy) }
        catch { cont.resume(throwing: error) }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        if let nextURL = request.url, GitHubUpdater.isTrustedGitHubURL(nextURL) {
            completionHandler(request)
        } else {
            completionHandler(nil)
            takeContinuationOnce()?.resume(throwing: GitHubUpdater.UpdateError.untrustedDownloadHost)
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        guard let error, let cont = takeContinuationOnce() else { return }
        cont.resume(throwing: error)
    }
}

private final class TrustedRedirectDelegate: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(request.url.flatMap { GitHubUpdater.isTrustedGitHubURL($0) ? request : nil })
    }
}

enum GitHubUpdater {
    enum UpdateError: LocalizedError {
        case routeChanged
        case invalidURL, untrustedDownloadHost, httpStatus(Int), invalidResponse
        case unverifiedRelease, readOnlyInstall, checksumMismatch
        case extractFailed, appNotFoundInArchive, bundleIdentifierMismatch, signatureVerificationFailed

        var errorDescription: String? {
            switch self {
            case .routeChanged: return "防护线路已变化，请核验后重新检查更新"
            case .invalidURL: return "更新地址无效"
            case .invalidResponse: return "更新信息不完整或格式异常，请稍后重试"
            case .untrustedDownloadHost: return "更新下载地址不在受信任的 GitHub 域名白名单中，已中止更新"
            case .httpStatus(let code): return "GitHub 接口返回异常（HTTP \(code)）"
            case .unverifiedRelease: return "无法验证更新签名或发布清单，已停止更新。当前版本仍可使用。"
            case .readOnlyInstall: return "应用所在位置不可写，请移到「应用程序」文件夹后重新打开。"
            case .checksumMismatch: return "安装包完整性核对未通过，已中止更新以保障安全"
            case .extractFailed: return "解压更新包失败，请检查磁盘空间后重试"
            case .appNotFoundInArchive: return "更新包中未找到 Claude Shield.app"
            case .bundleIdentifierMismatch: return "更新包 Bundle ID 或版本校验不匹配，已中止替换"
            case .signatureVerificationFailed: return "新版本应用签名核对未通过，已中止替换以保障安全"
            }
        }
    }

    static func isTrustedGitHubURL(_ url: URL) -> Bool {
        guard url.scheme?.lowercased() == "https",
              url.port == nil,
              url.user == nil, url.password == nil,
              let host = url.host?.lowercased() else { return false }
        let path = url.path.lowercased()
        let repo = AppReleaseConfig.githubRepo.lowercased()
        if host == "github.com" { return path == "/\(repo)" || path.hasPrefix("/\(repo)/") }
        if host == "api.github.com" { return path.hasPrefix("/repos/\(repo)/") }
        return host == "objects.githubusercontent.com"
            || host == "release-assets.githubusercontent.com"
            || host == "github-releases.githubusercontent.com"
    }

    enum InstalledIdentity: Equatable {
        case adHoc
        case developer(String)

        init?(flags: UInt32, team: String?) {
            if SecCodeSignatureFlags(rawValue: flags).contains(.adhoc), team == nil {
                self = .adHoc
            } else if !SecCodeSignatureFlags(rawValue: flags).contains(.adhoc),
                      let team, team.range(of: #"\A[A-Z0-9]{10}\z"#, options: .regularExpression) != nil {
                self = .developer(team)
            } else {
                return nil
            }
        }

        var teamID: String? {
            if case let .developer(team) = self { return team }
            return nil
        }
    }

    static func currentAppTeamID() -> String? { currentIdentity()?.teamID }

    static func currentIdentity() -> InstalledIdentity? {
        var code: SecCode?
        guard SecCodeCopySelf(SecCSFlags(), &code) == errSecSuccess, let code else { return nil }
        var staticCode: SecStaticCode?
        guard SecCodeCopyStaticCode(code, SecCSFlags(), &staticCode) == errSecSuccess, let staticCode else { return nil }
        var infoCF: CFDictionary?
        guard SecCodeCopySigningInformation(staticCode, SecCSFlags(rawValue: kSecCSSigningInformation), &infoCF) == errSecSuccess,
              let info = infoCF as? [String: Any],
              let flags = info[kSecCodeInfoFlags as String] as? NSNumber else { return nil }
        return InstalledIdentity(flags: flags.uint32Value, team: info[kSecCodeInfoTeamIdentifier as String] as? String)
    }

    // Release archives have no links. Reject internal as well as escaping links and special files.
    static func hasEscapingSymlink(in root: URL) -> Bool {
        var failed = false
        guard let items = FileManager.default.enumerator(at: root, includingPropertiesForKeys: nil,
                                                         errorHandler: { _, _ in failed = true; return false }) else { return true }
        for case let url as URL in items {
            var item = stat()
            guard lstat(url.path, &item) == 0, item.st_uid == geteuid(), item.st_mode & 0o7022 == 0 else { return true }
            switch item.st_mode & S_IFMT {
            case S_IFREG: if item.st_nlink != 1 { return true }
            case S_IFDIR: break
            default: return true
            }
        }
        return failed
    }

    private static func fetchData(url: URL, accept: String?, route: UpdateRoute, limit: Int) async throws -> Data {
        guard isTrustedGitHubURL(url) else { throw UpdateError.untrustedDownloadHost }
        var req = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalAndRemoteCacheData)
        req.setValue("Claude-Shield/\(AppReleaseConfig.currentVersion)", forHTTPHeaderField: "User-Agent")
        req.setValue("no-cache", forHTTPHeaderField: "Cache-Control")
        if let accept { req.setValue(accept, forHTTPHeaderField: "Accept") }
        let session = URLSession(configuration: route.configuration(for: .metadata),
                                 delegate: TrustedRedirectDelegate(), delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        let (bytes, response) = try await session.bytes(for: req)
        guard let http = response as? HTTPURLResponse else { throw UpdateError.invalidResponse }
        guard http.statusCode == 200 else { throw UpdateError.httpStatus(http.statusCode) }
        guard http.expectedContentLength <= limit else { throw UpdateError.invalidResponse }
        var data = Data()
        for try await byte in bytes {
            guard data.count < limit else { throw UpdateError.invalidResponse }
            data.append(byte)
        }
        return data
    }

    private static let fallbackNotesSummary = "包含最新安全防护优化与体验改进"
    private static let markdownLink = try? NSRegularExpression(pattern: #"\[([^\]]+)\]\([^\)]+\)"#)
    private static let stopHeadingKeywords = ["发行文件", "安装镜像", "安装包", "校验", "下载说明", "assets", "checksum", "downloads", "sha256"]

    static func cleanMarkdownInline(_ raw: String) -> String {
        var s = raw
        if let linkRe = markdownLink {
            s = linkRe.stringByReplacingMatches(in: s, range: NSRange(s.startIndex..<s.endIndex, in: s), withTemplate: "$1")
        }
        s = s.replacingOccurrences(of: "**", with: "").replacingOccurrences(of: "__", with: "").replacingOccurrences(of: "`", with: "")
        while s.contains("  ") { s = s.replacingOccurrences(of: "  ", with: " ") }
        return s.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func trimClause(_ text: String, maxChars: Int) -> String {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.count > maxChars else { return trimmed }
        let prefix = String(trimmed.prefix(maxChars))
        for sep in ["。", "；", ";", ". "] {
            if let idx = prefix.range(of: sep, options: .backwards)?.lowerBound,
               prefix.distance(from: prefix.startIndex, to: idx) >= maxChars / 2 {
                return String(prefix[..<idx]) + (sep == ". " ? "." : sep)
            }
        }
        return prefix.trimmingCharacters(in: CharacterSet(charactersIn: "，,、：: ")) + "…"
    }

    private static func stripBulletPrefix(_ trimmed: String) -> String? {
        for prefix in ["- ", "* ", "• "] where trimmed.hasPrefix(prefix) {
            return String(trimmed.dropFirst(prefix.count)).trimmingCharacters(in: .whitespaces)
        }
        return nil
    }

    private static func splitHighlight(_ rawBullet: String) -> AppUpdateHighlight? {
        if rawBullet.hasPrefix("**"),
           let closeRange = rawBullet.range(of: "**", range: rawBullet.index(rawBullet.startIndex, offsetBy: 2)..<rawBullet.endIndex) {
            let title = cleanMarkdownInline(String(rawBullet[rawBullet.index(rawBullet.startIndex, offsetBy: 2)..<closeRange.lowerBound]))
                .trimmingCharacters(in: CharacterSet(charactersIn: "：: "))
            let detail = cleanMarkdownInline(String(rawBullet[closeRange.upperBound...]))
                .trimmingCharacters(in: CharacterSet(charactersIn: "：:—–- "))
            guard !title.isEmpty else { return nil }
            return AppUpdateHighlight(title: title, detail: detail.isEmpty ? nil : trimClause(detail, maxChars: 96))
        }
        let clean = cleanMarkdownInline(rawBullet)
        guard !clean.isEmpty else { return nil }
        for sep in ["：", ": "] {
            if let r = clean.range(of: sep), clean.distance(from: clean.startIndex, to: r.lowerBound) <= 28 {
                let title = String(clean[..<r.lowerBound]).trimmingCharacters(in: .whitespaces)
                let detail = String(clean[r.upperBound...]).trimmingCharacters(in: .whitespaces)
                if !title.isEmpty { return AppUpdateHighlight(title: title, detail: detail.isEmpty ? nil : trimClause(detail, maxChars: 96)) }
            }
        }
        return AppUpdateHighlight(title: trimClause(clean, maxChars: 64), detail: nil)
    }

    static func parseReleaseNotes(_ raw: String?) -> (highlights: [AppUpdateHighlight], summary: String) {
        guard let raw, !raw.isEmpty else { return ([], fallbackNotesSummary) }
        var highlights: [AppUpdateHighlight] = []
        var fallbackLines: [String] = []
        var inCodeFence = false
        for line in raw.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n") {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.hasPrefix("```") { inCodeFence.toggle(); continue }
            if inCodeFence || trimmed.isEmpty || trimmed.hasPrefix("---") || trimmed.hasPrefix("***") || trimmed.hasPrefix(">") { continue }
            if trimmed.hasPrefix("#") {
                let heading = trimmed.drop(while: { $0 == "#" || $0 == " " }).lowercased()
                if stopHeadingKeywords.contains(where: { heading.contains($0) }) { break }
                continue
            }
            let indent = line.prefix(while: { $0 == " " || $0 == "\t" }).reduce(0) { $0 + ($1 == "\t" ? 4 : 1) }
            if let bulletBody = stripBulletPrefix(trimmed) {
                if indent >= 2 {
                    if let last = highlights.last, last.detail == nil {
                        let sub = cleanMarkdownInline(bulletBody)
                        if !sub.isEmpty { highlights[highlights.count - 1] = AppUpdateHighlight(title: last.title, detail: trimClause(sub, maxChars: 96)) }
                    }
                    continue
                }
                guard highlights.count < 4 else { continue }
                if let item = splitHighlight(bulletBody) { highlights.append(item) }
            } else if highlights.isEmpty && fallbackLines.count < 3 {
                let clean = cleanMarkdownInline(trimmed)
                if !clean.isEmpty { fallbackLines.append(clean) }
            }
        }
        if highlights.isEmpty { highlights = fallbackLines.map { AppUpdateHighlight(title: trimClause($0, maxChars: 64), detail: nil) } }
        let summary = highlights.isEmpty ? fallbackNotesSummary : trimClause(highlights.prefix(2).map(\.title).joined(separator: " · "), maxChars: 72)
        return (highlights, summary)
    }

    // Never elevate an updater script. A read-only install (including the
    // mounted DMG) must be replaced explicitly by the user in Finder.
    static func canReplaceCurrentApp() -> Bool {
        let target = Bundle.main.bundleURL
        guard target.pathExtension == "app", Bundle.main.bundleIdentifier == "com.local.claude.shield",
              (try? target.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == false else { return false }
        return FileManager.default.isWritableFile(atPath: target.deletingLastPathComponent().path)
    }

    static func checkLatestRelease(route: UpdateRoute) async throws -> AppUpdateInfo? {
        guard let url = URL(string: "https://api.github.com/repos/\(AppReleaseConfig.githubRepo)/releases/latest") else {
            throw UpdateError.invalidURL
        }
        let data = try await fetchData(url: url, accept: "application/vnd.github+json", route: route, limit: 1_048_576)
        let release = try JSONDecoder().decode(GitHubRelease.self, from: data)
        guard let candidate = try UpdateCandidate(release: release) else { return nil }
        async let sums = fetchData(url: candidate.checksumURL, accept: nil, route: route, limit: candidate.checksumSize)
        async let signature = fetchData(url: candidate.signatureURL, accept: nil, route: route, limit: UpdateStatement.signatureLength)
        return try await candidate.authenticate(checksums: sums, signature: signature)
    }

    private static let log = Logger(subsystem: "com.local.claude.shield", category: "Updater")

    private static func archiveDigest(_ url: URL) throws -> String {
        let archive = try FileHandle(forReadingFrom: url)
        defer { try? archive.close() }
        var hasher = SHA256()
        while try autoreleasepool(invoking: {
            guard let chunk = try archive.read(upToCount: 256 * 1024), !chunk.isEmpty else { return false }
            hasher.update(data: chunk)
            return true
        }) { }
        return hasher.finalize().map { String(format: "%02x", $0) }.joined()
    }

    private static func runToolAsync(_ path: String, _ arguments: [String], timeout: TimeInterval) async throws -> Bool {
        try await withCheckedThrowingContinuation { cont in
            DispatchQueue.global(qos: .userInitiated).async {
                do { cont.resume(returning: try runTool(path, arguments, timeout: timeout)) }
                catch { cont.resume(throwing: error) }
            }
        }
    }

    private static func runTool(_ path: String, _ arguments: [String], timeout: TimeInterval) throws -> Bool {
        let process = Process()
        let exited = DispatchSemaphore(value: 0)
        process.executableURL = URL(fileURLWithPath: path)
        process.arguments = arguments
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        process.terminationHandler = { _ in exited.signal() }
        try process.run()
        if exited.wait(timeout: .now() + timeout) == .timedOut {
            if process.isRunning { process.terminate() }
            if exited.wait(timeout: .now() + 1) == .timedOut, process.isRunning {
                kill(process.processIdentifier, SIGKILL)
                _ = exited.wait(timeout: .now() + 1)
            }
            log.error("Update tool timed out: \(path, privacy: .public)")
            return false
        }
        guard process.terminationStatus != 0 else { return true }
        log.error("Update tool \(path, privacy: .public) exited \(process.terminationStatus)")
        return false
    }

    static func validateBundleContents(_ app: URL, version: String) throws -> Bool {
        let fm = FileManager.default
        guard AppReleaseConfig.isVersion(version, newerThan: AppReleaseConfig.currentVersion) else { return false }
        let aegis = app.appendingPathComponent("Contents/Helpers/Aegis.app")
        for (base, id, executable) in [(app, "com.local.claude.shield", "ClaudeShield"),
                                       (aegis, "com.local.claude.shield.aegis", "Aegis")] {
            let plistURL = base.appendingPathComponent("Contents/Info.plist")
            let binary = base.appendingPathComponent("Contents/MacOS/" + executable)
            guard (try base.resourceValues(forKeys: [.isSymbolicLinkKey])).isSymbolicLink == false,
                  (try binary.resourceValues(forKeys: [.isRegularFileKey])).isRegularFile == true,
                  fm.isExecutableFile(atPath: binary.path),
                  let plist = try PropertyListSerialization.propertyList(from: Data(contentsOf: plistURL), format: nil) as? [String: Any],
                  plist["CFBundleIdentifier"] as? String == id, plist["CFBundleExecutable"] as? String == executable,
                  plist["CFBundleVersion"] as? String == version,
                  plist["CFBundleShortVersionString"] as? String == version else { return false }
            if base == app {
                let core = app.appendingPathComponent("Contents/MacOS/claude-shield-core")
                guard fm.isExecutableFile(atPath: core.path),
                      (try core.resourceValues(forKeys: [.isRegularFileKey])).isRegularFile == true,
                      let expected = plist["ShieldCoreSHA256"] as? String, try archiveDigest(core) == expected else { return false }
            }
        }
        return true
    }

    static func verifyBundleSignature(_ appURL: URL, identity: InstalledIdentity) async throws {
        let core = appURL.appendingPathComponent("Contents/MacOS/claude-shield-core")
        let aegis = appURL.appendingPathComponent("Contents/Helpers/Aegis.app")
        for (url, deep, id) in [(appURL, true, "com.local.claude.shield"),
                                (core, false, "com.local.claude.shield.core"),
                                (aegis, true, "com.local.claude.shield.aegis")] {
            var args = deep ? ["--verify", "--deep", "--strict"] : ["--verify", "--strict"]
            if let team = identity.teamID {
                // A Developer ID installation must ALSO retain its Apple team and bundle identifiers.
                args += ["-R", "anchor apple generic and identifier \"\(id)\" and certificate leaf[subject.OU] = \"\(team)\""]
            }
            args.append(url.path)
            guard (try? await runToolAsync("/usr/bin/codesign", args, timeout: 20)) == true else {
                throw UpdateError.signatureVerificationFailed
            }
        }
    }

    struct PreparedApplication {
        let app: URL
        let executableDigests: [String]
    }

    static func prepareArchive(_ zip: URL, in staging: URL, info: AppUpdateInfo, identity: InstalledIdentity,
                               onStage: @Sendable (String) -> Void) async throws -> PreparedApplication {
        onStage("正在验证发布签名与安装包…")
        guard info.statement.isAuthentic(info.signature),
              AppReleaseConfig.isVersion(info.version, newerThan: AppReleaseConfig.currentVersion) else {
            throw UpdateError.unverifiedRelease
        }
        let values = try zip.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey, .isSymbolicLinkKey])
        guard values.isRegularFile == true, values.isSymbolicLink == false, values.fileSize == info.zipSize,
              try archiveDigest(zip) == info.statement.zipDigest else { throw UpdateError.checksumMismatch }

        try Task.checkCancellation()
        onStage("正在解压并核对应用、核心和 Aegis…")
        let extractDir = staging.appendingPathComponent("extracted", isDirectory: true)
        try FileManager.default.createDirectory(at: extractDir, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        guard try await runToolAsync("/usr/bin/ditto", ["-x", "-k", zip.path, extractDir.path], timeout: 60),
              try FileManager.default.contentsOfDirectory(atPath: extractDir.path) == ["Claude Shield.app"],
              !hasEscapingSymlink(in: extractDir) else { throw UpdateError.extractFailed }
        let app = extractDir.appendingPathComponent("Claude Shield.app")
        guard try validateBundleContents(app, version: info.version) else { throw UpdateError.bundleIdentifierMismatch }

        try Task.checkCancellation()
        try await verifyBundleSignature(app, identity: identity)
        let digests = try ["Contents/MacOS/ClaudeShield", "Contents/MacOS/claude-shield-core",
                           "Contents/Helpers/Aegis.app/Contents/MacOS/Aegis"].map {
            try archiveDigest(app.appendingPathComponent($0))
        }
        return PreparedApplication(app: app, executableDigests: digests)
    }

    static func downloadAndInstall(
        info: AppUpdateInfo,
        route: UpdateRoute,
        routeIsCurrent: @MainActor @Sendable () -> Bool,
        onProgress: @escaping @Sendable (Double) -> Void,
        onStage: @escaping @Sendable (String) -> Void
    ) async throws {
        let zipURL = info.zipDownloadURL
        let safeVersion = info.version
        let assetName = UpdateStatement.archiveName(info.tagName)
        guard safeVersion.range(of: #"\A[0-9]+(\.[0-9]+){1,3}\z"#, options: .regularExpression) != nil,
              UpdateStatement.version(in: info.tagName) == safeVersion,
              AppReleaseConfig.isVersion(safeVersion, newerThan: AppReleaseConfig.currentVersion),
              zipURL.lastPathComponent == assetName,
              zipURL.absoluteString == "https://github.com/\(AppReleaseConfig.githubRepo)/releases/download/\(info.tagName)/\(assetName)",
              info.statement.isAuthentic(info.signature) else { throw UpdateError.unverifiedRelease }
        guard canReplaceCurrentApp() else { throw UpdateError.readOnlyInstall }
        guard let identity = currentIdentity() else { throw UpdateError.signatureVerificationFailed }
        guard await routeIsCurrent() else { throw UpdateError.routeChanged }
        try Task.checkCancellation()

        let fm = FileManager.default
        let cacheRoot = fm.urls(for: .cachesDirectory, in: .userDomainMask).first ?? fm.temporaryDirectory
        let updateRoot = cacheRoot.appendingPathComponent("ClaudeShieldUpdate", isDirectory: true)
        try fm.createDirectory(at: updateRoot, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        var rootInfo = stat()
        guard lstat(updateRoot.path, &rootInfo) == 0, (rootInfo.st_mode & S_IFMT) == S_IFDIR,
              rootInfo.st_uid == geteuid(), chmod(updateRoot.path, 0o700) == 0 else {
            throw UpdateError.extractFailed
        }
        let stagingDir = updateRoot.appendingPathComponent("\(safeVersion)-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: stagingDir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        var handedOffToHelper = false
        defer {
            if !handedOffToHelper {
                try? fm.removeItem(at: stagingDir)
            }
        }
        let zipPath = stagingDir.appendingPathComponent(assetName)

        guard await routeIsCurrent() else { throw UpdateError.routeChanged }
        let bridge = DownloadProgressBridge(expectedSize: info.zipSize, onProgress: onProgress)
        let session = URLSession(configuration: route.configuration(for: .archive), delegate: bridge, delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        let downloaded = try await bridge.download(url: zipURL, session: session)
        defer { try? fm.removeItem(at: downloaded) }
        try Task.checkCancellation()
        guard await routeIsCurrent() else { throw UpdateError.routeChanged }
        try fm.moveItem(at: downloaded, to: zipPath)
        let prepared = try await prepareArchive(zipPath, in: stagingDir, info: info, identity: identity, onStage: onStage)
        let targetAppPath = Bundle.main.bundleURL.path
        let pid = ProcessInfo.processInfo.processIdentifier
        guard let executable = Bundle.main.executableURL, canReplaceCurrentApp(),
              currentIdentity() == identity else { throw UpdateError.readOnlyInstall }
        let installedDigest = try archiveDigest(executable)
        try Task.checkCancellation()
        guard await routeIsCurrent() else { throw UpdateError.routeChanged }
        onStage("正在替换应用并重启…")
        // No on-disk script or mutable hash file. Pass verified executable hashes directly to the helper.
        let helper = Process()
        helper.executableURL = URL(fileURLWithPath: "/bin/bash")
        helper.arguments = ["-c", replacementScript, "shield-update", String(pid), prepared.app.path, targetAppPath,
                            stagingDir.path, identity.teamID ?? "", safeVersion, installedDigest] + prepared.executableDigests
        helper.environment = ["PATH": "/usr/bin:/bin", "HOME": fm.homeDirectoryForCurrentUser.path]
        helper.standardOutput = FileHandle.nullDevice
        helper.standardError = FileHandle.nullDevice
        try helper.run()
        handedOffToHelper = true
    }

    /// A backup stays beside the application until Launch Services accepts
    /// the new bundle. An unsuccessful start restores the original in place.
    static let replacementTransaction = #"""
    [[ -d "$TARGET_APP" && ! -L "$TARGET_APP" &&
       ! -e "$BACKUP_APP" && ! -L "$BACKUP_APP" ]] || exit 1
    PREPARED=$(mktemp -d "${TARGET_APP}.update.XXXXXXXX") || { restart_application; exit 1; }
    finish_install() {
      local status="$1"
      trap - EXIT
      if [[ "$status" != 0 ]]; then
        if [[ -d "$BACKUP_APP" && ! -L "$BACKUP_APP" ]]; then
          if [[ -d "$TARGET_APP" && ! -L "$TARGET_APP" ]]; then
            mv "$TARGET_APP" "$PREPARED/rejected" || exit 1
          fi
          [[ ! -e "$TARGET_APP" && ! -L "$TARGET_APP" ]] || exit 1
          mv "$BACKUP_APP" "$TARGET_APP" || exit 1
        fi
        rm -rf "$PREPARED"
        restart_application
      else
        rm -rf "$BACKUP_APP" "$PREPARED"
      fi
      exit "$status"
    }
    trap 'finish_install "$?"' EXIT
    replace_direct() {
      ditto "$NEW_APP" "$PREPARED/app" || return 1
      [[ -d "$PREPARED/app" && ! -L "$PREPARED/app" ]] || return 1
      verify_candidate "$PREPARED/app" || return 1
      mv "$TARGET_APP" "$BACKUP_APP" || return 1
      [[ ! -e "$TARGET_APP" && ! -L "$TARGET_APP" ]] || return 1
      mv "$PREPARED/app" "$TARGET_APP" || return 1
      verify_candidate "$TARGET_APP" || return 1
    }
    replace_direct || exit 1
    restart_application
    """#

    static let candidateChecks = #"""
    digest_matches() {
      [[ -f "$1" && ! -L "$1" && -x "$1" ]] || return 1
      local actual
      actual=$(/usr/bin/shasum -a 256 < "$1") || return 1
      [[ "${actual%% *}" == "$2" ]]
    }
    verify_candidate() {
      local app="$1" base entry identifier
      local browser="$app/Contents/Helpers/Aegis.app"
      [[ -d "$app" && ! -L "$app" && -d "$browser" && ! -L "$browser" ]] || return 1
      [[ -z "$(/usr/bin/find "$app" -type l -print -quit)" ]] || return 1
      digest_matches "$app/Contents/MacOS/ClaudeShield" "$APP_HASH" || return 1
      digest_matches "$app/Contents/MacOS/claude-shield-core" "$CORE_HASH" || return 1
      digest_matches "$browser/Contents/MacOS/Aegis" "$AEGIS_HASH" || return 1
      for base in "$app" "$browser"; do
        [[ "$(/usr/bin/plutil -extract CFBundleShortVersionString raw "$base/Contents/Info.plist")" == "$VERSION" ]] || return 1
        [[ "$(/usr/bin/plutil -extract CFBundleVersion raw "$base/Contents/Info.plist")" == "$VERSION" ]] || return 1
      done
      for entry in "$app" "$browser" "$app/Contents/MacOS/claude-shield-core"; do
        case "$entry" in
          "$app") identifier=com.local.claude.shield ;;
          "$browser") identifier=com.local.claude.shield.aegis ;;
          *) identifier=com.local.claude.shield.core ;;
        esac
        if [[ -n "$TEAM_ID" ]]; then
          /usr/bin/codesign --verify --deep --strict -R "anchor apple generic and identifier \"$identifier\" and certificate leaf[subject.OU] = \"$TEAM_ID\"" "$entry" >/dev/null 2>&1 || return 1
        else
          /usr/bin/codesign --verify --deep --strict "$entry" >/dev/null 2>&1 || return 1
        fi
      done
    }
    """#

    static let replacementScript = #"""
    #!/bin/bash
    set -euo pipefail
    export PATH=/usr/bin:/bin
    umask 077
    OLD_PID="$1"
    NEW_APP="$2"
    TARGET_APP="$3"
    STAGING_DIR="$4"
    TEAM_ID="$5"
    VERSION="$6"
    OLD_HASH="$7"
    APP_HASH="$8"
    CORE_HASH="$9"
    AEGIS_HASH="${10}"
    BACKUP_APP="${TARGET_APP}.bak.${STAGING_DIR##*/}"
    trap 'rm -rf "$STAGING_DIR"' EXIT
    [[ -z "$TEAM_ID" || "$TEAM_ID" =~ ^[A-Z0-9]{10}$ ]] || exit 1
    for digest in "$OLD_HASH" "$APP_HASH" "$CORE_HASH" "$AEGIS_HASH"; do
      [[ "$digest" =~ ^[0-9a-f]{64}$ ]] || exit 1
    done
    [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1

    for _ in $(seq 1 150); do
      if ! kill -0 "$OLD_PID" 2>/dev/null; then break; fi
      sleep 0.1
    done
    if kill -0 "$OLD_PID" 2>/dev/null; then exit 1; fi
    LOCK="${STAGING_DIR%/*}/.apply-lock"
    if ! mkdir "$LOCK" 2>/dev/null; then
      [[ ! -L "$LOCK" && -f "$LOCK/pid" && ! -L "$LOCK/pid" ]] || exit 1
      LOCK_PID=$(cat "$LOCK/pid")
      [[ "$LOCK_PID" =~ ^[0-9]+$ ]] || exit 1
      if kill -0 "$LOCK_PID" 2>/dev/null; then exit 1; fi
      rm -f "$LOCK/pid" && rmdir "$LOCK" && mkdir "$LOCK" || exit 1
    fi
    trap 'rm -f "$LOCK/pid"; rmdir "$LOCK" || true; rm -rf "$STAGING_DIR"' EXIT
    printf '%s\n' "$$" > "$LOCK/pid"

    \#(candidateChecks)
    digest_matches "$TARGET_APP/Contents/MacOS/ClaudeShield" "$OLD_HASH" || exit 1

    restart_application() {
      local CORE="${TARGET_APP}/Contents/MacOS/claude-shield-core"
      local BIN="${HOME}/.local/bin"
      if [[ -x "$CORE" && -d "$BIN" && ! -d "$BIN/claude-shield-core" ]]; then
        TMP_CORE=$(mktemp "$BIN/.claude-shield-core.tmp.XXXXXXXX" 2>/dev/null || true)
        if [[ -n "$TMP_CORE" ]]; then
          cp "$CORE" "$TMP_CORE" && chmod 755 "$TMP_CORE" &&
            mv -f "$TMP_CORE" "$BIN/claude-shield-core" || rm -f "$TMP_CORE"
        fi
      fi
      "$CORE" gate-control shutdown >/dev/null 2>&1 || true
      /bin/launchctl kickstart -k "gui/$(id -u)/com.local.claude.shield.gate" >/dev/null 2>&1 || true
      open -n "$TARGET_APP" --args --radar-only || exit 1
    }

    (
    \#(replacementTransaction)
    )
    """#
}
