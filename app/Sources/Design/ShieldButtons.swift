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

/// Glass surface for a control: clear glass (neutral secondary), translucent semantic glass (tinted secondary),
/// or prominent ink glass (primary CTA).
struct ShieldLiquidGlass: ViewModifier {
    var tint: Color?
    var borderTint: Color? = nil
    var prominent: Bool = false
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
            content
                .background(
                    ZStack {
                        shape.fill(prominent ? (tint ?? palette.cardSurface) : palette.cardSurface)
                        if !prominent, let tint { shape.fill(tint) }
                    }
                )
                .overlay(shape.strokeBorder(borderTint?.opacity(0.48) ?? palette.cardBorder, lineWidth: 0.9))
                .opacity(enabled ? 1 : 0.45)
        } else if tint == nil, !prominent, !preferLayered, #available(macOS 26.0, *) {
            // Native clear glass only: tinted system glass washes a dark ink out to grey in inactive
            // windows (white label becomes unreadable), so prominent and semantic glass use the layered body.
            // A delicate porcelain veil and specular hairline keep clear buttons legible on flat modal wells.
            content
                .background(
                    shape.fill(
                        palette.isDark
                            ? Color.white.opacity(hovered ? 0.095 : 0.055)
                            : Color.white.opacity(hovered ? 0.88 : 0.74)
                    )
                )
                .glassEffect(Glass.regular.interactive(), in: shape)
                .overlay(
                    shape.strokeBorder(
                        LinearGradient(
                            colors: [
                                Color.white.opacity(palette.isDark ? 0.18 : 0.92),
                                palette.isDark ? Color.white.opacity(0.06) : Color.black.opacity(0.11)
                            ],
                            startPoint: .top,
                            endPoint: .bottom
                        ),
                        lineWidth: 0.85
                    )
                )
                .shadow(color: Color.black.opacity(palette.isDark ? 0.28 : 0.055), radius: hovered ? 6 : 2.5, y: hovered ? 2 : 1)
                .opacity(enabled ? 1 : 0.45)
        } else {
            layered(content)
        }
    }

    private func layered(_ content: Content) -> some View {
        let isProminent = prominent
        let glassBase = palette.isDark ? Color.white.opacity(0.065) : Color.white.opacity(0.80)
        let sheenTop = Color.white.opacity(isProminent ? (palette.isDark ? 0.36 : 0.22) : (palette.isDark ? 0.14 : 0.76))
        let rimTop: Color = {
            if isProminent { return Color.white.opacity(palette.isDark ? 0.48 : 0.34) }
            if let borderTint {
                return borderTint.opacity(hovered ? (palette.isDark ? 0.58 : 0.42) : (palette.isDark ? 0.38 : 0.28))
            }
            return Color.white.opacity(palette.isDark ? 0.28 : 0.95)
        }()
        let rimBottom: Color = {
            if isProminent { return palette.isDark ? Color.black.opacity(0.14) : Color.black.opacity(0.26) }
            if let borderTint {
                return borderTint.opacity(hovered ? (palette.isDark ? 0.46 : 0.52) : (palette.isDark ? 0.28 : 0.36))
            }
            return palette.isDark ? Color.white.opacity(0.06) : Color.black.opacity(0.10)
        }()
        let contactShadow: Color = {
            if isProminent { return Color.black.opacity(palette.isDark ? 0.34 : 0.22) }
            return Color.black.opacity(palette.isDark ? 0.28 : 0.06)
        }()
        let accentGlow: Color = {
            guard !isProminent, let borderTint else { return .clear }
            return borderTint.opacity(hovered ? (palette.isDark ? 0.22 : 0.16) : (palette.isDark ? 0.09 : 0.07))
        }()

        return content
            .background(
                ZStack {
                    if !isProminent {
                        shape.fill(.ultraThinMaterial)
                        shape.fill(glassBase)
                    }
                    if let tint {
                        shape.fill(tint)
                    }
                    shape.fill(LinearGradient(colors: [sheenTop, .clear], startPoint: .top, endPoint: .center))
                    if isProminent && !palette.isDark {
                        shape.fill(LinearGradient(colors: [.clear, Color.black.opacity(0.14)], startPoint: .center, endPoint: .bottom))
                    }
                    GeometryReader { geo in
                        if let p = pointer.value, hovered {
                            RadialGradient(
                                colors: [Color.white.opacity(isProminent ? 0.22 : 0.52), .clear],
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
                .brightness(hovered && enabled ? (palette.isDark ? 0.03 : 0.02) : 0)
            )
            .overlay(
                ZStack {
                    if !isProminent && borderTint != nil {
                        shape.inset(by: 0.8)
                            .strokeBorder(
                                LinearGradient(
                                    colors: [Color.white.opacity(palette.isDark ? 0.16 : 0.82), .clear],
                                    startPoint: .top,
                                    endPoint: .center
                                ),
                                lineWidth: 0.75
                            )
                    }
                    shape.strokeBorder(LinearGradient(colors: [rimTop, rimBottom], startPoint: .top, endPoint: .bottom), lineWidth: 0.95)
                }
            )
            .shadow(color: enabled ? contactShadow : .clear, radius: hovered ? 8 : 3.5, y: hovered ? 3 : 1.5)
            .shadow(color: enabled ? accentGlow : .clear, radius: hovered ? 9 : 4, y: hovered ? 3 : 1.5)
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
        borderTint: Color? = nil,
        prominent: Bool = false,
        preferLayered: Bool = false,
        hovered: Bool,
        enabled: Bool = true,
        radius: CGFloat = ShieldRadius.control,
        palette: ShieldPalette
    ) -> some View {
        modifier(ShieldLiquidGlass(
            tint: tint,
            borderTint: borderTint,
            prominent: prominent,
            preferLayered: preferLayered,
            hovered: hovered,
            enabled: enabled,
            radius: radius,
            palette: palette
        ))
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
            .shieldLiquidGlass(
                tint: palette.primaryCTATint,
                prominent: true,
                hovered: hover.value && isEnabled && !isLoading,
                enabled: isEnabled,
                palette: palette
            )
            .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous))
        }
        .buttonStyle(ShieldLiquidPressStyle())
        .onHover { h in withAnimation(reduceMotion ? nil : ShieldGlass.hoverSpring) { hover.value = h } }
        .disabled(isLoading || !isEnabled)
    }
}

