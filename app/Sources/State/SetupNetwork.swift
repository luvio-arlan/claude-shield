import Foundation
import Network

extension SetupWizardState {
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
                    if self.isFirstRun, self.profileName == initialName, self.profileName == "主力身份" || self.profileName.hasPrefix("主力身份 ·") {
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
