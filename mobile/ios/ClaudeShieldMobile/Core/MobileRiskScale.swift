import SwiftUI

/// Single shared exposure-risk scale mirroring `core/src/risk_level.rs` verbatim.
/// Only evaluates the network layer (exit IP, region, DNS/IPv6 leaks, timezone alignment).
public enum MobileRiskTone: String, Codable, Sendable, Equatable {
    case good
    case warn
    case danger
    case unknown

    public var iconName: String {
        switch self {
        case .good: return "checkmark.shield.fill"
        case .warn: return "exclamationmark.shield.fill"
        case .danger: return "xmark.shield.fill"
        case .unknown: return "questionmark.circle.fill"
        }
    }
}

public struct MobileRiskLevel: Codable, Sendable, Equatable {
    public let grade: String
    public let label: String
    public let tone: MobileRiskTone
    public let shortText: String
    public let headline: String

    public init(grade: String, label: String, tone: MobileRiskTone, shortText: String, headline: String) {
        self.grade = grade
        self.label = label
        self.tone = tone
        self.shortText = shortText
        self.headline = headline
    }
}

public enum MobileRiskScale {
    public static let gradeSMin: Int = 90
    public static let gradeAMin: Int = 78
    public static let gradeBMin: Int = 60
    public static let gradeCMin: Int = 40

    public static let networkOnlyNotice =
        "仅检测网络层（出口 IP、归属地、DNS/IPv6 泄露与时区对齐），不涉及支付卡、手机号或账号行为。"

    public static func level(for score: Int) -> MobileRiskLevel {
        if score >= gradeSMin {
            return MobileRiskLevel(
                grade: "S",
                label: "极低风险",
                tone: .good,
                shortText: "极低风险 · 环境几乎无懈可击",
                headline: "网络环境表现很干净，从网络这一层看，触发风控的可能性很低。"
            )
        }
        if score >= gradeAMin {
            return MobileRiskLevel(
                grade: "A",
                label: "低风险",
                tone: .good,
                shortText: "低风险 · 干净，可放心使用",
                headline: "整体网络环境干净，可正常使用；顺手处理提示项会更稳。"
            )
        }
        if score >= gradeBMin {
            return MobileRiskLevel(
                grade: "B",
                label: "中等风险",
                tone: .warn,
                shortText: "中等风险 · 建议先处理提示项",
                headline: "检测到几处网络细节异常，建议处理后再登录 Claude。"
            )
        }
        if score >= gradeCMin {
            return MobileRiskLevel(
                grade: "C",
                label: "较高风险",
                tone: .danger,
                shortText: "较高风险 · 建议立即更换节点",
                headline: "当前网络风险偏高，登录易触发风控验证，建议先更换节点或按提示修复。"
            )
        }
        return MobileRiskLevel(
            grade: "F",
            label: "高风险",
            tone: .danger,
            shortText: "高风险 · 封号红线，请勿登录",
            headline: "当前网络环境风险过高，请勿登录 Claude，按下方提示逐项修复。"
        )
    }

    public static var unknownLevel: MobileRiskLevel {
        MobileRiskLevel(
            grade: "?",
            label: "无法评分",
            tone: .unknown,
            shortText: "无法评分 · 关键项目未检测",
            headline: "关键项目未完成检测，暂不能给出结论，请确认代理已开启后重试。"
        )
    }

    public static func level(grade: String, score: Int?) -> MobileRiskLevel {
        switch grade.trimmingCharacters(in: .whitespacesAndNewlines).uppercased() {
        case "S": return level(for: max(score ?? gradeSMin, gradeSMin))
        case "A": return level(for: score ?? gradeAMin)
        case "B": return level(for: score ?? gradeBMin)
        case "C": return level(for: score ?? gradeCMin)
        case "F": return level(for: score ?? 0)
        default: return unknownLevel
        }
    }

    public static func toneColor(for tone: MobileRiskTone, isDark: Bool) -> Color {
        switch tone {
        case .good:
            return isDark ? Color(red: 0.220, green: 0.835, blue: 0.604) : Color(red: 0.118, green: 0.557, blue: 0.353)
        case .warn:
            return isDark ? Color(red: 0.945, green: 0.725, blue: 0.305) : Color(red: 0.769, green: 0.482, blue: 0.106)
        case .danger:
            return isDark ? Color(red: 0.945, green: 0.440, blue: 0.445) : Color(red: 0.788, green: 0.231, blue: 0.231)
        case .unknown:
            return isDark ? Color(red: 0.565, green: 0.596, blue: 0.642) : Color(red: 0.455, green: 0.482, blue: 0.518)
        }
    }
}