/// BoardUI restrained secondary button: clear liquid glass at rest, luminous semantic glass on accent tones.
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
            case .info: return palette.titaniumAccent
            default: return palette.inkPrimary
            }
        }()
        let tint: Color? = {
            switch tone {
            case .danger where activeHover: return palette.dangerRed.opacity(palette.isDark ? 0.22 : 0.11)
            case .warn where activeHover: return palette.warnAmber.opacity(palette.isDark ? 0.22 : 0.12)
            case .good: return palette.safeGreen.opacity(activeHover ? (palette.isDark ? 0.24 : 0.16) : (palette.isDark ? 0.15 : 0.095))
            case .info: return palette.titaniumAccent.opacity(activeHover ? (palette.isDark ? 0.24 : 0.14) : (palette.isDark ? 0.14 : 0.085))
            default: return nil
            }
        }()
        let borderTint: Color? = {
            switch tone {
            case .danger where activeHover: return palette.dangerRed
            case .warn where activeHover: return palette.warnAmber
            case .good: return palette.safeGreen
            case .info: return palette.titaniumAccent
            default: return nil
            }
        }()
        let usesSemanticHoverTint = tone == .danger || tone == .warn || tone == .good || tone == .info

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
            .shieldLiquidGlass(
                tint: tint,
                borderTint: borderTint,
                preferLayered: usesSemanticHoverTint,
                hovered: activeHover,
                enabled: isEnabled,
                palette: palette
            )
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

// MARK: - Machined Segmented Control

struct ShieldSegmentItem<ID: Hashable>: Identifiable {
    let id: ID
    let title: String
    var icon: String? = nil
    var badge: String? = nil
    var badgeColor: Color? = nil
}

struct ShieldSegmentedControl<ID: Hashable>: View {
    let items: [ShieldSegmentItem<ID>]
    let selection: ID
    var fullWidth: Bool = true
    var height: CGFloat = 32
    var isEnabled: Bool = true
    let palette: ShieldPalette
    let onSelect: (ID) -> Void

