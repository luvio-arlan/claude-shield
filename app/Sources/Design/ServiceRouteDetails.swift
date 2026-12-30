import SwiftUI

/// Keep neutral probes visible even when a second, service-specific measurement succeeds.
struct ServiceRouteDetails: View {
    let snapshot: TelemetrySnapshot
    let palette: ShieldPalette

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if snapshot.proxy_port != 0 {
                    observation("代理通用", snapshot.proxy_canary)
                }
                observation(snapshot.proxy_port == 0 ? "VPN 通用" : "系统通用", snapshot.rawSystem)
            }
            if snapshot.system_canary != nil {
                observation("系统复核 · Claude 网页", snapshot.tun)
            }
            if let hint = snapshot.bridgeHint {
                Label(hint, systemImage: "info.circle")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .help("通用地址来自独立的 IP 探测。分流时另用隧道复核网页出口；通用地址不同本身不表示泄露。仅核验当前选定线路，不代表其他端口或应用。")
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
