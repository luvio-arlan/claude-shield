import CoreImage
import ImageIO
import SwiftUI

/// Bounded multi-tier cache for Nine-Scenes artwork so AppKit's global `NSImage(named:)` cache
/// does not permanently retain decoded bitmaps after the Console closes, and thumbnails / blurred
/// card backs decode asynchronously off the main thread without per-frame Gaussian blur work.
@MainActor
enum GuardianArtworkCache {
    enum Tier: Hashable, Sendable {
        case full
        case thumbnail
        case blurredReverse
    }

    private struct RequestKey: Hashable {
        let level: Int
        let tier: Tier
    }

    private static let fullCache: NSCache<NSNumber, NSImage> = {
        let c = NSCache<NSNumber, NSImage>()
        c.countLimit = 9
        c.totalCostLimit = 28 * 1024 * 1024
        return c
    }()

    private static let thumbCache: NSCache<NSNumber, NSImage> = {
        let c = NSCache<NSNumber, NSImage>()
        c.countLimit = 9
        c.totalCostLimit = 4 * 1024 * 1024
        return c
    }()

    private static let blurredCache: NSCache<NSNumber, NSImage> = {
        let c = NSCache<NSNumber, NSImage>()
        c.countLimit = 9
        c.totalCostLimit = 8 * 1024 * 1024
        return c
    }()

    private static var inFlight: [RequestKey: [(NSImage?) -> Void]] = [:]
    private static var purgeGeneration: UInt64 = 0
    private nonisolated static let blurContext = CIContext(options: [.useSoftwareRenderer: false])

    private static func cache(for tier: Tier) -> NSCache<NSNumber, NSImage> {
        switch tier {
        case .full: return fullCache
        case .thumbnail: return thumbCache
        case .blurredReverse: return blurredCache
        }
    }

    private static func cost(for tier: Tier) -> Int {
        switch tier {
        case .full: return 1024 * 640 * 4
        case .thumbnail: return 280 * 175 * 4
        case .blurredReverse: return 512 * 320 * 4
        }
    }

    static func cachedImage(forLevel level: Int, tier: Tier = .full) -> NSImage? {
        cache(for: tier).object(forKey: NSNumber(value: level))
    }

    static func image(forLevel level: Int, tier: Tier = .full) -> NSImage? {
        let key = NSNumber(value: level)
        if let hit = cache(for: tier).object(forKey: key) { return hit }
        guard let url = Bundle.main.url(forResource: "scene-\(level)", withExtension: "jpg"),
              let img = Self.decodeSynchronously(url: url, tier: tier) else {
            return nil
        }
        cache(for: tier).setObject(img, forKey: key, cost: cost(for: tier))
        return img
    }

    static func loadAsync(level: Int, tier: Tier = .full, completion: @escaping @MainActor (NSImage?) -> Void) {
        if let hit = cachedImage(forLevel: level, tier: tier) {
            completion(hit)
            return
        }
        guard let url = Bundle.main.url(forResource: "scene-\(level)", withExtension: "jpg") else {
            completion(nil)
            return
        }
        let reqKey = RequestKey(level: level, tier: tier)
        if inFlight[reqKey] != nil {
            inFlight[reqKey]?.append(completion)
            return
        }
        inFlight[reqKey] = [completion]
        let gen = purgeGeneration
        DispatchQueue.global(qos: .userInitiated).async {
            let decoded = Self.decodeSynchronously(url: url, tier: tier)
            DispatchQueue.main.async {
                let callbacks = inFlight.removeValue(forKey: reqKey) ?? []
                if let img = decoded, gen == purgeGeneration {
                    cache(for: tier).setObject(img, forKey: NSNumber(value: level), cost: cost(for: tier))
                }
                for cb in callbacks { cb(decoded) }
            }
        }
    }

    nonisolated private static func decodeSynchronously(url: URL, tier: Tier) -> NSImage? {
        guard let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        switch tier {
        case .full:
            let opts: [CFString: Any] = [
                kCGImageSourceShouldCacheImmediately: true,
                kCGImageSourceShouldCache: true
            ]
            guard let cg = CGImageSourceCreateImageAtIndex(src, 0, opts as CFDictionary) else { return nil }
            return NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))

        case .thumbnail:
            let opts: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true,
                kCGImageSourceThumbnailMaxPixelSize: 280
            ]
            guard let cg = CGImageSourceCreateThumbnailAtIndex(src, 0, opts as CFDictionary) else { return nil }
            return NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))

        case .blurredReverse:
            let opts: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true,
                kCGImageSourceThumbnailMaxPixelSize: 512
            ]
            guard let cg = CGImageSourceCreateThumbnailAtIndex(src, 0, opts as CFDictionary) else { return nil }
            let ci = CIImage(cgImage: cg)
            let clamped = ci.clampedToExtent()
            guard let filter = CIFilter(name: "CIGaussianBlur") else {
                return NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))
            }
            filter.setValue(clamped, forKey: kCIInputImageKey)
            filter.setValue(10.0, forKey: kCIInputRadiusKey)
            guard let out = filter.outputImage?.cropped(to: ci.extent),
                  let rendered = blurContext.createCGImage(out, from: ci.extent) else {
                return NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))
            }
            return NSImage(cgImage: rendered, size: NSSize(width: rendered.width, height: rendered.height))
        }
    }

    static func purge() {
        purgeGeneration &+= 1
        fullCache.removeAllObjects()
        thumbCache.removeAllObjects()
        blurredCache.removeAllObjects()
    }
}

struct GuardianCardArtworkLayer: View, Equatable {
    let level: Int
    var tier: GuardianArtworkCache.Tier = .full

    @StateObject private var decoded = LocalState<(level: Int, tier: GuardianArtworkCache.Tier, image: NSImage)?>(nil)

    static func == (lhs: Self, rhs: Self) -> Bool {
        lhs.level == rhs.level && lhs.tier == rhs.tier
    }

    private var resolvedImage: NSImage? {
        if ShieldSnapshot.isRendering {
            return GuardianArtworkCache.image(forLevel: level, tier: tier)
        }
        if let hit = GuardianArtworkCache.cachedImage(forLevel: level, tier: tier) {
            return hit
        }
        if let cur = decoded.value, cur.level == level, cur.tier == tier {
            return cur.image
        }
        return nil
    }

    var body: some View {
        Group {
            if let image = resolvedImage {
                Image(nsImage: image).resizable().interpolation(.high)
            } else {
                let finish = GuardianCardFinish.forLevel(level)
                LinearGradient(colors: finish.bgGradient, startPoint: .topLeading, endPoint: .bottomTrailing)
            }
        }
        .task(id: "\(level)-\(tier)") {
            guard !ShieldSnapshot.isRendering else { return }
            if GuardianArtworkCache.cachedImage(forLevel: level, tier: tier) != nil { return }
            let targetLevel = level
            let targetTier = tier
            GuardianArtworkCache.loadAsync(level: targetLevel, tier: targetTier) { img in
                guard let img else { return }
                decoded.value = (targetLevel, targetTier, img)
            }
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
