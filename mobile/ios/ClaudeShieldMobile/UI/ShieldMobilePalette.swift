import SwiftUI
import UIKit

// MARK: - BoardUI Warm Mineral Palette & Typography (iOS 17+ Light & Dark Tokens)
// Aligned with macOS `app/Sources/ShieldPalette.swift` (#FBF9F5 / #141210, coral #D97655,
// jade #1E8E5A, amber #C47B1B, crimson #C93B3B).

public enum ShieldMobileRadius {
    public static let sheet: CGFloat = 24
    public static let card: CGFloat = 18
    public static let subcard: CGFloat = 14
    public static let control: CGFloat = 12
    public static let small: CGFloat = 8
}

public enum ShieldMobileType {
    public static let kpiLarge = Font.system(size: 28, weight: .bold, design: .rounded)
    public static let kpiMedium = Font.system(size: 20, weight: .bold, design: .rounded)
    public static let title1 = Font.system(size: 24, weight: .bold, design: .rounded)
    public static let title2 = Font.system(size: 19, weight: .bold, design: .rounded)
    public static let title3 = Font.system(size: 16.5, weight: .semibold, design: .rounded)
    public static let headline = Font.system(size: 15.5, weight: .semibold)
    public static let bodyMedium = Font.system(size: 14.5, weight: .medium)
    public static let bodyRegular = Font.system(size: 14.5, weight: .regular)
    public static let subheadSemibold = Font.system(size: 13, weight: .semibold)
    public static let subheadRegular = Font.system(size: 13, weight: .regular)
    public static let captionSemibold = Font.system(size: 12, weight: .semibold)
    public static let captionRegular = Font.system(size: 12, weight: .regular)
    public static let monoHero = Font.system(size: 18, weight: .bold, design: .monospaced)
    public static let monoBody = Font.system(size: 13.5, weight: .semibold, design: .monospaced)
    public static let monoCaption = Font.system(size: 11.5, weight: .medium, design: .monospaced)
}

public struct ShieldMobilePalette: Sendable {
    public let isDark: Bool

    public init(colorScheme: ColorScheme) {
        self.isDark = (colorScheme == .dark)
    }

    public init(isDark: Bool) {
        self.isDark = isDark
    }

    // MARK: - Dynamic UIColor-backed Surfaces

