import Foundation

// MARK: - Kernel Firewall (pf) Rules Parser & Concise Summary Formatter

enum PfRulesViewMode: String, CaseIterable, Identifiable {
    case summary
    case raw

    var id: String { rawValue }

    var label: String {
        switch self {
        case .summary: return "摘要"
        case .raw: return "原始"
        }
    }
}

enum PfRuleAction: String {
    case allow
    case block

    var label: String {
        switch self {
        case .allow: return "放行"
        case .block: return "阻断"
        }
    }
}

struct PfRuleGroup: Identifiable {
    let id: String
    let action: PfRuleAction
    let title: String
    let detail: String
    let rawLines: [String]

    var ruleCount: Int { rawLines.count }
}

struct PfRulesParsedSnapshot {
    let status: PfGuardStatusModel
    let rawLines: [String]
    let groups: [PfRuleGroup]
    let allowCount: Int
    let blockCount: Int

    var totalCount: Int {
        rawLines.isEmpty ? status.active_rules_count : rawLines.count
    }
}

enum PfRulesParser {
    static func parse(_ status: PfGuardStatusModel) -> PfRulesParsedSnapshot {
        let lines = status.loaded_rules
            .split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .filter { !$0.isEmpty && !$0.hasPrefix("#") }

        var loopbackLines: [String] = []
        var loopbackPorts: [String] = []
        var hasLo0 = false

        var tunLines: [String] = []
        var hasGenericUtun = false
        var utunNumbers: Set<Int> = []

        var ipv6Lines: [String] = []
        var ipv6Protos: [String] = []
        var keepsLinkLocal = false

        var udpBypassLines: [String] = []
        var udpPortSpecs: [String] = []

        var otherAllowLines: [String] = []
        var otherBlockLines: [String] = []

        for line in lines {
            let lower = line.lowercased()
            let isBlock = lower.hasPrefix("block")

            if !isBlock, let utunToken = extractInterfaceToken(from: lower), utunToken.hasPrefix("utun") {
                tunLines.append(line)
                if utunToken == "utun" {
                    hasGenericUtun = true
                } else if let num = Int(utunToken.dropFirst(4)) {
                    utunNumbers.insert(num)
                }
                continue
            }

            if !isBlock, (lower.contains(" on lo0") || lower.contains("127.0.0.1")) {
                loopbackLines.append(line)
                if lower.contains(" on lo0") { hasLo0 = true }
                if let port = extractPortSpec(from: lower), !loopbackPorts.contains(port) {
                    loopbackPorts.append(port)
                }
                continue
            }

            if isBlock, lower.contains("inet6") {
                ipv6Lines.append(line)
                if lower.contains("proto tcp") && !ipv6Protos.contains("TCP") { ipv6Protos.append("TCP") }
                if lower.contains("proto udp") && !ipv6Protos.contains("UDP") { ipv6Protos.append("UDP") }
                if lower.contains("fe80::/10") { keepsLinkLocal = true }
                continue
            }

            if isBlock, lower.contains("proto udp") {
                udpBypassLines.append(line)
                if let spec = extractPortSpec(from: lower), !udpPortSpecs.contains(spec) {
                    udpPortSpecs.append(spec)
                }
                continue
            }

            if isBlock {
                otherBlockLines.append(line)
            } else {
                otherAllowLines.append(line)
            }
        }

        var groups: [PfRuleGroup] = []

        if !loopbackLines.isEmpty {
            var parts: [String] = []
            if hasLo0 { parts.append("lo0") }
            for port in loopbackPorts {
                parts.append("TCP 127.0.0.1:\(port)")
            }
            groups.append(
                PfRuleGroup(
                    id: "loopback_proxy",
                    action: .allow,
                    title: "本地回环与代理",
                    detail: parts.isEmpty ? "本机回环与本地代理通道" : parts.joined(separator: " · "),
                    rawLines: loopbackLines
                )
            )
        }

        if !tunLines.isEmpty {
            let compressed = compressUtunLabels(hasGeneric: hasGenericUtun, numbers: utunNumbers)
            groups.append(
                PfRuleGroup(
                    id: "vpn_tun",
                    action: .allow,
                    title: "VPN / TUN 隧道",
                    detail: compressed.isEmpty ? "虚拟隧道网卡" : compressed.joined(separator: " · "),
                    rawLines: tunLines
                )
            )
        }

        if !ipv6Lines.isEmpty {
            let orderedProtos = ["TCP", "UDP"].filter { ipv6Protos.contains($0) }
            let protoText = orderedProtos.isEmpty ? "IPv6" : orderedProtos.joined(separator: "/")
            let detail = keepsLinkLocal
                ? "物理网卡公网 \(protoText) · 保留 fe80::/10"
                : "物理网卡公网 \(protoText) 出站"
            groups.append(
                PfRuleGroup(
                    id: "ipv6_block",
                    action: .block,
                    title: "原生 IPv6 旁路",
                    detail: detail,
                    rawLines: ipv6Lines
                )
            )
        }

        if !udpBypassLines.isEmpty {
            let portText = udpPortSpecs.isEmpty
                ? "UDP 旁路端口"
                : "UDP " + udpPortSpecs.map(formatUdpPortToken).joined(separator: " · ")
            groups.append(
                PfRuleGroup(
                    id: "quic_webrtc_block",
                    action: .block,
                    title: "QUIC 与 WebRTC",
                    detail: portText,
                    rawLines: udpBypassLines
                )
            )
        }

        if !otherAllowLines.isEmpty {
            groups.append(
                PfRuleGroup(
                    id: "other_allow",
                    action: .allow,
                    title: "其他放行规则",
                    detail: "锚点内自定义放行策略",
                    rawLines: otherAllowLines
                )
            )
        }

        if !otherBlockLines.isEmpty {
            groups.append(
                PfRuleGroup(
                    id: "other_block",
                    action: .block,
                    title: "其他阻断规则",
                    detail: "锚点内自定义阻断策略",
                    rawLines: otherBlockLines
                )
            )
        }

        let allowCount = groups.filter { $0.action == .allow }.reduce(0) { $0 + $1.ruleCount }
        let blockCount = groups.filter { $0.action == .block }.reduce(0) { $0 + $1.ruleCount }

        return PfRulesParsedSnapshot(
            status: status,
            rawLines: lines,
            groups: groups,
            allowCount: allowCount,
            blockCount: blockCount
        )
    }