    @Namespace private var pillNS
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    var body: some View {
        let trackShape = RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
        HStack(spacing: 3) {
            ForEach(items) { item in
                ShieldSegmentButton(
                    item: item,
                    active: item.id == selection,
                    fullWidth: fullWidth,
                    height: height,
                    isEnabled: isEnabled,
                    reduceTransparency: reduceTransparency,
                    palette: palette,
                    namespace: pillNS
                ) {
                    guard isEnabled else { return }
                    if item.id != selection {
                        ShieldHapticSound.play?(.softTap)
                    }
                    if reduceMotion {
                        onSelect(item.id)
                    } else {
                        withAnimation(ShieldMotion.snappySpring) {
                            onSelect(item.id)
                        }
                    }
                }
            }
        }
        .padding(3)
        .background(
            ZStack {
                trackShape.fill(palette.isDark ? palette.recessedTray : palette.recessedHover.opacity(0.72))
                if !reduceTransparency {
                    trackShape.fill(
                        LinearGradient(
                            colors: [Color.black.opacity(palette.isDark ? 0.28 : 0.065), .clear],
                            startPoint: .top,
                            endPoint: UnitPoint(x: 0.5, y: 0.45)
                        )
                    )
                }
            }
        )
        .overlay(trackShape.strokeBorder(palette.isDark ? palette.cardBorder : Color.black.opacity(0.09), lineWidth: 0.8))
        .opacity(isEnabled ? 1 : 0.58)
        .disabled(!isEnabled)
    }
}

private struct ShieldSegmentButton<ID: Hashable>: View {
    let item: ShieldSegmentItem<ID>
    let active: Bool
    let fullWidth: Bool
    let height: CGFloat
    let isEnabled: Bool
    let reduceTransparency: Bool
    let palette: ShieldPalette
    let namespace: Namespace.ID
    let action: () -> Void

    @StateObject private var hover = ShieldLocal(false)

    var body: some View {
        let hovered = hover.value && !active && isEnabled
        let fg: Color = active ? palette.inkPrimary : (hovered ? palette.inkPrimary.opacity(0.86) : palette.labelColor.opacity(0.86))
        let thumbRadius = max(ShieldRadius.small - 0.5, 7.5)
        let thumbShape = RoundedRectangle(cornerRadius: thumbRadius, style: .continuous)
        let fontSize: CGFloat = height >= 32 ? 12.5 : 12

        Button(action: action) {
            HStack(spacing: 5.5) {
                if let icon = item.icon {
                    Image(systemName: icon)
                        .font(.system(size: height >= 32 ? 12 : 11.5, weight: active ? .semibold : .medium))
                        .foregroundColor(active ? palette.titaniumAccent : fg)
                }
                Text(item.title)
                    .font(.system(size: fontSize, weight: active ? .semibold : .medium))
                    .lineLimit(1)
                if let badge = item.badge {
                    let bColor = item.badgeColor ?? palette.labelColor
                    Text(badge)
                        .font(.system(size: 11, weight: .bold, design: .monospaced))
                        .foregroundColor(bColor)
                        .padding(.horizontal, 5.5).padding(.vertical, 1)
                        .background(Capsule().fill(bColor.opacity(palette.isDark ? 0.18 : 0.12)))
                }
            }
            .foregroundColor(fg)
            .padding(.horizontal, fullWidth ? 8 : 11)
            .frame(maxWidth: fullWidth ? .infinity : nil)
            .frame(height: height)
            .background(
                ZStack {
                    if active {
                        ZStack {
                            thumbShape.fill(reduceTransparency ? palette.cardSurface : palette.activeSegmentFill)
                            if !reduceTransparency {
                                thumbShape.fill(
                                    LinearGradient(
                                        colors: [Color.white.opacity(palette.isDark ? 0.11 : 0.72), .clear],
                                        startPoint: .top,
                                        endPoint: .center
                                    )
                                )
                            }
                        }
                        .overlay(
                            thumbShape.strokeBorder(
                                LinearGradient(
                                    colors: [
                                        Color.white.opacity(palette.isDark ? 0.22 : 0.96),
                                        Color.black.opacity(palette.isDark ? 0.28 : 0.085)
                                    ],
                                    startPoint: .top,
                                    endPoint: .bottom
                                ),
                                lineWidth: 0.85
                            )
                        )
                        .shadow(color: Color.black.opacity(palette.isDark ? 0.36 : 0.08), radius: 1.5, y: 0.75)
                        .shadow(color: Color.black.opacity(palette.isDark ? 0.22 : 0.05), radius: 4.5, y: 2)
                        .matchedGeometryEffect(id: "shieldSegmentPill", in: namespace)
                    } else if hovered {
                        thumbShape.fill(palette.isDark ? Color.white.opacity(0.06) : Color.black.opacity(0.038))
                    }
                }
            )
            .contentShape(thumbShape)
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
