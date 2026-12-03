import SwiftUI

// MARK: - BoardUI Shared Primitives (SwiftUI-Only · Compiled into Claude Shield & Aegis)
// Keep strictly SwiftUI-only and macOS 13.0+ compatible.

enum ShieldTone {
    case good, warn, danger, info, neutral
}

/// Optional SwiftUI-only tactile sound hook (implemented in Claude Shield; stays nil in Aegis).
enum ShieldUISoundKind {
    case primaryTap, softTap, toggleOn, toggleOff
}

enum ShieldHapticSound {
    @MainActor static var play: ((ShieldUISoundKind) -> Void)?
}

extension ShieldPalette {
    func color(for tone: ShieldTone) -> Color {
        switch tone {
        case .good: return safeGreen
        case .warn: return warnAmber
        case .danger: return dangerRed
        case .info: return titaniumAccent
        case .neutral: return subtleLabelColor
        }
    }

    /// High-contrast text color placed directly on solid semantic fills (fixes dark-mode pastel contrast).
    func solidFillForeground(for tone: ShieldTone) -> Color {
        switch tone {
        case .neutral:
            return isDark ? inkPrimary : .white
        case .good, .warn, .danger, .info:
            return isDark ? primaryCTAForeground : .white
        }
    }
}

// MARK: - Card & Containers

struct ShieldCard<Content: View>: View {
    let palette: ShieldPalette
    var padding: CGFloat = 22
    var radius: CGFloat = ShieldRadius.card
    var tintBorder: Color? = nil
    @ViewBuilder let content: () -> Content

    var body: some View {
        content()
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: radius, style: .continuous).fill(palette.cardSurface))
            .overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(tintBorder.map { AnyShapeStyle($0) } ?? AnyShapeStyle(palette.cardBorder), lineWidth: 0.9))
            .shadow(color: palette.cardShadow, radius: 5, y: 1.5)
    }
}

// MARK: - Status Indicators, Chips & Badges

struct ShieldStatusLine: View {
    let tone: ShieldTone
    let text: String
    let palette: ShieldPalette

    var body: some View {
        HStack(spacing: 7) {
            Circle().fill(palette.color(for: tone)).frame(width: 7.5, height: 7.5).shadow(color: palette.color(for: tone).opacity(0.42), radius: 2.5)
            Text(text).font(ShieldType.body2Medium).foregroundColor(palette.labelColor).lineLimit(1)
        }
    }
}

struct ShieldChip: View {
    let text: String
    var icon: String? = nil
    var tone: ShieldTone = .neutral
    var bold: Bool = false
    let palette: ShieldPalette

    var body: some View {
        let color = palette.color(for: tone)
        HStack(spacing: 5) {
            if let icon { Image(systemName: icon).font(.system(size: 11, weight: .semibold)) }
            Text(text).font(ShieldType.captionSemibold).lineLimit(1)
        }
        .foregroundColor(bold ? palette.solidFillForeground(for: tone) : (tone == .neutral ? palette.labelColor : color))
        .padding(.horizontal, 10).frame(height: 25)
        .background(Capsule().fill(bold ? color : (tone == .neutral ? palette.recessedTray : color.opacity(palette.isDark ? 0.18 : 0.11))))
        .overlay(Capsule().strokeBorder(bold ? Color.clear : (tone == .neutral ? palette.cardBorder : color.opacity(palette.isDark ? 0.30 : 0.22)), lineWidth: 0.7))
    }
}

struct ShieldKbd: View {
    let text: String
    let palette: ShieldPalette

    var body: some View {
        Text(text)
            .font(.system(size: 11, weight: .semibold, design: .monospaced))
            .foregroundColor(palette.labelColor)
            .padding(.horizontal, 6.5).frame(height: 22)
            .background(RoundedRectangle(cornerRadius: 6, style: .continuous).fill(palette.recessedTray))
            .overlay(RoundedRectangle(cornerRadius: 6, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))
    }
}

// MARK: - Switches & Toggle Rows

enum ShieldSwitchSize {
    case regular, compact
    var trackWidth: CGFloat { self == .regular ? 44 : 34 }
    var trackHeight: CGFloat { self == .regular ? 25 : 20 }
    var thumbSize: CGFloat { self == .regular ? 21 : 16 }
}

