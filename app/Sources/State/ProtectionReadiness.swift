import Foundation

/// One concrete protection item shown in the console checklist and counted in `defenseScore`.
/// A single definition keeps the headline “N/9 项已启用” and the actionable list in lockstep.
struct ProtectionCheckItem: Identifiable, Equatable {
    enum Action: Equatable {
        case none
        case runCheckup
        case openBrowser
        case openPurity
        case openSettings
        case openSpaces
        case hideOriginal
        case launchClaude
        case enableFirewall
    }

    let id: String
    let title: String
    let value: String
    let detail: String
    let ok: Bool
    let isPending: Bool
    let action: Action
    let actionTitle: String?

    var actionHint: String {
        if let actionTitle { return actionTitle }
        switch action {
        case .openBrowser: return "打开隔离浏览器设置"
        case .openPurity: return "打开网络体检"
        case .openSpaces: return "打开身份空间"
        case .openSettings: return "打开系统设置"
        default: return ""
        }
    }

    var changesState: Bool {
        switch action {
        case .runCheckup, .hideOriginal, .launchClaude, .enableFirewall: return true
        default: return false
        }
    }
}

/// Routing preference alone is insufficient when the browser is unavailable or the system
/// handler has changed. All surfaces show the same first missing prerequisite.
enum LoginTakeover: String {
    case unknown = "待核验"
    case disabled = "接管已关闭"
    case unsupported = "需要 macOS 14"
    case missing = "未安装 Aegis"
    case unconfigured = "Aegis 待配置"
    case unlocked = "未接管"
    case needsRouter = "待授权"
    case active = "在 Aegis 中打开"

    static func evaluate(locked: Bool, aegis: AegisStatusModel?, routerActive: Bool) -> Self {
        guard let aegis else { return .unknown }
        guard aegis.oauth_takeover else { return .disabled }
        guard aegis.supported else { return .unsupported }
        guard aegis.installed else { return .missing }
        guard aegis.configured else { return .unconfigured }
        guard locked else { return .unlocked }
        return routerActive ? .active : .needsRouter
    }
}

enum RouteFreshness {
    /// The slowest background cadence is 30 s. A stalled probe must not leave a
    /// green indicator indefinitely. Reject future dates after a clock change too.
    static let maxAge: TimeInterval = 45

    static func isCurrent(_ sample: Date?, now: Date = Date()) -> Bool {
        guard let sample else { return false }
        return (0..<maxAge).contains(now.timeIntervalSince(sample))
    }
}

enum ProtectionReadiness {
    /// Both the compact score and the console use these items.
    static let itemCount = TelemetrySnapshot.defenseCount

    /// The settings footer names these five protections. A verified route alone
    /// says nothing about the login handler or local Claude Code preferences.
    static func builtins(_ defenses: LocalDefenseModel, exitReady: Bool, login: LoginTakeover) -> (ready: Bool, labels: String) {
        let checks = [
            ("断线保护", exitReady),
            ("登录接管", login == .active),
            ("终端门禁", defenses.cli_ready),
            ("系统沙盒", defenses.sandbox_enabled),
            ("关闭非必要遥测", defenses.telemetry_disabled)
        ]
        let pending = checks.filter { !$0.1 }
        return (pending.isEmpty, (pending.isEmpty ? checks : pending).map(\.0).joined(separator: " · "))
    }

    struct Input {
        let snapshot: TelemetrySnapshot
        let hasCurrentRoute: Bool
        let pf: PfGuardStatusModel?
        let aegis: AegisStatusModel?
        let systemURLRouterActive: Bool
        let firewallBusy: Bool
        let hideOriginalBusy: Bool
    }

