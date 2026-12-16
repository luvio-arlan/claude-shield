import SwiftUI

// MARK: - BoardUI Buttons & Liquid Glass (SwiftUI-Only · Compiled into Claude Shield & Aegis)
// Spec: docs/DESIGN_SYSTEM.md · 液态玻璃按钮. Clear glass (secondary) is Apple's native Liquid Glass
// on macOS 26+ (`glassEffect(.interactive())`); prominent glass (primary) and macOS 13–25 use the
// layered recipe (ink body, specular sheen, pointer-following light, gradient rim) so the label stays
// legible in inactive windows. Both honour Reduce Transparency / Reduce Motion.

/// Liquid glass press: a short springy squeeze with a touch of light, never an opacity fade.
struct ShieldLiquidPressStyle: ButtonStyle {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed && !reduceMotion ? ShieldGlass.pressScale : 1)
            .brightness(configuration.isPressed ? 0.035 : 0)
            .animation(reduceMotion ? nil : ShieldGlass.pressSpring, value: configuration.isPressed)
    }
}

enum ShieldGlass {
    static let pressScale: CGFloat = 0.972
    static let pressSpring = Animation.interactiveSpring(response: 0.26, dampingFraction: 0.72)
    static let hoverSpring = Animation.spring(response: 0.32, dampingFraction: 0.86)
    /// Pointer light follows the cursor; a slightly softer spring keeps it fluid without lag.
    static let pointerSpring = Animation.interactiveSpring(response: 0.20, dampingFraction: 0.86)
}

/// Glass surface for a control. `tint == nil` is clear glass (secondary); a tint is prominent glass (primary).
struct ShieldLiquidGlass: ViewModifier {
    var tint: Color?
    var preferLayered: Bool = false
    var hovered: Bool
    var enabled: Bool = true
    var radius: CGFloat = ShieldRadius.control
    let palette: ShieldPalette

    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    // ShieldLocal: the CommandLineTools toolchain ships no SwiftUI macro plugin for property wrappers.
    @StateObject private var pointer = ShieldLocal<CGPoint?>(nil)

    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: radius, style: .continuous) }

    func body(content: Content) -> some View {
        if reduceTransparency {
            content.background(shape.fill(tint ?? palette.cardSurface))
                .overlay(shape.strokeBorder(palette.cardBorder, lineWidth: 0.8))
                .opacity(enabled ? 1 : 0.45)
        } else if tint == nil, !preferLayered, #available(macOS 26.0, *) {
            // Native clear glass only: tinted system glass washes a dark ink out to grey in inactive
            // windows (white label becomes unreadable), so prominent glass always uses the layered body.
            content
                .glassEffect(Glass.regular.interactive(), in: shape)
                .opacity(enabled ? 1 : 0.45)
        } else {
            layered(content)
        }
    }

    private func layered(_ content: Content) -> some View {
        let isProminent = tint != nil
        let body = tint ?? (palette.isDark ? Color.white.opacity(0.07) : Color.white.opacity(0.62))
        let sheenTop = Color.white.opacity(isProminent ? (palette.isDark ? 0.30 : 0.20) : (palette.isDark ? 0.12 : 0.70))
        let rimTop = Color.white.opacity(palette.isDark ? 0.34 : (isProminent ? 0.30 : 0.95))
        let rimBottom = palette.isDark ? Color.white.opacity(0.05) : Color.black.opacity(isProminent ? 0.18 : 0.08)
        let shadow = (tint ?? Color.black).opacity(palette.isDark ? 0.34 : (isProminent ? 0.26 : 0.08))

        return content
            .background(
                ZStack {
                    if !isProminent { shape.fill(.ultraThinMaterial) }
                    shape.fill(body)
                    shape.fill(LinearGradient(colors: [sheenTop, .clear], startPoint: .top, endPoint: .center))
                    GeometryReader { geo in
                        if let p = pointer.value, hovered {
                            RadialGradient(
                                colors: [Color.white.opacity(isProminent ? 0.22 : 0.55), .clear],
                                center: UnitPoint(x: p.x / max(geo.size.width, 1), y: p.y / max(geo.size.height, 1)),
                                startRadius: 0,
                                endRadius: max(geo.size.width, geo.size.height) * 0.55
                            )
                            .clipShape(shape)
                            .blendMode(.plusLighter)
                            .transition(.opacity)
                        }
                    }
                }
                .brightness(hovered && enabled ? (palette.isDark ? 0.03 : 0.025) : 0)
            )
            .overlay(shape.strokeBorder(LinearGradient(colors: [rimTop, rimBottom], startPoint: .top, endPoint: .bottom), lineWidth: 0.9))
            .shadow(color: enabled ? shadow : .clear, radius: hovered ? 9 : 4, y: hovered ? 3.5 : 1.5)
            .opacity(enabled ? 1 : 0.45)
            .onContinuousHover { phase in
                guard enabled && !reduceMotion else {
                    if pointer.value != nil { pointer.value = nil }
                    return
                }
                switch phase {
                case .active(let location):
                    if let prev = pointer.value, hypot(location.x - prev.x, location.y - prev.y) < 2.0 { return }
                    withAnimation(ShieldGlass.pointerSpring) { pointer.value = location }
                case .ended:
                    withAnimation(ShieldGlass.hoverSpring) { pointer.value = nil }
                }
            }
    }
}