struct ShieldSwitch: View {
    let isOn: Bool
    var size: ShieldSwitchSize = .regular
    let palette: ShieldPalette
    let action: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        Button {
            ShieldHapticSound.play?(isOn ? .toggleOff : .toggleOn)
            action()
        } label: {
            ZStack(alignment: isOn ? .trailing : .leading) {
                Capsule().fill(isOn ? palette.safeGreen : palette.switchTrackOff).frame(width: size.trackWidth, height: size.trackHeight)
                Circle().fill(Color.white).frame(width: size.thumbSize, height: size.thumbSize).shadow(color: Color.black.opacity(0.18), radius: 1.5, y: 0.8).padding(2)
            }
            .animation(reduceMotion ? nil : .easeOut(duration: ShieldMotion.toggle), value: isOn)
            .contentShape(Capsule())
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.03))
        .accessibilityLabel(isOn ? "已开启" : "已关闭")
    }
}

struct ShieldSwitchRow: View {
    let title: String
    let subtitle: String
    var badge: (text: String, tone: ShieldTone)? = nil
    let isOn: Bool
    var isLoading: Bool = false
    var compact: Bool = false
    let palette: ShieldPalette
    let action: () -> Void

    var body: some View {
        HStack(spacing: compact ? 10 : 14) {
            VStack(alignment: .leading, spacing: compact ? 2 : 3) {
                HStack(spacing: 8) {
                    Text(title).font(compact ? ShieldType.body2Semibold : ShieldType.bodyMedium).foregroundColor(palette.inkPrimary)
                    if let badge { ShieldChip(text: badge.text, tone: badge.tone, palette: palette) }
                }
                Text(subtitle)
                    .font(compact ? ShieldType.caption2Medium : ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
                    .lineSpacing(1.8)
            }
            Spacer(minLength: 10)
            if isLoading {
                ProgressView().controlSize(.small).frame(width: compact ? 34 : 44)
            } else {
                ShieldSwitch(isOn: isOn, size: compact ? .compact : .regular, palette: palette, action: action)
            }
        }
        .padding(.vertical, compact ? 10 : 13)
    }
}

// MARK: - Buttons

struct ShieldPrimaryButton: View {
    let title: String
    var icon: String? = nil
    var isLoading = false
    var isEnabled = true
    var fullWidth = false
    var height: CGFloat = 38
    let palette: ShieldPalette
    let action: () -> Void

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
            .background(
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .fill(palette.primaryCTAGradient)
                    .brightness(hover.value && isEnabled ? (palette.isDark ? -0.04 : 0.06) : 0)
                    .opacity(isEnabled ? 1 : 0.45)
            )
            .overlay(
                RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                    .strokeBorder(palette.primaryCTABorder, lineWidth: 0.75)
            )
            .shadow(color: isEnabled ? palette.primaryCTAShadow : .clear, radius: hover.value ? 6 : 3, y: 1.5)
            .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .disabled(isLoading || !isEnabled)
    }
}

/// BoardUI restrained secondary button: neutral surface at rest, semantic tint on hover.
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

    @StateObject private var hover = ShieldLocal(false)

    var body: some View {
        let isDanger = tone == .danger
        let isWarn = tone == .warn
        let isGood = tone == .good
        let fg: Color = isDanger ? (hover.value ? palette.dangerRed : palette.labelColor)
            : (isWarn ? (hover.value ? palette.warnAmber : palette.inkPrimary) : (isGood ? palette.safeGreen : palette.inkPrimary))
        let bg: Color = {
            if isDanger && hover.value { return palette.dangerRed.opacity(palette.isDark ? 0.16 : 0.08) }
            if isWarn && hover.value { return palette.warnAmber.opacity(palette.isDark ? 0.16 : 0.08) }
            if isGood { return palette.safeGreen.opacity(hover.value ? (palette.isDark ? 0.22 : 0.14) : (palette.isDark ? 0.14 : 0.08)) }
            if hover.value { return palette.isDark ? palette.recessedHover : palette.recessedTray }
            return palette.isDark ? palette.recessedTray : palette.cardSurface
        }()
        let border: Color = {
            if isDanger && hover.value { return palette.dangerRed.opacity(0.36) }
            if isWarn && hover.value { return palette.warnAmber.opacity(0.36) }
            if isGood { return palette.safeGreen.opacity(hover.value ? 0.52 : 0.34) }
            return hover.value ? palette.borderHover : palette.cardBorder
        }()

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
            .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(bg))
            .overlay(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).strokeBorder(border, lineWidth: 0.85))
            .shadow(color: palette.isDark ? .clear : palette.cardShadow, radius: 2, y: 1)
            .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .disabled(isLoading || !isEnabled)
    }
}

