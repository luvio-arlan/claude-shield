import Cocoa
import SwiftUI

// MARK: - Shared Metric Thresholds & Interaction Primitives

enum ShieldMetricsStyle {
    static func purityColor(_ score: Int, safe: Color, warn: Color, danger: Color) -> Color {
        if score >= LaunchGuardContext.safePurityThreshold { return safe }
        if score >= 60 { return warn }
        return danger
    }

    static func latencyColor(_ ms: Int, safe: Color, warn: Color, danger: Color) -> Color {
        if ms < 350 { return safe }
        if ms < 700 { return warn }
        return danger
    }

    static func apiLatencyColor(_ ms: Int, jitter: Int?, safe: Color, warn: Color, danger: Color) -> Color {
        let j = jitter ?? 0
        if ms >= 800 || j >= 150 { return danger }
        if ms >= 450 || j >= 80 { return warn }
        return safe
    }
}

struct ShieldStatusPresentation: Equatable {
    let tone: ShieldTone
    let title: String
    let heroTitle: String
    let badge: String
    let dot: Bool

    func accentColor(in palette: ShieldPalette) -> Color {
        palette.color(for: tone)
    }
    static func gateReasonCopy(_ reason: String?) -> (title: String, menuText: String, isDrift: Bool) {
        switch reason {
        case "api_drift": return ("Claude API 出口偏离", "API 出口偏离", true)
        case "api_unverified": return ("API 出口未核验", "API 待核验", false)
        case "ip_drift", "drift": return ("出口已变化", "出口已变", true)
        case "transit_hop": return ("中转节点变化", "中转变化", true)
        case "region_banned", "tun_region_leak": return ("出口地区受限", "地区受限", true)
        case "exit_verifying", "network_unverified", "boot_unverified": return ("正在核验出口", "核验出口…", false)
        case "upstream_wave_drop": return ("上游连接中断", "上游中断", false)
        case "backend_restart": return ("代理后端中断", "后端中断", false)
        case "network_changed", "utun_changed", "tun_lost", "route_changed": return ("网络路由变化", "路由变化", false)
        case "system_sleep": return ("休眠断网保护", "休眠保护", false)
        case "space_purify_done": return ("环境重置待换出口", "待换出口", false)
        case "switch_interrupted": return ("空间切换已回退", "切换回退", false)
        case "aegis_exit_check", "unknown_exit": return ("出口校验未通过", "校验未过", true)
        case "self_test_failed": return ("浏览器自检拦截", "自检拦截", true)
        case "direct_mode": return ("代理直连已拦", "直连已拦", true)
        case "offline", "upstream_down": return ("代理暂不可达", "代理断开", false)
        default: return ("已秒断保护", "已暂停保护", false)
        }
    }
}

