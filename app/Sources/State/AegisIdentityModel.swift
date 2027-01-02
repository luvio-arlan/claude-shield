import Foundation

/// Shared identity contract for the dashboard and Aegis.
struct AegisIdentityModel: Codable, Sendable, Equatable {
    let profile_id: String
    let profile_name: String
    let profile_color: String
    let store_uuid: String
    let timezone: String
    let language: String
    let accept_language: String
    let platform: String
    let webrtc: String

    /// "Los Angeles" from "America/Los_Angeles".
    var cityName: String {
        TimeZone.cityLabel(for: timezone) ?? timezone
    }
}

extension TimeZone {
    static func cityLabel(for identifier: String) -> String? {
        identifier.split(separator: "/").last.map { $0.replacingOccurrences(of: "_", with: " ") }
    }
}
