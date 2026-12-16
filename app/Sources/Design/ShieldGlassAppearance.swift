import Cocoa
import Combine
import SwiftUI

enum ShieldGlassPreset: String, CaseIterable, Identifiable {
    case classic = "经典瓷白"
    case frosted = "柔雾磨砂"
    case standard = "标准玻璃"
    case clear = "极致通透"

    var id: String { rawValue }

    var transparency: Double {
        switch self {
        case .classic: return 0.0
        case .frosted: return 0.38
        case .standard: return 0.65
        case .clear: return 0.88
        }
    }
}

@MainActor
final class ShieldGlassAppearance: ObservableObject {
    static let shared = ShieldGlassAppearance()
    private static let defaultsKey = "shieldLiquidGlassTransparency"
    static let defaultTransparency: Double = ShieldGlassPreset.standard.transparency

    private var saveWorkItem: DispatchWorkItem?

    @Published var transparency: Double {
        didSet {
            let quantized = (min(1.0, max(0.0, transparency)) * 100.0).rounded() / 100.0
            if abs(quantized - transparency) > 0.0001 {
                transparency = quantized
                return
            }
            if abs(quantized - oldValue) < 0.0001 { return }
            schedulePersist(quantized)
        }
    }

    private init() {
        if UserDefaults.standard.object(forKey: Self.defaultsKey) != nil {
            let raw = UserDefaults.standard.double(forKey: Self.defaultsKey)
            self.transparency = (min(1.0, max(0.0, raw)) * 100.0).rounded() / 100.0
        } else {
            self.transparency = Self.defaultTransparency
        }
    }

    private func schedulePersist(_ value: Double) {
        saveWorkItem?.cancel()
        let work = DispatchWorkItem {
            UserDefaults.standard.set(value, forKey: Self.defaultsKey)
        }
        saveWorkItem = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25, execute: work)
    }

    func commitPersistence() {
        saveWorkItem?.cancel()
        saveWorkItem = nil
        UserDefaults.standard.set(transparency, forKey: Self.defaultsKey)
    }

    func applyPreset(_ preset: ShieldGlassPreset) {
        transparency = preset.transparency
        commitPersistence()
    }

    var percent: Int {
        Int((transparency * 100).rounded())
    }

    var matchedPreset: ShieldGlassPreset? {
        ShieldGlassPreset.allCases.first { abs($0.transparency - transparency) < 0.03 }
    }

    var badgeLabel: String {
        matchedPreset?.rawValue ?? "自定义 \(percent)%"
    }

    func effectiveTransparency(reduceTransparency: Bool) -> Double {
        reduceTransparency ? 0.0 : transparency
    }

    func palette(isDark: Bool, reduceTransparency: Bool) -> ShieldPalette {
        ShieldPalette(isDark: isDark, glassTransparency: effectiveTransparency(reduceTransparency: reduceTransparency))
    }
}

enum ShieldGlassSurfaceRole {
    case popover
    case hover
    case dialog
    case hud
    case sidebar
    case consoleCanvas
}

