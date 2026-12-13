import SwiftUI

struct GuardianCardArtworkLayer: View, Equatable {
    let level: Int

    var body: some View {
        if let image = NSImage(named: "scene-\(level).jpg") {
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
