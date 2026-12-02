import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

// MARK: - BoardUI Warm Mineral Palette, Typography & Motion (iOS 17+ Light & Dark Tokens)
// Aligned with macOS `app/Sources/ShieldPalette.swift` & BoardUI motion language.

public enum ShieldMobileRadius {
    public static let sheet: CGFloat = 24
    public static let card: CGFloat = 20
    public static let subcard: CGFloat = 14
    public static let control: CGFloat = 12
    public static let small: CGFloat = 8
}

/// Lightweight local state box matching macOS `ShieldLocal` so pure-SwiftUI mobile views
/// compile identically on both iOS Xcode and macOS CommandLineTools toolchains.
public final class ShieldMobileLocal<Value>: ObservableObject {
    @Published public var value: Value
    public init(_ initial: Value) { self.value = initial }
}

public enum ShieldMobileMotion {
    /// BoardUI signature ease-out: `cubic-bezier(0.22, 1, 0.36, 1)`
    public static let easeOut = Animation.timingCurve(0.22, 1.0, 0.36, 1.0, duration: 0.24)
    /// BoardUI modal condense ease: `cubic-bezier(0.32, 0.72, 0, 1)`
    public static let modalEase = Animation.timingCurve(0.32, 0.72, 0.0, 1.0, duration: 0.30)
    /// Tight non-bouncy layout spring
    public static let snappySpring = Animation.spring(response: 0.28, dampingFraction: 0.84)
}

public enum ShieldMobileType {
    public static let kpiLarge = Font.system(size: 28, weight: .bold, design: .rounded)
    public static let kpiMedium = Font.system(size: 20, weight: .bold, design: .rounded)
    public static let title1 = Font.system(size: 24, weight: .bold, design: .rounded)
    public static let title2 = Font.system(size: 20, weight: .bold, design: .rounded)
    public static let title3 = Font.system(size: 16.5, weight: .semibold, design: .rounded)
    public static let headline = Font.system(size: 15.5, weight: .semibold)
    public static let bodyMedium = Font.system(size: 14.5, weight: .medium)
    public static let bodyRegular = Font.system(size: 14.5, weight: .regular)
    public static let subheadSemibold = Font.system(size: 13.5, weight: .semibold)
    public static let subheadRegular = Font.system(size: 13.5, weight: .regular)
    public static let captionSemibold = Font.system(size: 12, weight: .semibold)
    public static let captionRegular = Font.system(size: 12, weight: .regular)
    public static let monoHero = Font.system(size: 19, weight: .bold, design: .monospaced)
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