    public static let dynamicCanvasBg = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark
            ? UIColor(red: 0.078, green: 0.071, blue: 0.063, alpha: 1) // #141210
            : UIColor(red: 0.984, green: 0.976, blue: 0.961, alpha: 1) // #FBF9F5
    })

    public static let dynamicCardSurface = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark
            ? UIColor(red: 0.118, green: 0.110, blue: 0.102, alpha: 1) // #1E1C1A
            : UIColor.white
    })

    public static let dynamicRecessedTray = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark
            ? UIColor(red: 0.161, green: 0.149, blue: 0.137, alpha: 1)
            : UIColor(red: 0.953, green: 0.945, blue: 0.925, alpha: 1)
    })

    public var canvasBg: Color {
        isDark ? Color(red: 0.078, green: 0.071, blue: 0.063) : Color(red: 0.984, green: 0.976, blue: 0.961)
    }

    public var cardSurface: Color {
        isDark ? Color(red: 0.118, green: 0.110, blue: 0.102) : Color.white
    }

    public var recessedTray: Color {
        isDark ? Color(red: 0.161, green: 0.149, blue: 0.137) : Color(red: 0.953, green: 0.945, blue: 0.925)
    }

    public var cardBorder: Color {
        isDark ? Color.white.opacity(0.095) : Color(red: 0.12, green: 0.10, blue: 0.08).opacity(0.085)
    }

    public var dividerColor: Color {
        isDark ? Color.white.opacity(0.08) : Color.black.opacity(0.065)
    }

    public var cardShadow: Color {
        isDark ? Color.black.opacity(0.32) : Color(red: 0.12, green: 0.10, blue: 0.08).opacity(0.05)
    }

    // MARK: - Inks

    public var inkPrimary: Color {
        isDark ? Color(red: 0.965, green: 0.957, blue: 0.945) : Color(red: 0.086, green: 0.078, blue: 0.071)
    }

    public var labelColor: Color {
        isDark ? Color(red: 0.690, green: 0.675, blue: 0.655) : Color(red: 0.388, green: 0.369, blue: 0.349)
    }

    public var subtleLabelColor: Color {
        isDark ? Color(red: 0.560, green: 0.545, blue: 0.525) : Color(red: 0.490, green: 0.471, blue: 0.447)
    }

    // MARK: - Brand & Semantic Mineral Tones

    /// Warm Claude Coral (`#D97655`)
    public var claudeCoral: Color {
        isDark ? Color(red: 0.902, green: 0.557, blue: 0.420) : Color(red: 0.851, green: 0.463, blue: 0.333)
    }

    /// Jade Safe Green (`#1E8E5A`)
    public var safeGreen: Color {
        isDark ? Color(red: 0.220, green: 0.835, blue: 0.604) : Color(red: 0.118, green: 0.557, blue: 0.353)
    }

    /// Mineral Amber Warning (`#C47B1B`)
    public var warnAmber: Color {
        isDark ? Color(red: 0.945, green: 0.725, blue: 0.305) : Color(red: 0.769, green: 0.482, blue: 0.106)
    }

    /// Coral Crimson Danger (`#C93B3B`)
    public var dangerRed: Color {
        isDark ? Color(red: 0.945, green: 0.440, blue: 0.445) : Color(red: 0.788, green: 0.231, blue: 0.231)
    }

    public var amberBannerBg: Color {
        isDark
            ? Color(red: 0.23, green: 0.175, blue: 0.095).opacity(0.72)
            : Color(red: 0.992, green: 0.965, blue: 0.910)
    }

    public var amberBannerBorder: Color {
        warnAmber.opacity(isDark ? 0.40 : 0.30)
    }

    public var dangerBannerBg: Color {
        isDark
            ? Color(red: 0.25, green: 0.11, blue: 0.12).opacity(0.72)
            : Color(red: 0.996, green: 0.945, blue: 0.945)
    }

    public var dangerBannerBorder: Color {
        dangerRed.opacity(isDark ? 0.42 : 0.28)
    }

    public var primaryCTAFill: LinearGradient {
        LinearGradient(
            colors: isDark
                ? [Color(red: 0.955, green: 0.945, blue: 0.928), Color(red: 0.880, green: 0.868, blue: 0.845)]
                : [Color(red: 0.165, green: 0.155, blue: 0.145), Color(red: 0.102, green: 0.094, blue: 0.086)],
            startPoint: .top,
            endPoint: .bottom
        )
    }

    public var primaryCTAForeground: Color {
        isDark ? Color(red: 0.09, green: 0.08, blue: 0.07) : Color.white
    }

    public func color(for tone: MobileRiskTone) -> Color {
        switch tone {
        case .good: return safeGreen
        case .warn: return warnAmber
        case .danger: return dangerRed
        case .unknown: return subtleLabelColor
        }
    }

    public func spaceColor(_ token: String) -> Color {
        switch token.lowercased() {
        case "amber": return warnAmber
        case "indigo":
            return isDark ? Color(red: 0.49, green: 0.60, blue: 0.98) : Color(red: 0.31, green: 0.39, blue: 0.82)
        case "violet":
            return isDark ? Color(red: 0.70, green: 0.56, blue: 0.98) : Color(red: 0.49, green: 0.33, blue: 0.82)
        case "coral": return claudeCoral
        case "teal":
            return isDark ? Color(red: 0.25, green: 0.80, blue: 0.82) : Color(red: 0.07, green: 0.54, blue: 0.58)
        case "slate":
            return isDark ? Color(red: 0.66, green: 0.72, blue: 0.80) : Color(red: 0.36, green: 0.42, blue: 0.50)
        default:
            return safeGreen
        }
    }

    public static let spaceColorTokens: [(id: String, label: String)] = [
        ("jade", "翠玉"),
        ("coral", "暖陶"),
        ("amber", "琥珀"),
        ("indigo", "靛青"),
        ("violet", "紫苑"),
        ("teal", "青碧"),
        ("slate", "钛灰"),
    ]
}
