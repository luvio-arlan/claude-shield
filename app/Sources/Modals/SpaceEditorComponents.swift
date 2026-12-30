import SwiftUI

// MARK: - BoardUI Subcomponents for Space Editor & Onboarding Exit Mode

/// Shared BoardUI exit-mode switch (`本地代理` / `系统 VPN`) backed by machined `ShieldSegmentedControl`.
struct SpaceExitModeToggle: View {
    let useVPN: Bool
    var isEnabled: Bool = true
    var height: CGFloat = 32
    let palette: ShieldPalette
    let onChange: (Bool) -> Void

    var body: some View {
        ShieldSegmentedControl(
            items: [
                ShieldSegmentItem(id: false, title: "本地代理", icon: "network"),
                ShieldSegmentItem(id: true, title: "系统 VPN", icon: "lock.shield")
            ],
            selection: useVPN,
            fullWidth: true,
            height: height,
            isEnabled: isEnabled,
            palette: palette,
            onSelect: onChange
        )
    }
}

/// Recessed porcelain tray holding glazed identity color swatches aligned with `ShieldTextField(height: 38)`.
struct SpaceColorSwatchBar: View {
    let tokens: [(String, String)]
    @Binding var selection: String
    var height: CGFloat = 38
    let palette: ShieldPalette

    var body: some View {
        HStack(spacing: 7) {
            ForEach(tokens, id: \.0) { token, label in
                SpaceColorSwatchButton(
                    color: palette.profileColor(token),
                    label: label,
                    selected: selection == token,
                    palette: palette
                ) {
                    guard selection != token else { return }
                    ShieldHapticSound.play?(.softTap)
                    selection = token
                }
            }
        }
        .padding(.horizontal, 10)
        .frame(height: height)
        .background(
            RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                .fill(palette.recessedTray.opacity(palette.isDark ? 0.55 : 0.65))
        )
        .overlay(
            RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.8)
        )
    }
}

private struct SpaceColorSwatchButton: View {
    let color: Color
    let label: String
    let selected: Bool
    let palette: ShieldPalette
    let action: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button(action: action) {
            ZStack {
                Circle()
                    .fill(color)
                    .overlay(
                        Circle().fill(
                            LinearGradient(
                                colors: [Color.white.opacity(0.32), .clear],
                                startPoint: .top,
                                endPoint: .center
                            )
                        )
                    )
                    .frame(width: 20, height: 20)
                    .overlay {
                        if selected {
                            Image(systemName: "checkmark")
                                .font(.system(size: 10, weight: .bold))
                                .foregroundColor(.white)
                                .shadow(color: Color.black.opacity(0.24), radius: 1, y: 0.5)
                        }
                    }
                    .shadow(
                        color: selected ? color.opacity(palette.isDark ? 0.48 : 0.36) : Color.black.opacity(palette.isDark ? 0.25 : 0.08),
                        radius: selected ? 3.5 : 1.2,
                        y: selected ? 1 : 0.5
                    )
            }
            .padding(2.5)
            .overlay(
                Circle()
                    .strokeBorder(selected ? color.opacity(0.85) : (hover.value ? color.opacity(0.45) : Color.clear), lineWidth: 1.5)
            )
            .scaleEffect(!reduceMotion && hover.value && !selected ? 1.10 : 1.0)
            .animation(reduceMotion ? nil : ShieldMotion.snappySpring, value: selected)
            .animation(reduceMotion ? nil : ShieldMotion.hoverEase, value: hover.value)
            .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .onHover { hover.value = $0 }
        .help(label)
        .accessibilityLabel("标识颜色 \(label)")
    }
}

/// Full-width machined localhost port field matching `ShieldProxyNodePicker` (40pt height) with zero dead space.
struct SpacePortInputField: View {
    @Binding var text: String
    var placeholder: String = "7897"
    var height: CGFloat = 40
    let palette: ShieldPalette

    @FocusState private var isFocused: Bool
    @StateObject private var hover = LocalState(false)

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
        HStack(spacing: 9) {
            Image(systemName: "cable.connector.horizontal")
                .font(ShieldType.body2Semibold)
                .foregroundColor(palette.titaniumAccent)
                .frame(width: 25, height: 25)
                .background(palette.titaniumAccent.opacity(0.10), in: RoundedRectangle(cornerRadius: 7))
                .accessibilityHidden(true)
            Text("端口")
                .font(ShieldType.captionSemibold)
                .foregroundColor(palette.labelColor)
            Spacer(minLength: 2)
            Text(verbatim: "127.0.0.1")
                .font(ShieldType.monoCaption)
                .foregroundColor(palette.subtleLabelColor)
                .fixedSize()
            Text(verbatim: ":")
                .font(ShieldType.monoBody)
                .foregroundColor(palette.subtleLabelColor)
                .padding(.horizontal, -6)

            TextField(placeholder, text: $text)
                .textFieldStyle(.plain)
                .focused($isFocused)
                .font(ShieldType.monoBody)
                .foregroundColor(palette.inkPrimary)
                .frame(width: 56)
                .accessibilityLabel("本地代理端口")
        }
        .padding(.leading, 8)
        .padding(.trailing, 9)
        .frame(maxWidth: .infinity)
        .frame(height: height)
        .background(shape.fill(palette.inputSurface))
        .overlay(
            shape.strokeBorder(
                isFocused
                    ? palette.titaniumAccent.opacity(0.85)
                    : (hover.value ? palette.borderHover : palette.cardBorder),
                lineWidth: isFocused ? 1.5 : 0.9
            )
        )
        .shadow(
            color: isFocused
                ? palette.titaniumAccent.opacity(palette.isDark ? 0.20 : 0.14)
                : (palette.isDark ? .clear : palette.cardShadow),
            radius: isFocused ? 5 : 2,
            y: isFocused ? 0 : 1
        )
        .animation(.easeOut(duration: 0.14), value: isFocused)
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}

