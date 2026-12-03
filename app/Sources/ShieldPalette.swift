import SwiftUI

// MARK: - Ivory Porcelain & Brushed Titanium Design System (BoardUI-Aligned Native SwiftUI Tokens)
// Shared verbatim by Claude Shield (app/Sources) and Aegis (browser/Sources): keep SwiftUI-only.

enum ShieldMotion {
    static let fast: Double = 0.12
    static let hover: Double = 0.15
    static let toggle: Double = 0.20
    static let modal: Double = 0.28

    /// BoardUI signature modal open/close curve: cubic-bezier(0.32, 0.72, 0, 1).
    static var modalEase: Animation {
        .timingCurve(0.32, 0.72, 0, 1, duration: modal)
    }

    /// BoardUI strong deceleration curve without overshoot: cubic-bezier(0.22, 1, 0.36, 1).
    static var decelEase: Animation {
        .timingCurve(0.22, 1.0, 0.36, 1.0, duration: 0.26)
    }

    static var hoverEase: Animation {
        .easeOut(duration: hover)
    }

    static var snappySpring: Animation {
        .spring(response: 0.26, dampingFraction: 0.86)
    }
}

/// SwiftUI state holder usable in plain `swiftc` builds without SwiftUI macro plugins.
final class ShieldLocal<Value>: ObservableObject {
    @Published var value: Value
    init(_ initial: Value) { self.value = initial }
}

/// BoardUI corner radius scale.
enum ShieldRadius {
    static let sheet: CGFloat = 22
    static let card: CGFloat = 18
    static let subcard: CGFloat = 14
    static let control: CGFloat = 10
    static let small: CGFloat = 8
}

/// BoardUI-inspired composite typography hierarchy (minimum legible 12pt in Console/Aegis, 11pt in Popover).
enum ShieldType {
    static let kpiLarge = Font.system(size: 26, weight: .bold, design: .rounded)
    static let kpiMedium = Font.system(size: 19, weight: .bold, design: .rounded)
    static let title1 = Font.system(size: 24, weight: .bold, design: .rounded)
    static let title2 = Font.system(size: 20, weight: .bold, design: .rounded)
    static let title3 = Font.system(size: 17, weight: .semibold, design: .rounded)
    static let headline = Font.system(size: 15.5, weight: .semibold)
    static let bodyMedium = Font.system(size: 14, weight: .medium)
    static let bodyRegular = Font.system(size: 14, weight: .regular)
    static let body2Semibold = Font.system(size: 13, weight: .semibold)
    static let body2Medium = Font.system(size: 13, weight: .medium)
    static let body2Regular = Font.system(size: 13, weight: .regular)
    static let captionSemibold = Font.system(size: 12, weight: .semibold)
    static let captionMedium = Font.system(size: 12, weight: .medium)
    static let captionRegular = Font.system(size: 12, weight: .regular)
    static let caption2Semibold = Font.system(size: 11, weight: .semibold)
    static let caption2Medium = Font.system(size: 11, weight: .medium)
    static let monoHeadline = Font.system(size: 16, weight: .bold, design: .monospaced)
    static let monoBody = Font.system(size: 13.5, weight: .semibold, design: .monospaced)
    static let monoCaption = Font.system(size: 12, weight: .medium, design: .monospaced)
}

/// BoardUI tonal press style: subtle brightness step without muddy opacity fade or shrink-scaling.
struct ShieldTonalPressStyle: ButtonStyle {
    var pressedBrightness: Double = -0.045
    var pressedOpacity: Double = 1.0

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .brightness(configuration.isPressed ? pressedBrightness : 0)
            .opacity(configuration.isPressed ? pressedOpacity : 1.0)
            .animation(.easeOut(duration: ShieldMotion.fast), value: configuration.isPressed)
    }
}

/// BoardUI signature entrance: condense into place with fade + subtle scale + <=3px blur (reduced-motion safe).
struct ShieldBlurCondense: ViewModifier {
    let presented: Bool
    var scale: CGFloat = 0.96
    var blurRadius: CGFloat = 2.5
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        content
            .opacity(presented ? 1 : 0)
            .scaleEffect(presented || reduceMotion ? 1 : scale)
            .blur(radius: presented || reduceMotion ? 0 : blurRadius)
            .animation(reduceMotion ? .easeOut(duration: 0.14) : ShieldMotion.modalEase, value: presented)
    }
}

extension View {
    func shieldBlurCondense(_ presented: Bool, scale: CGFloat = 0.96, blur: CGFloat = 2.5) -> some View {
        modifier(ShieldBlurCondense(presented: presented, scale: scale, blurRadius: blur))
    }
}

struct ShieldPalette {
    let isDark: Bool