/// Quiet BoardUI ghost button for low-emphasis or destructive actions.
struct ShieldGhostButton: View {
    let title: String
    var icon: String? = nil
    var tone: ShieldTone = .neutral
    var isEnabled = true
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = ShieldLocal(false)

    var body: some View {
        let fg: Color = {
            switch tone {
            case .danger: return hover.value ? palette.dangerRed : palette.subtleLabelColor
            case .warn: return hover.value ? palette.warnAmber : palette.labelColor
            default: return hover.value ? palette.inkPrimary : palette.labelColor
            }
        }()
        let bg: Color = {
            guard hover.value else { return .clear }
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
            .frame(height: 34)
            .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(bg))
            .contentShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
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

// MARK: - Text Field & Segmented Control

struct ShieldTextField: View {
    let placeholder: String
    @Binding var text: String
    var isMonospaced: Bool = true
    var height: CGFloat = 38
    let palette: ShieldPalette
    @FocusState private var isFocused: Bool

    var body: some View {
        TextField(placeholder, text: $text)
            .textFieldStyle(.plain)
            .focused($isFocused)
            .font(.system(size: 13.5, weight: .medium, design: isMonospaced ? .monospaced : .default))
            .foregroundColor(palette.inkPrimary)
            .padding(.horizontal, 12).frame(height: height)
            .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(palette.inputSurface))
            .overlay(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).strokeBorder(isFocused ? palette.titaniumAccent.opacity(0.85) : palette.cardBorder, lineWidth: isFocused ? 1.5 : 0.9))
            .shadow(color: isFocused ? palette.titaniumAccent.opacity(0.14) : .clear, radius: 4, y: 0)
            .animation(.easeOut(duration: 0.14), value: isFocused)
    }
}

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
    let palette: ShieldPalette
    let onSelect: (ID) -> Void

    @Namespace private var pillNS
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        HStack(spacing: 3) {
            ForEach(items) { item in
                ShieldSegmentButton(
                    item: item,
                    active: item.id == selection,
                    fullWidth: fullWidth,
                    height: height,
                    palette: palette,
                    namespace: pillNS
                ) {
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
        .background(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).fill(palette.recessedTray))
        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.7))
    }
}

private struct ShieldSegmentButton<ID: Hashable>: View {
    let item: ShieldSegmentItem<ID>
    let active: Bool
    let fullWidth: Bool
    let height: CGFloat
    let palette: ShieldPalette
    let namespace: Namespace.ID
    let action: () -> Void

    @StateObject private var hover = ShieldLocal(false)

