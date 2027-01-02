import Foundation

/// Privacy-safe local diagnostic summary copied from the console when reporting a problem.
/// Only structured states go to the pasteboard. Never include raw IPC reasons, notes or URLs.
enum DiagnosticsSummary {
    struct Input {
        let appVersion: String
        let coreVersion: String?
        let osVersion: String
        let snapshot: TelemetrySnapshot
        let hasCurrentRoute: Bool
        let gate: ProxyGateStatusModel?
        let pf: PfGuardStatusModel?
        let purity: PurityReport?
        let checklist: [ProtectionCheckItem]
    }

    static let dataUnavailable = "—"

    static func render(_ input: Input) -> String {
        let snap = input.snapshot
        let gate = input.gate
        let pf = input.pf
        let okCount = ProtectionReadiness.score(input.checklist)
        var lines: [String] = []
        lines.append("Claude Shield 诊断信息")
        lines.append("应用版本：\(input.appVersion)")
        let core = input.coreVersion.flatMap { value in
            value.range(of: #"^[0-9]{1,6}\.[0-9]{1,6}\.[0-9]{1,6}$"#, options: .regularExpression) == nil ? nil : value
        }
        lines.append("核心版本：\(core ?? dataUnavailable)")
        lines.append("系统版本：\(input.osVersion)")
        lines.append("")
        lines.append("## 防护状态")
        lines.append("防护项：\(okCount)/\(input.checklist.count)")
        for item in ProtectionReadiness.pendingActions(input.checklist) {
            lines.append("- 待处理：\(item.title) · \(item.value)")
        }
        lines.append("线路闸门：\(gate.map(gateStateText) ?? "未知")")
        lines.append("系统防火墙：\(pf.map(pfStateText) ?? "未知")")
        lines.append("")
        lines.append("## 线路核验")
        if input.hasCurrentRoute {
            // Only use fixed verdict labels. The UI's location label can contain server data.
            func channelText(_ probe: ChannelProbeModel?) -> String {
                guard let probe else { return "未核验" }
                guard probe.reachable else { return "不可达" }
                return snap.routeStatus(probe).label ?? "已核验"
            }
            lines.append("\(snap.proxy_port == 0 ? "VPN" : "代理")通道：\(channelText(snap.proxy))")
            lines.append("系统通道：\(channelText(snap.tun))")
            lines.append("Claude 网页：\(channelText(snap.claude_edge))")
            lines.append("Claude API：\(channelText(snap.api_edge))")
            lines.append("出口地区：\(snap.regionBanned ? "受限" : (snap.exitRegionKnown ? "支持" : "待核验"))")
            lines.append("分流状态：\(snap.hasSplitRoute ? "各通道出口不同" : "未发现差异")")
            lines.append("API 延迟：\(snap.currentAPILatency?.warm_rtt_ms.map { "\($0) ms" } ?? dataUnavailable)")
        } else {
            lines.append("当前线路待核验，已省略历史测量")
        }
        lines.append("")
        lines.append("## 纯净度")
        if input.hasCurrentRoute, let p = input.purity {
            lines.append("评分：\(p.purity_score)")
            lines.append("DNS：\(p.dnsStatus.dashboardLabel)")
            lines.append("IPv6 隔离：\(p.ipv6Label)")
            lines.append("时区对齐：\(p.ip_timezone == nil ? "待确认" : (p.timezone_aligned ? "一致" : "存在偏移"))")
        } else {
            lines.append("评分：\(dataUnavailable)")
        }
        lines.append("")
        lines.append("## 时间")
        let validTime = snap.checked_at.range(of: #"^[0-9]{2}:[0-9]{2}:[0-9]{2}$"#, options: .regularExpression) != nil
        lines.append("观测时间：\(input.hasCurrentRoute && validTime ? snap.checked_at : dataUnavailable)")
        lines.append("")
        lines.append("（已隐去 IP、域名、端口与身份空间名称）")
        return lines.joined(separator: "\n")
    }

    static func gateStateText(_ gate: ProxyGateStatusModel) -> String {
        if !gate.running { return "服务未连接" }
        if gate.isUpstreamFailing { return "上游连接异常" }
        if gate.isOpen { return "已放行" }
        if gate.mode == "paused" { return "已暂停" }
        switch gate.reason {
        case "api_drift": return "已拦截（API 出口不符）"
        case "api_unverified": return "已拦截（API 待核验）"
        case "ip_drift", "drift": return "已拦截（出口不符）"
        case "route_changed", "network_changed", "utun_changed": return "已拦截（线路变更）"
        case "exit_verifying", "boot_unverified": return "已拦截（等待核验）"
        default: return "已拦截"
        }
    }

    static func pfStateText(_ pf: PfGuardStatusModel) -> String {
        if pf.isVerified { return "已验证（\(pf.active_rules_count) 条规则）" }
        return pf.hasAnySystemArtifact ? "待重新激活" : "未开启"
    }
}