extension ShieldViewModel {
    /// Single source of truth for radar, popover, and console status tone, headline, and badge.
    var statusPresentation: ShieldStatusPresentation {
        if snapshot.expected_ip == "检测中..." {
            return ShieldStatusPresentation(
                tone: .info, title: "正在检测出口", heroTitle: "正在检测出口",
                badge: "检测中", dot: true
            )
        }
        if gateUnavailable && snapshot.isSafe && networkPhase == .steady && !liveExit.verifying {
            let text = gateStatus == nil ? "正在连接防护服务" : "防护服务未连接"
            return ShieldStatusPresentation(tone: .warn, title: text, heroTitle: text, badge: gateStatus == nil ? "连接中" : "未连接", dot: true)
        }
        if exitReady, pfStatus?.needsReactivation == true {
            return ShieldStatusPresentation(
                tone: .warn, title: "防火墙待验证", heroTitle: "出口正常，防火墙待验证",
                badge: "待激活", dot: true
            )
        }
        if exitReady && snapshot.hasSplitRoute {
            return ShieldStatusPresentation(tone: .warn, title: "Claude 走其他出口",
                heroTitle: "Claude 与通用出口不同", badge: "已分流", dot: true)
        }
        if snapshot.isSafe && needsLiveCheck && gateStatus?.isOpen == true && networkPhase == .steady {
            return ShieldStatusPresentation(tone: .info, title: "正在核验出口", heroTitle: "正在核验当前线路", badge: "核验中", dot: true)
        }
        if showsSafe {
            return ShieldStatusPresentation(
                tone: .good, title: "防护正常运行", heroTitle: "防护正常运行",
                badge: "正常", dot: true
            )
        }
        let currentGateMode = gateStatus?.mode ?? snapshot.defenses.gateModeValue
        if currentGateMode != "paused", isGateClosedByStatus, snapshot.isConfirmedIPDrift,
           !snapshot.regionBanned, networkPhase == .steady, !spaceTransitionActive {
            return ShieldStatusPresentation(tone: .danger, title: "出口与绑定不符",
                heroTitle: "出口与身份绑定不符", badge: "已拦截", dot: true)
        }
        if isShowingCalmNetworkTransition && !snapshot.regionBanned && currentGateMode != "paused" {
            if isRetryingTransientProbe && networkPhase == .steady && !liveExit.verifying {
                return ShieldStatusPresentation(
                    tone: .info,
                    title: "正在复测出口",
                    heroTitle: "正在复测出口",
                    badge: "复测中",
                    dot: true
                )
            }
            if liveExit.verifying {
                return ShieldStatusPresentation(
                    tone: .info,
                    title: "正在核验出口",
                    heroTitle: "正在核验新出口",
                    badge: "核验中",
                    dot: true
                )
            }
            let offline = networkPhase == .offline
            return ShieldStatusPresentation(
                tone: isCalmSettling ? .info : .warn,
                title: offline ? "等待网络连接" : "网络切换中",
                heroTitle: offline ? "等待网络连接" : "正在适应新网络",
                badge: offline ? "未联网" : "重连中",
                dot: true
            )
        }
        if isGateClosedByStatus && !snapshot.regionBanned && !snapshot.desktopUnprotected && !snapshot.hasUnprotectedCLI && !liveExit.verifying {
            let isPaused = currentGateMode == "paused"
            if !isPaused, let secs = gateStatus?.cooldown_remaining_secs, secs > 0 {
                return ShieldStatusPresentation(
                    tone: .warn,
                    title: "防抖冷却中（\(secs)s）",
                    heroTitle: "线路波动防抖冷却中（剩余 \(secs)s）",
                    badge: "冷却中",
                    dot: true
                )
            }
            if !isPaused && gateStatus?.reason == "exit_verifying" {
                return ShieldStatusPresentation(tone: .warn, title: "出口待核验",
                    heroTitle: "出口待核验", badge: "未放行", dot: true)
            }
            let copy = ShieldStatusPresentation.gateReasonCopy(gateStatus?.reason)
            let urgent = copy.isDrift || (snapshot.anyClaudeRunning && !isPaused)
            return ShieldStatusPresentation(
                tone: urgent ? .danger : .warn,
                title: isPaused ? "已静默暂停访问" : copy.title,
                heroTitle: isPaused ? "已静默暂停 Claude 访问" : "\(copy.title)，已保护通道",
                badge: isPaused ? "已暂停" : "已秒断",
                dot: !isPaused
            )
        }
        if snapshot.regionBanned {
            let code = snapshot.bannedRegionCode.map { "（\($0)）" } ?? ""
            return ShieldStatusPresentation(
                tone: .danger, title: "出口地区受限\(code)", heroTitle: "出口地区受限\(code)",
                badge: "地区受限", dot: true
            )
        }
        if !snapshot.isConfirmedIPDrift && (snapshot.desktopUnprotected || snapshot.hasUnprotectedCLI) {
            return ShieldStatusPresentation(
                tone: .danger, title: "发现未保护进程", heroTitle: "发现未保护进程",
                badge: "需处理", dot: true
            )
        }
        if !snapshot.anyClaudeRunning && snapshot.defenses.isGateRunning && snapshot.defenses.gateModeValue != "open" {
            return ShieldStatusPresentation(
                tone: .warn, title: "已静默暂停访问", heroTitle: "已静默暂停 Claude 访问",
                badge: "已暂停", dot: false
            )
        }
        let isCritical = snapshot.desktopUnprotected || snapshot.hasUnprotectedCLI
            || (snapshot.isConfirmedIPDrift && snapshot.anyClaudeRunning)
        return ShieldStatusPresentation(
            tone: isCritical ? .danger : .warn,
            title: "检测到出口异常",
            heroTitle: "检测到出口异常",
            badge: "已拦截",
            dot: true
        )
    }
}

