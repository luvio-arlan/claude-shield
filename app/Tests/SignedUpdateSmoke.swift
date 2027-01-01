import Foundation

/// Runs in a disposable, ad-hoc signed .app with a lower version number. The downloaded
/// executables are inspected but never started. The only mocked operation is relaunch.
@main
struct SignedUpdateSmoke {
    typealias Updater = GitHubUpdater
    struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ reason: String) { description = reason }
    }

    static func fixture(_ root: URL, tag: String, notes: String) throws -> GitHubRelease {
        let base = "https://github.com/\(AppReleaseConfig.githubRepo)/releases"
        let assets = try [UpdateStatement.archiveName(tag), "SHA256SUMS.txt", UpdateStatement.signatureName].map { name in
            let size = try root.appendingPathComponent(name).resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0
            return GitHubReleaseAsset(name: name, browser_download_url: "\(base)/download/\(tag)/\(name)", size: size)
        }
        return GitHubRelease(tag_name: tag, name: nil, body: notes, html_url: "\(base)/tag/\(tag)",
                             published_at: nil, draft: false, prerelease: false, assets: assets)
    }

    static func simulateSwap(_ prepared: Updater.PreparedApplication, staging: URL, version: String,
                             acceptLaunch: Bool) throws {
        let root = staging.appendingPathComponent(acceptLaunch ? "replace" : "rollback")
        let target = root.appendingPathComponent("Claude Shield.app")
        let marker = target.appendingPathComponent("previous")
        let fm = FileManager.default
        try fm.createDirectory(at: target, withIntermediateDirectories: true)
        try Data("original".utf8).write(to: marker)
        let script = #"""
        set -euo pipefail
        umask 077
        NEW_APP="$1"
        TARGET_APP="$2"
        BACKUP_APP="$2.backup"
        VERSION="$3"
        TEAM_ID=""
        APP_HASH="$4"
        CORE_HASH="$5"
        AEGIS_HASH="$6"
        ACCEPT="$7"
        restart_application() {
          [[ "$ACCEPT" == yes || -f "$TARGET_APP/previous" ]] || exit 1
          touch "$TARGET_APP/restarted"
        }
        \#(Updater.candidateChecks)
        \#(Updater.replacementTransaction)
        """#
        let helper = Process()
        helper.executableURL = URL(fileURLWithPath: "/bin/bash")
        helper.environment = ["PATH": "/usr/bin:/bin"]
        helper.arguments = ["-c", script, "qa", prepared.app.path, target.path, version]
            + prepared.executableDigests + [acceptLaunch ? "yes" : "no"]
        try helper.run()
        helper.waitUntilExit()
        guard helper.terminationStatus == (acceptLaunch ? 0 : 1),
              try fm.contentsOfDirectory(atPath: root.path) == ["Claude Shield.app"],
              fm.fileExists(atPath: target.appendingPathComponent("restarted").path),
              fm.fileExists(atPath: marker.path) != acceptLaunch,
              fm.fileExists(atPath: target.appendingPathComponent("Contents/MacOS/ClaudeShield").path) == acceptLaunch else {
            throw Failure("Replacement or launch-failure recovery did not preserve the expected app")
        }
    }

    static func run() async throws {
        let args = CommandLine.arguments
        let root = URL(fileURLWithPath: args[1], isDirectory: true)
        let staging = URL(fileURLWithPath: args[2], isDirectory: true)
        let tag = args[3]
        let notes = try String(contentsOfFile: args[4], encoding: .utf8)
        let release = try args.count == 6
            ? JSONDecoder().decode(GitHubRelease.self, from: Data(contentsOf: URL(fileURLWithPath: args[5])))
            : fixture(root, tag: tag, notes: notes)
        guard AppReleaseConfig.currentVersion == "0.0.0", Updater.currentIdentity() == .adHoc,
              let candidate = try UpdateCandidate(release: release), candidate.tag == tag else {
            throw Failure("Client cannot detect this update")
        }
        let manifest = try Data(contentsOf: root.appendingPathComponent("SHA256SUMS.txt"))
        let signature = try Data(contentsOf: root.appendingPathComponent(UpdateStatement.signatureName))
        let info = try candidate.authenticate(checksums: manifest, signature: signature)
        guard info.canInstallHere, info.actionTitle == "立即更新" else { throw Failure("In-app installation unavailable") }
        let downloading = AppUpdatePhase.downloading(info)
        guard downloading.isBusy, downloading.info == info else { throw Failure("Lost release while downloading") }
        var invalid = signature
        invalid[0] ^= 1
        let modified = try UpdateCandidate(release: fixture(root, tag: tag, notes: notes + "changed"))
        guard (try? candidate.authenticate(checksums: manifest, signature: invalid)) == nil,
              (try? modified?.authenticate(checksums: manifest, signature: signature)) == nil else {
            throw Failure("Changed signature or release notes accepted")
        }
        let zip = root.appendingPathComponent(UpdateStatement.archiveName(tag))
        var bytes = try Data(contentsOf: zip)
        bytes[bytes.count / 2] ^= 1
        let broken = staging.appendingPathComponent("corrupted.zip")
        try bytes.write(to: broken)
        do {
            _ = try await Updater.prepareArchive(broken, in: staging, info: info, identity: .adHoc) { _ in }
            throw Failure("Corrupted archive accepted")
        } catch Updater.UpdateError.checksumMismatch {}
        let prepared = try await Updater.prepareArchive(zip, in: staging, info: info, identity: .adHoc) { print($0) }
        do {
            try await Updater.verifyBundleSignature(prepared.app, identity: .developer("0000000000"))
            throw Failure("Unexpected Developer ID accepted")
        } catch Updater.UpdateError.signatureVerificationFailed {}
        try simulateSwap(prepared, staging: staging, version: info.version, acceptLaunch: true)
        try simulateSwap(prepared, staging: staging, version: info.version, acceptLaunch: false)
        print("Passed \(tag) discovery, signature, tamper rejection, team pinning, replacement and rollback.")
    }

    static func main() async {
        do { try await run() }
        catch {
            FileHandle.standardError.write(Data("Update smoke test failed: \(error)\n".utf8))
            exit(1)
        }
    }
}
