import Foundation
import CryptoKit
import Darwin
import Security
import os

// MARK: - GitHub Auto-Updater (Zero-Dependency, Proxy-Aware, SHA-256 Verified)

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

struct AppUpdateInfo: Equatable, Sendable {
    let version: String
    let tagName: String
    let title: String
    let notesSummary: String
    let highlights: [AppUpdateHighlight]
    let htmlURL: URL
    let zipDownloadURL: URL?
    let zipAssetName: String?
    let zipSize: Int
    let checksumURL: URL?

    var formattedSize: String? {
        guard zipSize > 0 else { return nil }
        return ByteCountFormatter.string(fromByteCount: Int64(zipSize), countStyle: .file)
    }
}

enum AppUpdatePhase: Equatable {
    case idle, checking
    case upToDate(String)
    case available(AppUpdateInfo)
    case downloading(AppUpdateInfo, Double)
    case installing(AppUpdateInfo, String)
    case failed(String)

    var info: AppUpdateInfo? {
        switch self {
        case .available(let i), .downloading(let i, _), .installing(let i, _): return i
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

    init(onProgress: @escaping @Sendable (Double) -> Void) { self.onProgress = onProgress }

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
        guard totalBytesExpectedToWrite > 0 else { return }
        let pct = min(1.0, max(0.0, Double(totalBytesWritten) / Double(totalBytesExpectedToWrite)))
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
        if let http = downloadTask.response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            cont.resume(throwing: GitHubUpdater.UpdateError.httpStatus(http.statusCode))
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
        case invalidURL, untrustedDownloadHost, httpStatus(Int), noZipAsset
        case missingChecksumAsset, checksumVerificationFailed, checksumMismatch
        case extractFailed, appNotFoundInArchive, bundleIdentifierMismatch, signatureVerificationFailed

        var errorDescription: String? {
            switch self {
            case .invalidURL: return "更新地址无效"
            case .untrustedDownloadHost: return "更新下载地址不在受信任的 GitHub 域名白名单中，已中止更新"
            case .httpStatus(let code): return "GitHub 接口返回异常（HTTP \(code)）"
            case .noZipAsset: return "该版本未附带 macOS ZIP 安装包，请前往 GitHub 手动下载"
            case .missingChecksumAsset: return "该版本缺少安装包校验清单，为保障安全已暂停自动更新，可前往 GitHub 手动下载"
            case .checksumVerificationFailed: return "暂时无法核对安装包完整性，已中止更新，稍后重试即可"
            case .checksumMismatch: return "安装包完整性核对未通过，已中止更新以保障安全"
            case .extractFailed: return "解压更新包失败，请重试或前往 GitHub 手动下载"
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

    static func currentAppTeamID() -> String? {
        var code: SecCode?
        guard SecCodeCopySelf(SecCSFlags(), &code) == errSecSuccess, let code else { return nil }
        var staticCode: SecStaticCode?
        guard SecCodeCopyStaticCode(code, SecCSFlags(), &staticCode) == errSecSuccess, let staticCode else { return nil }
        var infoCF: CFDictionary?
        guard SecCodeCopySigningInformation(staticCode, SecCSFlags(rawValue: kSecCSSigningInformation), &infoCF) == errSecSuccess,
              let info = infoCF as? [String: Any],
              let team = info[kSecCodeInfoTeamIdentifier as String] as? String,
              team.range(of: #"\A[A-Z0-9]{10}\z"#, options: .regularExpression) != nil else { return nil }
        return team
    }

    private static func hasEscapingSymlink(in root: URL) -> Bool {
        let fm = FileManager.default
        let rootResolved = root.resolvingSymlinksInPath().standardizedFileURL.path
        let prefix = rootResolved.hasSuffix("/") ? rootResolved : rootResolved + "/"
        guard let enumerator = fm.enumerator(
            at: root, includingPropertiesForKeys: [.isSymbolicLinkKey], options: []
        ) else { return true }
        for case let entry as URL in enumerator {
            guard (try? entry.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == true else { continue }
            let target = entry.resolvingSymlinksInPath().standardizedFileURL.path
            if target != rootResolved && !target.hasPrefix(prefix) { return true }
            guard let rawDest = try? fm.destinationOfSymbolicLink(atPath: entry.path) else { return true }
            let lexical: String
            if rawDest.hasPrefix("/") {
                lexical = URL(fileURLWithPath: rawDest).standardizedFileURL.path
            } else {
                let parentResolved = entry.deletingLastPathComponent().resolvingSymlinksInPath().standardizedFileURL
                lexical = parentResolved.appendingPathComponent(rawDest).standardizedFileURL.path
            }
            if lexical != rootResolved && !lexical.hasPrefix(prefix) { return true }
        }
        return false
    }

    private static func makeSession(proxyPort: Int?, timeout: TimeInterval, delegate: URLSessionDelegate? = nil) -> URLSession {
        let cfg = URLSessionConfiguration.ephemeral
        cfg.timeoutIntervalForRequest = timeout
        cfg.timeoutIntervalForResource = max(timeout, 180)
        cfg.requestCachePolicy = .reloadIgnoringLocalCacheData
        if let port = proxyPort, port > 0 {
            cfg.connectionProxyDictionary = [
                kCFNetworkProxiesHTTPEnable as String: 1,
                kCFNetworkProxiesHTTPProxy as String: "127.0.0.1",
                kCFNetworkProxiesHTTPPort as String: port,
                kCFNetworkProxiesHTTPSEnable as String: 1,
                kCFNetworkProxiesHTTPSProxy as String: "127.0.0.1",
                kCFNetworkProxiesHTTPSPort as String: port
            ]
        }
        return URLSession(configuration: cfg, delegate: delegate, delegateQueue: nil)
    }

    private static func fetchDataWithFallback(url: URL, accept: String?, proxyPort: Int) async throws -> (Data, HTTPURLResponse) {
        var req = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalAndRemoteCacheData)
        req.setValue("Claude-Shield/\(AppReleaseConfig.currentVersion)", forHTTPHeaderField: "User-Agent")
        req.setValue("no-cache", forHTTPHeaderField: "Cache-Control")
        if let accept { req.setValue(accept, forHTTPHeaderField: "Accept") }
        func attempt(port: Int?) async throws -> (Data, HTTPURLResponse) {
            let redirectGuard = TrustedRedirectDelegate()
            let session = makeSession(proxyPort: port, timeout: 12, delegate: redirectGuard)
            defer { session.finishTasksAndInvalidate() }
            let (data, resp) = try await session.data(for: req)
            guard let http = resp as? HTTPURLResponse else { throw UpdateError.httpStatus(0) }
            return (data, http)
        }
        let order: [Int?] = proxyPort > 0 ? [proxyPort, nil] : [nil]
        var lastResult: (Data, HTTPURLResponse)?
        var lastError: Error?
        for port in order {
            do {
                let res = try await attempt(port: port)
                if (200...299).contains(res.1.statusCode) || res.1.statusCode == 404 { return res }
                lastResult = res
            } catch {
                try Task.checkCancellation()
                lastError = error
            }
        }
        if let lastResult { return lastResult }
        throw lastError ?? UpdateError.httpStatus(0)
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

    static func checkLatestRelease(proxyPort: Int) async throws -> AppUpdateInfo? {
        guard let url = URL(string: "https://api.github.com/repos/\(AppReleaseConfig.githubRepo)/releases/latest") else {
            throw UpdateError.invalidURL
        }
        let (data, http) = try await fetchDataWithFallback(url: url, accept: "application/vnd.github+json", proxyPort: proxyPort)
        if http.statusCode == 404 { return nil }
        guard (200...299).contains(http.statusCode) else { throw UpdateError.httpStatus(http.statusCode) }
        let release = try JSONDecoder().decode(GitHubRelease.self, from: data)
        if release.draft == true || release.prerelease == true { return nil }
        guard release.tag_name.range(of: #"\Av[0-9]+(\.[0-9]+){1,3}\z"#, options: .regularExpression) != nil,
              AppReleaseConfig.isVersion(release.tag_name, newerThan: AppReleaseConfig.currentVersion) else { return nil }
        let arch = AppReleaseConfig.currentArch.lowercased()
        let zipAssets = release.assets.filter { let n = $0.name.lowercased(); return n.hasSuffix(".zip") && !n.contains("windows") }
        let matchedZip = zipAssets.first(where: { $0.name.lowercased().contains(arch) })
            ?? zipAssets.first(where: { $0.name.lowercased().contains("universal") })
        let checksumAsset = release.assets.first(where: { $0.name.caseInsensitiveCompare("SHA256SUMS.txt") == .orderedSame })
            ?? release.assets.first(where: { let u = $0.name.uppercased(); return u.contains("SHA256") && (u.contains("MAC") || u.contains("DARWIN")) })
        guard let htmlURL = URL(string: release.html_url), isTrustedGitHubURL(htmlURL) else { throw UpdateError.invalidURL }
        let parsedNotes = parseReleaseNotes(release.body)
        return AppUpdateInfo(
            version: AppReleaseConfig.normalizedVersion(release.tag_name),
            tagName: release.tag_name,
            title: release.name.flatMap { $0.isEmpty ? nil : $0 } ?? release.tag_name,
            notesSummary: parsedNotes.summary,
            highlights: parsedNotes.highlights,
            htmlURL: htmlURL,
            zipDownloadURL: matchedZip.flatMap { URL(string: $0.browser_download_url) },
            zipAssetName: matchedZip?.name,
            zipSize: matchedZip?.size ?? 0,
            checksumURL: checksumAsset.flatMap { URL(string: $0.browser_download_url) }
        )
    }

    static func checksumCandidates(primary: URL, tagName: String) -> [URL] {
        let canonical = URL(string: "https://github.com/\(AppReleaseConfig.githubRepo)/releases/download/\(tagName)/SHA256SUMS.txt")
        return [primary] + [canonical].compactMap { $0 }.filter { $0 != primary }
    }

    static func expectedDigest(for assetName: String, in manifest: String) -> String? {
        for line in manifest.components(separatedBy: .newlines) {
            let parts = line.split(whereSeparator: { $0.isWhitespace })
            guard parts.count >= 2 else { continue }
            var name = String(parts[1])
            if name.hasPrefix("*") { name.removeFirst() }
            if name.hasPrefix("./") { name.removeFirst(2) }
            let hash = String(parts[0]).lowercased()
            if name == assetName, hash.count == 64, hash.allSatisfy(\.isHexDigit) { return hash }
        }
        return nil
    }

    private static func resolveExpectedDigest(assetName: String, candidates: [URL], proxyPort: Int) async throws -> String {
        for url in candidates where isTrustedGitHubURL(url) {
            do {
                let (data, http) = try await fetchDataWithFallback(url: url, accept: nil, proxyPort: proxyPort)
                if (200...299).contains(http.statusCode),
                   let text = String(data: data, encoding: .utf8),
                   let hash = expectedDigest(for: assetName, in: text) { return hash }
                logUpdate("checksum list \(url.lastPathComponent) HTTP \(http.statusCode) has no row for \(assetName)")
            } catch {
                try Task.checkCancellation()
                logUpdate("checksum list \(url.lastPathComponent) fetch failed: \(error.localizedDescription)")
            }
        }
        throw UpdateError.checksumVerificationFailed
    }

    private static let logQueue = DispatchQueue(label: "com.claudeshield.updater.log", qos: .utility)
    private static let logFormatter = ISO8601DateFormatter()

    static func logUpdate(_ message: String) {
        logQueue.sync {
            let url = RustCoreBridge.cacheDir.appendingPathComponent("update.log")
            let line = "\(logFormatter.string(from: Date())) v\(AppReleaseConfig.currentVersion) \(message)\n"
            var data = (try? Data(contentsOf: url)) ?? Data()
            data.append(Data(line.utf8))
            try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? data.suffix(65_536).write(to: url, options: .atomic)
        }
    }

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
        let stderr = Pipe()
        let exited = DispatchSemaphore(value: 0)
        let drained = DispatchSemaphore(value: 0)
        let tail = OSAllocatedUnfairLock(initialState: Data())
        process.executableURL = URL(fileURLWithPath: path)
        process.arguments = arguments
        process.standardOutput = FileHandle.nullDevice
        process.standardError = stderr
        process.terminationHandler = { _ in exited.signal() }
        try process.run()
        DispatchQueue.global(qos: .utility).async {
            defer { drained.signal() }
            while let chunk = try? stderr.fileHandleForReading.read(upToCount: 4096), !chunk.isEmpty {
                tail.withLock { data in data.append(chunk); data = data.suffix(8192) }
            }
        }
        if exited.wait(timeout: .now() + timeout) == .timedOut {
            if process.isRunning { process.terminate() }
            if exited.wait(timeout: .now() + 1) == .timedOut, process.isRunning {
                kill(process.processIdentifier, SIGKILL)
                _ = exited.wait(timeout: .now() + 1)
            }
            logUpdate("\(path) timed out")
            return false
        }
        guard process.terminationStatus != 0 else { return true }
        _ = drained.wait(timeout: .now() + 1)
        logUpdate("\(path) exited \(process.terminationStatus): \(tail.withLock { String(decoding: $0, as: UTF8.self) })")
        return false
    }

    private static func verifyBundleSignature(_ appURL: URL, teamID: String?) async throws {
        var appArgs = ["--verify", "--deep", "--strict"]
        if let teamID {
            appArgs += ["-R", "anchor apple generic and identifier \"com.local.claude.shield\" and certificate leaf[subject.OU] = \"\(teamID)\""]
        }
        appArgs.append(appURL.path)
        guard (try? await runToolAsync("/usr/bin/codesign", appArgs, timeout: 20)) == true else {
            throw UpdateError.signatureVerificationFailed
        }
        let corePath = appURL.appendingPathComponent("Contents/MacOS/claude-shield-core").path
        let aegisPath = appURL.appendingPathComponent("Contents/Helpers/Aegis.app").path
        for (path, deep) in [(corePath, false), (aegisPath, true)] where FileManager.default.fileExists(atPath: path) {
            var args = deep ? ["--verify", "--deep", "--strict"] : ["--verify", "--strict"]
            if let teamID { args += ["-R", "anchor apple generic and certificate leaf[subject.OU] = \"\(teamID)\""] }
            args.append(path)
            guard (try? await runToolAsync("/usr/bin/codesign", args, timeout: 20)) == true else {
                throw UpdateError.signatureVerificationFailed
            }
        }
    }

    static func downloadAndInstall(
        info: AppUpdateInfo,
        proxyPort: Int,
        onProgress: @escaping @Sendable (Double) -> Void,
        onStage: @escaping @Sendable (String) -> Void
    ) async throws {
        guard let zipURL = info.zipDownloadURL, let rawAssetName = info.zipAssetName else { throw UpdateError.noZipAsset }
        let safeVersion = info.version
        let assetName = (rawAssetName as NSString).lastPathComponent
        guard safeVersion.range(of: #"\A[0-9]+(\.[0-9]+){1,3}\z"#, options: .regularExpression) != nil,
              info.tagName.range(of: #"\Av[0-9]+(\.[0-9]+){1,3}\z"#, options: .regularExpression) != nil,
              assetName == rawAssetName, !assetName.isEmpty, assetName != ".", assetName != "..",
              assetName.rangeOfCharacter(from: CharacterSet(charactersIn: "/\\:").union(.controlCharacters)) == nil else {
            throw UpdateError.invalidURL
        }
        guard let sumURL = info.checksumURL else { throw UpdateError.missingChecksumAsset }
        guard isTrustedGitHubURL(zipURL), isTrustedGitHubURL(sumURL) else { throw UpdateError.untrustedDownloadHost }

        func downloadOnce(port: Int?) async throws -> URL {
            let bridge = DownloadProgressBridge(onProgress: onProgress)
            let session = makeSession(proxyPort: port, timeout: 30, delegate: bridge)
            defer { session.finishTasksAndInvalidate() }
            return try await bridge.download(url: zipURL, session: session)
        }

        let fm = FileManager.default
        let cacheRoot = fm.urls(for: .cachesDirectory, in: .userDomainMask).first ?? fm.temporaryDirectory
        let updateRoot = cacheRoot.appendingPathComponent("ClaudeShieldUpdate", isDirectory: true)
        try fm.createDirectory(at: updateRoot, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try? fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: updateRoot.path)
        let stagingDir = updateRoot.appendingPathComponent("\(safeVersion)-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: stagingDir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        var handedOffToHelper = false
        defer {
            if !handedOffToHelper {
                try? fm.removeItem(at: stagingDir)
            }
        }
        let zipPath = stagingDir.appendingPathComponent(assetName)

        func stage(_ downloaded: URL) throws {
            defer { try? fm.removeItem(at: downloaded) }
            try Task.checkCancellation()
            try? fm.removeItem(at: zipPath)
            try fm.moveItem(at: downloaded, to: zipPath)
        }

        var usedProxy = proxyPort > 0
        if usedProxy {
            do {
                try stage(try await downloadOnce(port: proxyPort))
            } catch {
                try Task.checkCancellation()
                onProgress(0)
                usedProxy = false
                try stage(try await downloadOnce(port: nil))
            }
        } else {
            try stage(try await downloadOnce(port: nil))
        }

        onStage("正在校验安装包完整性...")
        let sumCandidates = checksumCandidates(primary: sumURL, tagName: info.tagName)
        let expected = try await resolveExpectedDigest(assetName: assetName, candidates: sumCandidates, proxyPort: proxyPort)
        if try archiveDigest(zipPath) != expected {
            guard usedProxy else { throw UpdateError.checksumMismatch }
            logUpdate("checksum mismatch via proxy \(proxyPort); retrying checksum and zip direct")
            let directExpected = try await resolveExpectedDigest(assetName: assetName, candidates: sumCandidates, proxyPort: 0)
            onProgress(0)
            try stage(try await downloadOnce(port: nil))
            guard try archiveDigest(zipPath) == directExpected else { throw UpdateError.checksumMismatch }
        }

        onStage("正在解压新版本...")
        let extractDir = stagingDir.appendingPathComponent("extracted", isDirectory: true)
        try fm.createDirectory(at: extractDir, withIntermediateDirectories: true)

        try Task.checkCancellation()
        guard try await runToolAsync("/usr/bin/ditto", ["-x", "-k", zipPath.path, extractDir.path], timeout: 60),
              !hasEscapingSymlink(in: extractDir) else { throw UpdateError.extractFailed }

        let newAppURL = extractDir.appendingPathComponent("Claude Shield.app")
        let candidateApp: URL
        if fm.fileExists(atPath: newAppURL.path) {
            candidateApp = newAppURL
        } else if let found = (try? fm.contentsOfDirectory(at: extractDir, includingPropertiesForKeys: nil))?
            .first(where: { $0.pathExtension == "app" }) {
            candidateApp = found
        } else {
            throw UpdateError.appNotFoundInArchive
        }

        guard (try candidateApp.resourceValues(forKeys: [.isSymbolicLinkKey])).isSymbolicLink == false,
              fm.isExecutableFile(atPath: candidateApp.appendingPathComponent("Contents/MacOS/ClaudeShield").path) else {
            throw UpdateError.appNotFoundInArchive
        }
        let infoPlistURL = candidateApp.appendingPathComponent("Contents/Info.plist")
        guard let plistData = try? Data(contentsOf: infoPlistURL),
              let plist = try? PropertyListSerialization.propertyList(from: plistData, format: nil) as? [String: Any],
              let bundleID = plist["CFBundleIdentifier"] as? String,
              bundleID == "com.local.claude.shield",
              let bundleVer = plist["CFBundleShortVersionString"] as? String,
              AppReleaseConfig.normalizedVersion(bundleVer) == safeVersion,
              AppReleaseConfig.isVersion(bundleVer, newerThan: AppReleaseConfig.currentVersion) else {
            throw UpdateError.bundleIdentifierMismatch
        }

        try Task.checkCancellation()
        let teamID = currentAppTeamID()
        try await verifyBundleSignature(candidateApp, teamID: teamID)
        try Task.checkCancellation()

        onStage("正在替换应用并重启...")

        let targetAppPath = Bundle.main.bundleURL.pathExtension == "app"
            ? Bundle.main.bundleURL.path : "/Applications/Claude Shield.app"
        let pid = ProcessInfo.processInfo.processIdentifier
        let scriptURL = stagingDir.appendingPathComponent("apply-update.sh")
        let script = """
        #!/usr/bin/env bash
        set -euo pipefail
        export PATH=/usr/bin:/bin
        OLD_PID="$1"
        NEW_APP="$2"
        TARGET_APP="$3"
        STAGING_DIR="$4"
        TEAM_ID="${5:-}"
        BACKUP_APP="${TARGET_APP}.bak.${STAGING_DIR##*/}"
        trap 'rm -rf "$STAGING_DIR"' EXIT

        for _ in $(seq 1 150); do
          if ! kill -0 "$OLD_PID" 2>/dev/null; then break; fi
          sleep 0.1
        done
        if kill -0 "$OLD_PID" 2>/dev/null; then exit 1; fi
        LOCK="${STAGING_DIR%/*}/.apply-lock"
        if ! mkdir "$LOCK" 2>/dev/null; then
          LOCK_PID=$(cat "$LOCK/pid" 2>/dev/null || true)
          if [[ -n "$LOCK_PID" ]] && kill -0 "$LOCK_PID" 2>/dev/null; then exit 1; fi
          rm -rf "$LOCK" && mkdir "$LOCK" || exit 1
        fi
        printf '%s\n' "$$" > "$LOCK/pid"
        trap 'rm -rf "$LOCK" "$STAGING_DIR"' EXIT

        replace_direct() (
          local NEW_APP="$1" TARGET_APP="$2" BACKUP_APP="$3" TEAM_ID="${4:-}" PREPARED
          [[ ! -e "$BACKUP_APP" && ! -L "$BACKUP_APP" ]] || return 2
          PREPARED=$(mktemp -d "${TARGET_APP}.update.XXXXXXXX") || return 1
          trap 'rm -rf "$PREPARED"' EXIT
          ditto "$NEW_APP" "$PREPARED/app" || return 1
          [[ ! -L "$PREPARED/app" ]] || return 2
          /usr/bin/xattr -cr "$PREPARED/app" 2>/dev/null || true
          if [[ -n "$TEAM_ID" ]]; then
            /usr/bin/codesign --verify --deep --strict -R "anchor apple generic and identifier \\"com.local.claude.shield\\" and certificate leaf[subject.OU] = \\"$TEAM_ID\\"" "$PREPARED/app" >/dev/null 2>&1 || return 2
          else
            /usr/bin/codesign --verify --deep --strict "$PREPARED/app" >/dev/null 2>&1 || return 2
          fi
          if [[ -e "$TARGET_APP" || -L "$TARGET_APP" ]]; then
            mv "$TARGET_APP" "$BACKUP_APP" || return 1
          fi
          if [ ! -e "$TARGET_APP" ] && [ ! -L "$TARGET_APP" ] && mv "$PREPARED/app" "$TARGET_APP"; then
            rm -rf "$BACKUP_APP" 2>/dev/null || true
            return 0
          fi
          if [[ -e "$BACKUP_APP" || -L "$BACKUP_APP" ]]; then
            [[ ! -e "$TARGET_APP" && ! -L "$TARGET_APP" ]] || return 2
            mv "$BACKUP_APP" "$TARGET_APP" || return 2
          fi
          return 1
        )

        elevate() {
          /usr/bin/osascript - "$@" <<'APPLESCRIPT'
        on run argv
          set cmd to "/bin/bash -c " & quoted form of (item 1 of argv) & " --"
          repeat with arg in items 2 thru -1 of argv
            set cmd to cmd & " " & quoted form of (contents of arg)
          end repeat
          do shell script cmd with administrator privileges
        end run
        APPLESCRIPT
        }
        if replace_direct "$NEW_APP" "$TARGET_APP" "$BACKUP_APP" "$TEAM_ID" 2>/dev/null; then
          :
        else
          status=$?
          REPLACE_COMMAND="$(declare -f replace_direct)"$'\\n''export PATH=/usr/bin:/bin; replace_direct "$@"'
          if [[ "$status" != 1 ]] || ! elevate "$REPLACE_COMMAND" "$NEW_APP" "$TARGET_APP" "$BACKUP_APP" "$TEAM_ID"; then
            [[ ! -d "$TARGET_APP" ]] || open -n "$TARGET_APP" --args --radar-only || true
            exit 1
          fi
        fi

        if [[ -x "${TARGET_APP}/Contents/MacOS/claude-shield-core" && -d "${HOME}/.local/bin" ]]; then
          TMP_CORE=$(mktemp "${HOME}/.local/bin/.claude-shield-core.tmp.XXXXXXXX" 2>/dev/null || true)
          if [[ -n "${TMP_CORE}" ]] && cp "${TARGET_APP}/Contents/MacOS/claude-shield-core" "${TMP_CORE}" 2>/dev/null; then
            chmod 755 "${TMP_CORE}" 2>/dev/null || true
            mv -f "${TMP_CORE}" "${HOME}/.local/bin/claude-shield-core" 2>/dev/null || rm -f "${TMP_CORE}"
          fi
        fi
        "${TARGET_APP}/Contents/MacOS/claude-shield-core" gate-control shutdown >/dev/null 2>&1 || true
        /bin/launchctl kickstart -k "gui/$(id -u)/com.local.claude.shield.gate" >/dev/null 2>&1 || true
        LSREG="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
        [[ -x "${LSREG}" ]] && "${LSREG}" -f "${TARGET_APP}" >/dev/null 2>&1 || true

        open -n "$TARGET_APP" --args --radar-only || exit 1
        rm -rf "$BACKUP_APP" 2>/dev/null || true
        """
        try script.write(to: scriptURL, atomically: true, encoding: .utf8)
        try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: scriptURL.path)

        let helper = Process()
        helper.executableURL = URL(fileURLWithPath: "/bin/bash")
        helper.arguments = [scriptURL.path, String(pid), candidateApp.path, targetAppPath, stagingDir.path, teamID ?? ""]
        helper.standardOutput = FileHandle.nullDevice
        helper.standardError = FileHandle.nullDevice
        try helper.run()
        handedOffToHelper = true
    }
}
