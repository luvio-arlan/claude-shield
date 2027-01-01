import Foundation

/// Transport metadata remains untrusted until the detached signature validates.
/// No API field can supply the verification key or point the client at another repository.
struct UpdateCandidate: Sendable {
    let tag: String
    let notes: String
    let htmlURL: URL
    let zipURL: URL
    let zipSize: Int
    let checksumURL: URL
    let checksumSize: Int
    let signatureURL: URL

    init?(release: GitHubRelease) throws {
        let tag = release.tag_name
        let root = "https://github.com/\(AppReleaseConfig.githubRepo)/releases"
        guard release.draft == false, release.prerelease == false,
              let version = UpdateStatement.version(in: tag),
              release.html_url == "\(root)/tag/\(tag)",
              let page = URL(string: release.html_url) else { throw GitHubUpdater.UpdateError.invalidResponse }
        guard AppReleaseConfig.isVersion(version, newerThan: AppReleaseConfig.currentVersion) else { return nil }

        func asset(_ name: String, size: ClosedRange<Int>) throws -> (URL, Int) {
            let hits = release.assets.filter { $0.name == name }
            guard hits.count == 1, let item = hits.first, size.contains(item.size),
                  item.browser_download_url == "\(root)/download/\(tag)/\(name)",
                  let url = URL(string: item.browser_download_url) else { throw GitHubUpdater.UpdateError.unverifiedRelease }
            return (url, item.size)
        }
        let length = UpdateStatement.signatureLength
        let zip = try asset(UpdateStatement.archiveName(tag), size: 1...UpdateStatement.archiveLimit)
        let sum = try asset("SHA256SUMS.txt", size: 1...UpdateStatement.checksumLimit)
        self.signatureURL = try asset(UpdateStatement.signatureName, size: length...length).0
        self.tag = tag
        self.htmlURL = page
        self.zipURL = zip.0
        self.zipSize = zip.1
        self.checksumURL = sum.0
        self.checksumSize = sum.1
        self.notes = release.body ?? ""
    }

    func authenticate(checksums: Data, signature: Data) throws -> AppUpdateInfo {
        guard checksums.count == checksumSize,
              let statement = UpdateStatement(tag: tag, zipSize: zipSize, checksums: checksums, notes: notes),
              statement.isAuthentic(signature) else { throw GitHubUpdater.UpdateError.unverifiedRelease }
        return AppUpdateInfo(source: self, statement: statement, signature: signature)
    }
}

struct AppUpdateInfo: Equatable, Sendable {
    let statement: UpdateStatement
    let signature: Data
    let notesSummary: String
    let highlights: [AppUpdateHighlight]
    let htmlURL: URL
    let zipDownloadURL: URL
    let canInstallHere: Bool

    fileprivate init(source: UpdateCandidate, statement: UpdateStatement, signature: Data) {
        self.statement = statement
        self.signature = signature
        let notes = GitHubUpdater.parseReleaseNotes(source.notes)
        notesSummary = notes.summary
        highlights = notes.highlights
        htmlURL = source.htmlURL
        zipDownloadURL = source.zipURL
        canInstallHere = GitHubUpdater.canReplaceCurrentApp()
    }

    var version: String { String(statement.tag.dropFirst()) }
    var tagName: String { statement.tag }
    var zipSize: Int { statement.zipSize }
    var formattedSize: String { ByteCountFormatter.string(fromByteCount: Int64(zipSize), countStyle: .file) }
    var actionTitle: String { canInstallHere ? "立即更新" : "安装说明" }
    var installHint: String {
        canInstallHere ? "更新签名已验证，安装后将自动重启" : "请先将 Claude Shield 移到可写的「应用程序」文件夹，再打开检查更新。"
    }
}