    #if canImport(UIKit)
    public static let dynamicCanvasBg = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark
            ? UIColor(red: 0.078, green: 0.071, blue: 0.063, alpha: 1)
            : UIColor(red: 0.984, green: 0.976, blue: 0.961, alpha: 1)
    })

    public static let dynamicCardSurface = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark
            ? UIColor(red: 0.118, green: 0.110, blue: 0.102, alpha: 1)
            : UIColor.white
    })

    public static let dynamicRecessedTray = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark
            ? UIColor(red: 0.161, green: 0.149, blue: 0.137, alpha: 1)
            : UIColor(red: 0.957, green: 0.937, blue: 0.906, alpha: 1)
    })
    #endif

    public var canvasBg: Color {
        isDark ? Color(red: 0.078, green: 0.071, blue: 0.063) : Color(red: 0.984, green: 0.976, blue: 0.961)
    }

    public var cardSurface: Color {
        isDark ? Color(red: 0.114, green: 0.106, blue: 0.094) : Color.white
    }

    public var recessedTray: Color {
        isDark ? Color(red: 0.153, green: 0.141, blue: 0.125) : Color(red: 0.957, green: 0.937, blue: 0.906)
    }

    public var codeSurface: Color {
        isDark ? Color(red: 0.094, green: 0.086, blue: 0.078) : Color(red: 0.965, green: 0.949, blue: 0.918)
    }

    public var codeHeaderSurface: Color {
        isDark ? Color(red: 0.137, green: 0.125, blue: 0.110) : Color(red: 0.929, green: 0.906, blue: 0.863)
    }

    public var progressTrack: Color {
        isDark ? Color(red: 0.200, green: 0.184, blue: 0.165) : Color(red: 0.898, green: 0.867, blue: 0.816)
    }

    public var cardBorder: Color {
        isDark ? Color.white.opacity(0.095) : Color(red: 0.12, green: 0.10, blue: 0.08).opacity(0.085)
    }

    public var cardBorderStrong: Color {
        isDark ? Color.white.opacity(0.16) : Color(red: 0.12, green: 0.10, blue: 0.08).opacity(0.14)
    }

    public var dividerColor: Color {
        isDark ? Color.white.opacity(0.08) : Color.black.opacity(0.065)
    }

    public var cardShadow: Color {
        isDark ? Color.black.opacity(0.24) : Color(red: 0.12, green: 0.10, blue: 0.08).opacity(0.035)
    }

    public var inkPrimary: Color {
        isDark ? Color(red: 0.965, green: 0.957, blue: 0.945) : Color(red: 0.086, green: 0.078, blue: 0.071)
    }

    public var labelColor: Color {
        isDark ? Color(red: 0.690, green: 0.675, blue: 0.655) : Color(red: 0.357, green: 0.337, blue: 0.314)
    }

    public var subtleLabelColor: Color {
        isDark ? Color(red: 0.560, green: 0.545, blue: 0.525) : Color(red: 0.490, green: 0.471, blue: 0.447)
    }

    public var claudeCoral: Color {
        isDark ? Color(red: 0.902, green: 0.557, blue: 0.420) : Color(red: 0.851, green: 0.463, blue: 0.333)
    }

    public var safeGreen: Color {
        isDark ? Color(red: 0.220, green: 0.835, blue: 0.604) : Color(red: 0.118, green: 0.557, blue: 0.353)
    }

    public var warnAmber: Color {
        isDark ? Color(red: 0.945, green: 0.725, blue: 0.305) : Color(red: 0.769, green: 0.482, blue: 0.106)
    }

    public var dangerRed: Color {
        isDark ? Color(red: 0.945, green: 0.440, blue: 0.445) : Color(red: 0.788, green: 0.231, blue: 0.231)
    }

    public var accentPillBg: Color {
        claudeCoral.opacity(isDark ? 0.18 : 0.11)
    }

    public var accentPillBorder: Color {
        claudeCoral.opacity(isDark ? 0.38 : 0.28)
    }

    public var amberBannerBg: Color {
        isDark ? Color(red: 0.23, green: 0.175, blue: 0.095).opacity(0.72) : Color(red: 0.992, green: 0.965, blue: 0.910)
    }

    public var amberBannerBorder: Color {
        warnAmber.opacity(isDark ? 0.40 : 0.30)
    }

    public var dangerBannerBg: Color {
        isDark ? Color(red: 0.25, green: 0.11, blue: 0.12).opacity(0.72) : Color(red: 0.996, green: 0.945, blue: 0.945)
    }

    public var dangerBannerBorder: Color {
        dangerRed.opacity(isDark ? 0.42 : 0.28)
    }

    public var primaryCTAFill: LinearGradient {
        LinearGradient(
            colors: isDark
                ? [Color(red: 0.955, green: 0.945, blue: 0.928), Color(red: 0.880, green: 0.868, blue: 0.845)]
                : [Color(red: 0.145, green: 0.137, blue: 0.129), Color(red: 0.094, green: 0.088, blue: 0.082)],
            startPoint: .top,
            endPoint: .bottom
        )
    }

    public var primaryCTAForeground: Color {
        isDark ? Color(red: 0.09, green: 0.08, blue: 0.07) : Color(red: 0.992, green: 0.984, blue: 0.969)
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