    var body: some View {
        let hovered = hover.value && !active
        let fg: Color = active ? palette.inkPrimary : palette.labelColor.opacity(hovered ? 1.0 : 0.88)
        Button(action: action) {
            HStack(spacing: 5) {
                if let icon = item.icon {
                    Image(systemName: icon).font(.system(size: 11.5, weight: active ? .semibold : .medium)).foregroundColor(active ? palette.titaniumAccent : fg)
                }
                Text(item.title).font(.system(size: 12, weight: active ? .semibold : .medium)).lineLimit(1)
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
            .padding(.horizontal, fullWidth ? 8 : 11).frame(maxWidth: fullWidth ? .infinity : nil).frame(height: height)
            .background(
                ZStack {
                    if active {
                        RoundedRectangle(cornerRadius: ShieldRadius.small, style: .continuous)
                            .fill(palette.activeSegmentFill)
                            .overlay(RoundedRectangle(cornerRadius: ShieldRadius.small, style: .continuous).strokeBorder(palette.cardSpecularBorder, lineWidth: 0.7))
                            .shadow(color: palette.cardShadow, radius: 3, y: 1)
                            .matchedGeometryEffect(id: "shieldSegmentPill", in: namespace)
                    } else if hovered {
                        RoundedRectangle(cornerRadius: ShieldRadius.small, style: .continuous)
                            .fill(palette.isDark ? Color.white.opacity(0.055) : Color.black.opacity(0.035))
                    }
                }
            )
            .contentShape(RoundedRectangle(cornerRadius: ShieldRadius.small, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}

// MARK: - Toasts, Meters, Skeletons & Empty States

struct ShieldToastBanner: View {
    let message: String
    var tone: ShieldTone = .good
    let palette: ShieldPalette
    var onDismiss: (() -> Void)? = nil

    var body: some View {
        let dot = palette.color(for: tone)
        HStack(spacing: 9) {
            Circle().fill(dot).frame(width: 8, height: 8).shadow(color: dot.opacity(0.55), radius: 3)
            Text(message).font(ShieldType.body2Medium).foregroundColor(palette.isDark ? palette.inkPrimary : .white).lineLimit(2)
            if let onDismiss {
                Button(action: onDismiss) {
                    Image(systemName: "xmark").font(.system(size: 10, weight: .bold))
                        .foregroundColor((palette.isDark ? palette.inkPrimary : Color.white).opacity(0.65))
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 10)
        .background(Capsule().fill(palette.toastSurface))
        .overlay(Capsule().strokeBorder(Color.white.opacity(palette.isDark ? 0.14 : 0.10), lineWidth: 0.8))
        .shadow(color: Color.black.opacity(palette.isDark ? 0.45 : 0.22), radius: 14, y: 6)
    }
}

struct ShieldMeterBar: View {
    let value: Double
    let tint: Color
    let palette: ShieldPalette
    var height: CGFloat = 7
    var trailingTint: Color? = nil
    var shimmer: Bool = false
    var indeterminate: Bool = false
    var glowLeadingEdge: Bool = false
    var isActive: Bool = true
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var clampedValue: Double { max(0, min(1, value)) }
    private var animates: Bool { isActive && !reduceMotion && (shimmer || indeterminate) }

    private var fillGradient: LinearGradient {
        LinearGradient(colors: [tint, trailingTint ?? tint], startPoint: .leading, endPoint: .trailing)
    }

    var body: some View {
        GeometryReader { geo in
            let totalWidth = max(height, geo.size.width)
            let fillWidth = max(height, totalWidth * CGFloat(clampedValue))
            ZStack(alignment: .leading) {
                Capsule().fill(palette.recessedTray)
                if indeterminate {
                    indeterminateTrack(totalWidth: totalWidth)
                } else {
                    determinateTrack(fillWidth: fillWidth)
                }
            }
        }
        .frame(height: height)
    }

    @ViewBuilder
    private func determinateTrack(fillWidth: CGFloat) -> some View {
        ZStack(alignment: .trailing) {
            Capsule()
                .fill(fillGradient)
                .overlay(
                    Group {
                        if shimmer && animates {
                            TimelineView(.animation(minimumInterval: 1.0 / 60.0)) { tl in
                                Canvas { ctx, size in
                                    let phase = (tl.date.timeIntervalSinceReferenceDate / 1.55).truncatingRemainder(dividingBy: 1.0)
                                    let ribbonW = max(28, size.width * 0.34)
                                    let cx = -ribbonW * 0.7 + CGFloat(phase) * (size.width + ribbonW * 1.4)
                                    var g = ctx
                                    g.translateBy(x: cx, y: size.height * 0.5)
                                    g.rotate(by: .degrees(20))
                                    let rect = CGRect(x: -ribbonW * 0.5, y: -size.height * 1.8, width: ribbonW, height: size.height * 3.6)
                                    g.fill(
                                        Path(rect),
                                        with: .linearGradient(
                                            Gradient(stops: [
                                                .init(color: .clear, location: 0.0),
                                                .init(color: palette.updateShimmerHighlight.opacity(palette.isDark ? 0.42 : 0.52), location: 0.5),
                                                .init(color: .clear, location: 1.0)
                                            ]),
                                            startPoint: CGPoint(x: rect.minX, y: 0),
                                            endPoint: CGPoint(x: rect.maxX, y: 0)
                                        )
                                    )
                                }
                            }
                            .allowsHitTesting(false)
                        }
                    }
                    .clipShape(Capsule())
                )

            if glowLeadingEdge && clampedValue > 0.02 {
                Circle()
                    .fill(palette.updateShimmerHighlight.opacity(palette.isDark ? 0.75 : 0.85))
                    .frame(width: max(4, height * 0.72), height: max(4, height * 0.72))
                    .blur(radius: 1.4)
                    .padding(.trailing, max(1, height * 0.16))
                    .shadow(color: palette.updateProgressGlow, radius: height * 0.9)
                    .allowsHitTesting(false)
            }
        }
        .frame(width: fillWidth, height: height)
        .shadow(color: glowLeadingEdge ? palette.updateProgressGlow.opacity(0.42) : .clear, radius: glowLeadingEdge ? 5 : 0)
        .animation(reduceMotion ? nil : ShieldMotion.decelEase, value: clampedValue)
    }

    @ViewBuilder
    private func indeterminateTrack(totalWidth: CGFloat) -> some View {
        let segWidth = max(height * 3, totalWidth * 0.36)
        if animates {
            TimelineView(.animation(minimumInterval: 1.0 / 60.0)) { tl in
                let raw = (tl.date.timeIntervalSinceReferenceDate / 1.5).truncatingRemainder(dividingBy: 2.0)
                let pingPong = raw <= 1.0 ? raw : (2.0 - raw)
                let eased = 0.5 - 0.5 * cos(pingPong * .pi)
                Capsule()
                    .fill(fillGradient)
                    .frame(width: segWidth, height: height)
                    .shadow(color: glowLeadingEdge ? palette.updateProgressGlow.opacity(0.5) : .clear, radius: 4)
                    .offset(x: CGFloat(eased) * max(0, totalWidth - segWidth))
            }
            .clipShape(Capsule())
        } else {
            Capsule()
                .fill(fillGradient.opacity(0.75))
                .frame(width: segWidth, height: height)
                .offset(x: (totalWidth - segWidth) * 0.5)
                .clipShape(Capsule())
        }
    }
}

// MARK: - Orbital Spinner & Shimmer Text (TimelineView-Driven, Zero Idle CPU)

enum ShieldOrbitalState: Equatable { case running, verifying, complete, failed }

struct ShieldOrbitalSpinner: View {
    var size: CGFloat = 56
    var state: ShieldOrbitalState = .running
    var isActive: Bool = true
    let palette: ShieldPalette
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var animates: Bool { isActive && !reduceMotion && (state == .running || state == .verifying) }

    var body: some View {
        Group {
            if animates {
                TimelineView(.animation(minimumInterval: 1.0 / 60.0)) { tl in canvas(t: tl.date.timeIntervalSinceReferenceDate) }
            } else {
                canvas(t: 0)
            }
        }
        .frame(width: size, height: size)
        .allowsHitTesting(false)
    }

    private func canvas(t: Double) -> some View {
        Canvas { ctx, sz in
            let c = CGPoint(x: sz.width * 0.5, y: sz.height * 0.5)
            let lineW = max(1.8, sz.width * 0.044)
            let radius = (min(sz.width, sz.height) - lineW) * 0.5 - 2
            let ringRect = CGRect(x: c.x - radius, y: c.y - radius, width: radius * 2, height: radius * 2)
            let breath = animates ? (0.5 + 0.5 * sin(t * (state == .verifying ? 4.2 : 2.5))) : 0.65
            let accent: Color = state == .running ? palette.inkPrimary : (state == .failed ? palette.warnAmber : palette.safeGreen)

            let haloR = radius * (1.28 + 0.08 * CGFloat(breath))
            ctx.fill(
                Path(ellipseIn: CGRect(x: c.x - haloR, y: c.y - haloR, width: haloR * 2, height: haloR * 2)),
                with: .radialGradient(Gradient(colors: [accent.opacity((palette.isDark ? 0.14 : 0.075) * breath), .clear]), center: c, startRadius: radius * 0.15, endRadius: haloR)
            )
            ctx.stroke(Path(ellipseIn: ringRect), with: .color(palette.updateRingTrack), lineWidth: lineW)

            if state == .complete || state == .failed {
                ctx.stroke(Path(ellipseIn: ringRect), with: .color(accent.opacity(0.88)), lineWidth: lineW)
            } else {
                let angleRad = animates ? (t * (state == .verifying ? 4.4 : 2.95)).truncatingRemainder(dividingBy: .pi * 2) : -Double.pi * 0.48
                let sweep: Double = state == .verifying ? 0.68 : 0.54
                let steps = 28
                for i in 0..<steps {
                    let a0 = angleRad - (1.0 - Double(i) / Double(steps)) * sweep * .pi * 2
                    let a1 = angleRad - (1.0 - Double(i + 1) / Double(steps)) * sweep * .pi * 2
                    var seg = Path()
                    seg.addArc(center: c, radius: radius, startAngle: .radians(a0), endAngle: .radians(a1), clockwise: false)
                    ctx.stroke(seg, with: .color(accent.opacity(pow(Double(i + 1) / Double(steps), 1.55))), style: StrokeStyle(lineWidth: lineW, lineCap: i == steps - 1 ? .round : .butt))
                }
                let head = CGPoint(x: c.x + CGFloat(cos(angleRad)) * radius, y: c.y + CGFloat(sin(angleRad)) * radius)
                let dotR = lineW * 0.52
                ctx.fill(Path(ellipseIn: CGRect(x: head.x - dotR, y: head.y - dotR, width: dotR * 2, height: dotR * 2)), with: .color(palette.updateShimmerHighlight.opacity(palette.isDark ? 0.45 : 0.25)))
            }

            let coreR = sz.width * 0.145 * (animates ? (0.94 + 0.10 * CGFloat(breath)) : 1.0)
            ctx.fill(Path(ellipseIn: CGRect(x: c.x - coreR, y: c.y - coreR, width: coreR * 2, height: coreR * 2)), with: .color(accent))
        }
    }
}

struct ShieldShimmerText: View {
    let text: String
    var font: Font = .system(size: 20, weight: .semibold, design: .rounded)
    var isActive: Bool = true
    var period: Double = 2.2
    let palette: ShieldPalette
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var baseTint: Color { palette.isDark ? Color.white.opacity(0.44) : Color(red: 0.56, green: 0.58, blue: 0.62) }

    var body: some View {
        let baseText = Text(text).font(font)
        if isActive && !reduceMotion {
            TimelineView(.animation(minimumInterval: 1.0 / 60.0)) { tl in
                let phase = (tl.date.timeIntervalSinceReferenceDate / period).truncatingRemainder(dividingBy: 1.0)
                let center = -0.22 + phase * 1.44
                let s0 = max(0, min(1, center - 0.20))
                let s1 = max(s0, min(1, center))
                let s2 = max(s1, min(1, center + 0.20))
                baseText.foregroundColor(.clear).overlay(
                    LinearGradient(
                        gradient: Gradient(stops: [
                            .init(color: baseTint, location: 0.0),
                            .init(color: baseTint, location: s0),
                            .init(color: palette.inkPrimary, location: s1),
                            .init(color: baseTint, location: s2),
                            .init(color: baseTint, location: 1.0)
                        ]),
                        startPoint: .leading,
                        endPoint: .trailing
                    )
                    .mask(baseText)
                )
            }
        } else {
            baseText.foregroundColor(palette.inkPrimary)
        }
    }
}

/// BoardUI skeleton placeholder (visibility-gated animation, zero idle CPU when hidden).
struct ShieldSkeleton: View {
    var height: CGFloat = 14
    var radius: CGFloat = 6
    let palette: ShieldPalette

    @StateObject private var bright = ShieldLocal(false)
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private func stop() {
        guard bright.value else { return }
        var tx = Transaction()
        tx.disablesAnimations = true
        withTransaction(tx) { bright.value = false }
    }

    var body: some View {
        RoundedRectangle(cornerRadius: radius, style: .continuous)
            .fill(palette.recessedTray)
            .opacity(bright.value ? 0.92 : 0.48)
            .frame(height: height)
            .animation(
                !reduceMotion && bright.value ? .easeInOut(duration: 1.1).repeatForever(autoreverses: true) : nil,
                value: bright.value
            )
            .task {
                guard !reduceMotion else { return }
                try? await Task.sleep(nanoseconds: 50_000_000)
                guard !Task.isCancelled else { return }
                bright.value = true
            }
            .onDisappear { stop() }
    }
}

struct ShieldEmptyState: View {
    let icon: String
    let title: String
    let detail: String
    var actionTitle: String? = nil
    let palette: ShieldPalette
    var onAction: (() -> Void)? = nil

    var body: some View {
        VStack(spacing: 12) {
            ZStack {
                Circle().fill(palette.recessedTray).frame(width: 48, height: 48)
                Image(systemName: icon).font(.system(size: 20, weight: .semibold)).foregroundColor(palette.titaniumAccent)
            }
            Text(title).font(ShieldType.headline).foregroundColor(palette.inkPrimary)
            Text(detail).font(ShieldType.body2Regular).foregroundColor(palette.labelColor).multilineTextAlignment(.center).frame(maxWidth: 360)
            if let actionTitle, let onAction {
                ShieldSecondaryButton(title: actionTitle, icon: "plus", palette: palette, action: onAction).padding(.top, 4)
            }
        }
        .frame(maxWidth: .infinity).padding(.vertical, 32).padding(.horizontal, 20)
    }
}
