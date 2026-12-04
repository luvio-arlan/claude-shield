import Foundation

// MARK: - App Version (personal-use build: no auto-updater; install new builds with ./scripts/dev-reload.sh)

enum AppReleaseConfig {
    static var currentVersion: String {
        if let v = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String,
           !v.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return v.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return "5.0.9"
    }

    static var shortDisplayVersion: String {
        "v\(currentVersion)"
    }
}
