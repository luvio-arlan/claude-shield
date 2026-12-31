import Foundation
import Network

extension SetupWizardState {
    static func isValidIPAddress(_ ip: String) -> Bool {
        IPv4Address(ip) != nil || IPv6Address(ip) != nil
    }

    func validateNetworkStep() -> Bool {
        guard !isDetecting else {
            errorMessage = "正在核验出口，请稍候。"
            return false
        }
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
        if port == 0 && !(detectedInfo?.proxy_port == 0 && detectedInfo?.canSuggestExit == true && detectedInfo?.exit_ip == ip) {
            errorMessage = "请连接一个 IPv4 系统 VPN，点击「重新检测」确认出口一致。"
            return false
        }
        if let info = detectedInfo, info.proxy_port == port, info.exit_ip == ip {
            let cc = info.country_code.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
            if TelemetrySnapshot.blockedRegions.contains(cc) || TelemetrySnapshot.extraUnsupportedRegions.contains(cc) {
                errorMessage = "当前出口地区（\(cc)）不符合服务可用范围，请先确认当地服务支持情况。"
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
        let initialIP = expectedIP
        let initialTZ = targetTZ
        let initialName = profileName
        guard let preferredPort = Int(proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines)),
              (1...65535).contains(preferredPort) || initialPort == "0" else {
            isDetecting = false
            errorMessage = "请填写有效的本地端口，或选择系统 VPN。"
            return
        }
        Task.detached(priority: .userInitiated) {
            let res = RustCoreBridge.detectEnvironment(port: preferredPort)
            await MainActor.run {
                self.isDetecting = false
                guard self.proxyPortText == initialPort, self.expectedIP == initialIP,
                      self.targetTZ == initialTZ, !self.isApplying else { return }
                guard let res = res else {
                    self.errorMessage = "无法调用安全核心探测网络环境，请检查代理软件是否已启动。"
                    return
                }
                self.detectedInfo = res
                guard res.canSuggestExit else {
                    if !res.proxy_reachable {
                        self.errorMessage = res.proxy_port == 0
                            ? "系统 VPN 未通过核验，请确认只有一个 IPv4 隧道。"
                            : (res.proxy_port_open == true ? "端口已监听，但 HTTPS 出口未通过核验。" : "本地端口未连通，请检查代理或选择系统 VPN。")
                    } else {
                        self.errorMessage = res.exitCheckLabel + "，已保留原有设置。请核对线路后重新检测。"
                    }
                    return
                }
                self.proxyPortText = String(res.proxy_port)
                self.expectedIP = res.exit_ip
                if !res.detected_tz.isEmpty {
                    self.targetTZ = res.detected_tz
                    if self.profileName == initialName, self.profileName == "主力身份" || self.profileName.hasPrefix("主力身份 ·") {
                        let city = res.city.isEmpty
                            ? (res.detected_tz.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") } ?? "")
                            : res.city
                        if !city.isEmpty { self.profileName = "主力身份 · \(city)" }
                    }
                }
            }
        }
    }
}
