import Foundation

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

    private static let decoder = JSONDecoder()

    static func loadCachedTelemetry() -> TelemetrySnapshot? {
        let url = cacheDir.appendingPathComponent("last_telemetry.json")
        guard let data = try? Data(contentsOf: url) else { return nil }
        return try? decoder.decode(TelemetrySnapshot.self, from: data)
    }

    static func loadCachedPurity() -> PurityReport? {
        let url = cacheDir.appendingPathComponent("last_purity.json")
        guard let data = try? Data(contentsOf: url) else { return nil }
        return try? decoder.decode(PurityReport.self, from: data)
    }

    static func runCore(_ args: [String]) -> Data? {
        let bin = coreBinaryPath
        guard FileManager.default.isExecutableFile(atPath: bin) else { return nil }
        let task = Process()
        task.executableURL = URL(fileURLWithPath: bin)
        task.arguments = args
        let pipe = Pipe()
        task.standardOutput = pipe
        task.standardError = FileHandle.nullDevice
        do {
            try task.run()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            task.waitUntilExit()
            return data.isEmpty ? nil : data
        } catch {
            return nil
        }
    }

    static func fetchTelemetry(mode: TelemetryProbeMode = .full, resetPool: Bool = false, skipApi: Bool = false) -> TelemetrySnapshot? {
        if let snap = CoreWorkerClient.shared.fetchTelemetry(mode: mode, resetPool: resetPool, skipApi: skipApi) {
            return snap
        }
        let args = mode == .light ? ["telemetry", "--light"] : ["telemetry"]
        guard let data = runCore(args) else { return nil }
        return try? decoder.decode(TelemetrySnapshot.self, from: data)
    }

    static func fetchLocalDefenses() -> LocalDefenseModel? {
        if let defenses = CoreWorkerClient.shared.fetchDefenses() {
            return defenses
        }
        guard let data = runCore(["defenses"]) else { return nil }
        return try? decoder.decode(LocalDefenseModel.self, from: data)
    }

    static func fetchPurity() -> PurityReport? {
        if let report = CoreWorkerClient.shared.fetchPurity() {
            return report
        }
        guard let data = runCore(["purity", "--json"]) else { return nil }
        return try? decoder.decode(PurityReport.self, from: data)
    }

    static func runPatrol(notify: Bool, autoKill: Bool) -> PatrolReportModel? {
        if let report = CoreWorkerClient.shared.runPatrol(notify: notify, autoKill: autoKill) {
            return report
        }
        var args = ["patrol", "--json"]
        if notify { args.append("--notify") }
        if !autoKill { args.append("--no-kill") }
        guard let data = runCore(args) else { return nil }
        return try? decoder.decode(PatrolReportModel.self, from: data)
    }

    static func fetchGate(resetPool: Bool = false) -> GateResultModel? {
        if let gate = CoreWorkerClient.shared.fetchGate(resetPool: resetPool) {
            return gate
        }
        guard let data = runCore(["gate", "--json"]) else { return nil }
        return try? decoder.decode(GateResultModel.self, from: data)
    }

    static func launchDesktop(skipGate: Bool, verifiedIP: String?) -> LaunchDesktopOutcomeModel? {
        CoreWorkerClient.shared.launchDesktop(skipGate: skipGate, verifiedIP: verifiedIP)
    }

    static func killClaude(includeCLI: Bool) -> KillOutcomeModel? {
        CoreWorkerClient.shared.killClaude(includeCLI: includeCLI)
    }

    static func killPIDs(_ pids: [String]) -> Int {
        CoreWorkerClient.shared.killPIDs(pids)
    }

    static func resetWorkerPool() {
        CoreWorkerClient.shared.resetPool()
    }

    static func loadLastLaunchIP() -> String? {
        let url = cacheDir.appendingPathComponent("last_launch_ip")
        guard let raw = try? String(contentsOf: url, encoding: .utf8) else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

    static func saveLastLaunchIP(_ ip: String) {
        let trimmed = ip.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed != "无法连通", trimmed != "未配置", trimmed != "..." else { return }
        try? FileManager.default.createDirectory(at: cacheDir, withIntermediateDirectories: true)
        let url = cacheDir.appendingPathComponent("last_launch_ip")
        try? (trimmed + "\n").write(to: url, atomically: true, encoding: .utf8)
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
              let items = try? decoder.decode([String].self, from: data) else {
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
        return try? decoder.decode(DetectResultModel.self, from: data)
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
        oauthBrowserMode: String = "capsule",
        appPath: String
    ) -> SetupReportModel? {
        var args = [
            "setup", "--json",
            "--ip", ip.trimmingCharacters(in: .whitespacesAndNewlines),
            "--port", String(port),
            "--tz", tz.trimmingCharacters(in: .whitespacesAndNewlines),
            "--oauth-mode", oauthBrowserMode,
            "--app-path", appPath
        ]
        if !hideOriginal { args.append("--no-hide") }
        if !autostart { args.append("--no-autostart") }
        if !patrol { args.append("--no-patrol") }
        if !enableProxyGate { args.append("--no-gate") }
        if !gateKeepAlive { args.append("--no-gate-keepalive") }
        if !gateBlockTelemetry { args.append("--no-telemetry-block") }
        guard let data = runCore(args) else { return nil }
        return try? decoder.decode(SetupReportModel.self, from: data)
    }

    static func fetchGateDaemonStatus() -> ProxyGateStatusModel? {
        CoreWorkerClient.shared.fetchGateDaemonStatus()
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

    static func isGateEnabledConfig() -> Bool {
        let url = cacheDir.appendingPathComponent("gate_enabled")
        if let raw = try? String(contentsOf: url, encoding: .utf8) {
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            return trimmed != "0" && trimmed != "false"
        }
        let plist = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/LaunchAgents/com.local.claude.shield.gate.plist")
        return FileManager.default.fileExists(atPath: plist.path)
    }

    static func isGateBlockTelemetryEnabled() -> Bool {
        let url = cacheDir.appendingPathComponent("gate_block_telemetry")
        guard let raw = try? String(contentsOf: url, encoding: .utf8) else { return true }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return trimmed != "0" && trimmed != "false"
    }

    static func fetchPfStatus() -> PfGuardStatusModel? {
        CoreWorkerClient.shared.fetchPfStatus()
    }

    static func togglePfGuardPrivileged(enable: Bool) -> (ok: Bool, message: String) {
        let bin = coreBinaryPath
        guard FileManager.default.isExecutableFile(atPath: bin) else {
            return (false, "未找到 claude-shield-core 可执行文件，请先完成防护部署")
        }
        let sub = enable ? "enable" : "disable"
        let escapedBin = bin.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"")
        let shellCmd = "\\\"\(escapedBin)\\\" pf-guard \(sub)"
        let script = "do shell script \"\(shellCmd)\" with administrator privileges"
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
        proc.arguments = ["-e", script]
        let outPipe = Pipe()
        let errPipe = Pipe()
        proc.standardOutput = outPipe
        proc.standardError = errPipe
        do {
            try proc.run()
            let outData = outPipe.fileHandleForReading.readDataToEndOfFile()
            let errData = errPipe.fileHandleForReading.readDataToEndOfFile()
            proc.waitUntilExit()
            if proc.terminationStatus == 0 {
                let text = String(data: outData, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                return (true, text.isEmpty ? (enable ? "已启用内核级 pf 防泄露盾" : "已关闭内核级 pf 防泄露盾") : text)
            }
            let errText = String(data: errData, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            if errText.contains("User canceled") || errText.contains("-128") {
                return (false, "已取消管理员授权")
            }
            return (false, errText.isEmpty ? "内核 pf 锚点操作失败" : errText)
        } catch {
            return (false, "无法唤起系统授权弹窗：\(error.localizedDescription)")
        }
    }

    static func fetchBrowserStatus() -> BrowserCapsuleSnapshotModel? {
        CoreWorkerClient.shared.fetchBrowserStatus()
    }

    static func launchBrowserCapsule(url: String? = nil, engineOverride: String? = nil) -> BrowserLaunchOutcomeModel? {
        CoreWorkerClient.shared.launchBrowserCapsule(url: url, engineOverride: engineOverride)
    }

    static func setBrowserEngine(_ engineID: String) -> BrowserCapsuleSnapshotModel? {
        CoreWorkerClient.shared.setBrowserEngine(engineID)
    }

    static func setOAuthBrowserMode(_ mode: String) -> Bool {
        CoreWorkerClient.shared.setOAuthBrowserMode(mode)
    }

    static func regenerateBrowserFingerprint() -> BrowserFingerprintModel? {
        CoreWorkerClient.shared.regenerateBrowserFingerprint()
    }

    static func runUninstall() -> UninstallReportModel? {
        guard let data = runCore(["uninstall", "--json"]) else { return nil }
        return try? decoder.decode(UninstallReportModel.self, from: data)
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
              <key>ProcessType</key><string>Interactive</string>
            </dict>
            </plist>
            """
            do {
                try plist.write(to: plistURL, atomically: true, encoding: .utf8)
                let bootout = Process()
                bootout.executableURL = URL(fileURLWithPath: "/bin/launchctl")
                bootout.arguments = ["bootout", "gui/\(uid)", plistURL.path]
                try? bootout.run()
                bootout.waitUntilExit()
                let boot = Process()
                boot.executableURL = URL(fileURLWithPath: "/bin/launchctl")
                boot.arguments = ["bootstrap", "gui/\(uid)", plistURL.path]
                try? boot.run()
                boot.waitUntilExit()
                return true
            } catch {
                return false
            }
        } else {
            let bootout = Process()
            bootout.executableURL = URL(fileURLWithPath: "/bin/launchctl")
            bootout.arguments = ["bootout", "gui/\(uid)", plistURL.path]
            try? bootout.run()
            bootout.waitUntilExit()
            try? FileManager.default.removeItem(at: plistURL)
            return false
        }
    }
}
