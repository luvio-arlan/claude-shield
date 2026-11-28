import SwiftUI

// MARK: - Claude Shield Design System — the ONLY place Console cards/switches/buttons are styled
//
// Rules (AGENTS.md §3): plain-language copy, one primary action per card, colour carries
// meaning only (jade = protected, amber = attention, red = danger), no engineering jargon.

enum ShieldTone {
    case good, warn, danger, info, neutral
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
}

struct ShieldCard<Content: View>: View {
    let palette: ShieldPalette
    var padding: CGFloat = 20
    var radius: CGFloat = 16
    @ViewBuilder let content: () -> Content

    var body: some View {
        content()
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: radius, style: .continuous).fill(palette.cardSurface))
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(palette.cardSpecularBorder, lineWidth: 0.85)
            )
            .shadow(color: palette.cardShadow, radius: 8, y: 2)
    }
}

/// Polished switch (spring knob); the whole row stays the tap target via the caller's Button.
struct ShieldSwitch: View {
    let isOn: Bool
    let palette: ShieldPalette
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack(alignment: isOn ? .trailing : .leading) {
                Capsule()
                    .fill(isOn ? palette.safeGreen : (palette.isDark ? Color.white.opacity(0.16) : Color.black.opacity(0.13)))
                    .frame(width: 42, height: 24)
                Circle()
                    .fill(Color.white)
                    .frame(width: 20, height: 20)
                    .shadow(color: Color.black.opacity(0.18), radius: 1.5, y: 0.8)
                    .padding(2)
            }
            .animation(.spring(response: 0.26, dampingFraction: 0.82), value: isOn)
            .contentShape(Capsule())
        }
        .buttonStyle(SnappyButtonStyle(scale: 0.95, pressedOpacity: 0.95))
        .accessibilityLabel(isOn ? "已开启" : "已关闭")
    }
}

struct ShieldStatusLine: View {
    let tone: ShieldTone
    let text: String
    let palette: ShieldPalette

    var body: some View {
        HStack(spacing: 7) {
            Circle()
                .fill(palette.color(for: tone))
                .frame(width: 7, height: 7)
                .shadow(color: palette.color(for: tone).opacity(0.45), radius: 2.5)
            Text(text)
                .font(.system(size: 12.5, weight: .medium))
                .foregroundColor(palette.labelColor)
                .lineLimit(1)
        }
    }
}

struct ShieldPrimaryButton: View {
    let title: String
    var icon: String? = nil
    var isLoading = false
    var isEnabled = true
    let palette: ShieldPalette
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 7) {
                if isLoading {
                    ProgressView().controlSize(.small).scaleEffect(0.72).frame(width: 14, height: 14)
                } else if let icon {
                    Image(systemName: icon).font(.system(size: 12.5, weight: .semibold))
                }
                Text(title).font(.system(size: 13.5, weight: .semibold))
            }
            .foregroundColor(palette.primaryCTAForeground)
            .padding(.horizontal, 20)
            .frame(height: 40)
            .background(
                RoundedRectangle(cornerRadius: 11, style: .continuous)
                    .fill(palette.primaryCTAGradient)
                    .opacity(isEnabled ? 1 : 0.45)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 11, style: .continuous)
                    .strokeBorder(palette.primaryCTABorder, lineWidth: 0.7)
            )
            .shadow(color: isEnabled ? palette.primaryCTAShadow : .clear, radius: 6, y: 2)
        }
        .buttonStyle(SnappyButtonStyle(scale: 0.97))
        .disabled(isLoading || !isEnabled)
    }
}

struct ShieldSecondaryButton: View {
    let title: String
    var icon: String? = nil
    let palette: ShieldPalette
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                if let icon { Image(systemName: icon).font(.system(size: 12, weight: .semibold)) }
                Text(title).font(.system(size: 13, weight: .medium))
            }
            .foregroundColor(palette.inkPrimary.opacity(0.86))
            .padding(.horizontal, 16)
            .frame(height: 36)
            .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.recessedTray))
        }
        .buttonStyle(SnappyButtonStyle(scale: 0.97))
    }
}

/// "What it does for you" tile: icon, short title, one plain sentence.
struct ShieldFeatureTile: View {
    let icon: String
    let title: String
    let detail: String
    let palette: ShieldPalette

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            ZStack {
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .fill(palette.safeGreen.opacity(palette.isDark ? 0.16 : 0.10))
                    .frame(width: 32, height: 32)
                Image(systemName: icon)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(palette.safeGreen)
            }
            Text(title)
                .font(.system(size: 13.5, weight: .semibold))
                .foregroundColor(palette.inkPrimary)
            Text(detail)
                .font(.system(size: 12))
                .foregroundColor(palette.labelColor)
                .fixedSize(horizontal: false, vertical: true)
                .lineSpacing(1.5)
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(RoundedRectangle(cornerRadius: 13, style: .continuous).fill(palette.recessedTray))
    }
}
