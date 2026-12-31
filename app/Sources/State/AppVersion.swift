import Foundation

enum AppReleaseConfig {
    static var currentVersion: String {
        if let v = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String,
           !v.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return v.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return "12.1.15"
    }

    static var shortDisplayVersion: String {
        "v\(currentVersion)"
    }
}
