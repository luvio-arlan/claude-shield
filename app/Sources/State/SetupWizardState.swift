import Foundation
import Combine
import Network

/// One serialized desktop request, including the space the user reviewed.
protocol DesktopSetupRequest: Encodable, Sendable {}

struct SetupRequest: DesktopSetupRequest {
    let expected_ip: String
    let proxy_port: Int
    let target_tz: String
    let hide_original: Bool
    let enable_autostart: Bool
    let enable_daily_patrol: Bool
    let app_bundle_path: String
    let profile_name: String?
    let original: IdentityProfileModel?
}

/// A toggle can only update one global preference, never redeploy the app.
struct PreferenceRequest: DesktopSetupRequest {
    enum Key: String, Encodable, Sendable {
        case dailyPatrol = "daily_patrol"
        case hideOriginal = "hide_original"
    }
    let preference: Key
    let enabled: Bool
    let original: IdentityProfileModel
}

@MainActor
final class SetupWizardState: ObservableObject {
    @Published var isFirstRun: Bool
    @Published var showOnboarding: Bool
    @Published var onboardingStep: Int = 0
    @Published var isDetecting: Bool = false
    @Published var isApplying: Bool = false
    @Published var applyStage: Int = 0
    @Published var profileName: String = "主力身份"
    @Published var expectedIP: String = ""
    @Published var proxyPortText: String = "7897"
    @Published var targetTZ: String = "America/Los_Angeles"
    @Published var hideOriginal: Bool = true
    @Published var enableAutostart: Bool = true
    @Published var enableDailyPatrol: Bool = true
    @Published var enableSystemPfGuard: Bool = true
    @Published var pfActivatedOK: Bool = false
    @Published var pfActivationMessage: String?
    @Published var detectedInfo: DetectResultModel?
    @Published var setupReport: SetupReportModel?
    @Published var errorMessage: String?

    private var lastSyncedIP: String
    private var lastSyncedPort: String
    private var lastSyncedTZ: String

    init(isFirstRun: Bool, currentSnapshot: TelemetrySnapshot) {
        self.isFirstRun = isFirstRun
        self.showOnboarding = isFirstRun
        let initIP = (currentSnapshot.expected_ip != "未配置" && currentSnapshot.expected_ip != "检测中...")
            ? currentSnapshot.expected_ip
            : ""
        let initPort = String(currentSnapshot.proxy_port)
        let initTZ = currentSnapshot.target_tz
        self.expectedIP = initIP
        self.proxyPortText = initPort
        self.targetTZ = initTZ
        self.lastSyncedIP = initIP
        self.lastSyncedPort = initPort
        self.lastSyncedTZ = initTZ
        self.hideOriginal = isFirstRun ? true : currentSnapshot.defenses.hideOriginalPreference
        self.enableAutostart = isFirstRun ? true : currentSnapshot.defenses.login_item_enabled
        self.enableDailyPatrol = isFirstRun ? true : currentSnapshot.defenses.daily_patrol_enabled
    }

    func syncFromSnapshot(_ snapshot: TelemetrySnapshot) {
        guard !showOnboarding && !isApplying && !isDetecting && !isSavingPreferences else { return }
        if !isFirstRun {
            if snapshot.expected_ip != "未配置" && snapshot.expected_ip != "检测中..." {
                if (expectedIP.isEmpty || expectedIP == lastSyncedIP) && expectedIP != snapshot.expected_ip {
                    expectedIP = snapshot.expected_ip
                }
                lastSyncedIP = snapshot.expected_ip
            }
            let snapPort = String(snapshot.proxy_port)
            if proxyPortText == lastSyncedPort && proxyPortText != snapPort {
                proxyPortText = snapPort
            }
            lastSyncedPort = snapPort
            if targetTZ == lastSyncedTZ && targetTZ != snapshot.target_tz {
                targetTZ = snapshot.target_tz
            }
            lastSyncedTZ = snapshot.target_tz
            let nextHide = snapshot.defenses.hideOriginalPreference
            if hideOriginal != nextHide { hideOriginal = nextHide }
            let nextAuto = snapshot.defenses.login_item_enabled
            if enableAutostart != nextAuto { enableAutostart = nextAuto }
            let nextPatrol = snapshot.defenses.daily_patrol_enabled
            if enableDailyPatrol != nextPatrol { enableDailyPatrol = nextPatrol }
        }
    }

    @Published var isSavingPreferences = false
    enum Field { case name, address, timeZone }
    private(set) var invalidField: Field?
    private(set) var originalProfile: IdentityProfileModel?
    private var lastProxyPort = "7897"

