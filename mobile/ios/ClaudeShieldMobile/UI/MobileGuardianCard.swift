import SwiftUI

// MARK: - 3D Interactive Collector Guardian Pass Card + 9-Node Promotion Road (Pure SwiftUI)

public struct MobileGuardianIdCardView: View {
    public let edition: MobileGuardianRank
    public let serialText: String
    public let holderLabel: String
    public var holderLevel: Int? = nil
    public var isLocked: Bool = false
    public var interactiveTilt: Bool = true
    public var onTap: (() -> Void)? = nil

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var dragNormBox = ShieldMobileLocal(CGPoint(x: -0.24, y: -0.24))
    @StateObject private var isDraggingBox = ShieldMobileLocal(false)

    public init(
        edition: MobileGuardianRank,
        serialText: String,
        holderLabel: String,
        holderLevel: Int? = nil,
        isLocked: Bool = false,
        interactiveTilt: Bool = true,
        onTap: (() -> Void)? = nil
    ) {
        self.edition = edition
        self.serialText = serialText
        self.holderLabel = holderLabel
        self.holderLevel = holderLevel
        self.isLocked = isLocked
        self.interactiveTilt = interactiveTilt
        self.onTap = onTap
    }

    private var finish: MobileGuardianCardFinish {
        MobileGuardianCardFinish.forLevel(edition.level)
    }