    static func build(_ input: Input) -> [ProtectionCheckItem] {
        let snap = input.snapshot
        let d = snap.defenses
        let pf = input.pf
        let login = LoginTakeover.evaluate(locked: d.oauth_locked, aegis: input.aegis,
                                           routerActive: input.systemURLRouterActive)
        let gateOpen = d.isGateRunning && d.gateModeValue == "open"
        let paused = d.isGateRunning && d.gateModeValue == "paused"
        let transportOK = input.hasCurrentRoute && gateOpen && snap.proxyOK && snap.apiOK
            && snap.routeStatus(snap.claude_edge).verified
        let systemOK = !paused && input.hasCurrentRoute && snap.routeStatus(snap.tun).verified
        let processesOK = !snap.desktopUnprotected && !snap.hasUnprotectedCLI
        let launchPaused = paused && processesOK && d.cli_ready && !snap.desktopRunning
        let loginOK = login == .active
        let routePending = !input.hasCurrentRoute
        let routeValue: String
        if !d.isGateRunning { routeValue = "服务未连接" }
        else if !gateOpen { routeValue = d.gateModeValue == "paused" ? "已暂停" : "尚未放行" }
        else { routeValue = transportOK ? "已核验" : "待核验" }
        let privacyOK = d.sandbox_enabled && d.telemetry_disabled
        let firewalled = pf?.isVerified == true

        return [
            ProtectionCheckItem(
                id: "transport", title: snap.proxy_port == 0 ? "VPN 线路" : "代理线路",
                value: routeValue,
                detail: paused ? "受保护的连接已暂停，恢复前需核验当前出口" : transportOK
                    ? "网页和 API 的出口均与绑定一致，闸门已放行"
                    : "请检查闸门状态与网页、API 的出口核验结果",
                ok: transportOK, isPending: routePending && gateOpen,
                action: paused ? .none : (transportOK ? .openPurity : .runCheckup), actionTitle: paused || transportOK ? nil : "重新检测"
            ),
            ProtectionCheckItem(
                id: "system", title: "系统通道",
                value: paused ? "已暂停" : (systemOK ? "已核验" : "待核验"),
                detail: paused ? "恢复连接后将重新核验系统通道" : systemOK
                    ? "本次系统通道探测与绑定出口一致"
                    : "尚未确认系统出口，请检查网络连接与隧道状态",
                ok: systemOK, isPending: routePending,
                action: paused ? .none : (systemOK ? .openPurity : .runCheckup), actionTitle: paused || systemOK ? nil : "重新检测"
            ),
            ProtectionCheckItem(
                id: "login", title: "Claude 登录",
                value: login.rawValue,
                detail: loginOK
                    ? "登录与授权页在隔离浏览器中打开"
                    : "请在隔离浏览器页面检查 Aegis 和系统授权",
                ok: loginOK, isPending: login == .unknown,
                action: .openBrowser, actionTitle: loginOK ? nil : "查看接管设置"
            ),
            ProtectionCheckItem(
                id: "original", title: "原版防误触",
                value: d.original_app_exposed ? "可直接启动" : (d.original_hidden ? "已安全隐藏" : "未安装原版"),
                detail: d.original_app_exposed
                    ? "原版应用仍可直接启动，可能绕过代理直接连接"
                    : "原版应用不会误点启动，卸载时自动恢复",
                ok: !d.original_app_exposed, isPending: input.hideOriginalBusy,
                action: d.original_app_exposed ? .hideOriginal : .openSettings,
                actionTitle: d.original_app_exposed ? (input.hideOriginalBusy ? "隐藏中…" : "立即隐藏") : nil
            ),
            ProtectionCheckItem(
                id: "sandbox", title: "系统沙盒与隐私",
                value: privacyOK ? "已开启" : "部分未启",
                detail: privacyOK
                    ? "Claude Code 使用系统沙盒并关闭非必要遥测"
                    : "Claude Code 尚未启用系统沙盒或仍会发送非必要遥测",
                ok: privacyOK, isPending: false,
                action: .openSettings, actionTitle: privacyOK ? nil : "查看设置"
            ),
            ProtectionCheckItem(
                id: "processes", title: "运行中的 Claude",
                value: processesOK
                    ? (snap.anyClaudeRunning ? "进程配置正常" : (d.cli_ready ? "未运行" : "本地门禁待配置"))
                    : "发现未保护进程",
                detail: processesOK
                    ? (launchPaused ? "恢复连接并核验出口后可启动 Claude" : snap.anyClaudeRunning
                        ? "已检查运行中进程的启动参数，当前放行状态见防护概览"
                        : (d.cli_ready ? "可从受保护的入口启动 Claude" : "Claude Code 本地门禁待配置"))
                    : "有 Claude 进程未通过代理绑定或无门禁核验，请先保存工作再退出该进程",
                ok: processesOK && (d.cli_ready || snap.desktopRunning), isPending: false,
                action: launchPaused ? .none : processesOK ? (d.cli_ready || snap.desktopRunning ? .launchClaude : .openSettings) : .openSettings,
                actionTitle: launchPaused ? nil : processesOK
                    ? (d.cli_ready || snap.desktopRunning
                        ? (snap.desktopRunning ? "切回 Claude" : "启动 Claude")
                        : "配置本地门禁")
                    : "查看处理方式"
            ),
            ProtectionCheckItem(
                id: "autostart", title: "开机自动启动",
                value: d.login_item_enabled ? "已开启" : "未开启",
                detail: d.login_item_enabled
                    ? "登录 macOS 后自动恢复后台防护"
                    : "登录后不会自动开始防护，重启后需要手动打开",
                ok: d.login_item_enabled, isPending: false,
                action: .openSettings, actionTitle: d.login_item_enabled ? nil : "去开启"
            ),
            ProtectionCheckItem(
                id: "patrol", title: "每日自动巡检",
                value: d.daily_patrol_enabled ? "已开启" : "未开启",
                detail: d.daily_patrol_enabled
                    ? "每天自动体检出口纯净度与本地防线"
                    : "不会定期检查出口纯净度与本地防线",
                ok: d.daily_patrol_enabled, isPending: false,
                action: .openSettings, actionTitle: d.daily_patrol_enabled ? nil : "去开启"
            ),
            ProtectionCheckItem(
                id: "firewall", title: "系统级防泄露",
                value: firewalled ? "已验证生效"
                    : (pf == nil ? "待核验" : (pf?.hasAnySystemArtifact == true ? "待重新激活" : "未开启")),
                detail: firewalled
                    ? "已核验系统防火墙规则，限制 IPv6 及常见 QUIC、STUN 端口"
                    : ((pf?.note.isEmpty == false ? pf?.note : nil)
                        ?? "尚未开启系统级防泄露，IPv6 与 QUIC 可能绕过代理"),
                ok: firewalled, isPending: input.firewallBusy || pf == nil,
                action: firewalled || pf == nil ? .openSettings : .enableFirewall,
                actionTitle: firewalled || pf == nil ? nil : (input.firewallBusy ? "激活中…" : "一键开启")
            ),
        ]
    }