    func beginWizard(snapshot: TelemetrySnapshot, profile: IdentityProfileModel?, firstRun: Bool = false) {
        guard !isApplying && !isDetecting && !isSavingPreferences else { return }
        isFirstRun = firstRun
        loadFields(snapshot, profile)
        setupReport = nil
        pfActivationMessage = nil
        pfActivatedOK = false
        applyStage = 0
        onboardingStep = 0
        showOnboarding = true
    }

    func endWizard(snapshot: TelemetrySnapshot, profile: IdentityProfileModel?) {
        guard !isApplying && !isDetecting else { return }
        isFirstRun = false
        if setupReport?.ok != true { loadFields(snapshot, profile) }
        showOnboarding = false
        originalProfile = nil
    }

    private func loadFields(_ snapshot: TelemetrySnapshot, _ profile: IdentityProfileModel?) {
        originalProfile = profile
        errorMessage = nil
        detectedInfo = nil
        profileName = profile?.name ?? "主力身份"
        let address = profile?.expected_ip ?? snapshot.expected_ip
        expectedIP = Self.isValidIPAddress(address) ? address : ""
        proxyPortText = String(profile?.proxy_port ?? snapshot.proxy_port)
        targetTZ = profile?.target_tz ?? snapshot.target_tz
        lastProxyPort = proxyPortText == "0" ? "7897" : proxyPortText
        lastSyncedIP = expectedIP
        lastSyncedPort = proxyPortText
        lastSyncedTZ = targetTZ
        hideOriginal = isFirstRun || snapshot.defenses.hideOriginalPreference
        enableAutostart = isFirstRun || snapshot.defenses.login_item_enabled
        enableDailyPatrol = isFirstRun || snapshot.defenses.daily_patrol_enabled
        enableSystemPfGuard = isFirstRun || (snapshot.defenses.pf_guard_configured ?? true)
    }

    func bindInitialProfile(_ profile: IdentityProfileModel?) {
        guard showOnboarding, onboardingStep < 2, originalProfile == nil, let profile else { return }
        originalProfile = profile
        if !isFirstRun {
            profileName = profile.name
            expectedIP = Self.isValidIPAddress(profile.expected_ip) ? profile.expected_ip : ""
            proxyPortText = String(profile.proxy_port)
            targetTZ = profile.target_tz
        }
    }

    // A confirmed cleanup can rotate this space's browser store during setup.
    func followReviewedReset(_ profile: IdentityProfileModel) {
        guard let initial = originalProfile, initial.id == profile.id,
              initial.expected_ip == profile.expected_ip, initial.proxy_port == profile.proxy_port,
              initial.target_tz == profile.target_tz, initial.name == profile.name,
              initial.mihomo_group == profile.mihomo_group, initial.mihomo_node == profile.mihomo_node else { return }
        originalProfile = profile
        detectedInfo = nil
    }

    func setVPNMode(_ vpn: Bool) {
        guard !isDetecting && !isApplying, vpn != (proxyPortText == "0") else { return }
        if vpn, let port = UInt16(proxyPortText), port > 0 { lastProxyPort = proxyPortText }
        proxyPortText = vpn ? "0" : lastProxyPort
        detectedInfo = nil
        errorMessage = nil
    }

    static func isValidTimezone(_ tz: String) -> Bool {
        !tz.isEmpty && tz.utf8.count <= 64 && !tz.hasPrefix("/") && !tz.contains("..")
            && TimeZone(identifier: tz) != nil
    }

    static func isValidIPAddress(_ ip: String) -> Bool {
        IPv4Address(ip) != nil || IPv6Address(ip) != nil
    }

    func validateNetworkStep() -> Bool {
        invalidField = nil
        guard !isDetecting else {
            errorMessage = "正在核验出口，请稍候。"
            return false
        }
        let ip = expectedIP.trimmingCharacters(in: .whitespacesAndNewlines)
        let tz = targetTZ.trimmingCharacters(in: .whitespacesAndNewlines)
        let name = profileName.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty, name.unicodeScalars.count <= 40, name.rangeOfCharacter(from: .controlCharacters) == nil else {
            invalidField = .name
            errorMessage = "请输入 1 到 40 个字的身份名称，请勿换行。"
            return false
        }
        invalidField = .address
        guard !ip.isEmpty, ip != "未配置", Self.isValidIPAddress(ip) else {
            errorMessage = "请输入有效的 IPv4 或 IPv6 出口地址（例如 192.0.2.2）。"
            return false
        }
        guard let port = Int(proxyPortText.trimmingCharacters(in: .whitespacesAndNewlines)), (1...65535).contains(port) || (port == 0 && proxyPortText == "0") else {
            errorMessage = "请输入有效的本地代理端口（例如 7897 或 7890）。"
            return false
        }
        guard Self.isValidTimezone(tz) else {
            invalidField = .timeZone
            errorMessage = "请输入系统能识别的时区，例如 America/Los_Angeles。"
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
        invalidField = nil
        errorMessage = nil
        return true
    }
}