extension View {
    func shieldLiquidGlass(
        tint: Color? = nil,
        preferLayered: Bool = false,
        hovered: Bool,
        enabled: Bool = true,
        radius: CGFloat = ShieldRadius.control,
        palette: ShieldPalette
    ) -> some View {
        modifier(ShieldLiquidGlass(tint: tint, preferLayered: preferLayered, hovered: hovered, enabled: enabled, radius: radius, palette: palette))
    }
}

// MARK: - Buttons

/// Primary call to action: prominent liquid glass tinted with the machined-titanium CTA ink.
struct ShieldPrimaryButton: View {
    let title: String
    var icon: String? = nil
    var isLoading = false
    var isEnabled = true
    var fullWidth = false
    var height: CGFloat = 38
    let palette: ShieldPalette
    let action: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var hover = ShieldLocal(false)

    var body: some View {
        Button {
            ShieldHapticSound.play?(.primaryTap)
            action()
        } label: {
            HStack(spacing: 7) {
                if isLoading {
                    ProgressView()
                        .controlSize(.small)
                        .colorScheme(palette.isDark ? .light : .dark)
                        .scaleEffect(0.75)
                        .frame(width: 14, height: 14)
                } else if let icon {
                    Image(systemName: icon).font(.system(size: 12.5, weight: .semibold))
                }
                Text(title).font(ShieldType.bodyMedium).lineLimit(1)
            }
            .foregroundColor(palette.primaryCTAForeground)
            .padding(.horizontal, 18)
            .frame(maxWidth: fullWidth ? .infinity : nil)
            .frame(height: height)
            .shieldLiquidGlass(tint: palette.primaryCTATint, hovered: hover.value && isEnabled && !isLoading, enabled: isEnabled, palette: palette)
            .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous))
        }
        .buttonStyle(ShieldLiquidPressStyle())
        .onHover { h in withAnimation(reduceMotion ? nil : ShieldGlass.hoverSpring) { hover.value = h } }
        .disabled(isLoading || !isEnabled)
    }
}

/// BoardUI restrained secondary button: clear liquid glass at rest, semantic tint on hover.
struct ShieldSecondaryButton: View {
    let title: String
    var icon: String? = nil
    var tone: ShieldTone = .neutral
    var isLoading = false
    var fullWidth = false
    var isEnabled = true
    var height: CGFloat = 36
    let palette: ShieldPalette
    let action: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var hover = ShieldLocal(false)