/// Shared backdrop for macOS 26+ native Liquid Glass and macOS 13–25 layered fallback.
/// Inside NSPopover on macOS 26+, the popover itself already draws Apple's Liquid Glass chrome,
/// so we never cover it with an extra NSVisualEffectView.
struct ShieldGlassSurfaceBackground: View {
    let role: ShieldGlassSurfaceRole
    let palette: ShieldPalette
    var usesNativePanelGlass: Bool = false
    var accentGlow: LinearGradient? = nil
    var glowHeight: CGFloat = 112

    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    private var isNativePopoverGlass: Bool {
        guard !reduceTransparency, !ShieldSnapshot.isRendering else { return false }
        if #available(macOS 26.0, *) {
            return role == .popover
        }
        return false
    }

    var body: some View {
        ZStack(alignment: .top) {
            baseLayer

            if let accentGlow {
                accentGlow
                    .frame(height: glowHeight)
                    .allowsHitTesting(false)
            }
        }
    }

    @ViewBuilder
    private var baseLayer: some View {
        if reduceTransparency || ShieldSnapshot.isRendering {
            opaqueSurface
        } else if isNativePopoverGlass || usesNativePanelGlass {
            ZStack(alignment: .top) {
                veilColor
                if palette.isGlassActive && (role == .dialog || role == .hover || role == .hud) {
                    LinearGradient(
                        colors: [
                            Color.white.opacity(palette.isDark ? 0.08 * palette.glassTransparency : 0.34 * palette.glassTransparency),
                            .clear
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                    .frame(height: role == .dialog ? 88 : 64)
                    .allowsHitTesting(false)
                }
            }
        } else {
            ZStack(alignment: .top) {
                VisualEffectView(material: fallbackMaterial, blendingMode: .behindWindow)
                veilColor
                if role == .hover || role == .hud {
                    LinearGradient(
                        colors: [Color.white.opacity(palette.isDark ? 0.12 : 0.42), .clear],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                    .frame(height: 72)
                    .allowsHitTesting(false)
                }
            }
        }
    }

    private var opaqueSurface: Color {
        switch role {
        case .sidebar: return palette.sidebarBg
        case .hover: return palette.cardSurface
        case .popover, .dialog, .hud, .consoleCanvas: return palette.canvasBg
        }
    }

    private var veilColor: Color {
        switch role {
        case .popover: return palette.popoverGlassWash
        case .hover: return palette.hoverGlassWash
        case .dialog, .hud: return palette.dialogGlassWash
        case .sidebar: return palette.sidebarGlassWash
        case .consoleCanvas: return palette.consoleCanvasGlassWash
        }
    }

    private var fallbackMaterial: NSVisualEffectView.Material {
        switch role {
        case .popover, .hover: return .popover
        case .dialog, .hud, .consoleCanvas: return .hudWindow
        case .sidebar: return .sidebar
        }
    }
}

@MainActor
enum ShieldGlassPanelHost {
    static var supportsNativePanelGlass: Bool {
        guard !NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency else { return false }
        if #available(macOS 26.0, *) {
            return true
        }
        return false
    }

    /// Always uses Apple's `.regular` frosted Liquid Glass — never `.clear`, which leaves underlying text unblurred.
    @discardableResult
    static func install<V: View>(
        hostingView: NSHostingView<V>,
        in panel: NSPanel,
        cornerRadius: CGFloat
    ) -> Bool {
        hostingView.wantsLayer = true
        hostingView.layer?.backgroundColor = NSColor.clear.cgColor
        hostingView.autoresizingMask = [.width, .height]

        if #available(macOS 26.0, *), !NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency {
            let glass = NSGlassEffectView()
            glass.style = .regular
            glass.cornerRadius = cornerRadius
            glass.contentView = hostingView
            panel.contentView = glass
            return true
        }
        panel.contentView = hostingView
        return false
    }
}

// MARK: - Studio Console Settings Card (液态玻璃通透度实时调节)

struct ShieldGlassSettingsCard: View {
    let palette: ShieldPalette

    @ObservedObject private var glass = ShieldGlassAppearance.shared
    @StateObject private var lastDetent = LocalState(-1)
    @StateObject private var isDraggingSlider = LocalState(false)
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let isDark = palette.isDark
        let isCustomDefault = abs(glass.transparency - ShieldGlassAppearance.defaultTransparency) > 0.01

        ShieldCard(palette: palette, padding: 0, radius: 18) {
            VStack(spacing: 0) {
                HStack(spacing: 14) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 9, style: .continuous)
                            .fill(palette.recessedTray)
                            .frame(width: 34, height: 34)
                        Image(systemName: "sparkles")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(palette.titaniumAccent)
                    }