/// Calm 40pt status well shown in place of port/node input when System VPN exit mode is selected.
struct SpaceVPNExitBadge: View {
    var height: CGFloat = 40
    let palette: ShieldPalette

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
        HStack(spacing: 9) {
            ZStack {
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(palette.titaniumAccent.opacity(palette.isDark ? 0.20 : 0.11))
                    .frame(width: 24, height: 24)
                Image(systemName: "lock.shield.fill")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(palette.titaniumAccent)
            }

            Text("使用当前活动的系统 VPN 隧道")
                .font(ShieldType.body2Medium)
                .foregroundColor(palette.inkPrimary)
                .lineLimit(1)
                .truncationMode(.tail)

            Spacer(minLength: 4)

            Text("免填端口")
                .font(ShieldType.caption2Medium)
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)
                .padding(.horizontal, 7)
                .padding(.vertical, 2.5)
                .background(Capsule().fill(palette.recessedTray))
        }
        .padding(.leading, 8)
        .padding(.trailing, 9)
        .frame(maxWidth: .infinity)
        .frame(height: height)
        .background(shape.fill(palette.cardSurface.opacity(palette.isDark ? 0.72 : 0.86)))
        .overlay(shape.strokeBorder(palette.cardBorder, lineWidth: 0.85))
    }
}

/// Interactive collapsible header bar for Advanced Settings inside `SpaceEditorSheet`.
struct SpaceAdvancedDisclosureHeader: View {
    let isExpanded: Bool
    let summary: String
    let palette: ShieldPalette
    let onToggle: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var hover = LocalState(false)

    var body: some View {
        Button {
            ShieldHapticSound.play?(.softTap)
            onToggle()
        } label: {
            HStack(spacing: 7) {
                Image(systemName: "chevron.right")
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundColor(hover.value || isExpanded ? palette.inkPrimary : palette.subtleLabelColor)
                    .rotationEffect(.degrees(isExpanded ? 90 : 0))
                    .animation(reduceMotion ? nil : ShieldMotion.hoverEase, value: isExpanded)
                    .frame(width: 12)
                Text("高级设置")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(hover.value || isExpanded ? palette.inkPrimary : palette.labelColor)
                Spacer(minLength: 8)
                Text(summary)
                    .font(ShieldType.monoCaption)
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            .padding(.horizontal, 13)
            .padding(.vertical, 10)
            .background(hover.value ? palette.recessedHover.opacity(0.65) : Color.clear)
            .contentShape(Rectangle())
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.015))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}

/// Four-state verification and guidance strip inside `SpaceEditorSheet`'s exit card.
struct SpaceExitVerificationStrip: View {
    enum State {
        case verified(ip: String, place: String)
        case saved(ip: String, city: String)
        case detecting(bindingNode: Bool)
        case idle
    }

    let state: State
    let palette: ShieldPalette

    var body: some View {
        let stripShape = RoundedRectangle(cornerRadius: ShieldRadius.control, style: .continuous)
        switch state {
        case .verified(let ip, let place):
            HStack(spacing: 8) {
                Image(systemName: "checkmark.seal.fill")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(palette.safeGreen)
                Text(ip)
                    .font(ShieldType.monoCaption)
                    .foregroundColor(palette.inkPrimary)
                if !place.isEmpty {
                    Text("· \(place)")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.labelColor)
                        .lineLimit(1)
                }
                Spacer(minLength: 6)
                Text("已核验")
                    .font(ShieldType.caption2Semibold)
                    .foregroundColor(palette.safeGreen)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background(Capsule().fill(palette.safeGreen.opacity(palette.isDark ? 0.18 : 0.12)))
            }
            .padding(.horizontal, 11)
            .padding(.vertical, 8.5)
            .background(stripShape.fill(palette.safeGreen.opacity(palette.isDark ? 0.14 : 0.08)))
            .overlay(stripShape.strokeBorder(palette.safeGreen.opacity(0.26), lineWidth: 0.75))

        case .saved(let ip, let city):
            HStack(spacing: 8) {
                Image(systemName: "bookmark.fill")
                    .font(ShieldType.captionMedium)
                    .foregroundColor(palette.titaniumAccent)
                Text(ip)
                    .font(ShieldType.monoCaption)
                    .foregroundColor(palette.inkPrimary)
                Text("· \(city)")
                    .font(ShieldType.captionMedium)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
                Spacer(minLength: 6)
                Text("已保存")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
            }
            .padding(.horizontal, 11)
            .padding(.vertical, 8.5)
            .background(stripShape.fill(palette.cardSurface.opacity(palette.isDark ? 0.65 : 0.85)))
            .overlay(stripShape.strokeBorder(palette.cardBorder, lineWidth: 0.7))

        case .detecting(let bindingNode):
            HStack(spacing: 8) {
                ProgressView().controlSize(.mini)
                Text(bindingNode
                     ? "正在连通节点核验真实出口，期间会短暂暂停 Claude 访问…"
                     : "正在核验所选线路的出口与时区…")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 11)
            .padding(.vertical, 8.5)
            .background(stripShape.fill(palette.cardSurface.opacity(palette.isDark ? 0.60 : 0.80)))
            .overlay(stripShape.strokeBorder(palette.cardBorder, lineWidth: 0.7))

        case .idle:
            HStack(spacing: 7) {
                Image(systemName: "globe.americas")
                    .font(.system(size: 12, weight: .medium))
                    .foregroundColor(palette.titaniumAccent.opacity(0.85))
                Text("检测出口后，自动匹配 IP 和时区。")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 3)
        }
    }
}