    static func repairs(_ items: [ProtectionCheckItem]) -> [ProtectionCheckItem.Action] {
        let order: [ProtectionCheckItem.Action] = [.hideOriginal, .enableFirewall, .runCheckup]
        return order.filter { action in items.contains { !$0.ok && $0.action == action } }
    }

    static func score(_ items: [ProtectionCheckItem]) -> Int {
        items.filter(\.ok).count
    }

    static func pendingActions(_ items: [ProtectionCheckItem]) -> [ProtectionCheckItem] {
        items.filter { !$0.ok }
    }

    /// One sentence that tells the user what to fix first, or confirms everything is in place.
    static func headline(_ items: [ProtectionCheckItem]) -> String {
        let pending = pendingActions(items)
        if pending.isEmpty { return "全部 \(items.count) 项防护已就绪" }
        let actionable = pending.filter { $0.action != .none }
        guard let first = actionable.first else {
            return pending.allSatisfy { ["transport", "system"].contains($0.id) }
                ? "线路已暂停，恢复连接时将重新核验出口" : "部分防护状态待核验"
        }
        return "还有 \(actionable.count) 项可以补强，建议优先处理「\(first.title)」"
    }

    /// A timezone mismatch is advisory: the exit is verified, but the clock can still disagree.
    static func timezoneHint(snapshot: TelemetrySnapshot, purity: PurityReport?) -> (message: String, tz: String)? {
        guard let purity, purity.exit_ip == snapshot.expected_ip,
              let voted = purity.ip_timezone, !voted.isEmpty, !purity.timezone_aligned else { return nil }
        return ("出口未变，但多源核验时区为 \(voted)（当前配置 \(purity.target_timezone)）", voted)
    }
}