    private static func extractInterfaceToken(from lowerLine: String) -> String? {
        let tokens = lowerLine.split(separator: " ")
        guard let onIdx = tokens.firstIndex(of: "on"), tokens.indices.contains(onIdx + 1) else {
            return nil
        }
        return String(tokens[onIdx + 1])
    }

    private static func extractPortSpec(from lowerLine: String) -> String? {
        let tokens = lowerLine.split(separator: " ")
        guard let portIdx = tokens.firstIndex(of: "port") else { return nil }
        var idx = portIdx + 1
        if tokens.indices.contains(idx), tokens[idx] == "=" {
            idx += 1
        }
        guard tokens.indices.contains(idx) else { return nil }
        let raw = String(tokens[idx]).trimmingCharacters(in: CharacterSet(charactersIn: ",{}"))
        return raw.isEmpty ? nil : raw
    }

    private static func compressUtunLabels(hasGeneric: Bool, numbers: Set<Int>) -> [String] {
        var result: [String] = []
        if hasGeneric { result.append("utun") }
        let sorted = numbers.sorted()
        guard !sorted.isEmpty else { return result }

        var rangeStart = sorted[0]
        var rangeEnd = sorted[0]
        for num in sorted.dropFirst() {
            if num == rangeEnd + 1 {
                rangeEnd = num
            } else {
                result.append(rangeStart == rangeEnd ? "utun\(rangeStart)" : "utun\(rangeStart)–\(rangeEnd)")
                rangeStart = num
                rangeEnd = num
            }
        }
        result.append(rangeStart == rangeEnd ? "utun\(rangeStart)" : "utun\(rangeStart)–\(rangeEnd)")
        return result
    }

    private static func formatUdpPortToken(_ spec: String) -> String {
        let displaySpec = spec.replacingOccurrences(of: ":", with: "–")
        switch spec {
        case "443", "https":
            return "443 (QUIC)"
        case "3478", "stun", "nat-stun-port":
            return "3478 (STUN)"
        case "5349", "stuns":
            return "5349 (TURNS)"
        case "19302:19309":
            return "19302–19309"
        default:
            return displaySpec
        }
    }
}

enum PfRulesFormatter {
    static func copyText(_ snap: PfRulesParsedSnapshot, mode: PfRulesViewMode) -> String {
        switch mode {
        case .raw:
            return snap.rawLines.joined(separator: "\n")
        case .summary:
            let st = snap.status
            var out: [String] = [
                "# \(st.anchor_name)（共 \(snap.totalCount) 条：放行 \(snap.allowCount) · 阻断 \(snap.blockCount)）"
            ]
            for group in snap.groups {
                out.append("[\(group.action.label) · \(group.ruleCount) 条] \(group.title) — \(group.detail)")
            }
            if !snap.rawLines.isEmpty {
                out.append("")
                out.append(contentsOf: snap.rawLines)
            }
            return out.joined(separator: "\n")
        }
    }
}