typealias LocalState = ShieldLocal

enum MenuBarShieldState: Hashable {
    case checking
    case loading
    case armed
    case alert
}

@MainActor
enum ShieldBrandGraphics {
    private static var menuBarIconCache: [MenuBarShieldState: NSImage] = [:]
    private static var badgeEmblemCache: [String: NSImage] = [:]

    private static let sparkTemplateCG: CGImage? = {
        let candidates: [URL?] = [
            Bundle.main.url(forResource: "claude-spark-template", withExtension: "png"),
            URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
                .appendingPathComponent("assets/claude-spark-template.png"),
        ]
        for url in candidates.compactMap({ $0 }) {
            if let img = NSImage(contentsOf: url),
               let cg = img.cgImage(forProposedRect: nil, context: nil, hints: nil) {
                return cg
            }
        }
        return nil
    }()

    static func tautShieldPath(cx: CGFloat, cy: CGFloat, w: CGFloat, h: CGFloat) -> CGPath {
        let hw = w / 2.0
        let hh = h / 2.0
        func pt(_ nx: CGFloat, _ ny: CGFloat) -> CGPoint {
            CGPoint(x: cx + nx * hw, y: cy + ny * hh)
        }

        let p = CGMutablePath()
        p.move(to: pt(0.0, 0.99))
        p.addCurve(to: pt(0.89, 0.84), control1: pt(0.28, 0.99), control2: pt(0.64, 0.93))
        p.addCurve(to: pt(0.99, 0.70), control1: pt(0.96, 0.81), control2: pt(0.99, 0.77))
        p.addCurve(to: pt(0.90, 0.02), control1: pt(0.99, 0.44), control2: pt(0.97, 0.22))
        p.addCurve(to: pt(0.07, -0.96), control1: pt(0.80, -0.44), control2: pt(0.45, -0.80))
        p.addCurve(to: pt(-0.07, -0.96), control1: pt(0.025, -0.995), control2: pt(-0.025, -0.995))
        p.addCurve(to: pt(-0.90, 0.02), control1: pt(-0.45, -0.80), control2: pt(-0.80, -0.44))
        p.addCurve(to: pt(-0.99, 0.70), control1: pt(-0.97, 0.22), control2: pt(-0.99, 0.44))
        p.addCurve(to: pt(-0.89, 0.84), control1: pt(-0.99, 0.77), control2: pt(-0.96, 0.81))
        p.addCurve(to: pt(0.0, 0.99), control1: pt(-0.64, 0.93), control2: pt(-0.28, 0.99))
        p.closeSubpath()
        return p
    }