                    VStack(alignment: .leading, spacing: 3) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text("液态玻璃外观")
                                .font(ShieldType.bodyMedium)
                                .foregroundColor(palette.inkPrimary)
                            ShieldTitleBadge(
                                text: reduceTransparency ? "系统纯色" : glass.badgeLabel,
                                tone: reduceTransparency ? .neutral : .info,
                                dot: false,
                                palette: palette
                            )
                        }
                        Text("调节界面玻璃通透度")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(1)
                    }

                    Spacer(minLength: 10)

                    HStack(alignment: .firstTextBaseline, spacing: 2) {
                        Text(verbatim: "\(reduceTransparency ? 0 : glass.percent)")
                            .font(.system(size: 20, weight: .bold, design: .rounded))
                            .foregroundColor(palette.inkPrimary)
                            .monospacedDigit()
                            .contentTransition(.numericText())
                        Text("%")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                    .animation(reduceMotion ? nil : .easeOut(duration: 0.14), value: glass.percent)
                }
                .padding(.horizontal, 22)
                .padding(.top, 16)
                .padding(.bottom, 14)

                glassPreviewStage(isDark: isDark)
                    .padding(.horizontal, 22)
                    .padding(.bottom, 14)

                HStack(spacing: 8) {
                    ForEach(ShieldGlassPreset.allCases) { preset in
                        presetPill(preset)
                    }
                }
                .padding(.horizontal, 22)
                .padding(.bottom, 13)
                .disabled(reduceTransparency)
                .opacity(reduceTransparency ? 0.5 : 1)

                HStack(spacing: 12) {
                    Text("稳重")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.subtleLabelColor)

                    Slider(value: $glass.transparency, in: 0...1, step: 0.01) { editing in
                        isDraggingSlider.value = editing
                        if editing {
                            lastDetent.value = glass.percent / 10
                        } else {
                            glass.commitPersistence()
                            lastDetent.value = -1
                        }
                    }
                    .tint(palette.titaniumAccent)
                    .disabled(reduceTransparency)
                    .onChange(of: glass.percent) { pct in
                        guard isDraggingSlider.value else { return }
                        let bucket = pct / 10
                        if lastDetent.value != -1 && lastDetent.value != bucket {
                            ShieldHapticSound.play?(.softTap)
                        }
                        lastDetent.value = bucket
                    }

                    Text("通透")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.subtleLabelColor)

                    if isCustomDefault && !reduceTransparency {
                        ShieldGhostButton(title: "恢复默认", height: 28, palette: palette) {
                            withAnimation(reduceMotion ? nil : ShieldMotion.snappySpring) {
                                glass.applyPreset(.standard)
                            }
                        }
                    }
                }
                .padding(.horizontal, 22)
                .padding(.bottom, reduceTransparency ? 14 : 18)

                if reduceTransparency {
                    Rectangle().fill(palette.dividerColor).frame(height: 1)

                    HStack(spacing: 8) {
                        Image(systemName: "accessibility")
                            .font(.system(size: 12, weight: .medium))
                            .foregroundColor(palette.subtleLabelColor)
                        Text("系统已开启「降低透明度」，当前保持纯色高对比度外观。")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.subtleLabelColor)
                            .lineLimit(2)
                            .fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
                    }
                    .padding(.horizontal, 22)
                    .padding(.vertical, 12)
                    .background(palette.recessedTray.opacity(0.42))
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
        }
    }

    private func presetPill(_ preset: ShieldGlassPreset) -> some View {
        let selected = !reduceTransparency && glass.matchedPreset == preset
        return Button {
            ShieldHapticSound.play?(.softTap)
            withAnimation(reduceMotion ? nil : ShieldMotion.snappySpring) {
                glass.applyPreset(preset)
            }
        } label: {
            VStack(spacing: 2) {
                Text(preset.rawValue)
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(selected ? palette.inkPrimary : palette.labelColor)
                Text("\(Int((preset.transparency * 100).rounded()))%")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(selected ? palette.titaniumAccent : palette.subtleLabelColor)
                    .monospacedDigit()
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 7)
            .background(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .fill(selected ? palette.activeSegmentFill : palette.recessedTray.opacity(0.70))
            )
            .overlay(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .strokeBorder(
                        selected ? palette.titaniumAccent.opacity(palette.isDark ? 0.55 : 0.42) : palette.cardBorder,
                        lineWidth: selected ? 1.0 : 0.7
                    )
            )
            .shadow(color: selected ? palette.cardShadow : .clear, radius: 4, y: 1)
            .contentShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
    }

    private func glassPreviewStage(isDark: Bool) -> some View {
        let shape = RoundedRectangle(cornerRadius: 13, style: .continuous)
        let cardShape = RoundedRectangle(cornerRadius: 12, style: .continuous)
        return ZStack {
            LinearGradient(
                colors: isDark
                    ? [Color(red: 0.07, green: 0.19, blue: 0.30), Color(red: 0.11, green: 0.30, blue: 0.34), Color(red: 0.18, green: 0.22, blue: 0.38)]
                    : [Color(red: 0.18, green: 0.56, blue: 0.78), Color(red: 0.24, green: 0.68, blue: 0.66), Color(red: 0.46, green: 0.64, blue: 0.90)],
                startPoint: .topLeading,
                endPoint: .bottomTrailing
            )

            RadialGradient(
                colors: [Color.white.opacity(isDark ? 0.18 : 0.46), .clear],
                center: UnitPoint(x: 0.22, y: 0.20),
                startRadius: 4,
                endRadius: 96
            )

            RadialGradient(
                colors: [Color(red: 0.20, green: 0.85, blue: 0.62).opacity(isDark ? 0.30 : 0.42), .clear],
                center: UnitPoint(x: 0.78, y: 0.84),
                startRadius: 4,
                endRadius: 108
            )

            HStack(spacing: 12) {
                HStack(spacing: 6.5) {
                    Circle()
                        .fill(palette.safeGreen)
                        .frame(width: 8, height: 8)
                    Text("守护正常")
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                }

                Rectangle()
                    .fill(palette.dividerColor)
                    .frame(width: 1, height: 16)

                Text("192.220.61.94 · Los Angeles")
                    .font(ShieldType.monoCaption)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)

                Spacer(minLength: 8)

                Text("315ms")
                    .font(ShieldType.monoCaption)
                    .foregroundColor(palette.safeGreen)

                Text("S 级")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.solidFillForeground(for: .good))
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background(Capsule().fill(palette.safeGreen))
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .background(
                previewPillGlass(shape: cardShape, isDark: isDark)
                    .shadow(color: Color.black.opacity(isDark ? 0.32 : 0.12), radius: 9, y: 3)
            )
            .overlay(cardShape.strokeBorder(palette.cardGlassRim, lineWidth: 0.95))
            .padding(.horizontal, 14)
        }
        .frame(height: 68)
        .clipShape(shape)
        .overlay(shape.strokeBorder(palette.cardBorder, lineWidth: 0.75))
    }

    @ViewBuilder
    private func previewPillGlass(shape: RoundedRectangle, isDark: Bool) -> some View {
        if reduceTransparency {
            shape.fill(palette.cardSurface)
        } else if !ShieldSnapshot.isRendering, #available(macOS 26.0, *) {
            ZStack {
                Color.clear
                    .glassEffect(.regular, in: shape)
                shape.fill(palette.popoverGlassWash)
            }
        } else {
            ZStack {
                if !ShieldSnapshot.isRendering {
                    shape.fill(.ultraThinMaterial)
                }
                shape.fill(palette.popoverGlassWash)
                shape.fill(
                    LinearGradient(
                        colors: [Color.white.opacity(isDark ? 0.14 : 0.42), .clear],
                        startPoint: .top,
                        endPoint: .center
                    )
                )
            }
        }
    }
}