    // MARK: Surfaces (BoardUI Neutral Architecture: Crisp Pure Cards on Quiet Alabaster / Graphite)
    var canvasBg: Color {
        isDark ? Color(red: 0.067, green: 0.071, blue: 0.078) : Color(red: 0.969, green: 0.969, blue: 0.961)
    }

    var sidebarBg: Color {
        isDark ? Color(red: 0.082, green: 0.090, blue: 0.102) : Color(red: 0.945, green: 0.945, blue: 0.935)
    }

    var popoverGlassWash: Color {
        isDark
            ? Color(red: 0.082, green: 0.090, blue: 0.102).opacity(0.84)
            : Color(red: 0.972, green: 0.972, blue: 0.965).opacity(0.90)
    }

    var cardSurface: Color {
        isDark ? Color(red: 0.106, green: 0.114, blue: 0.129) : Color.white
    }

    var cardSurfaceHover: Color {
        isDark ? Color(red: 0.133, green: 0.145, blue: 0.165) : Color(red: 0.988, green: 0.988, blue: 0.984)
    }

    var popoverCardSurface: Color {
        isDark ? Color(red: 0.145, green: 0.157, blue: 0.176).opacity(0.86) : Color.white.opacity(0.95)
    }

    /// Opaque BoardUI secondary surface (`neutral-100` light / `#22252B` dark) — crisp & 100% hit-testable.
    var recessedTray: Color {
        isDark ? Color(red: 0.141, green: 0.153, blue: 0.176) : Color(red: 0.949, green: 0.949, blue: 0.938)
    }

    var recessedHover: Color {
        isDark ? Color(red: 0.180, green: 0.196, blue: 0.224) : Color(red: 0.914, green: 0.914, blue: 0.898)
    }

    var activeSegmentFill: Color {
        isDark ? Color(red: 0.212, green: 0.227, blue: 0.255) : Color.white
    }

    // MARK: Borders & Elevation (BoardUI 1px Hairline + Subtle Contact Shadow)
    var cardBorder: Color {
        isDark ? Color.white.opacity(0.095) : Color(red: 0.08, green: 0.09, blue: 0.11).opacity(0.085)
    }

    var borderHover: Color {
        isDark ? Color.white.opacity(0.18) : Color(red: 0.08, green: 0.09, blue: 0.11).opacity(0.165)
    }

    var cardSpecularBorder: LinearGradient {
        LinearGradient(
            colors: isDark
                ? [Color.white.opacity(0.14), Color.white.opacity(0.055)]
                : [Color.black.opacity(0.065), Color.black.opacity(0.095)],
            startPoint: .top,
            endPoint: .bottom
        )
    }

    var dividerColor: Color {
        isDark ? Color.white.opacity(0.075) : Color.black.opacity(0.065)
    }

    var cardShadow: Color {
        isDark ? Color.black.opacity(0.30) : Color.black.opacity(0.042)
    }

    // MARK: Typography Inks (High-clarity contrast)
    var inkPrimary: Color {
        isDark ? Color(red: 0.955, green: 0.961, blue: 0.970) : Color(red: 0.067, green: 0.075, blue: 0.090)
    }

    var labelColor: Color {
        isDark ? Color(red: 0.665, green: 0.695, blue: 0.735) : Color(red: 0.365, green: 0.392, blue: 0.428)
    }

    var subtleLabelColor: Color {
        isDark ? Color(red: 0.565, green: 0.596, blue: 0.642) : Color(red: 0.455, green: 0.482, blue: 0.518)
    }

    // MARK: Input & Control Surfaces
    var inputSurface: Color {
        isDark ? Color.black.opacity(0.28) : Color.white
    }

    var switchTrackOff: Color {
        isDark ? Color.white.opacity(0.18) : Color.black.opacity(0.15)
    }

    var toastSurface: Color {
        isDark ? Color(red: 0.16, green: 0.18, blue: 0.21) : Color(red: 0.12, green: 0.13, blue: 0.15)
    }

    var claudeSpark: Color {
        isDark ? Color(red: 0.90, green: 0.56, blue: 0.42) : Color(red: 0.80, green: 0.43, blue: 0.28)
    }

    // MARK: Semantic Status & Mineral Warning Palette
    var safeGreen: Color {
        isDark ? Color(red: 0.220, green: 0.835, blue: 0.604) : Color(red: 0.067, green: 0.588, blue: 0.396)
    }

    /// Refined Mineral Amber for drift/interception warnings (warm, authoritative, easy on the eyes).
    var warnAmber: Color {
        isDark ? Color(red: 0.945, green: 0.725, blue: 0.305) : Color(red: 0.745, green: 0.465, blue: 0.075)
    }

    /// Refined Coral Crimson for critical region bans / breaches.
    var dangerRed: Color {
        isDark ? Color(red: 0.945, green: 0.440, blue: 0.445) : Color(red: 0.790, green: 0.215, blue: 0.245)
    }