    static func drawTwinWingShield(
        in ctx: CGContext,
        cx: CGFloat,
        cy: CGFloat,
        cutCenterY: CGFloat,
        outerW: CGFloat,
        outerH: CGFloat,
        ringThicknessX: CGFloat,
        ringThicknessY: CGFloat,
        gapWidth: CGFloat,
        upperLeftColor: CGColor,
        lowerRightColor: CGColor
    ) {
        let outerShield = tautShieldPath(cx: cx, cy: cy, w: outerW, h: outerH)
        let innerShield = tautShieldPath(
            cx: cx,
            cy: cy + outerH * 0.004,
            w: max(1, outerW - ringThicknessX * 2),
            h: max(1, outerH - ringThicknessY * 2)
        )

        let ring = CGMutablePath()
        ring.addPath(outerShield)
        ring.addPath(innerShield)

        let shift = (gapWidth / 2.0) * sqrt(2.0)
        let span = max(outerW, outerH) * 2.5

        ctx.saveGState()
        ctx.addPath(ring)
        ctx.clip(using: .evenOdd)
        let ulPoly = CGMutablePath()
        ulPoly.move(to: CGPoint(x: cx - span, y: cutCenterY - span + shift))
        ulPoly.addLine(to: CGPoint(x: cx + span, y: cutCenterY + span + shift))
        ulPoly.addLine(to: CGPoint(x: cx + span, y: cutCenterY + span * 2.5))
        ulPoly.addLine(to: CGPoint(x: cx - span, y: cutCenterY + span * 2.5))
        ulPoly.closeSubpath()
        ctx.addPath(ulPoly)
        ctx.setFillColor(upperLeftColor)
        ctx.fillPath()
        ctx.restoreGState()

        ctx.saveGState()
        ctx.addPath(ring)
        ctx.clip(using: .evenOdd)
        let lrPoly = CGMutablePath()
        lrPoly.move(to: CGPoint(x: cx - span, y: cutCenterY - span - shift))
        lrPoly.addLine(to: CGPoint(x: cx + span, y: cutCenterY + span - shift))
        lrPoly.addLine(to: CGPoint(x: cx + span, y: cutCenterY - span * 2.5))
        lrPoly.addLine(to: CGPoint(x: cx - span, y: cutCenterY - span * 2.5))
        lrPoly.closeSubpath()
        ctx.addPath(lrPoly)
        ctx.setFillColor(lowerRightColor)
        ctx.fillPath()
        ctx.restoreGState()
    }

    static func drawClaudeSpark(in ctx: CGContext, rect: CGRect, tint: CGColor) {
        if let sparkCG = sparkTemplateCG {
            ctx.saveGState()
            ctx.interpolationQuality = .high
            ctx.clip(to: rect, mask: sparkCG)
            ctx.setFillColor(tint)
            ctx.fill(rect)
            ctx.restoreGState()
            return
        }

        let cx = rect.midX
        let cy = rect.midY
        let r = min(rect.width, rect.height) * 0.46
        ctx.saveGState()
        ctx.setStrokeColor(tint)
        ctx.setLineWidth(max(1.2, r * 0.22))
        ctx.setLineCap(.round)
        for i in 0..<8 {
            let a = CGFloat(i) * (.pi / 4.0)
            let len = (i % 2 == 0) ? r : r * 0.84
            ctx.move(to: CGPoint(x: cx, y: cy))
            ctx.addLine(to: CGPoint(x: cx + cos(a) * len, y: cy + sin(a) * len))
        }
        ctx.strokePath()
        ctx.restoreGState()
    }