    var body: some View {
        let activeHover = hover.value && isEnabled && !isLoading
        let fg: Color = {
            switch tone {
            case .danger: return activeHover ? palette.dangerRed : palette.labelColor
            case .warn: return activeHover ? palette.warnAmber : palette.inkPrimary
            case .good: return palette.safeGreen
            default: return palette.inkPrimary
            }
        }()
        let tint: Color? = {
            switch tone {
            case .danger where activeHover: return palette.dangerRed.opacity(palette.isDark ? 0.22 : 0.12)
            case .warn where activeHover: return palette.warnAmber.opacity(palette.isDark ? 0.22 : 0.12)
            case .good: return palette.safeGreen.opacity(activeHover ? (palette.isDark ? 0.26 : 0.16) : (palette.isDark ? 0.16 : 0.10))
            default: return nil
            }
        }()
        let usesSemanticHoverTint = tone == .danger || tone == .warn || tone == .good

        Button {
            ShieldHapticSound.play?(.softTap)
            action()
        } label: {
            HStack(spacing: 6) {
                if isLoading {
                    ProgressView().controlSize(.mini).scaleEffect(0.8).frame(width: 13, height: 13)
                } else if let icon {
                    Image(systemName: icon).font(.system(size: 12, weight: .semibold))
                }
                Text(title).font(ShieldType.body2Semibold).lineLimit(1)
            }
            .foregroundColor(fg.opacity(isEnabled ? 1 : 0.45))
            .padding(.horizontal, 14).frame(maxWidth: fullWidth ? .infinity : nil).frame(height: height)
            .shieldLiquidGlass(tint: tint, preferLayered: usesSemanticHoverTint, hovered: activeHover, enabled: isEnabled, palette: palette)
            .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous))
        }
        .buttonStyle(ShieldLiquidPressStyle())
        .onHover { h in withAnimation(reduceMotion ? nil : ShieldGlass.hoverSpring) { hover.value = h } }
        .disabled(isLoading || !isEnabled)
    }
}

/// Quiet BoardUI ghost button for low-emphasis or destructive actions.
struct ShieldGhostButton: View {
    let title: String
    var icon: String? = nil
    var tone: ShieldTone = .neutral
    var isEnabled = true
    var height: CGFloat = 34
    let palette: ShieldPalette
    let action: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var hover = ShieldLocal(false)

    var body: some View {
        let activeHover = hover.value && isEnabled
        let fg: Color = {
            switch tone {
            case .danger: return activeHover ? palette.dangerRed : palette.labelColor
            case .warn: return activeHover ? palette.warnAmber : palette.labelColor
            default: return activeHover ? palette.inkPrimary : palette.labelColor
            }
        }()
        let bg: Color = {
            guard activeHover else { return .clear }
            switch tone {
            case .danger: return palette.dangerRed.opacity(palette.isDark ? 0.14 : 0.08)
            case .warn: return palette.warnAmber.opacity(palette.isDark ? 0.14 : 0.08)
            default: return palette.recessedTray
            }
        }()

        Button(action: action) {
            HStack(spacing: 5.5) {
                if let icon { Image(systemName: icon).font(.system(size: 12, weight: .medium)) }
                Text(title).font(ShieldType.body2Medium).lineLimit(1)
            }
            .foregroundColor(fg.opacity(isEnabled ? 1 : 0.45))
            .padding(.horizontal, 11)
            .frame(height: height)
            .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(bg))
            .contentShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(reduceMotion ? nil : ShieldMotion.hoverEase) { hover.value = h } }
        .disabled(!isEnabled)
    }
}

struct ShieldCloseButton: View {
    var size: CGFloat = 26
    var helpText: String = "关闭"
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = ShieldLocal(false)

    var body: some View {
        Button {
            ShieldHapticSound.play?(.softTap)
            action()
        } label: {
            Image(systemName: "xmark")
                .font(.system(size: max(10, size * 0.40), weight: .semibold))
                .foregroundColor(hover.value ? palette.inkPrimary : palette.subtleLabelColor)
                .frame(width: size, height: size)
                .background(Circle().fill(hover.value ? palette.recessedHover : palette.recessedTray))
                .contentShape(Circle())
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .help(helpText)
    }
}
