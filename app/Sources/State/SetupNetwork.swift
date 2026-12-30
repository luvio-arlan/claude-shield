import Foundation
import Network

extension SetupWizardState {
    static func isValidIPAddress(_ ip: String) -> Bool {
        IPv4Address(ip) != nil || IPv6Address(ip) != nil
    }

    func validateNetworkStep() -> Bool {
        let ip = expectedIP.trimmingCharacters(in: .whitespacesAndNewlines)
        let tz = targetTZ.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !ip.isEmpty, ip != "未配置", Self.isValidIPAddress(ip) else {
            errorMessage = "请输入有效的 IPv4 或 IPv6 出口地址（例如 45.77.12.34）。"
            return false
        }
        guard let port = Int(proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines)), (1...65535).contains(port) || (port == 0 && proxyPortText == "0") else {
            errorMessage = "请输入有效的本地代理端口（例如 7897 或 7890）。"
            return false
        }
        guard !tz.isEmpty else {
            errorMessage = "请选择或填写与出口节点一致的目标时区（例如 America/Los_Angeles）。"
            return false
        }
        if port == 0 && !(detectedInfo?.proxy_port == 0 && detectedInfo?.proxy_reachable == true && detectedInfo?.tun_matches == true && detectedInfo?.exit_ip == ip) {
            errorMessage = "请连接一个 IPv4 系统 VPN，点击「重新检测」确认出口一致。"
            return false
        }
        if let info = detectedInfo, info.exit_ip == ip {
            let cc = info.country_code.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
            if TelemetrySnapshot.blockedRegions.contains(cc) || TelemetrySnapshot.extraUnsupportedRegions.contains(cc) {
                errorMessage = "当前检测到的出口位于 Claude 不支持的地区（\(cc)），请先在代理软件中切换到美国、日本、新加坡或欧洲等支持地区的节点后再重新检测。"
                return false
            }
            if let api = info.api_edge, !api.verified(for: ip) {
                errorMessage = api.reachable && api.ip != ip
                    ? "网页出口 \(ip) 与 API 出口 \(api.ip) 不一致，请检查分流规则。"
                    : "API 出口未通过核验，请重新检测。"
                return false
            }
            if !info.proxy_reachable {
                errorMessage = "本地代理端口 :\(port) 当前不可连通，请先启动代理软件并点击「重新检测」。"
                return false
            }
        }
        errorMessage = nil
        return true
    }

    func runAutoDetect() {
        guard !isDetecting else { return }
        detectedInfo = nil
        isDetecting = true
        errorMessage = nil
        let initialPort = proxyPortText
        let preferredPort = Int(proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines))
        if preferredPort == 0 && initialPort != "0" {
            isDetecting = false
            errorMessage = "请填写有效的本地端口，或选择系统 VPN。"
            return
        }
        Task.detached(priority: .userInitiated) {
            let res = RustCoreBridge.detectEnvironment(port: preferredPort)
            await MainActor.run {
                self.isDetecting = false
                guard self.proxyPortText == initialPort else { return }
                guard let res = res else {
                    self.errorMessage = "无法调用安全核心探测网络环境，请检查代理软件是否已启动。"
                    return
                }
                self.detectedInfo = res
                self.proxyPortText = String(res.proxy_port)
                if !res.exit_ip.isEmpty {
                    self.expectedIP = res.exit_ip
                }
                if !res.detected_tz.isEmpty {
                    self.targetTZ = res.detected_tz
                    if self.profileName == "主力身份" || self.profileName.hasPrefix("主力身份 ·") {
                        let city = res.city.isEmpty
                            ? (res.detected_tz.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") } ?? "")
                            : res.city
                        if !city.isEmpty { self.profileName = "主力身份 · \(city)" }
                    }
                }
                if !res.proxy_reachable {
                    let route = res.tun_ip.isEmpty ? "未检测到系统出口。" : "已检测到系统出口 \(res.tun_ip)，仅供参考。"
                    if res.proxy_port == 0 {
                        self.errorMessage = "系统 VPN 核验失败，请确认只有一个 IPv4 隧道并重新检测。"
                    } else {
                        self.errorMessage = route + (res.proxy_port_open == true ? "端口已监听，但未通过 HTTPS 出口核验。" : "请开启本地 HTTP 或混合端口；仅使用 VPN 时请选择「系统 VPN」。")
                    }
                }
            }
        }
    }
}
