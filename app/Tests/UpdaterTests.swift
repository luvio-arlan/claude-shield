import Foundation
import CryptoKit
import Network
import Security

@main struct UpdaterTests {
    static func main() throws {
        let domain = "ClaudeShield.Tests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: domain)!
        defer { defaults.removePersistentDomain(forName: domain) }
        precondition(UpdatePreferences.automatic(in: defaults))
        for enabled in [false, true] {
            UpdatePreferences.setAutomatic(enabled, in: defaults)
            precondition(UpdatePreferences.automatic(in: defaults) == enabled)
        }
        let now = Date(timeIntervalSince1970: 100_000)
        for elapsed: Double in [0, 900, 3600, 21_599, 21_600, 86_400, -3600] {
            let last = now.addingTimeInterval(-elapsed)
            precondition(UpdatePreferences.isDue(now: now, lastAttempt: last, lastSuccess: last) == (elapsed < 0 || elapsed >= 21_600))
        }
        precondition(!UpdatePreferences.isDue(now: now, lastAttempt: now, lastSuccess: nil))
        precondition(UpdatePreferences.isDue(now: now, lastAttempt: now.addingTimeInterval(-600), lastSuccess: nil))
        testRoute()
        try testManifest()
        try testRelease()
        try testInstalledIdentity()
        try testInstallation()
        print("Updater route, privacy and release integrity checks passed (P-256, binding, version checks, install and rollback).")
    }

