import Foundation

// MARK: - 空间净尘 (Space Purify) — 1:1 DTO mirror of core/src/space_purify.rs

struct PurifyItemModel: Codable, Sendable, Equatable, Identifiable {
    let id: String
    let label: String
    let tier: UInt8
    let bytes: UInt64
    let count: UInt32
    let kind: String
}

struct PurifyCategoryModel: Codable, Sendable, Equatable, Identifiable {
    let id: String
    let title: String
    let summary: String
    let tier1_count: UInt32
    let tier2_count: UInt32
    let bytes: UInt64
    let items: [PurifyItemModel]
}

struct EnvSecretWarningModel: Codable, Sendable, Equatable, Identifiable {
    var id: String { "\(file_label):\(line_number):\(var_name)" }
    let file_label: String
    let var_name: String
    let line_number: UInt32
}

struct PurifyScanReportModel: Codable, Sendable, Equatable {
    let profile_id: String
    let profile_name: String
    let is_primary: Bool
    let store_uuid: String
    let expected_ip: String
    let last_purified_from_ip: String?
    let risk_score: UInt8
    let risk_grade: String
    let headline: String
    let total_items: UInt32
    let tier1_items: UInt32
    let tier2_items: UInt32
    let total_bytes: UInt64
    let preservable_assets: [String]
    let aegis_bookmark_count: UInt32
    let categories: [PurifyCategoryModel]
    let env_warnings: [EnvSecretWarningModel]
    let pending_webkit_purges: UInt32

    var hasManagedTraces: Bool { tier1_items > 0 || tier2_items > 0 }
    var shortStoreID: String { String(store_uuid.prefix(8)) }
}

struct PurifyStepResultModel: Codable, Sendable, Equatable, Identifiable {
    let id: String
    let title: String
    let detail: String
    let ok: Bool
    let freed_bytes: UInt64
    let removed_count: UInt32
    let duration_ms: UInt64
}

struct PurifyResidualModel: Codable, Sendable, Equatable, Identifiable {
    var id: String { "\(category):\(label)" }
    let category: String
    let label: String
    let reason: String
    let hint: String
}

struct PurifyExecutionReportModel: Codable, Sendable, Equatable {
    let ok: Bool
    let verified_clean: Bool
    let profile_id: String
    let profile_name: String
    let before_score: UInt8
    let after_score: UInt8
    let freed_bytes: UInt64
    let removed_items: UInt32
    let preserved_assets: [String]
    let previous_expected_ip: String
    let old_store_uuid: String
    let new_store_uuid: String
    let webkit_purged_immediately: Bool
    let steps: [PurifyStepResultModel]
    let residuals: [PurifyResidualModel]
    let env_warnings: [EnvSecretWarningModel]
    let summary: String

    var shortNewStoreID: String { String(new_store_uuid.prefix(8)) }
    var shortOldStoreID: String { String(old_store_uuid.prefix(8)) }
}
