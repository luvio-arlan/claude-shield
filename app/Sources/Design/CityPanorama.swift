import SwiftUI
import ImageIO

// Keep the console and popover scenes when a profile and its measured exit differ.
@MainActor
enum CityPanorama {
    private static let cache: NSCache<NSNumber, CGImage> = {
        let cache = NSCache<NSNumber, CGImage>()
        cache.countLimit = 2
        return cache
    }()
    private static let edges = [
        [0,209,418,627,836,1045,1254],
        [0,209,418,627,836,1045,1254],
        [0,235,470,690,880,1065,1254],
        [0,234,443,651,862,1063,1254],
        [0,234,443,664,861,1061,1254],
        [0,234,448,659,862,1057,1254]
    ]

    static func image(_ index: Int) -> CGImage? {
        if let image = cache.object(forKey: NSNumber(value: index)) { return image }
        if index == 0,
           let url = Bundle.main.url(forResource: "city-los-angeles", withExtension: "heic"),
           let source = CGImageSourceCreateWithURL(url as CFURL, nil),
           let image = CGImageSourceCreateImageAtIndex(source, 0, nil) {
            cache.setObject(image, forKey: NSNumber(value: index))
            return image
        }
        let sheet = index / 12
        let row = (index % 12) / 2
        guard edges.indices.contains(sheet),
              let url = Bundle.main.url(forResource: "city-\(sheet)", withExtension: "heic"),
              let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { return nil }
        let y = edges[sheet][row]
        let rect = CGRect(x: (index % 2) * 627 + 5, y: y + 5,
                          width: 617, height: edges[sheet][row + 1] - y - 10)
        guard let crop = image.cropping(to: rect) else { return nil }
        cache.setObject(crop, forKey: NSNumber(value: index))
        return crop
    }
}
