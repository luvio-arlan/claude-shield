import SwiftUI

@MainActor enum GuardianAcquisitions {
    private static let key = "guardian.firstUnlock.v6"

    static func record(level: Int, now: Date = Date(), defaults: UserDefaults = .standard) {
        guard !ShieldSnapshot.isRendering, (1...9).contains(level) else { return }
        let previous = defaults.dictionary(forKey: key)
        var dates = previous ?? [:]
        for n in 1...level where dates[String(n)] == nil {
            // The first complete snapshot is a baseline, not a series of new unlocks.
            dates[String(n)] = previous == nil ? 0.0 : now.timeIntervalSince1970
        }
        if dates.count != previous?.count { defaults.set(dates, forKey: key) }
    }

    static func label(for item: GuardianRankEdition, unlocked: Bool, defaults: UserDefaults = .standard) -> String {
        let value = defaults.dictionary(forKey: key)?[String(item.level)] as? Double
        if let value, value > 0 {
            let date = Date(timeIntervalSince1970: value)
            return "首次记录解锁 · " + date.formatted(date: .numeric, time: .shortened)
        }
        if item.level == 1 { return "初始卡面" }
        if value != nil || unlocked { return "获得时间未记录" }
        return "\(item.minPower) 分解锁"
    }
}

struct GuardianCardReverse: View {
    let edition: GuardianRankEdition
    let unlocked: Bool
    let serial: String

    var body: some View {
        ZStack {
            GuardianCardArtworkLayer(level: edition.level)
                .scaleEffect(1.18)
                .blur(radius: 10)
            Color.black.opacity(0.48)
            RoundedRectangle(cornerRadius: 13)
                .strokeBorder(LinearGradient(colors: [.white.opacity(0.7), .white.opacity(0.15), .white.opacity(0.6)],
                                             startPoint: .topLeading, endPoint: .bottomTrailing))
                .padding(7)
            VStack(spacing: 12) {
                Text(serial).font(ShieldType.monoCaption).tracking(2)
                Spacer()
                Text(edition.sealGlyph)
                    .font(.custom("Songti SC", size: 32).weight(.bold))
                    .frame(width: 68, height: 68)
                    .overlay(Circle().stroke(.white.opacity(0.7)))
                    .overlay(Circle().inset(by: 4).stroke(.white.opacity(0.36)))
                Text(edition.title).font(.custom("Songti SC", size: 19)).tracking(5)
                Spacer()
                Text(GuardianAcquisitions.label(for: edition, unlocked: unlocked))
                    .font(ShieldType.captionMedium)
            }
            .padding(.vertical, 24)
            .foregroundColor(.white)
        }
        .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
    }
}
