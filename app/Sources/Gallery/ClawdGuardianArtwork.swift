import SwiftUI

/// Bounded cache for Nine-Scenes artwork so AppKit's global `NSImage(named:)` cache
/// does not permanently retain 9 decoded full-resolution bitmaps after the Console closes.
@MainActor
enum GuardianArtworkCache {
    private static let cache: NSCache<NSNumber, NSImage> = {
        let c = NSCache<NSNumber, NSImage>()
        c.countLimit = 9
        c.totalCostLimit = 28 * 1024 * 1024
        return c
    }()

    static func image(forLevel level: Int) -> NSImage? {
        let key = NSNumber(value: level)
        if let hit = cache.object(forKey: key) { return hit }
        guard let url = Bundle.main.url(forResource: "scene-\(level)", withExtension: "jpg"),
              let img = NSImage(contentsOf: url) else {
            return nil
        }
        cache.setObject(img, forKey: key, cost: 1024 * 640 * 4)
        return img
    }

    static func purge() {
        cache.removeAllObjects()
    }
}

struct GuardianCardArtworkLayer: View, Equatable {
    let level: Int

    var body: some View {
        if let image = GuardianArtworkCache.image(forLevel: level) {
            Image(nsImage: image).resizable().interpolation(.high)
        } else {
            Color.black
        }
    }
}

struct GuardianSeededRNG {
    private var state: UInt64

    init(seed: UInt64) { state = seed &* 0x9E37_79B9_7F4A_7C15 &+ 1 }

    mutating func next() -> CGFloat {
        state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
        return CGFloat((state >> 33) % 10_000) / 10_000
    }
}
