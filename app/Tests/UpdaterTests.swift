import Foundation
import CryptoKit
import Network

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
        testManifest()
        try testRelease()
        try testInstallation()
        print("Updater route, privacy and release integrity and installation rollback checks passed.")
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

    private static func testManifest() {
        let file = "Claude-Shield-v19.4.1-macOS-arm64.zip"
        let hash = String(repeating: "a0", count: 32)
        let row = "\(hash)  \(file)\n"
        func digest(_ text: String) -> String? { GitHubUpdater.expectedDigest(for: file, in: text) }
        precondition(digest(row) == hash)
        precondition(digest("\(hash.uppercased()) *./\(file)\r\n") == hash)
        precondition(digest("\(hash)  \(file).bak\n") == nil)
        precondition(digest(row + row.replacingOccurrences(of: hash, with: String(hash.reversed()))) == nil,
                     "Conflicting archive checksums must not be accepted")
        precondition(digest("\(hash)  \(file) unexpected.txt\n") == nil)
        precondition(digest("abc  \(file)\n" + row) == nil)
    }

    private static func testRelease() throws {
        let tag = "v99999.4.1"
        let root = "https://github.com/\(AppReleaseConfig.githubRepo)/releases"
        func asset(_ name: String, _ ref: String = tag) -> GitHubReleaseAsset {
            GitHubReleaseAsset(name: name, browser_download_url: "\(root)/download/\(ref)/\(name)", size: 4096)
        }
        let zip = asset("Claude-Shield-\(tag)-macOS-arm64.zip")
        let sum = asset("SHA256SUMS.txt")
        func update(_ files: [GitHubReleaseAsset], signed: Bool = true, link: String? = nil) throws -> AppUpdateInfo? {
            let release = GitHubRelease(tag_name: tag, name: nil, body: "- **更新** 首条说明", html_url: link ?? "\(root)/tag/\(tag)",
                                        published_at: nil, draft: false, prerelease: false, assets: files)
            return try GitHubUpdater.updateInfo(for: release, signed: signed)
        }
        let signed = try update([zip, sum])
        precondition(signed?.zipDownloadURL?.absoluteString == zip.browser_download_url)
        precondition(signed?.highlights.first?.title == "更新")
        let manual = try update([zip, sum], signed: false)
        precondition(manual != nil && manual?.zipDownloadURL == nil)
        // Verify both sides of each packaging constraint against the actual client.
        struct Limits: Decodable {
            struct Updater: Decodable { let zip_bytes: Int; let checksums_bytes: Int }
            let updater: Updater
        }
        let rootDir = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
        let data = try Data(contentsOf: rootDir.appendingPathComponent("perf/budget.json"))
        let limits = try JSONDecoder().decode(Limits.self, from: data).updater
        func sized(_ item: GitHubReleaseAsset, _ bytes: Int) -> GitHubReleaseAsset {
            GitHubReleaseAsset(name: item.name, browser_download_url: item.browser_download_url, size: bytes)
        }
        let exact = try update([sized(zip, limits.zip_bytes), sized(sum, limits.checksums_bytes)])
        precondition(exact?.zipDownloadURL != nil)
        let large = sized(zip, limits.zip_bytes + 1)
        let oversize = sized(sum, limits.checksums_bytes + 1)
        for files in [[large, sum], [zip, oversize], [zip], [sum], [zip, zip, sum], [zip, asset(sum.name, "v1.0.0")],
                      [asset(zip.name, "v1.0.0"), sum], [asset("unrelated-arm64.zip"), sum]] {
            let info = try update(files)
            precondition(info != nil && info?.zipDownloadURL == nil)
        }
        do {
            _ = try update([zip, sum], link: "\(root)/tag/v1.0.0")
            preconditionFailure("Mismatched tag link must fail the check")
        } catch GitHubUpdater.UpdateError.invalidResponse {}
        for url in ["https://github.com/unrelated/repo", "http://github.com/\(AppReleaseConfig.githubRepo)",
                    "https://github.com.example.org/asset", "https://user@release-assets.githubusercontent.com/file"] {
            precondition(!GitHubUpdater.isTrustedGitHubURL(URL(string: url)!))
        }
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
        verify_candidate() { [[ "$MODE" != "reject" && -f "$1/new" ]]; }
        restart_application() {
          if [[ -f "$TARGET_APP/new" && "$MODE" == "fail-start" ]]; then exit 1; fi
          [[ -f "$TARGET_APP/old" || -f "$TARGET_APP/new" ]] || exit 1
          touch "$TARGET_APP/restarted"
        }
        mkdir "$TARGET_APP" "$NEW_APP"
        touch "$TARGET_APP/old" "$NEW_APP/new"
        """#
        for mode in ["ok", "reject", "fail-start"] {
            let status = try run(["-c", fixture + "\n" + GitHubUpdater.replacementTransaction, "--", mode])
            precondition((status == 0) == (mode == "ok"))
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
