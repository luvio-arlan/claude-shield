import SwiftUI

// MARK: - Shared exposure-risk visuals (one scale for Mac purity + phone check; core/src/risk_level.rs)

extension RiskLevelModel {
    var shieldTone: ShieldTone {
        switch tone {
        case "good": return .good
        case "warn": return .warn
        case "danger": return .danger
        default: return .neutral
        }
    }

    var icon: String {
        switch tone {
        case "good": return "checkmark.shield.fill"
        case "warn": return "exclamationmark.shield.fill"
        case "danger": return "xmark.shield.fill"
        default: return "questionmark.circle.fill"
        }
    }
}

/// Score ring with the grade letter — identical on every surface that shows a risk score.
struct ShieldScoreRing: View {
    let score: Int?
    let level: RiskLevelModel
    var size: CGFloat = 96
    let palette: ShieldPalette

    var body: some View {
        let color = palette.color(for: level.shieldTone)
        let line = size * 0.075
        ZStack {
            Circle().stroke(color.opacity(0.15), lineWidth: line)
            Circle()
                .trim(from: 0, to: CGFloat(max(0, min(100, score ?? 0))) / 100)
                .stroke(color, style: StrokeStyle(lineWidth: line, lineCap: .round))
                .rotationEffect(.degrees(-90))
                .animation(.spring(response: 0.5, dampingFraction: 0.82), value: score)
            VStack(spacing: 0) {
                Text(score.map(String.init) ?? "—")
                    .font(.system(size: size * 0.32, weight: .bold, design: .rounded))
                    .foregroundColor(color)
                    .monospacedDigit()
                Text(level.grade == "?" ? "无法评分" : "\(level.grade) 级")
                    .font(.system(size: max(11, size * 0.12), weight: .semibold))
                    .foregroundColor(palette.labelColor)
            }
        }
        .frame(width: size, height: size)
    }
}

/// "A · 低风险" badge in the level's tone.
struct ShieldRiskBadge: View {
    let level: RiskLevelModel
    let palette: ShieldPalette

    var body: some View {
        ShieldChip(text: level.grade == "?" ? level.label : "\(level.grade) · \(level.label)", icon: level.icon, tone: level.shieldTone, palette: palette)
    }
}
