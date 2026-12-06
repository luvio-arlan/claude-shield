import Foundation

// MARK: - App Version

enum AppReleaseConfig {
    static var currentVersion: String {
        if let v = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String,
           !v.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return v.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return "5.1.3"
    }

    static var shortDisplayVersion: String {
        "v\(currentVersion)"
    }
}
