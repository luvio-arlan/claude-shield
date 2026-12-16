import SwiftUI

struct GuardianCardReverse: View {
    let edition: GuardianRankEdition
    let unlocked: Bool
    let serial: String
    let holderLabel: String
    var nx: CGFloat = -0.2
    var ny: CGFloat = -0.2
    var hovering: Bool = false
    var cardWidth: CGFloat = 388

    private var finish: GuardianCardFinish { GuardianCardFinish.forLevel(edition.level) }
    private var corner: CGFloat { cardWidth >= 320 ? 18 : 16 }

    var body: some View {
        let px = hovering ? nx : 0
        let py = hovering ? ny : 0
        let compact = cardWidth < 360

        ZStack {
            // Pre-blurred off-main artwork base (zero per-frame Gaussian blur during 3D flips)
            GuardianCardArtworkLayer(level: edition.level, tier: .blurredReverse)
                .scaleEffect(1.16)
                .offset(x: -px * 3.5, y: -py * 2.5)
                .allowsHitTesting(false)

            // Velvet obsidian wash + radial vignette
            LinearGradient(
                colors: [Color.black.opacity(0.62), Color.black.opacity(0.46), Color.black.opacity(0.68)],
                startPoint: .topLeading,
                endPoint: .bottomTrailing
            )
            .allowsHitTesting(false)

            // Brushed metallic grain & dynamic specular glaze on back face
            Canvas { ctx, size in
                let w = size.width
                let h = size.height
                var grain = Path()
                var y: CGFloat = 0
                while y < h {
                    grain.addRect(CGRect(x: 0, y: y, width: w, height: 0.5))
                    y += 3.0
                }
                ctx.fill(grain, with: .color(Color.white.opacity(0.028)))
                let spot = CGPoint(x: w * (0.5 + nx * 0.45), y: h * (0.5 + ny * 0.45))
                let r = h * 0.92
                ctx.fill(
                    Path(ellipseIn: CGRect(x: spot.x - r, y: spot.y - r, width: r * 2, height: r * 2)),
                    with: .radialGradient(
                        Gradient(colors: [
                            finish.foilPrimary.opacity(hovering ? 0.24 : 0.11),
                            finish.rimAccent.opacity(hovering ? 0.09 : 0.04),
                            .clear
                        ]),
                        center: spot,
                        startRadius: 0,
                        endRadius: r
                    )
                )
            }
            .allowsHitTesting(false)

            // Outer & inner precision double engraved metallic frames
            RoundedRectangle(cornerRadius: max(10, corner - 5), style: .continuous)
                .strokeBorder(
                    LinearGradient(
                        colors: [
                            finish.rimAccent.opacity(0.75),
                            Color.white.opacity(0.18),
                            finish.foilPrimary.opacity(0.65),
                            Color.white.opacity(0.15)
                        ],
                        startPoint: UnitPoint(x: 0.5 + nx * 0.5, y: 0),
                        endPoint: UnitPoint(x: 0.5 - nx * 0.5, y: 1)
                    ),
                    lineWidth: 0.95
                )
                .padding(8)
                .allowsHitTesting(false)

            RoundedRectangle(cornerRadius: max(8, corner - 8), style: .continuous)
                .strokeBorder(Color.white.opacity(0.16), lineWidth: 0.55)
                .padding(12)
                .allowsHitTesting(false)

            // Engraved collector plaque typography (subtle forward parallax)
            VStack(spacing: 0) {
                HStack(alignment: .center) {
                    Text(serial)
                        .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                        .tracking(1.6)
                        .foregroundColor(.white.opacity(0.88))
                    Spacer(minLength: 8)
                    Text("\(edition.lightName) · \(edition.soundName)")
                        .font(.system(size: 11, weight: .medium))
                        .tracking(0.8)
                        .foregroundColor(finish.rimAccent.opacity(0.92))
                }

                Spacer(minLength: 6)

                HStack(alignment: .center, spacing: compact ? 14 : 18) {
                    // Sculpted circular seal medallion
                    ZStack {
                        Circle()
                            .fill(
                                RadialGradient(
                                    colors: [finish.foilPrimary.opacity(0.24), Color.black.opacity(0.32)],
                                    center: .center,
                                    startRadius: 4,
                                    endRadius: 34
                                )
                            )
                        Circle()
                            .strokeBorder(
                                LinearGradient(
                                    colors: [finish.rimAccent.opacity(0.90), Color.white.opacity(0.32), finish.foilPrimary.opacity(0.75)],
                                    startPoint: .topLeading,
                                    endPoint: .bottomTrailing
                                ),
                                lineWidth: 1.2
                            )
                        Circle()
                            .inset(by: 4.5)
                            .strokeBorder(Color.white.opacity(0.28), lineWidth: 0.65)
                        Text(edition.sealGlyph)
                            .font(.custom("Songti SC", size: compact ? 24 : 28).weight(.bold))
                            .foregroundColor(.white)
                    }
                    .frame(width: compact ? 54 : 62, height: compact ? 54 : 62)

                    VStack(alignment: .leading, spacing: 5) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(edition.title)
                                .font(.custom("Songti SC", size: compact ? 18 : 20).weight(.bold))
                                .tracking(compact ? 2.4 : 3)
                                .foregroundColor(.white)
                            Text(edition.realm.name)
                                .font(.system(size: 11, weight: .medium))
                                .foregroundColor(finish.rimAccent.opacity(0.88))
                        }

                        VStack(alignment: .leading, spacing: 2) {
                            ForEach(edition.inscription.components(separatedBy: "，"), id: \.self) { line in
                                Text(line)
                                    .font(.custom("Songti SC", size: compact ? 12.5 : 13.5).weight(.medium))
                                    .tracking(2.0)
                                    .foregroundColor(.white.opacity(0.82))
                            }
                        }
                    }
                    Spacer(minLength: 0)
                }

                Spacer(minLength: 6)

                Rectangle()
                    .fill(Color.white.opacity(0.14))
                    .frame(height: 0.6)
                    .padding(.bottom, 8)

                HStack(alignment: .center, spacing: 8) {
                    Text("CLAUDE SHIELD")
                        .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                        .tracking(1.6)
                        .foregroundColor(.white.opacity(0.66))
                        .fixedSize()
                    Spacer(minLength: 6)
                    if unlocked {
                        Text(holderLabel)
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(.white.opacity(0.84))
                            .lineLimit(1)
                    } else {
                        Label("未解锁", systemImage: "lock.fill")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(.white.opacity(0.76))
                            .fixedSize()
                    }
                }
            }
            .offset(x: px * 2.5, y: py * 1.8)
            .shadow(color: .black.opacity(0.45), radius: 2, y: 1)
            .padding(.horizontal, compact ? 18 : 22)
            .padding(.vertical, compact ? 15 : 18)
        }
        .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
    }
}