    static func makeMenuBarIcon(state: MenuBarShieldState) -> NSImage {
        if let cached = menuBarIconCache[state] {
            return cached
        }
        let size = NSSize(width: 18, height: 18)
        let image = NSImage(size: size, flipped: false) { rect in
            guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
            ctx.setAllowsAntialiasing(true)
            ctx.setShouldAntialias(true)

            let primaryColor: NSColor
            let secondaryColor: NSColor
            let sparkColor: NSColor
            let dotColor: NSColor

            switch state {
            case .armed:
                primaryColor = NSColor.labelColor
                secondaryColor = NSColor.labelColor.withAlphaComponent(0.72)
                sparkColor = NSColor.labelColor
                dotColor = NSColor(srgbRed: 0.13, green: 0.77, blue: 0.42, alpha: 1.0)
            case .checking, .loading:
                primaryColor = NSColor.labelColor.withAlphaComponent(0.88)
                secondaryColor = NSColor.labelColor.withAlphaComponent(0.58)
                sparkColor = NSColor.labelColor.withAlphaComponent(0.85)
                if state == .checking {
                    let dark = NSAppearance.currentDrawing().bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                    dotColor = NSColor(ShieldPalette(isDark: dark).color(for: .info))
                } else {
                    dotColor = NSColor(srgbRed: 0.96, green: 0.65, blue: 0.14, alpha: 1.0)
                }
            case .alert:
                let alertRed = NSColor(srgbRed: 0.95, green: 0.29, blue: 0.29, alpha: 1.0)
                primaryColor = alertRed
                secondaryColor = alertRed.withAlphaComponent(0.76)
                sparkColor = alertRed
                dotColor = alertRed
            }

            let cx = rect.midX - 0.5
            let cy = rect.midY
            let cutY = cy + 0.8

            ctx.beginTransparencyLayer(auxiliaryInfo: nil)

            drawTwinWingShield(
                in: ctx,
                cx: cx,
                cy: cy,
                cutCenterY: cutY,
                outerW: 13.4,
                outerH: 15.8,
                ringThicknessX: 1.95,
                ringThicknessY: 2.15,
                gapWidth: 1.15,
                upperLeftColor: primaryColor.cgColor,
                lowerRightColor: secondaryColor.cgColor
            )

            if state == .alert {
                ctx.saveGState()
                ctx.setFillColor(sparkColor.cgColor)
                let bar = CGRect(x: cx - 0.85, y: cutY - 0.6, width: 1.7, height: 4.5)
                ctx.addPath(CGPath(roundedRect: bar, cornerWidth: 0.85, cornerHeight: 0.85, transform: nil))
                ctx.fillPath()
                ctx.fillEllipse(in: CGRect(x: cx - 0.9, y: cutY - 3.1, width: 1.8, height: 1.8))
                ctx.restoreGState()
            } else {
                let sparkSize: CGFloat = 6.8
                let sparkRect = CGRect(x: cx - sparkSize / 2.0, y: cutY - sparkSize / 2.0, width: sparkSize, height: sparkSize)
                drawClaudeSpark(in: ctx, rect: sparkRect, tint: sparkColor.cgColor)
            }

            let dotCenter = CGPoint(x: rect.maxX - 3.3, y: rect.minY + 3.4)
            let haloR: CGFloat = 3.55
            ctx.saveGState()
            ctx.setBlendMode(.clear)
            ctx.fillEllipse(in: CGRect(x: dotCenter.x - haloR, y: dotCenter.y - haloR, width: haloR * 2, height: haloR * 2))
            ctx.restoreGState()

            ctx.endTransparencyLayer()

            let dotR: CGFloat = 2.45
            ctx.saveGState()
            ctx.setFillColor(dotColor.cgColor)
            ctx.fillEllipse(in: CGRect(x: dotCenter.x - dotR, y: dotCenter.y - dotR, width: dotR * 2, height: dotR * 2))
            ctx.restoreGState()

            return true
        }
        image.isTemplate = false
        menuBarIconCache[state] = image
        return image
    }