    var titaniumAccent: Color {
        isDark ? Color(red: 0.320, green: 0.805, blue: 0.640) : Color(red: 0.110, green: 0.515, blue: 0.410)
    }

    var amberBannerBg: Color {
        isDark ? Color(red: 0.22, green: 0.175, blue: 0.095).opacity(0.68) : Color(red: 0.992, green: 0.968, blue: 0.918)
    }

    var amberBannerBorder: Color {
        warnAmber.opacity(isDark ? 0.38 : 0.28)
    }

    var dangerBannerBg: Color {
        isDark ? Color(red: 0.24, green: 0.11, blue: 0.12).opacity(0.68) : Color(red: 0.995, green: 0.945, blue: 0.945)
    }

    var dangerBannerBorder: Color {
        dangerRed.opacity(isDark ? 0.40 : 0.28)
    }

    // MARK: Profile Space Accent Colors
    func profileColor(_ token: String) -> Color {
        switch token.lowercased() {
        case "amber": return warnAmber
        case "indigo":
            return isDark ? Color(red: 0.49, green: 0.60, blue: 0.98) : Color(red: 0.31, green: 0.39, blue: 0.82)
        case "violet":
            return isDark ? Color(red: 0.70, green: 0.56, blue: 0.98) : Color(red: 0.49, green: 0.33, blue: 0.82)
        case "coral":
            return isDark ? Color(red: 0.95, green: 0.54, blue: 0.44) : Color(red: 0.82, green: 0.36, blue: 0.26)
        case "teal":
            return isDark ? Color(red: 0.25, green: 0.80, blue: 0.82) : Color(red: 0.07, green: 0.54, blue: 0.58)
        case "slate":
            return isDark ? Color(red: 0.66, green: 0.72, blue: 0.80) : Color(red: 0.36, green: 0.42, blue: 0.50)
        default:
            return safeGreen
        }
    }

    // MARK: Primary Machined Titanium CTA
    var primaryCTAGradient: LinearGradient {
        LinearGradient(
            colors: isDark
                ? [Color(red: 0.955, green: 0.958, blue: 0.946), Color(red: 0.875, green: 0.882, blue: 0.865)]
                : [Color(red: 0.184, green: 0.200, blue: 0.224), Color(red: 0.110, green: 0.122, blue: 0.141)],
            startPoint: .top,
            endPoint: .bottom
        )
    }

    var primaryCTAForeground: Color {
        isDark ? Color(red: 0.086, green: 0.098, blue: 0.114) : Color.white
    }

    var primaryCTABorder: Color {
        isDark ? Color.white.opacity(0.65) : Color.white.opacity(0.16)
    }

    var primaryCTAShadow: Color {
        isDark ? Color.black.opacity(0.32) : Color(red: 0.07, green: 0.09, blue: 0.12).opacity(0.22)
    }

    var jadePillFill: Color {
        safeGreen.opacity(isDark ? 0.16 : 0.105)
    }

    var jadePillBorder: Color {
        safeGreen.opacity(isDark ? 0.30 : 0.20)
    }

    // MARK: App Update & Shimmer Semantics
    var updateProgressStart: Color {
        isDark ? Color(red: 0.220, green: 0.596, blue: 1.0) : Color(red: 0.086, green: 0.486, blue: 0.996)
    }

    var updateProgressEnd: Color {
        isDark ? Color(red: 0.410, green: 0.755, blue: 1.0) : Color(red: 0.240, green: 0.625, blue: 1.0)
    }

    var updateProgressGlow: Color {
        isDark ? Color(red: 0.48, green: 0.80, blue: 1.0).opacity(0.62) : Color(red: 0.14, green: 0.56, blue: 1.0).opacity(0.42)
    }

    var updateRingTrack: Color {
        isDark ? Color.white.opacity(0.115) : Color.black.opacity(0.085)
    }

    var updateShimmerHighlight: Color {
        isDark ? Color.white.opacity(0.92) : Color.white.opacity(0.82)
    }

    func topAtmosphereGlow(isSafe: Bool) -> LinearGradient {
        let tint = isSafe ? safeGreen : warnAmber
        return LinearGradient(
            colors: [
                tint.opacity(isDark ? 0.125 : 0.085),
                tint.opacity(isDark ? 0.035 : 0.025),
                Color.clear
            ],
            startPoint: .top,
            endPoint: .bottom
        )
    }

    func warningAtmosphereGlow(critical: Bool) -> LinearGradient {
        let tint = critical ? dangerRed : warnAmber
        return LinearGradient(
            colors: [
                tint.opacity(isDark ? 0.19 : 0.12),
                tint.opacity(isDark ? 0.05 : 0.03),
                Color.clear
            ],
            startPoint: .top,
            endPoint: .bottom
        )
    }
}
