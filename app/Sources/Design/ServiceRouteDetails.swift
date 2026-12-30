import SwiftUI

/// Keep neutral probes visible even when a second, service-specific measurement succeeds.
struct ServiceRouteDetails: View {
    let snapshot: TelemetrySnapshot
    let palette: ShieldPalette

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            if snapshot.system_canary != nil { systemWeb }
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if snapshot.proxy_port != 0 {
                    observation("代理通用", snapshot.proxy_canary)
                }
                observation(snapshot.proxy_port == 0 ? "VPN 通用" : "系统通用", snapshot.rawSystem)
            }
        }
        .help("系统网页按 Claude 域名核验。通用地址来自独立探测，不能代替业务出口核验。")
    }

    private var systemWeb: some View {
        let probe = snapshot.tun
        let confirmed = probe.verified(for: snapshot.expected_ip)
        let mismatch = probe.reachable && probe.ip != snapshot.expected_ip
        let tint = mismatch || (probe.reachable && probe.regionCode != nil && !confirmed) ? palette.dangerRed : palette.warnAmber
        let passed = confirmed && snapshot.tunOK
        let status: String
        if mismatch {
            status = (probe.regionCode.map { $0 + " · " } ?? "") + "与绑定不符"
        } else if passed {
            status = probe.locationLabel ?? "一致"
        } else {
            status = probe.regionCode == nil ? "未核验" : "地区受限"
        }
        return HStack(spacing: 6) {
            Image(systemName: passed ? "globe" : "exclamationmark.triangle.fill")
            Text("系统网页").font(ShieldType.captionSemibold)
            Text(verbatim: probe.reachable ? probe.ip : "—")
                .font(ShieldType.monoCaption).textSelection(.enabled)
            Spacer(minLength: 0)
            Text(status)
                .font(ShieldType.captionSemibold)
        }
        .font(ShieldType.caption2Medium)
        .lineLimit(1)
        .minimumScaleFactor(0.85)
        .foregroundColor(passed ? palette.labelColor : tint)
        .padding(.horizontal, 9).padding(.vertical, 6)
        .background((passed ? palette.labelColor : tint).opacity(0.09), in: RoundedRectangle(cornerRadius: 9))
        .accessibilityElement(children: .combine)
        .help("系统访问 claude.ai 的出口，当前身份绑定 " + snapshot.expected_ip)
    }

    private func observation(_ name: String, _ probe: ChannelProbeModel?) -> some View {
        let differs = probe?.reachable == true && snapshot.claude_edge.reachable && probe?.ip != snapshot.claude_edge.ip
        let ip = probe.flatMap { $0.reachable ? $0.ip : nil } ?? "未核验"
        return HStack(alignment: .firstTextBaseline, spacing: 4) {
            if differs {
                Image(systemName: "arrow.triangle.branch").foregroundColor(palette.warnAmber)
            }
            Text(name).font(ShieldType.caption2Medium).foregroundColor(palette.labelColor)
            Text(verbatim: ip)
                .font(ShieldType.monoCaption).foregroundColor(palette.inkPrimary)
                .textSelection(.enabled)
        }
        .lineLimit(1)
        .minimumScaleFactor(0.85)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(name)：\(ip)\(differs ? "，与网页出口不同" : "")")
        .help("\(name)：\(ip)")
    }
}
