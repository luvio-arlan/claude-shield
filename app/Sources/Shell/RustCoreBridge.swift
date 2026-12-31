import Foundation

extension Process {
    /// Launch, wait, return the exit status — or `nil` when the launch itself failed. Calling
    /// `waitUntilExit()` / `terminationStatus` on a task that never launched raises an Objective-C
    /// exception Swift cannot catch, which crashes the whole app.
    @discardableResult
    func runAndWait() -> Int32? {
        do { try run() } catch { return nil }
        waitUntilExit()
        return terminationStatus
    }
}

// MARK: - Rust Core Bridge (Single-Binary Zero-Fork-Overhead Engine)

enum RustCoreBridge {
    static var coreBinaryPath: String {
        if let bundled = Bundle.main.executableURL?
            .deletingLastPathComponent()
            .appendingPathComponent("claude-shield-core").path,
           FileManager.default.isExecutableFile(atPath: bundled) {
            return bundled
        }
        let localBin = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".local/bin/claude-shield-core").path
        return localBin
    }

    static var cacheDir: URL {
        FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".config/claude-guard")
    }

    static func loadCachedTelemetry() -> TelemetrySnapshot? {
        let url = cacheDir.appendingPathComponent("last_telemetry.json")
        guard let data = try? Data(contentsOf: url) else { return nil }
        return CoreWorkerClient.decode(TelemetrySnapshot.self, from: data)
    }

    static func loadCachedPurity() -> PurityReport? {
        let url = cacheDir.appendingPathComponent("last_purity.json")
        guard let data = try? Data(contentsOf: url) else { return nil }
        return CoreWorkerClient.decode(PurityReport.self, from: data)
    }

    /// Fallback CLI path (the worker is down). A wedged child must never pin the calling thread —
    /// every caller waits on this — so it is terminated after `timeout` (SIGKILL 2s later) and the
    /// call reports "no answer" instead of a partial/fake result.
    static func runCore(_ args: [String], timeout: TimeInterval = 90) -> Data? {
        let bin = coreBinaryPath
        guard FileManager.default.isExecutableFile(atPath: bin) else { return nil }
        let task = Process()
        task.executableURL = URL(fileURLWithPath: bin)
        task.arguments = args
        let pipe = Pipe()
        let exited = DispatchSemaphore(value: 0)
        let drained = DispatchSemaphore(value: 0)
        let lock = NSLock()
        var output = Data()
        var overflowed = false
        task.standardOutput = pipe
        task.standardError = FileHandle.nullDevice
        task.terminationHandler = { _ in exited.signal() }
        do { try task.run() } catch { return nil }
        DispatchQueue.global(qos: .utility).async {
            defer { drained.signal() }
            while let chunk = try? pipe.fileHandleForReading.read(upToCount: 16_384), !chunk.isEmpty {
                lock.lock()
                if output.count + chunk.count <= 16 * 1024 * 1024 {
                    output.append(chunk)
                } else {
                    overflowed = true
                }
                lock.unlock()
            }
        }
        if exited.wait(timeout: .now() + timeout) == .timedOut {
            if task.isRunning { task.terminate() }
            if exited.wait(timeout: .now() + 2) == .timedOut, task.isRunning {
                kill(task.processIdentifier, SIGKILL)
                _ = exited.wait(timeout: .now() + 1)
            }
            return nil
        }
        _ = drained.wait(timeout: .now() + 2)
        guard task.terminationReason == .exit else { return nil }
        lock.lock()
        let data = output
        let tooBig = overflowed
        lock.unlock()
        return (tooBig || data.isEmpty) ? nil : data
    }

    static func fetchTelemetry(mode: TelemetryProbeMode = .full, resetPool: Bool = false, skipApi: Bool = false) -> TelemetrySnapshot? {
        switch CoreWorkerClient.shared.fetchTelemetryOutcome(mode: mode, resetPool: resetPool, skipApi: skipApi) {
        case .snapshot(let snap):
            return snap
        case .superseded:
            return nil
        case .unavailable:
            let args = mode == .light ? ["telemetry", "--light"] : ["telemetry"]
            guard let data = runCore(args) else { return nil }
            return CoreWorkerClient.decode(TelemetrySnapshot.self, from: data)
        }
    }

    static func fetchLocalDefenses() -> LocalDefenseModel? {
        if let defenses = CoreWorkerClient.shared.fetchDefenses() {
            return defenses
        }
        guard let data = runCore(["defenses"]) else { return nil }
        return CoreWorkerClient.decode(LocalDefenseModel.self, from: data)
    }

    static func fetchPurity() -> PurityReport? {
        if let report = CoreWorkerClient.shared.fetchPurity() {
            return report
        }
        guard let data = runCore(["purity", "--json"]) else { return nil }
        return CoreWorkerClient.decode(PurityReport.self, from: data)
    }

    static func runPatrol(notify: Bool, autoKill: Bool) -> PatrolReportModel? {
        if let report = CoreWorkerClient.shared.runPatrol(notify: notify, autoKill: autoKill) {
            return report
        }
        var args = ["patrol", "--json"]
        if notify { args.append("--notify") }
        if !autoKill { args.append("--no-kill") }
        // `--notify` retries an offline network for up to 15 min (LaunchAgent path): cap it here.
        guard let data = runCore(args, timeout: 120) else { return nil }
        return CoreWorkerClient.decode(PatrolReportModel.self, from: data)
    }

    static func fetchGate(resetPool: Bool = false) -> GateResultModel? {
        if let gate = CoreWorkerClient.shared.fetchGate(resetPool: resetPool) {
            return gate
        }
        guard let data = runCore(["gate", "--json"]) else { return nil }
        return CoreWorkerClient.decode(GateResultModel.self, from: data)
    }

    static func launchDesktop(verifiedIP: String, profileID: String, proxyPort: Int) -> LaunchDesktopOutcomeModel? {
        guard let upstream = UInt16(exactly: proxyPort) else { return nil }
        return CoreWorkerClient.shared.launchDesktop(verifiedIP: verifiedIP, profileID: profileID, proxyPort: upstream)
    }

    static func confirmDesktopReady(pid: Int32, ip: String, profileID: String, proxyPort: Int) -> Bool {
        guard let port = UInt16(exactly: proxyPort) else { return false }
        return ip.withCString { address in
            profileID.withCString { id in claude_shield_desktop_ready(pid, address, id, port) }
        }
    }

    static func killClaude(includeCLI: Bool) -> KillOutcomeModel? {
        CoreWorkerClient.shared.killClaude(includeCLI: includeCLI)
    }

    static func killPIDs(_ pids: [String]) -> Int {
        CoreWorkerClient.shared.killPIDs(pids)
    }

    static func loadLastLaunchIP() -> String? {
        let url = cacheDir.appendingPathComponent("last_launch_ip")
        guard let raw = try? String(contentsOf: url, encoding: .utf8) else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    static func claudeDesktopAppURL() -> URL? {
        let vault = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".local/apps/Claude.app")
        if FileManager.default.fileExists(atPath: vault.path) {
            return vault
        }
        let apps = URL(fileURLWithPath: "/Applications/Claude.app")
        if FileManager.default.fileExists(atPath: apps.path) {
            return apps
        }
        return nil
    }

    static func hideOriginalApp() -> [String] {
        if let items = CoreWorkerClient.shared.hideOriginalApp() {
            return items
        }
        guard let data = runCore(["hide-original", "--json"]),
              let items = CoreWorkerClient.decode([String].self, from: data) else {
            return []
        }
        return items
    }

    static var needsInitialSetup: Bool {
        let ipURL = cacheDir.appendingPathComponent("expected_ip")
        guard let raw = try? String(contentsOf: ipURL, encoding: .utf8) else { return true }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty || trimmed == "未配置"
    }

    static func detectEnvironment(port: Int? = nil) -> DetectResultModel? {
        if let res = CoreWorkerClient.shared.detectEnvironment(port: port) {
            return res
        }
        var args = ["detect", "--json"]
        if let port = port {
            args.append(contentsOf: ["--port", String(port)])
        }
        guard let data = runCore(args) else { return nil }
        return CoreWorkerClient.decode(DetectResultModel.self, from: data)
    }

    static func runSetup(
        ip: String,
        port: Int,
        tz: String,
        hideOriginal: Bool,
        autostart: Bool,
        patrol: Bool,
        enableProxyGate: Bool = true,
        gateKeepAlive: Bool = true,
        gateBlockTelemetry: Bool = true,
        oauthBrowserMode: String? = nil,
        appPath: String,
        profileName: String? = nil
    ) -> SetupReportModel? {
        var args = [
            "setup", "--json",
            "--ip", ip.trimmingCharacters(in: .whitespacesAndNewlines),
            "--port", String(port),
            "--tz", tz.trimmingCharacters(in: .whitespacesAndNewlines),
            "--app-path", appPath
        ]
        if let oauthMode = oauthBrowserMode?.trimmingCharacters(in: .whitespacesAndNewlines), !oauthMode.isEmpty {
            args.append(contentsOf: ["--oauth-mode", oauthMode])
        }
        if let pName = profileName?.trimmingCharacters(in: .whitespacesAndNewlines), !pName.isEmpty {
            args.append(contentsOf: ["--profile-name", pName])
        }
        if !hideOriginal { args.append("--no-hide") }
        if !autostart { args.append("--no-autostart") }
        if !patrol { args.append("--no-patrol") }
        if !enableProxyGate { args.append("--no-gate") }
        if !gateKeepAlive { args.append("--no-gate-keepalive") }
        if !gateBlockTelemetry { args.append("--no-telemetry-block") }
        // Setup installs LaunchAgents, syncs Aegis and verifies the gate: allow it real time.
        guard let data = runCore(args, timeout: 300) else { return nil }
        return CoreWorkerClient.decode(SetupReportModel.self, from: data)
    }

    static func preemptProbes() {
        CoreWorkerClient.shared.preemptProbes()
    }

    static func fetchGateDaemonStatus() -> ProxyGateStatusModel? {
        CoreWorkerClient.shared.fetchGateDaemonStatus()
    }

    static func fetchProtectionStatus() -> ProtectionStatusBatchModel? {
        CoreWorkerClient.shared.fetchProtectionStatus()
    }

    @discardableResult
    static func controlGateDaemon(action: String, reason: String? = nil) -> ProxyGateStatusModel? {
        CoreWorkerClient.shared.controlGateDaemon(action: action, reason: reason)
    }

    static func isGateKeepAliveEnabled() -> Bool {
        let url = cacheDir.appendingPathComponent("gate_keep_alive")
        guard let raw = try? String(contentsOf: url, encoding: .utf8) else { return true }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return trimmed != "0" && trimmed != "false"
    }

    static func fetchPfStatus() -> PfGuardStatusModel? {
        CoreWorkerClient.shared.fetchPfStatus()
    }

    /// Privileged kernel pf enable/reset using argument-passed AppleScript (`on run argv` + `quoted form of`)
    /// with zero shell-string interpolation and concurrent pipe draining.
    static func togglePfGuardPrivileged(enable: Bool, proxyPort: Int? = nil) -> (ok: Bool, message: String) {
        // Root only ever runs the core sealed inside this app bundle — never the user-writable
        // ~/.local/bin copy, which any process running as the user could replace.
        guard let bin = Bundle.main.executableURL?
            .deletingLastPathComponent()
            .appendingPathComponent("claude-shield-core").path,
              FileManager.default.isExecutableFile(atPath: bin) else {
            return (false, "未找到应用内置的防护组件，请从「应用程序」文件夹重新打开 Claude Shield")
        }
        let sub = enable ? "enable" : "reset"
        let teamID = GitHubUpdater.currentAppTeamID() ?? ""
        guard let digest = Bundle.main.object(forInfoDictionaryKey: "ShieldCoreSHA256") as? String,
              digest.range(of: #"\A[0-9a-f]{64}\z"#, options: .regularExpression) != nil else {
            return (false, "缺少防火墙助手的完整性记录，请重新安装")
        }
        var argv = ["-", bin, sub, teamID, digest]
        if enable, let p = proxyPort, (0...65535).contains(p) {
            argv.append(String(p))
        }
        let appleScript = #"""
        on run argv
          set binPath to item 1 of argv
          set subCmd to item 2 of argv
          set teamID to item 3 of argv
          set expectedDigest to item 4 of argv
          set helperScript to "set -euo pipefail; STAGE=$(/usr/bin/mktemp -d /var/run/claude-shield-pf.XXXXXXXX); trap '/bin/rm -rf \"$STAGE\"' EXIT; /bin/chmod 700 \"$STAGE\"; /bin/cp -p \"$1\" \"$STAGE/core\"; /usr/sbin/chown root:wheel \"$STAGE/core\"; /bin/chmod 700 \"$STAGE/core\"; ACTUAL=$(/usr/bin/shasum -a 256 \"$STAGE/core\"); [ \"${ACTUAL%% *}\" = \"$3\" ] || exit 2; TEAM=\"$2\"; if [ -n \"$TEAM\" ]; then /usr/bin/codesign --verify --strict -R \"anchor apple generic and identifier \\\"com.local.claude.shield.core\\\" and certificate 1[field.1.2.840.113635.100.6.2.6] and certificate leaf[field.1.2.840.113635.100.6.1.13] and certificate leaf[subject.OU] = \\\"$TEAM\\\"\" \"$STAGE/core\" >/dev/null 2>&1; else /usr/bin/codesign --verify --strict \"$STAGE/core\" >/dev/null 2>&1; fi; shift 3; \"$STAGE/core\" pf-guard \"$@\""
          set cmd to "/bin/bash -c " & quoted form of helperScript & " -- " & quoted form of binPath & " " & quoted form of teamID & " " & quoted form of expectedDigest & " " & quoted form of subCmd
          if (count of argv) >= 5 then
            set cmd to cmd & " --port " & quoted form of (item 5 of argv)
          end if
          do shell script cmd with administrator privileges
        end run
        """#
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
        proc.arguments = argv
        let inPipe = Pipe()
        let outPipe = Pipe()
        let errPipe = Pipe()
        proc.standardInput = inPipe
        proc.standardOutput = outPipe
        proc.standardError = errPipe
        do {
            try proc.run()
            try inPipe.fileHandleForWriting.write(contentsOf: Data(appleScript.utf8))
            try? inPipe.fileHandleForWriting.close()
            let lock = NSLock()
            var outData = Data()
            var errData = Data()
            let group = DispatchGroup()
            group.enter()
            DispatchQueue.global(qos: .userInitiated).async {
                defer { group.leave() }
                while let chunk = try? outPipe.fileHandleForReading.read(upToCount: 4096), !chunk.isEmpty {
                    lock.lock(); if outData.count < 262_144 { outData.append(chunk) }; lock.unlock()
                }
            }
            group.enter()
            DispatchQueue.global(qos: .userInitiated).async {
                defer { group.leave() }
                while let chunk = try? errPipe.fileHandleForReading.read(upToCount: 4096), !chunk.isEmpty {
                    lock.lock(); if errData.count < 262_144 { errData.append(chunk) }; lock.unlock()
                }
            }
            proc.waitUntilExit()
            group.wait()
            if proc.terminationStatus == 0 {
                let text = String(data: outData, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                return (true, text.isEmpty ? (enable ? "系统级防泄露已实证生效" : "已彻底还原 macOS 系统防火墙") : text)
            }
            let errText = String(data: errData, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            if errText.contains("User canceled") || errText.contains("-128") {
                return (false, "已取消管理员授权")
            }
            let detail = errText.components(separatedBy: "❌ ").last ?? errText
            let message = detail.replacingOccurrences(of: #"\s*\(1\)$"#, with: "", options: .regularExpression)
            return (false, message.isEmpty ? "系统防火墙操作失败" : message)
        } catch {
            return (false, "无法唤起系统授权弹窗：\(error.localizedDescription)")
        }
    }

    static func fetchAegisStatus() -> AegisStatusModel? {
        CoreWorkerClient.shared.fetchAegisStatus()
    }

    static func openAegis(url: String? = nil) -> AegisLaunchOutcomeModel? {
        CoreWorkerClient.shared.openAegis(url: url)
    }

    static func handleOAuthURL(_ url: String) -> AegisLaunchOutcomeModel? {
        CoreWorkerClient.shared.handleOAuthURL(url)
    }

    static func setOAuthTakeover(_ enabled: Bool) -> AegisStatusModel? {
        CoreWorkerClient.shared.setOAuthTakeover(enabled)
    }

    /// Autopilot: keep the gate running and Aegis in sync with the copy shipped in this bundle.
    static func ensureProtection() -> ProtectionReportModel? {
        let bundle = Bundle.main.bundleURL.pathExtension == "app" ? Bundle.main.bundleURL.path : nil
        return CoreWorkerClient.shared.ensureProtection(appBundlePath: bundle)
    }

    static func fetchProfiles() -> ProfileStoreModel? {
        CoreWorkerClient.shared.fetchProfiles()
    }

    static func adoptCurrentExit(profileID: String, exit: String, port: Int) -> ProfileActionOutcomeModel? {
        CoreWorkerClient.shared.adoptCurrentExit(profileID: profileID, exit: exit, port: port)
    }

    static func upsertProfile(
        id: String?,
        name: String,
        color: String,
        expectedIP: String,
        proxyPort: Int,
        targetTZ: String,
        binding: (group: String, node: String)? = nil
    ) -> ProfileActionOutcomeModel? {
        CoreWorkerClient.shared.upsertProfile(
            id: id,
            name: name,
            color: color,
            expectedIP: expectedIP,
            proxyPort: proxyPort,
            targetTZ: targetTZ,
            binding: binding
        )
    }

    static func deleteProfile(id: String) -> ProfileActionOutcomeModel? {
        CoreWorkerClient.shared.deleteProfile(id: id)
    }

    static func runUninstall() -> UninstallReportModel? {
        guard let data = runCore(["uninstall", "--json"], timeout: 300) else { return nil }
        return CoreWorkerClient.decode(UninstallReportModel.self, from: data)
    }

    private static func xmlEscape(_ raw: String) -> String {
        raw.replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
            .replacingOccurrences(of: "'", with: "&apos;")
    }

    static func toggleLaunchAgent(enabled: Bool) -> Bool {
        let home = FileManager.default.homeDirectoryForCurrentUser
        let agentsDir = home.appendingPathComponent("Library/LaunchAgents")
        let plistURL = agentsDir.appendingPathComponent("com.local.claude.shield.radar.plist")
        let uid = getuid()

        if enabled {
            try? FileManager.default.createDirectory(at: agentsDir, withIntermediateDirectories: true)
            let appExecPath: String = {
                if Bundle.main.bundleURL.pathExtension == "app",
                   let execURL = Bundle.main.executableURL {
                    return execURL.path
                }
                return "/Applications/Claude Shield.app/Contents/MacOS/ClaudeShield"
            }()
            let plist = """
            <?xml version="1.0" encoding="UTF-8"?>
            <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
            <plist version="1.0">
            <dict>
              <key>Label</key><string>com.local.claude.shield.radar</string>
              <key>ProgramArguments</key>
              <array>
                <string>\(xmlEscape(appExecPath))</string>
                <string>--radar-only</string>
              </array>
              <key>RunAtLoad</key><true/>
              <key>KeepAlive</key><false/>
              <key>AbandonProcessGroup</key><true/>
              <key>ProcessType</key><string>Interactive</string>
            </dict>
            </plist>
            """
            do {
                try plist.write(to: plistURL, atomically: true, encoding: .utf8)
                let bootout = Process()
                bootout.executableURL = URL(fileURLWithPath: "/bin/launchctl")
                bootout.arguments = ["bootout", "gui/\(uid)", plistURL.path]
                bootout.standardOutput = FileHandle.nullDevice
                bootout.standardError = FileHandle.nullDevice
                bootout.runAndWait()
                let boot = Process()
                boot.executableURL = URL(fileURLWithPath: "/bin/launchctl")
                boot.arguments = ["bootstrap", "gui/\(uid)", plistURL.path]
                boot.standardOutput = FileHandle.nullDevice
                boot.standardError = FileHandle.nullDevice
                return boot.runAndWait() == 0
            } catch {
                return false
            }
        } else {
            let bootout = Process()
            bootout.executableURL = URL(fileURLWithPath: "/bin/launchctl")
            bootout.arguments = ["bootout", "gui/\(uid)", plistURL.path]
            bootout.standardOutput = FileHandle.nullDevice
            bootout.standardError = FileHandle.nullDevice
            bootout.runAndWait()
            try? FileManager.default.removeItem(at: plistURL)
            return false
        }
    }
}