    public var body: some View {
        let isDragging = isDraggingBox.value
        let dragNorm = dragNormBox.value
        let nx = isDragging ? dragNorm.x : -0.24
        let ny = isDragging ? dragNorm.y : -0.24
        let primaryInk: Color = finish.isLightFace ? Color(red: 0.12, green: 0.11, blue: 0.10) : .white
        let mutedInk: Color = finish.isLightFace ? Color(red: 0.44, green: 0.40, blue: 0.36) : Color.white.opacity(0.68)

        GeometryReader { geo in
            let w = max(240, geo.size.width)
            let h = w * 0.625
            let compact = w < 310
            let pxScale: CGFloat = compact ? 3.5 : 4.2
            let corner: CGFloat = 20

            ZStack {
                // 1. Song Dynasty glaze/silk base gradient
                RoundedRectangle(cornerRadius: corner, style: .continuous)
                    .fill(
                        LinearGradient(
                            colors: finish.bgGradient,
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        )
                    )

                // 2. Bespoke Song Dynasty vector scenery
                MobileGuardianSceneLayer(level: edition.level)
                    .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
                    .allowsHitTesting(false)

                // 3. Dynamic touch-following light sheen
                Canvas { ctx, size in
                    let c = CGPoint(x: size.width * (0.5 + nx * 0.46), y: size.height * (0.5 + ny * 0.44))
                    let r = size.height * 0.92
                    let alpha: CGFloat = isDragging ? 0.30 : 0.16
                    ctx.fill(
                        Path(ellipseIn: CGRect(x: c.x - r, y: c.y - r, width: r * 2, height: r * 2)),
                        with: .radialGradient(
                            Gradient(colors: [
                                finish.foilPrimary.opacity(alpha),
                                finish.foilSecondary.opacity(alpha * 0.35),
                                .clear,
                            ]),
                            center: c, startRadius: 0, endRadius: r
                        )
                    )
                    let spec = CGPoint(x: size.width * (0.5 - nx * 0.32), y: size.height * 0.16)
                    let rx = size.width * 0.42
                    let ry = size.height * 0.14
                    ctx.fill(
                        Path(ellipseIn: CGRect(x: spec.x - rx, y: spec.y - ry, width: rx * 2, height: ry * 2)),
                        with: .radialGradient(
                            Gradient(colors: [
                                Color.white.opacity(finish.isLightFace ? 0.42 : 0.18),
                                .clear,
                            ]),
                            center: spec, startRadius: 0, endRadius: rx
                        )
                    )
                }
                .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
                .allowsHitTesting(false)

                // 4. Editorial Collector Pass Layout
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .center) {
                        Text("CLAUDE SHIELD")
                            .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                            .tracking(1.6)
                            .foregroundColor(mutedInk)

                        Spacer(minLength: 6)

                        Text("LV.\(holderLevel ?? edition.level)")
                            .font(.system(size: 11, weight: .heavy, design: .monospaced))
                            .foregroundColor(finish.isLightFace ? primaryInk : finish.foilPrimary)
                            .padding(.horizontal, 9)
                            .frame(height: 21)
                            .background(
                                Capsule().fill(
                                    finish.isLightFace ? Color.black.opacity(0.055) : Color.black.opacity(0.28)
                                )
                            )
                            .overlay(
                                Capsule().strokeBorder(finish.rimAccent.opacity(0.50), lineWidth: 0.75)
                            )
                    }

                    Spacer(minLength: 8)

                    HStack(alignment: .center, spacing: 10) {
                        VStack(alignment: .leading, spacing: 6) {
                            Capsule()
                                .fill(
                                    LinearGradient(
                                        colors: [finish.foilPrimary, finish.foilSecondary],
                                        startPoint: .leading,
                                        endPoint: .trailing
                                    )
                                )
                                .frame(width: 24, height: 2.5)

                            VStack(alignment: .leading, spacing: 3) {
                                HStack(alignment: .center, spacing: 7) {
                                    Text(edition.title)
                                        .font(.system(size: compact ? 21 : 24, weight: .heavy, design: .serif))
                                        .foregroundColor(primaryInk)
                                        .lineLimit(1)
                                    Text(edition.sealGlyph)
                                        .font(.system(size: compact ? 11.5 : 12.5, weight: .bold, design: .serif))
                                        .foregroundColor(Color(red: 0.99, green: 0.95, blue: 0.90))
                                        .frame(width: compact ? 19 : 21, height: compact ? 19 : 21)
                                        .background(
                                            RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                                                .fill(MobileGuardianCardFinish.sealVermilion.opacity(0.92))
                                        )
                                        .overlay(
                                            RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                                                .inset(by: 1.2)
                                                .strokeBorder(Color.white.opacity(0.45), lineWidth: 0.6)
                                        )
                                        .rotationEffect(.degrees(-4))
                                }

                                Text("\(edition.editionName) · \(edition.realmName.components(separatedBy: " · ").first ?? "")")
                                    .font(.system(size: 12, weight: .medium))
                                    .foregroundColor(mutedInk)
                                    .lineLimit(1)
                            }
                        }

                        Spacer(minLength: 4)

                        ZStack {
                            Circle()
                                .fill(
                                    RadialGradient(
                                        colors: [
                                            finish.foilPrimary.opacity(finish.isLightFace ? 0.22 : 0.28),
                                            .clear,
                                        ],
                                        center: .center, startRadius: 2, endRadius: 46
                                    )
                                )
                                .frame(width: 86, height: 86)

                            MobileClawdPixelMascot(level: edition.level, pixelSize: pxScale, showShadow: true)
                                .offset(
                                    x: (isDragging && !reduceMotion) ? nx * 4.5 : 0,
                                    y: (isDragging && !reduceMotion) ? ny * 3.0 : 0
                                )
                        }
                        .frame(width: 19 * pxScale, height: 13 * pxScale)
                    }

                    Spacer(minLength: 8)

                    HStack(alignment: .center) {
                        Text(serialText)
                            .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                            .tracking(1.2)
                            .foregroundColor(mutedInk)

                        Spacer(minLength: 6)

                        if isLocked {
                            HStack(spacing: 4) {
                                Image(systemName: "lock.fill")
                                    .font(.system(size: 10, weight: .semibold))
                                Text("守护值 \(edition.minPower) 解锁")
                                    .font(.system(size: 11, weight: .semibold))
                            }
                            .foregroundColor(mutedInk)
                        } else {
                            Text(holderLabel)
                                .font(.system(size: 11, weight: .medium))
                                .foregroundColor(mutedInk)
                                .lineLimit(1)
                        }
                    }
                }
                .padding(.horizontal, compact ? 18 : 22)
                .padding(.vertical, compact ? 15 : 18)
            }
            .frame(width: w, height: h)
            .overlay(
                RoundedRectangle(cornerRadius: corner, style: .continuous)
                    .strokeBorder(
                        LinearGradient(
                            colors: [
                                Color.white.opacity(finish.isLightFace ? 0.85 : 0.28),
                                finish.rimAccent.opacity(isDragging ? 0.65 : 0.36),
                                Color.white.opacity(finish.isLightFace ? 0.30 : 0.08),
                            ],
                            startPoint: UnitPoint(x: 0.5 + nx * 0.4, y: 0),
                            endPoint: UnitPoint(x: 0.5 - nx * 0.4, y: 1)
                        ),
                        lineWidth: isDragging ? 1.3 : 1.0
                    )
            )
            .shadow(
                color: (isDragging ? finish.foilPrimary : Color.black).opacity(isDragging ? 0.26 : 0.14),
                radius: isDragging ? 18 : 10,
                x: nx * -4,
                y: isDragging ? 10 : 5
            )
            .scaleEffect((isDragging && !reduceMotion) ? 1.015 : 1.0)
            .rotation3DEffect(.degrees((isDragging && !reduceMotion) ? Double(-ny) * 6.5 : 0), axis: (x: 1, y: 0, z: 0), perspective: 0.5)
            .rotation3DEffect(.degrees((isDragging && !reduceMotion) ? Double(nx) * 8.5 : 0), axis: (x: 0, y: 1, z: 0), perspective: 0.5)
            .animation(reduceMotion ? nil : .spring(response: 0.28, dampingFraction: 0.78), value: isDragging)
            .contentShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
            .onTapGesture { onTap?() }
            .simultaneousGesture(
                DragGesture(minimumDistance: 6)
                    .onChanged { val in
                        guard interactiveTilt, !reduceMotion else { return }
                        let x = max(-1, min(1, (val.location.x / max(1, w)) * 2 - 1))
                        let y = max(-1, min(1, (val.location.y / max(1, h)) * 2 - 1))
                        dragNormBox.value = CGPoint(x: x, y: y)
                        if !isDraggingBox.value { isDraggingBox.value = true }
                    }
                    .onEnded { _ in
                        isDraggingBox.value = false
                        dragNormBox.value = CGPoint(x: -0.24, y: -0.24)
                    }
            )
        }
        .frame(maxWidth: .infinity)
        .aspectRatio(1.6, contentMode: .fit)
        .fixedSize(horizontal: false, vertical: true)
    }
}

