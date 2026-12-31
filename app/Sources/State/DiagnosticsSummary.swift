import Foundation

/// Privacy-safe local diagnostic summary copied from the console when reporting a problem.
/// Personal data (exit IPs, hostnames, ports, identity names) never leaves the machine.
enum DiagnosticsSummary {
    struct Input {
        let appVersion: String
        let coreVersion: String?
        let osVersion: String
        let snapshot: TelemetrySnapshot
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
        lines.append("核心版本：\(input.coreVersion ?? dataUnavailable)")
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
        lines.append("代理通道：\(channelText(snap.proxyOK, reachable: snap.proxy.reachable))")
        lines.append("系统通道：\(channelText(snap.tunOK, reachable: snap.tun.reachable))")
        lines.append("Claude 网页：\(channelText(snap.edgeOK, reachable: snap.claude_edge.reachable))")
        lines.append("Claude API：\(snap.apiOK ? "已核验" : (snap.api_edge == nil ? "未核验" : "与绑定不符或待核验"))")
        lines.append("出口地区：\(snap.regionBanned ? "受限" : (snap.exitRegionKnown ? "支持" : "待核验"))")
        lines.append("分流状态：\(snap.hasSplitRoute ? "存在通用出口分流" : "无")")
        lines.append("API 延迟：\(snap.api_latency.warm_rtt_ms.map { "\($0) ms" } ?? dataUnavailable)")
        lines.append("")
        lines.append("## 纯净度")
        if let p = input.purity {
            lines.append("评分：\(p.purity_score)（\(p.grade)）")
            lines.append("DNS：\(p.dnsStatus.dashboardLabel)")
            lines.append("IPv6 隔离：\(p.ipv6_leak ? "检测到泄露" : "已封闭")")
            lines.append("时区对齐：\(p.ip_timezone == nil ? "待确认" : (p.timezone_aligned ? "一致" : "存在偏移"))")
        } else {
            lines.append("评分：\(dataUnavailable)")
        }
        lines.append("")
        lines.append("## 时间")
        lines.append("观测时间：\(snap.checked_at)")
        lines.append("")
        lines.append("（已隐去 IP、域名、端口与身份空间名称）")
        return lines.joined(separator: "\n")
    }

    static func gateStateText(_ gate: ProxyGateStatusModel) -> String {
        if gate.isOpen { return "已放行" }
        if gate.mode == "paused" { return "已暂停" }
        return "已拦截（\(gate.reason ?? "unknown")）"
    }

    static func pfStateText(_ pf: PfGuardStatusModel) -> String {
        if pf.isVerified { return "已验证（\(pf.active_rules_count) 条规则）" }
        return pf.hasAnySystemArtifact ? "待重新激活" : "未开启"
    }

    private static func channelText(_ verified: Bool, reachable: Bool) -> String {
        if verified { return "已核验" }
        return reachable ? "待核验" : "不可达"
    }
}