    private static func testRoute() {
        func gate(port: Int = 17897, upstream: Int = 7897, mode: String = "open",
                  version: String? = AppReleaseConfig.currentVersion, failing: Bool = false,
                  pid: Int? = 1, cut: UInt64? = 1) -> ProxyGateStatusModel {
            ProxyGateStatusModel(running: true, mode: mode, reason: nil, gate_port: port, upstream_port: upstream,
                                 active_tunnels: 0, total_allowed: 0, blocked_telemetry: 0, blocked_fail_closed: 0,
                                 telemetry_block_enabled: true, daemon_pid: pid, status_revision: 2, cut_revision: cut,
                                 recent_audit: [], upstream_errors: 0, upstream_failing: failing,
                                 core_version: version, observed_exit_ip: nil, cooldown_remaining_secs: 0)
        }
        for invalid in [nil, gate(port: 0), gate(port: 65_536), gate(port: -1), gate(port: 7897),
                        gate(mode: "paused"), gate(mode: "tripped_drift"), gate(version: nil), gate(version: "1.0"),
                        gate(upstream: 0), gate(upstream: 7890), gate(failing: true), gate(pid: nil), gate(pid: 0), gate(cut: nil)] {
            precondition(UpdateRoute(gate: invalid, upstreamPort: 7897) == nil)
        }
        for upstream in [0, 7897] {
            let route = UpdateRoute(gate: gate(upstream: upstream), upstreamPort: upstream)!
            precondition(route.port == 17897)
            precondition(route == UpdateRoute(gate: gate(upstream: upstream), upstreamPort: upstream))
            precondition(route != UpdateRoute(gate: gate(upstream: upstream, pid: 2), upstreamPort: upstream))
            precondition(route != UpdateRoute(gate: gate(upstream: upstream, cut: 2), upstreamPort: upstream))
            precondition(route != UpdateRoute(gate: gate(upstream: 1234), upstreamPort: 1234))
            let cfg = route.configuration(for: .metadata)
            let archive = route.configuration(for: .archive)
            precondition(cfg.timeoutIntervalForResource == 24 && archive.timeoutIntervalForResource == 180)
            precondition(cfg.httpCookieStorage == nil && !cfg.httpShouldSetCookies &&
                         cfg.urlCredentialStorage == nil && cfg.urlCache == nil)
            if #available(macOS 14.0, *) {
                precondition(cfg.proxyConfigurations.count == 1 && !cfg.proxyConfigurations[0].allowFailover)
                precondition(cfg.proxyConfigurations[0].excludedDomains.isEmpty)
            } else {
                let proxies = cfg.connectionProxyDictionary
                precondition(proxies?[kCFNetworkProxiesHTTPSProxy as String] as? String == "127.0.0.1")
                precondition(proxies?[kCFNetworkProxiesHTTPSPort as String] as? Int == 17897)
            }
        }
    }

    private static func testManifest() throws {
        let tag = "v99999.4.1"
        let hash = String(repeating: "a0", count: 32)
        let other = String(repeating: "03", count: 32)
        let sums = "\(other)  Claude-Shield-v99999.4.1-macOS-arm64.dmg\n\(hash)  Claude-Shield-v99999.4.1-macOS-arm64.zip\n"
        func statement(_ checksums: String, _ version: String = tag, _ bytes: Int = 4096, notes: String = "第一行\n安全更新") -> UpdateStatement? {
            UpdateStatement(tag: version, zipSize: bytes, checksums: Data(checksums.utf8), notes: notes)
        }
        let valid = statement(sums)!
        precondition(valid.zipDigest == hash)
        let key = P256.Signing.PrivateKey()
        let proof = try key.signature(for: valid.message).rawRepresentation
        precondition(valid.matches(proof, key: key.publicKey))
        precondition(!valid.matches(proof, key: P256.Signing.PrivateKey().publicKey))
        precondition(!valid.isAuthentic(proof), "An arbitrary key must never authenticate a release")
        precondition(statement(sums, notes: "第一行\r\n安全更新\n")!.matches(proof, key: key.publicKey))
        for different in [
            statement(sums.replacingOccurrences(of: hash, with: other))!,
            statement(sums.replacingOccurrences(of: other, with: hash))!,
            statement(sums, tag, 4097)!, statement(sums, notes: "changed")!,
            statement(sums.replacingOccurrences(of: tag, with: "v99999.4.2"), "v99999.4.2")!
        ] {
            precondition(!different.matches(proof, key: key.publicKey), "A signature is bound to the exact release")
        }
        var bad = proof
        bad[0] ^= 1
        for invalid in [bad, Data(), proof.dropLast(), proof + Data([10])] {
            precondition(!valid.matches(invalid, key: key.publicKey))
        }
        for sums in [sums + sums, sums + "\n", sums + "comment\n", sums.replacingOccurrences(of: ".zip", with: ".zip.bak"),
                     sums.replacingOccurrences(of: ".dmg", with: ".zip"), sums.replacingOccurrences(of: "arm64", with: "universal"),
                     sums.replacingOccurrences(of: hash, with: "xx"), sums.replacingOccurrences(of: hash, with: hash.uppercased()),
                     sums.replacingOccurrences(of: hash, with: String(repeating: "z", count: 64)),
                     sums.replacingOccurrences(of: "  ", with: " *./"), sums.replacingOccurrences(of: "\n", with: "\r\n")] {
            precondition(statement(sums) == nil, "Reject noncanonical or ambiguous manifests")
        }
        precondition(statement(sums, tag, 0) == nil)
        precondition(statement(sums, tag, 64 * 1024 * 1024 + 1) == nil)
        precondition(statement(sums, "v99998.4.1") == nil)
        precondition(GitHubUpdater.parseReleaseNotes("- **更新** 首条说明").highlights.first?.title == "更新")
    }

    private static func testRelease() throws {
        let tag = "v99999.4.1"
        let root = "https://github.com/\(AppReleaseConfig.githubRepo)/releases"
        func asset(_ name: String, _ ref: String = tag, size: Int = 4096) -> GitHubReleaseAsset {
            GitHubReleaseAsset(name: name, browser_download_url: "\(root)/download/\(ref)/\(name)", size: size)
        }
        let zip = asset("Claude-Shield-\(tag)-macOS-arm64.zip")
        let sum = asset("SHA256SUMS.txt", size: 210)
        let sig = asset("SHA256SUMS.txt.sig", size: 64)
        func update(_ files: [GitHubReleaseAsset], version: String = tag, link: String? = nil, draft: Bool = false, beta: Bool = false) throws -> UpdateCandidate? {
            let release = GitHubRelease(tag_name: version, name: nil, body: "- **更新** 首条说明", html_url: link ?? "\(root)/tag/\(version)",
                                        published_at: nil, draft: draft, prerelease: beta, assets: files)
            return try UpdateCandidate(release: release)
        }
        let candidate = try update([zip, sum, sig])!
        precondition(candidate.zipURL.absoluteString == zip.browser_download_url)
        let digest = String(repeating: "a", count: 64)
        let text = "\(digest)  Claude-Shield-\(tag)-macOS-arm64.dmg\n\(digest)  \(zip.name)\n"
        let manifest = Data(text.utf8)
        let fake = P256.Signing.PrivateKey()
        let sample = UpdateStatement(tag: tag, zipSize: zip.size, checksums: manifest, notes: "- **更新** 首条说明")!
        let forged = try fake.signature(for: sample.message).rawRepresentation
        let sizedCandidate = try update([zip, asset(sum.name, size: manifest.count), sig])!
        do {
            _ = try sizedCandidate.authenticate(checksums: manifest, signature: forged)
            preconditionFailure("Never display or install updates signed by a different publisher")
        } catch GitHubUpdater.UpdateError.unverifiedRelease {}
        struct Limits: Decodable {
            struct Updater: Decodable { let zip_bytes: Int; let checksums_bytes: Int }
            let updater: Updater
        }
        let rootDir = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
        let data = try Data(contentsOf: rootDir.appendingPathComponent("perf/budget.json"))
        let limits = try JSONDecoder().decode(Limits.self, from: data).updater
        let exact = try update([asset(zip.name, size: limits.zip_bytes), asset(sum.name, size: limits.checksums_bytes), sig])
        precondition(exact != nil)
        let large = asset(zip.name, size: limits.zip_bytes + 1)
        let oversize = asset(sum.name, size: limits.checksums_bytes + 1)
        for files in [[large, sum, sig], [zip, oversize, sig], [zip], [sum], [zip, zip, sum, sig], [zip, asset(sum.name, "v1.0.0"), sig],
                      [asset(zip.name, "v1.0.0"), sum, sig], [asset("unrelated-arm64.zip"), sum, sig], [zip, sum], [zip, sig],
                      [zip, sum, sig, sig], [zip, sum, sum, sig], [zip, sum, asset(sig.name, "v1.0.0", size: 64)],
                      [zip, sum, asset(sig.name, size: 63)], [zip, sum, asset(sig.name, size: 65)]] {
            do {
                _ = try update(files)
                preconditionFailure("Missing, oversized, duplicate or misbound assets must fail closed")
            } catch GitHubUpdater.UpdateError.unverifiedRelease {}
        }
        for version in ["v0.0.1", AppReleaseConfig.shortDisplayVersion] {
            let result = try update([], version: version)
            precondition(result == nil, "Old and equal versions must not prompt for an update")
        }
        for malformed in ["v01.2.3", "V1.2.3", "v9999.0.0\n", "v9999.0.1+build", "v999999999999999999999.1.0"] {
            do { _ = try update([], version: malformed); preconditionFailure("Invalid version was parsed") }
            catch GitHubUpdater.UpdateError.invalidResponse {}
        }
        for call in [ { try update([], link: "\(root)/tag/v1.0.0") }, { try update([], draft:true) }, { try update([], beta:true) }] {
            do { _ = try call(); preconditionFailure("An unexpected release was accepted") }
            catch GitHubUpdater.UpdateError.invalidResponse {}
        }
        for url in ["https://github.com/unrelated/repo", "http://github.com/\(AppReleaseConfig.githubRepo)",
                    "https://github.com.example.org/asset", "https://user@release-assets.githubusercontent.com/file",
                    "https://127.0.0.1/", "https://localhost/", "https://[::1]/", "https://github.com:1234/\(AppReleaseConfig.githubRepo)"] {
            precondition(!GitHubUpdater.isTrustedGitHubURL(URL(string: url)!))
        }
    }

    private static func testInstalledIdentity() throws {
        let flag = SecCodeSignatureFlags.adhoc.rawValue
        typealias Identity = GitHubUpdater.InstalledIdentity
        precondition(Identity(flags: 0, team: nil) == nil, "An unreadable identity must not select ad-hoc verification")
        precondition(Identity(flags: flag, team: "A123456789") == nil)
        precondition(Identity(flags: 0, team: "malformed") == nil)
        precondition(Identity(flags: flag, team: nil) == .adHoc)
        precondition(Identity(flags: 0, team: "A123456789") == .developer("A123456789"))
        precondition(GitHubUpdater.currentIdentity() != nil, "The runtime should identify a locally signed executable")

        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent("Shield links \(UUID().uuidString)")
        try fm.createDirectory(at: root, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: root) }
        let file = root.appendingPathComponent("regular")
        try Data("safe".utf8).write(to: file)
        try fm.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
        precondition(!GitHubUpdater.hasEscapingSymlink(in: root))
        let link = root.appendingPathComponent("link")
        try fm.createSymbolicLink(at: link, withDestinationURL: file)
        precondition(GitHubUpdater.hasEscapingSymlink(in: root))
        try fm.removeItem(at: link)
        try fm.linkItem(at: file, to: link)
        precondition(GitHubUpdater.hasEscapingSymlink(in: root))
        try fm.removeItem(at: link)
        try fm.setAttributes([.posixPermissions: 0o666], ofItemAtPath: file.path)
        precondition(GitHubUpdater.hasEscapingSymlink(in: root))
    }

    private static func testInstallation() throws {
        let fm = FileManager.default
        let folder = fm.temporaryDirectory.appendingPathComponent("Shield replacement ' \(UUID().uuidString)")
        try fm.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: folder) }
        func run(_ arguments: [String]) throws -> Int32 {
            let process = Process()
            process.executableURL = URL(fileURLWithPath: "/bin/bash")
            process.arguments = arguments
            process.currentDirectoryURL = folder
            process.environment = ["PATH": "/usr/bin:/bin", "HOME": folder.path]
            try process.run()
            process.waitUntilExit()
            return process.terminationStatus
        }
        let syntax = try run(["-n", "-c", GitHubUpdater.replacementScript])
        precondition(syntax == 0)
        let candidate = folder.appendingPathComponent("Claude Shield.app")
        let browser = candidate.appendingPathComponent("Contents/Helpers/Aegis.app")
        let core = candidate.appendingPathComponent("Contents/MacOS/claude-shield-core")
        let version = "99999.1.0"
        let coreBytes = Data("test core".utf8)
        let digest = SHA256.hash(data: coreBytes).map { String(format: "%02x", $0) }.joined()
        func bundle(_ url: URL, id: String, executable: String, build: String) throws {
            let binary = url.appendingPathComponent("Contents/MacOS/" + executable)
            try fm.createDirectory(at: binary.deletingLastPathComponent(), withIntermediateDirectories: true)
            try Data("test".utf8).write(to: binary)
            try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: binary.path)
            let plist = ["CFBundleShortVersionString": version, "CFBundleVersion": build,
                         "CFBundleIdentifier": id, "CFBundleExecutable": executable, "ShieldCoreSHA256": digest]
            let data = try PropertyListSerialization.data(fromPropertyList: plist, format: .xml, options: 0)
            try data.write(to: url.appendingPathComponent("Contents/Info.plist"))
        }
        try bundle(candidate, id: "com.local.claude.shield", executable: "ClaudeShield", build: version)
        try coreBytes.write(to: core)
        try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: core.path)
        for build in ["99999.0.9", version] {
            try bundle(browser, id: "com.local.claude.shield.aegis", executable: "Aegis", build: build)
            let ok = try GitHubUpdater.validateBundleContents(candidate, version: version)
            precondition(ok == (build == version))
        }
        try Data("wrong core".utf8).write(to: core)
        let mismatched = try GitHubUpdater.validateBundleContents(candidate, version: version)
        precondition(!mismatched)

        // Run the production swap in a sandbox of fixture folders. The two
        // callbacks record outcomes instead of invoking system services.
        let fixture = #"""
        set -euo pipefail
        TARGET_APP="$PWD/installed app"
        BACKUP_APP="$PWD/backup app"
        NEW_APP="$PWD/replacement app"
        MODE="$1"
        verify_candidate() {
          [[ "$MODE" != "reject" && -f "$1/new" ]] || return 1
          [[ "$MODE" != "post-swap-failure" || "$1" != "$TARGET_APP" ]]
        }
        restart_application() {
          if [[ -f "$TARGET_APP/new" && "$MODE" == "fail-start" ]]; then exit 1; fi
          [[ -f "$TARGET_APP/old" || -f "$TARGET_APP/new" ]] || exit 1
          touch "$TARGET_APP/restarted"
        }
        mkdir "$TARGET_APP" "$NEW_APP"
        touch "$TARGET_APP/old" "$NEW_APP/new"
        """#
        for mode in ["ok", "reject", "fail-start", "post-swap-failure"] {
            let status = try run(["-c", fixture + "\n" + GitHubUpdater.replacementTransaction, "--", mode])
            guard (status == 0) == (mode == "ok") else {
                FileHandle.standardError.write(Data("Unexpected transaction outcome for \(mode)\n".utf8))
                exit(1)
            }
            let target = folder.appendingPathComponent("installed app")
            let actual = try fm.contentsOfDirectory(atPath: target.path)
            precondition(Set(actual) == Set([mode == "ok" ? "new" : "old", "restarted"]))
            let files = try fm.contentsOfDirectory(atPath: folder.path)
            precondition(!files.contains("backup app") && !files.contains(where: { $0.contains(".update.") }))
            try fm.removeItem(at: target)
            try fm.removeItem(at: folder.appendingPathComponent("replacement app"))
        }
    }
}