public struct MobileGuardianPromotionRoadView: View {
    public let currentRank: MobileGuardianRank
    public let power: Int
    public let palette: ShieldMobilePalette
    public var scrollable: Bool = true
    public let onSelectRank: (Int) -> Void
    public let onOpenGallery: () -> Void

    public init(
        currentRank: MobileGuardianRank,
        power: Int,
        palette: ShieldMobilePalette,
        scrollable: Bool = true,
        onSelectRank: @escaping (Int) -> Void,
        onOpenGallery: @escaping () -> Void
    ) {
        self.currentRank = currentRank
        self.power = power
        self.palette = palette
        self.scrollable = scrollable
        self.onSelectRank = onSelectRank
        self.onOpenGallery = onOpenGallery
    }

    public var body: some View {
        let next = MobileGuardianRank.all.first(where: { $0.level == currentRank.level + 1 })
        let span = max(1, (next?.minPower ?? currentRank.minPower) - currentRank.minPower)
        let progress: Double = next == nil ? 1.0 : min(1.0, max(0.0, Double(power - currentRank.minPower) / Double(span)))

        VStack(alignment: .leading, spacing: 11) {
            HStack(alignment: .center, spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("晋升之路 · 三境九品")
                        .font(ShieldMobileType.subheadSemibold)
                        .foregroundColor(palette.inkPrimary)
                    Text(
                        next.map { "守护值 \(power) · 距 LV.\($0.level)「\($0.title)」还需 \(max(0, $0.minPower - power))" }
                            ?? "守护值 \(power) · 已臻九品圆满"
                    )
                    .font(.system(size: 11.5))
                    .foregroundColor(palette.subtleLabelColor)
                    .lineLimit(1)
                }
                Spacer(minLength: 6)
                ShieldPillButton(title: "全部卡面", trailingIcon: "chevron.right", palette: palette, action: onOpenGallery)
            }

            HStack(spacing: 10) {
                ShieldProgressBar(progress: progress, palette: palette)
                Text("\(Int(progress * 100))%")
                    .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                    .foregroundColor(palette.claudeCoral)
                    .monospacedDigit()
            }

            if scrollable {
                ScrollView(.horizontal, showsIndicators: false) {
                    rankNodesStrip
                }
                .fixedSize(horizontal: false, vertical: true)
            } else {
                Color.clear
                    .frame(height: 76)
                    .overlay(alignment: .leading) {
                        rankNodesStrip
                            .fixedSize(horizontal: true, vertical: false)
                    }
                    .clipped()
            }
        }
    }

    private var rankNodesStrip: some View {
        HStack(spacing: 8) {
            ForEach(MobileGuardianRank.all) { ed in
                let reached = power >= ed.minPower
                let isCurrent = currentRank.level == ed.level
                Button {
                    onSelectRank(ed.level)
                } label: {
                    VStack(spacing: 5) {
                        ZStack {
                            Circle()
                                .fill(
                                    isCurrent ? palette.claudeCoral :
                                        (reached ? palette.safeGreen.opacity(0.18) : palette.cardSurface)
                                )
                                .frame(width: 22, height: 22)
                            if isCurrent {
                                Circle().fill(Color.white).frame(width: 7, height: 7)
                            } else if reached {
                                Image(systemName: "checkmark")
                                    .font(.system(size: 10, weight: .bold))
                                    .foregroundColor(palette.safeGreen)
                            } else {
                                Text("\(ed.level)")
                                    .font(.system(size: 10, weight: .bold, design: .monospaced))
                                    .foregroundColor(palette.subtleLabelColor)
                            }
                        }
                        Text("LV.\(ed.level)")
                            .font(.system(size: 10, weight: .bold, design: .monospaced))
                            .foregroundColor(isCurrent ? palette.claudeCoral : palette.subtleLabelColor)
                        Text(ed.title)
                            .font(.system(size: 11, weight: isCurrent ? .bold : .medium))
                            .foregroundColor((isCurrent || reached) ? palette.inkPrimary : palette.subtleLabelColor)
                            .lineLimit(1)
                    }
                    .frame(width: 68)
                    .padding(.vertical, 8)
                    .padding(.horizontal, 4)
                    .background(
                        RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                            .fill(
                                isCurrent ? palette.accentPillBg :
                                    (reached ? palette.safeGreen.opacity(palette.isDark ? 0.14 : 0.08) : palette.recessedTray)
                            )
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                            .strokeBorder(
                                isCurrent ? palette.claudeCoral.opacity(0.50) :
                                    (reached ? palette.safeGreen.opacity(0.30) : palette.cardBorder),
                                lineWidth: 0.9
                            )
                    )
                }
                .buttonStyle(.plain)
            }
        }
    }
}
