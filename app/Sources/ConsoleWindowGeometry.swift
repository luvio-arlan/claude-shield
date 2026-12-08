import Cocoa

/// Single source of truth for the Console window's 10:7 proportion, comfortable default size,
/// minimum floor, step zoom, and display-aware clamping.
enum ConsoleWindowGeometry {
    static let aspectSize = NSSize(width: 10, height: 7)
    static let aspectRatio: CGFloat = aspectSize.width / aspectSize.height
    static let minimumSize = NSSize(width: 1000, height: 700)
    static let defaultSize = NSSize(width: 1120, height: 784)
    static let stepDelta = NSSize(width: 80, height: 56)
    static let compactFloor = NSSize(width: 640, height: 448)

    static func proportionalSize(forWidth width: CGFloat) -> NSSize {
        let w = max(compactFloor.width, round(width))
        return NSSize(width: w, height: round(w / aspectRatio))
    }

    static func maxProportionalSize(in visibleFrame: NSRect, inset: NSSize) -> NSSize {
        let availW = max(compactFloor.width, floor(visibleFrame.width - inset.width))
        let availH = max(compactFloor.height, floor(visibleFrame.height - inset.height))
        let w = min(availW, floor(availH * aspectRatio))
        return proportionalSize(forWidth: w)
    }

    static func effectiveMinSize(for visibleFrame: NSRect?) -> NSSize {
        guard let vf = visibleFrame else { return minimumSize }
        let cap = maxProportionalSize(in: vf, inset: NSSize(width: 24, height: 20))
        return cap.width < minimumSize.width ? cap : minimumSize
    }

    static func effectiveDefaultSize(for visibleFrame: NSRect?) -> NSSize {
        guard let vf = visibleFrame else { return defaultSize }
        let minS = effectiveMinSize(for: vf)
        let cap = maxProportionalSize(in: vf, inset: NSSize(width: 48, height: 36))
        let w = max(minS.width, min(defaultSize.width, cap.width))
        return proportionalSize(forWidth: w)
    }

    static func centeredFrame(size: NSSize, in visibleFrame: NSRect?, yBias: CGFloat = 8) -> NSRect {
        guard let vf = visibleFrame else {
            return NSRect(origin: .zero, size: size)
        }
        let x = round(vf.midX - size.width / 2)
        let rawY = round(vf.midY - size.height / 2 + yBias)
        let y = min(max(vf.minY, rawY), max(vf.minY, vf.maxY - size.height))
        return NSRect(x: max(vf.minX, x), y: y, width: size.width, height: size.height)
    }

    static func defaultFrame(in visibleFrame: NSRect?) -> NSRect {
        centeredFrame(size: effectiveDefaultSize(for: visibleFrame), in: visibleFrame)
    }

    static func enlargedStandardFrame(in visibleFrame: NSRect) -> NSRect {
        let minS = effectiveMinSize(for: visibleFrame)
        let maxS = maxProportionalSize(in: visibleFrame, inset: NSSize(width: 32, height: 24))
        let target = maxS.width >= minS.width ? maxS : minS
        return centeredFrame(size: target, in: visibleFrame, yBias: 0)
    }

    static func clampedResize(
        _ proposed: NSSize,
        current: NSSize,
        minSize: NSSize,
        visibleFrame: NSRect?
    ) -> NSSize {
        let maxW: CGFloat = {
            guard let vf = visibleFrame else { return .greatestFiniteMagnitude }
            let cap = maxProportionalSize(in: vf, inset: NSSize(width: 12, height: 12))
            return max(minSize.width, cap.width)
        }()
        let dW = abs(proposed.width - current.width)
        let dH = abs(proposed.height - current.height) * aspectRatio
        let rawW = dH > dW ? proposed.height * aspectRatio : proposed.width
        let clampedW = min(max(rawW, minSize.width), maxW)
        return proportionalSize(forWidth: clampedW)
    }

    static func clampedRestoredFrame(_ saved: NSRect, in visibleFrame: NSRect?) -> NSRect {
        let minS = effectiveMinSize(for: visibleFrame)
        let maxW: CGFloat = {
            guard let vf = visibleFrame else { return max(minS.width, saved.width) }
            let cap = maxProportionalSize(in: vf, inset: NSSize(width: 16, height: 16))
            return max(minS.width, cap.width)
        }()
        let size = proportionalSize(forWidth: min(max(saved.width, minS.width), maxW))
        guard let vf = visibleFrame else {
            return NSRect(origin: saved.origin, size: size)
        }
        let x = min(max(vf.minX, round(saved.midX - size.width / 2)), max(vf.minX, vf.maxX - size.width))
        let y = min(max(vf.minY, round(saved.midY - size.height / 2)), max(vf.minY, vf.maxY - size.height))
        return NSRect(x: x, y: y, width: size.width, height: size.height)
    }

    static func steppedSize(from current: NSSize, delta: Int, visibleFrame: NSRect?) -> NSSize {
        let minS = effectiveMinSize(for: visibleFrame)
        let maxW: CGFloat = {
            guard let vf = visibleFrame else { return defaultSize.width + stepDelta.width * 6 }
            return max(minS.width, maxProportionalSize(in: vf, inset: NSSize(width: 24, height: 20)).width)
        }()
        let targetW = current.width + CGFloat(delta) * stepDelta.width
        return proportionalSize(forWidth: min(max(targetW, minS.width), maxW))
    }

    static func isExpanded(_ frame: NSRect, isFullScreen: Bool, visibleFrame: NSRect?) -> Bool {
        if isFullScreen { return true }
        let def = effectiveDefaultSize(for: visibleFrame)
        return frame.width > def.width + 24
    }
}
