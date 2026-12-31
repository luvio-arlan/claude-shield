import Foundation

/// One concrete protection item shown in the console checklist and counted in `defenseScore`.
/// A single definition keeps the headline “N/9 项已启用” and the actionable list in lockstep.
struct ProtectionCheckItem: Identifiable, Equatable {
    enum Action: Equatable {
        case none
        case runCheckup
        case openBrowser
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
}

enum ProtectionReadiness {
    /// Both the compact score and the console use these items.
    static let itemCount = TelemetrySnapshot.defenseCount

    struct Input {
        let snapshot: TelemetrySnapshot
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
        let wantsAegisOAuth = input.aegis?.oauth_takeover ?? true

        let transportOK = snap.proxyOK && snap.edgeOK && snap.apiOK
            && snap.claude_edge.regionCode != nil && !snap.regionBanned
        let systemOK = snap.tunOK && snap.tun.regionCode != nil && !snap.regionBanned
        let processesOK = !snap.desktopUnprotected && !snap.hasUnprotectedCLI
        let loginOK = d.oauth_locked && wantsAegisOAuth && input.systemURLRouterActive
        let privacyOK = d.sandbox_enabled && d.telemetry_disabled
        let firewalled = pf?.isVerified == true

        return [
            ProtectionCheckItem(
                id: "transport", title: "代理线路",
                value: transportOK ? "已核验" : "待核验",
                detail: transportOK
                    ? "Claude 网页与 API 均从绑定出口发出"
                    : "Claude 网页或 API 出口与绑定不一致，或当前地区不可用",
                ok: transportOK, isPending: snap.expected_ip == "检测中...",
                action: .runCheckup, actionTitle: transportOK ? nil : "重新检测"
            ),
            ProtectionCheckItem(
                id: "system", title: "系统通道",
                value: systemOK ? "已核验" : "待核验",
                detail: systemOK
                    ? "系统级 DNS 与网页通道使用同一绑定出口"
                    : "系统通道无法确认与绑定出口一致，旁路流量已被拦截",
                ok: systemOK, isPending: snap.expected_ip == "检测中...",
                action: .runCheckup, actionTitle: systemOK ? nil : "重新检测"
            ),
            ProtectionCheckItem(
                id: "login", title: "Claude 登录",
                value: !d.oauth_locked ? "未接管"
                    : (wantsAegisOAuth
                        ? (input.systemURLRouterActive ? "在 Aegis 中打开" : "待确认默认路由")
                        : "接管已关闭"),
                detail: loginOK
                    ? "登录与授权页在隔离浏览器中打开"
                    : "登录页尚未固定走隔离浏览器，可能混入真实身份",
                ok: loginOK, isPending: false,
                action: .openBrowser, actionTitle: loginOK ? nil : "查看接管设置"
            ),
            ProtectionCheckItem(
                id: "original", title: "原版防误触",
                value: d.original_hidden ? "已安全隐藏"
                    : (d.original_app_exposed ? "暴露在应用栏" : "未安装原版"),
                detail: d.original_app_exposed
                    ? "原版应用仍可直接启动，可能绕过代理直接连接"
                    : "原版应用不会误点启动，卸载时自动恢复",
                ok: d.original_hidden || !d.original_app_exposed, isPending: false,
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
                    ? (snap.anyClaudeRunning ? (snap.desktopRunning ? "桌面版受保护" : "Claude Code 受保护") : "未运行")
                    : "发现未保护进程",
                detail: processesOK
                    ? (snap.anyClaudeRunning
                        ? "进程参数与代理绑定完整，未发现绕过代理的会话"
                        : (d.cli_ready ? "可从受保护的入口启动 Claude" : "Claude Code 本地门禁待配置"))
                    : "有 Claude 进程未通过代理绑定或无门禁核验，请先保存工作再退出该进程",
                ok: processesOK && (d.cli_ready || snap.desktopRunning), isPending: false,
                action: processesOK ? (d.cli_ready || snap.desktopRunning ? .launchClaude : .openSettings) : .openSettings,
                actionTitle: processesOK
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
                    : (pf?.hasAnySystemArtifact == true ? "待重新激活" : "未开启"),
                detail: firewalled
                    ? "macOS 防火墙层已阻断 IPv6 / QUIC / WebRTC 旁路"
                    : ((pf?.note.isEmpty == false ? pf?.note : nil)
                        ?? "尚未开启系统级防泄露，IPv6 与 QUIC 可能绕过代理"),
                ok: firewalled, isPending: input.firewallBusy,
                action: .enableFirewall,
                actionTitle: firewalled ? nil : (input.firewallBusy ? "激活中…" : "一键开启")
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
        return "还有 \(pending.count) 项可以补强，建议优先处理「\(pending[0].title)」"
    }

    /// A timezone mismatch is advisory: the exit is verified, but the clock can still disagree.
    static func timezoneHint(snapshot: TelemetrySnapshot, purity: PurityReport?) -> (message: String, tz: String)? {
        guard let purity, purity.exit_ip == snapshot.expected_ip,
              let voted = purity.ip_timezone, !voted.isEmpty, !purity.timezone_aligned else { return nil }
        return ("出口未变，但多源核验时区为 \(voted)（当前配置 \(purity.target_timezone)）", voted)
    }
}