    static func makePopoverBadgeEmblem(isSafe: Bool, tone: ShieldTone = .danger, isDark: Bool) -> NSImage {
        let cacheKey = "\(isSafe)-\(tone)-\(isDark)"
        if let cached = badgeEmblemCache[cacheKey] {
            return cached
        }
        let ptSize: CGFloat = 38
        let scale: CGFloat = 3
        let pxSize = Int(ptSize * scale)
        let cs = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: nil,
            width: pxSize,
            height: pxSize,
            bitsPerComponent: 8,
            bytesPerRow: 0,
            space: cs,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return NSImage(size: NSSize(width: ptSize, height: ptSize))
        }
        ctx.interpolationQuality = .high
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)
        ctx.scaleBy(x: scale, y: scale)

        let cx = ptSize / 2.0
        let cy = ptSize / 2.0 - 0.3
        let sparkCy = cy + 1.5

        let ulColor: CGColor
        let lrColor: CGColor
        let sparkTint: CGColor
        let showSpark: Bool

        if isSafe {
            ulColor = isDark
                ? CGColor(srgbRed: 0.95, green: 0.93, blue: 0.89, alpha: 1.0)
                : CGColor(srgbRed: 0.114, green: 0.110, blue: 0.102, alpha: 1.0)
            lrColor = isDark
                ? CGColor(srgbRed: 0.72, green: 0.69, blue: 0.65, alpha: 1.0)
                : CGColor(srgbRed: 0.239, green: 0.227, blue: 0.212, alpha: 1.0)
            sparkTint = CGColor(srgbRed: 0.851, green: 0.463, blue: 0.333, alpha: 1.0)
            showSpark = true
        } else {
            switch tone {
            case .warn:
                ulColor = isDark
                    ? CGColor(srgbRed: 0.945, green: 0.725, blue: 0.305, alpha: 1.0)
                    : CGColor(srgbRed: 0.765, green: 0.475, blue: 0.075, alpha: 1.0)
                lrColor = isDark
                    ? CGColor(srgbRed: 0.785, green: 0.565, blue: 0.205, alpha: 1.0)
                    : CGColor(srgbRed: 0.595, green: 0.355, blue: 0.055, alpha: 1.0)
                sparkTint = ulColor
                showSpark = false
            case .info:
                ulColor = isDark
                    ? CGColor(srgbRed: 0.560, green: 0.750, blue: 0.920, alpha: 1.0)
                    : CGColor(srgbRed: 0.220, green: 0.390, blue: 0.570, alpha: 1.0)
                lrColor = isDark
                    ? CGColor(srgbRed: 0.400, green: 0.580, blue: 0.760, alpha: 1.0)
                    : CGColor(srgbRed: 0.160, green: 0.300, blue: 0.460, alpha: 1.0)
                sparkTint = ulColor
                showSpark = true
            case .danger, .good, .neutral:
                ulColor = isDark
                    ? CGColor(srgbRed: 0.98, green: 0.42, blue: 0.44, alpha: 1.0)
                    : CGColor(srgbRed: 0.84, green: 0.16, blue: 0.16, alpha: 1.0)
                lrColor = isDark
                    ? CGColor(srgbRed: 0.82, green: 0.26, blue: 0.28, alpha: 1.0)
                    : CGColor(srgbRed: 0.68, green: 0.12, blue: 0.12, alpha: 1.0)
                sparkTint = ulColor
                showSpark = false
            }
        }

        drawTwinWingShield(
            in: ctx,
            cx: cx,
            cy: cy,
            cutCenterY: sparkCy,
            outerW: 23.2,
            outerH: 27.6,
            ringThicknessX: 2.7,
            ringThicknessY: 3.1,
            gapWidth: 1.45,
            upperLeftColor: ulColor,
            lowerRightColor: lrColor
        )

        if showSpark {
            let sparkSize: CGFloat = 11.8
            let sparkRect = CGRect(x: cx - sparkSize / 2.0, y: sparkCy - sparkSize / 2.0, width: sparkSize, height: sparkSize)
            drawClaudeSpark(in: ctx, rect: sparkRect, tint: sparkTint)
        } else {
            ctx.saveGState()
            ctx.setFillColor(sparkTint)
            let bar = CGRect(x: cx - 1.25, y: sparkCy - 1.0, width: 2.5, height: 6.4)
            ctx.addPath(CGPath(roundedRect: bar, cornerWidth: 1.25, cornerHeight: 1.25, transform: nil))
            ctx.fillPath()
            ctx.fillEllipse(in: CGRect(x: cx - 1.35, y: sparkCy - 4.4, width: 2.7, height: 2.7))
            ctx.restoreGState()
        }

        guard let cg = ctx.makeImage() else {
            return NSImage(size: NSSize(width: ptSize, height: ptSize))
        }
        let img = NSImage(cgImage: cg, size: NSSize(width: ptSize, height: ptSize))
        badgeEmblemCache[cacheKey] = img
        return img
    }
}

