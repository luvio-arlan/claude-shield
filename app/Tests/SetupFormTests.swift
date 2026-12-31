import Foundation

@MainActor enum SetupFormTests {
    static func run() throws {
        let snapshot = TelemetrySnapshot.initial
        let original = IdentityProfileModel(
            id: "id-2", name: "工作空间", color: "jade", expected_ip: "192.0.2.7", proxy_port: 8190,
            target_tz: "Asia/Tokyo", store_uuid: "fixture", cli_config_dir: nil,
            is_primary: false, mihomo_group: nil, mihomo_node: nil
        )
        let first = SetupWizardState(isFirstRun: true, currentSnapshot: snapshot)
        precondition(first.enableSystemPfGuard && first.enableAutostart && first.enableDailyPatrol)
        let state = SetupWizardState(isFirstRun: false, currentSnapshot: snapshot)
        state.beginWizard(snapshot: snapshot, profile: original)
        precondition(state.showOnboarding && state.originalProfile == original)
        precondition(state.profileName == original.name && state.expectedIP == original.expected_ip)
        precondition(state.targetTZ == original.target_tz && state.proxyPortText == "8190")
        state.setVPNMode(true)
        precondition(state.proxyPortText == "0" && !state.validateNetworkStep())
        state.setVPNMode(false)
        precondition(state.proxyPortText == "8190" && state.validateNetworkStep())
        state.profileName = "工作空间 · 2"
        state.enableDailyPatrol = !snapshot.defenses.daily_patrol_enabled
        state.enableAutostart = !snapshot.defenses.login_item_enabled
        state.hideOriginal = !snapshot.defenses.hideOriginalPreference
        state.syncFromSnapshot(snapshot)
        precondition(state.enableDailyPatrol != snapshot.defenses.daily_patrol_enabled)
        precondition(state.enableAutostart != snapshot.defenses.login_item_enabled)
        precondition(state.hideOriginal != snapshot.defenses.hideOriginalPreference)
        state.targetTZ = "Not/A_Time_Zone"
        precondition(!state.validateNetworkStep() && state.errorMessage?.contains("时区") == true)
        precondition(state.invalidField == .timeZone)
        state.targetTZ = "UTC"
        state.profileName = String(repeating: "测", count: 41)
        precondition(!state.validateNetworkStep() && state.invalidField == .name)
        state.profileName = "--no-gate"
        precondition(state.validateNetworkStep() && state.errorMessage == nil && state.invalidField == nil)
        state.endWizard(snapshot: snapshot, profile: original)
        precondition(!state.showOnboarding && state.profileName == original.name)
        precondition(state.enableDailyPatrol == snapshot.defenses.daily_patrol_enabled)
        precondition(state.enableAutostart == snapshot.defenses.login_item_enabled)
        precondition(state.hideOriginal == snapshot.defenses.hideOriginalPreference)
        let form = SetupRequest(expected_ip: original.expected_ip, proxy_port: original.proxy_port,
                                target_tz: original.target_tz, hide_original: true,
                                enable_autostart: false, enable_daily_patrol: true,
                                app_bundle_path: "/Applications/Claude Shield.app",
                                profile_name: "--no-gate", original: original)
        let json = try JSONSerialization.jsonObject(with: JSONEncoder().encode(form)) as? [String: Any]
        precondition(json?["profile_name"] as? String == "--no-gate")
        precondition((json?["original"] as? [String: Any])?["id"] as? String == original.id)
        precondition(json?["enable_proxy_gate"] == nil)
        let toggle = PreferenceRequest(preference: .dailyPatrol, enabled: false, original: original)
        let encoded = try JSONSerialization.jsonObject(with: JSONEncoder().encode(toggle)) as? [String: Any]
        precondition(encoded?.count == 3 && encoded?["preference"] as? String == "daily_patrol")
        precondition(encoded?["enabled"] as? Bool == false && encoded?["original"] != nil)
        print("Setup form checks passed (active identity, edits, VPN, timezone, cancellation and private request).")
    }
}
