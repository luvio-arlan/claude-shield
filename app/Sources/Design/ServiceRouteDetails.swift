import SwiftUI

/// Compare the service routes first. Neutral probes are diagnostic only.
struct ServiceRouteDetails: View {
    let snapshot: TelemetrySnapshot
    let palette: ShieldPalette
    let showsSafe: Bool
    let hasCurrentRoute: Bool
    var compact = false
    @StateObject private var expanded = LocalState(false)

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 6) {
                route(snapshot.proxy_port == 0 ? "VPN 网页" : "代理网页 · \(snapshot.proxy_port)",
                      icon: "globe", probe: snapshot.claude_edge, latency: snapshot.claude_edge.latency_ms)
                if !compact || snapshot.system_canary != nil {
                    route("系统网页", icon: "network", probe: snapshot.tun, latency: snapshot.tun.latency_ms)
                }
                if !compact || snapshot.system_canary == nil {
                    route("Claude API", icon: "terminal", probe: snapshot.api_edge,
                          latency: snapshot.api_latency.isStale ? nil : snapshot.api_latency.warm_rtt_ms)
                }
            }
            .padding(5)
            Divider().padding(.horizontal, 12)
            HStack(spacing: 7) {
                if !hasCurrentRoute {
                    Label("等待当前线路核验", systemImage: "clock")
                        .font(ShieldType.caption2Medium).foregroundColor(palette.labelColor)
                } else if compact && snapshot.system_canary != nil {
                    apiSummary
                } else if !compact {
                    Label(snapshot.hasSplitRoute ? "通用探测发现分流" : "与身份绑定的出口对比",
                          systemImage: snapshot.hasSplitRoute ? "arrow.triangle.branch" : "arrow.left.arrow.right")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(snapshot.hasSplitRoute ? palette.warnAmber : palette.labelColor)
                }
                Spacer(minLength: 0)
                Button { expanded.value.toggle() } label: {
                    HStack(spacing: 4) {
                        Text("通用探测")
                        Image(systemName: expanded.value ? "chevron.up" : "chevron.down")
                    }
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.labelColor)
                    .padding(.vertical, 8)
                    .contentShape(Rectangle())
                }
                .buttonStyle(ShieldLiquidPressStyle())
                .accessibilityValue(expanded.value ? "已展开" : "已折叠")
            }
            .padding(.horizontal, 14)
            if expanded.value {
                VStack(spacing: 6) {
                    observation("身份绑定", snapshot.expected_ip)
                    if snapshot.proxy_port != 0 { observation("代理通用", address(snapshot.proxy_canary)) }
                    observation(snapshot.proxy_port == 0 ? "VPN 通用" : "系统通用", address(snapshot.rawSystem))
                }
                .padding(.horizontal, 14).padding(.bottom, 10)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .shieldGlassCard(radius: 14, fill: compact ? palette.popoverCardSurface : palette.cardSurface,
                         shadowRadius: 5, shadowY: 1.5, palette: palette)
    }

    private func address(_ probe: ChannelProbeModel?) -> String {
        guard hasCurrentRoute else { return "—" }
        return probe.flatMap { $0.reachable ? $0.ip : nil } ?? "—"
    }

    private func route(_ title: String, icon: String, probe: ChannelProbeModel?, latency: Int?) -> some View {
        let state = snapshot.routeStatus(hasCurrentRoute ? probe : nil)
        let color = state.failed ? palette.dangerRed : (showsSafe && state.verified ? palette.safeGreen : palette.titaniumAccent)
        return VStack(alignment: .leading, spacing: compact ? 5 : 8) {
            HStack(spacing: 5) {
                Image(systemName: state.failed ? "exclamationmark.triangle.fill" : icon)
                    .foregroundColor(color)
                Text(title).foregroundColor(state.failed ? color : palette.labelColor)
            }
            .font(ShieldType.captionSemibold)
            Text(verbatim: address(probe))
                .font(compact ? ShieldType.monoBody : ShieldType.monoHeadline)
                .foregroundColor(state.failed ? color : palette.inkPrimary)
                .textSelection(.enabled)
                .truncationMode(.middle)
                .help(address(probe))
            HStack(spacing: 4) {
                Text(hasCurrentRoute ? (probe?.locationLabel ?? "—") : "—")
                Spacer(minLength: 0)
                if !hasCurrentRoute {
                    Text("待核验")
                } else if let label = state.label {
                    Text(label).foregroundColor(color)
                } else if let latency {
                    Text(verbatim: "\(latency) ms").monospacedDigit()
                } else {
                    Text("一致").foregroundColor(color)
                }
            }
            .font(ShieldType.caption2Medium)
            .foregroundColor(palette.labelColor)
        }
        .lineLimit(1)
        .minimumScaleFactor(0.8)
        .padding(compact ? 9 : 13)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(state.failed ? palette.dangerBannerBg : Color.clear, in: RoundedRectangle(cornerRadius: 10))
        .help("\(title) · 身份绑定 \(snapshot.expected_ip)")
    }

    private var apiSummary: some View {
        let state = snapshot.routeStatus(snapshot.api_edge)
        let color = state.failed ? palette.dangerRed : palette.labelColor
        return HStack(spacing: 6) {
            Image(systemName: "terminal")
            Text("Claude API").font(ShieldType.captionSemibold)
            if snapshot.api_edge?.reachable == true {
                Text(verbatim: address(snapshot.api_edge)).font(ShieldType.monoCaption).textSelection(.enabled)
            }
            Text(state.failed ? (state.label ?? snapshot.apiLabel) : snapshot.apiLabel)
        }
        .font(ShieldType.caption2Medium)
        .foregroundColor(color)
        .lineLimit(1)
        .minimumScaleFactor(0.8)
    }

    private func observation(_ title: String, _ ip: String) -> some View {
        HStack {
            Text(title).font(ShieldType.caption2Medium).foregroundColor(palette.labelColor)
            Spacer()
            Text(verbatim: ip).font(ShieldType.monoCaption).foregroundColor(palette.inkPrimary).textSelection(.enabled)
        }
    }
}