struct PulsingOpacityView<Content: View>: View {
    let isActive: Bool
    let duration: Double
    let minOpacity: Double
    let maxOpacity: Double
    @ViewBuilder let content: () -> Content

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        // Static ambient halo avoids 60-120Hz SwiftUI ViewGraph wakeups & Liquid Glass re-layout on macOS 26+.
        let opacity = reduceMotion ? maxOpacity : (isActive ? (minOpacity + maxOpacity) * 0.55 : minOpacity)
        content().opacity(opacity)
    }
}

struct ShieldStatusBadge: View {
    let isSafe: Bool
    var tone: ShieldTone = .danger
    let accentColor: Color
    let isDark: Bool
    var isActive: Bool = true

    var body: some View {
        let tileBgTop = isDark
            ? Color(red: 0.185, green: 0.198, blue: 0.220)
            : Color.white
        let tileBgBot = isDark
            ? Color(red: 0.125, green: 0.135, blue: 0.152)
            : Color(red: 0.935, green: 0.940, blue: 0.928)
        let tileBorder = isSafe
            ? (isDark ? Color.white.opacity(0.15) : Color.black.opacity(0.08))
            : accentColor.opacity(isDark ? 0.55 : 0.45)

        ZStack {
            PulsingOpacityView(
                isActive: isActive,
                duration: 2.0,
                minOpacity: isDark ? 0.08 : 0.05,
                maxOpacity: isDark ? 0.22 : 0.14
            ) {
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .fill(accentColor)
            }
            .frame(width: 46, height: 46)

            RoundedRectangle(cornerRadius: 11, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [tileBgTop, tileBgBot],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                )
                .frame(width: 38, height: 38)
                .overlay(
                    RoundedRectangle(cornerRadius: 11, style: .continuous)
                        .strokeBorder(tileBorder, lineWidth: 0.85)
                )
                .shadow(color: Color.black.opacity(isDark ? 0.30 : 0.075), radius: 5, y: 2)

            Image(nsImage: ShieldBrandGraphics.makePopoverBadgeEmblem(isSafe: isSafe, tone: tone, isDark: isDark))
                .resizable()
                .interpolation(.high)
                .frame(width: 38, height: 38)

            Circle()
                .fill(accentColor)
                .frame(width: 8.5, height: 8.5)
                .overlay(
                    Circle()
                        .strokeBorder(isDark ? Color(red: 0.13, green: 0.14, blue: 0.16) : Color.white, lineWidth: 1.8)
                )
                .shadow(color: accentColor.opacity(0.45), radius: 2.5, y: 0.5)
                .offset(x: 15.5, y: 15.5)
        }
    }
}

/// Full reports scroll within radar height. An empty report uses its intrinsic height.
struct MatchedHeightTabStack: Layout {
    let compactReport: Bool
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? 400
        guard let primary = compactReport ? subviews.last : subviews.first else {
            return CGSize(width: width, height: 0)
        }
        let primaryHeight = primary.sizeThatFits(ProposedViewSize(width: width, height: nil)).height
        return CGSize(width: width, height: primaryHeight)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let exactProposal = ProposedViewSize(width: bounds.width, height: bounds.height)
        for subview in subviews {
            subview.place(at: bounds.origin, anchor: .topLeading, proposal: exactProposal)
        }
    }
}

struct VisualEffectView: NSViewRepresentable {
    let material: NSVisualEffectView.Material
    let blendingMode: NSVisualEffectView.BlendingMode

    func makeNSView(context: Context) -> NSVisualEffectView {
        let view = NSVisualEffectView()
        view.material = material
        view.blendingMode = blendingMode
        view.state = .active
        return view
    }

    func updateNSView(_ nsView: NSVisualEffectView, context: Context) {
        if nsView.material != material {
            nsView.material = material
        }
        if nsView.blendingMode != blendingMode {
            nsView.blendingMode = blendingMode
        }
    }
}


// MARK: - Console scroll container

struct ShieldConsoleScroll<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View {
        ScrollView(.vertical, showsIndicators: false) { content() }
    }
}
