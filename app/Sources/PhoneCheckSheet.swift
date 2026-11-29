import AppKit
import CoreImage
import SwiftUI

// MARK: - 扫码给手机体检 (in-Console modal; server lives in core/src/phone_check.rs)

@MainActor
final class PhoneCheckModel: ObservableObject {
    @Published private(set) var session: PhoneCheckSessionModel?
    @Published private(set) var qrImage: NSImage?
    @Published private(set) var isStarting = false
    @Published private(set) var now = Date()
    private var qrForURL: String?

    func start() {
        isStarting = true
        Task.detached(priority: .userInitiated) {
            let s = CoreWorkerClient.shared.startPhoneCheck()
            await MainActor.run {
                self.apply(s)
                self.isStarting = false
            }
        }
    }

    func poll() {
        now = Date()
        guard !isStarting, let phase = session?.phase, phase == "waiting" || phase == "checking" else { return }
        Task.detached(priority: .utility) {
            let s = CoreWorkerClient.shared.phoneCheckStatus()
            await MainActor.run { self.apply(s) }
        }
    }

    func stop() {
        CoreWorkerClient.shared.stopPhoneCheck()
    }

    /// Show a given state without starting a server (visual checks of each phase).
    func seed(_ s: PhoneCheckSessionModel, now: Date = Date()) {
        self.now = now
        apply(s)
    }

    /// Seconds left, from the absolute expiry so the countdown stays smooth between polls.
    var remainingSeconds: Int {
        guard let s = session, s.phase == "waiting" else { return 0 }
        return max(0, Int(s.expires_at) - Int(now.timeIntervalSince1970))
    }

    private func apply(_ s: PhoneCheckSessionModel?) {
        guard let s else {
            session = PhoneCheckSessionModel(phase: "error", url: nil, expires_at: 0, remaining_secs: 0, error: "无法启动手机体检，请重试", result: nil)
            return
        }
        if s != session { session = s }
        if let url = s.url, url != qrForURL {
            qrForURL = url
            qrImage = Self.qrCode(for: url)
        }
    }

    static func qrCode(for text: String) -> NSImage? {
        guard let filter = CIFilter(name: "CIQRCodeGenerator") else { return nil }
        filter.setValue(Data(text.utf8), forKey: "inputMessage")
        filter.setValue("M", forKey: "inputCorrectionLevel")
        guard let output = filter.outputImage?.transformed(by: CGAffineTransform(scaleX: 12, y: 12)),
              let cg = CIContext(options: [.useSoftwareRenderer: false]).createCGImage(output, from: output.extent) else { return nil }
        // Rasterise once: a lazy NSCIImageRep can draw blank in some SwiftUI render paths.
        return NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))
    }
}

struct PhoneCheckSheet: View {
    let palette: ShieldPalette
    let autoStart: Bool
    let onClose: () -> Void
    @StateObject private var model: PhoneCheckModel

    init(palette: ShieldPalette, autoStart: Bool = true, model: PhoneCheckModel? = nil, onClose: @escaping () -> Void) {
        self.palette = palette
        self.autoStart = autoStart
        self.onClose = onClose
        _model = StateObject(wrappedValue: model ?? PhoneCheckModel())
    }

    var body: some View {
        GeometryReader { geo in
            ZStack {
                Color.black.opacity(0.28)
                    .ignoresSafeArea()
                card(listMaxHeight: max(200, geo.size.height - 280))
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
        .onAppear { if autoStart { model.start() } }
        .onDisappear { if autoStart { model.stop() } }
        .task {
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                model.poll()
            }
        }
    }

    private func card(listMaxHeight: CGFloat) -> some View {
            VStack(alignment: .leading, spacing: 18) {
                header
                content(listMaxHeight: listMaxHeight)
            }
            .padding(24)
            .frame(width: 680)
            .background(RoundedRectangle(cornerRadius: 22, style: .continuous).fill(palette.cardSurface))
            .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.9))
            .shadow(color: Color.black.opacity(0.18), radius: 30, y: 12)
    }

    private var header: some View {
        HStack(spacing: 12) {
            ZStack {
                RoundedRectangle(cornerRadius: 10, style: .continuous).fill(palette.recessedTray).frame(width: 36, height: 36)
                Image(systemName: "iphone.gen3.radiowaves.left.and.right")
                    .font(.system(size: 16, weight: .semibold))
                    .foregroundColor(palette.titaniumAccent)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text("给手机体检")
                    .font(ShieldType.title3)
                    .foregroundColor(palette.inkPrimary)
                Text("检查手机的出口是否与 Mac 一致、有没有泄露")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
            }
            Spacer()
            ShieldCloseButton(helpText: "关闭并停止手机体检页", palette: palette, action: onClose)
        }
    }

    @ViewBuilder
    private func content(listMaxHeight: CGFloat) -> some View {
        switch model.session?.phase ?? "starting" {
        case "waiting": waitingView
        case "checking": progressView(title: "手机已连接，正在分析…", detail: "正在查询手机出口的纯净度，通常不超过 15 秒")
        case "done": resultView(listMaxHeight: listMaxHeight)
        case "expired": retryView(icon: "clock.badge.exclamationmark", title: "二维码已过期", detail: "为了安全，体检页只开放 5 分钟。重新生成一个即可。")
        case "error": retryView(icon: "wifi.exclamationmark", title: "暂时无法开始", detail: model.session?.error ?? "请确认这台 Mac 已连接 Wi‑Fi 后重试")
        default: progressView(title: "正在准备体检页…", detail: "只在你的局域网内临时开放")
        }
    }

    private var waitingView: some View {
        HStack(alignment: .top, spacing: 22) {
            ZStack {
                RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.white)
                if let qr = model.qrImage {
                    Image(nsImage: qr).interpolation(.none).resizable().scaledToFit().padding(12)
                }
            }
            .frame(width: 216, height: 216)
            .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.9))

            VStack(alignment: .leading, spacing: 12) {
                step(1, "让手机连上与这台 Mac 相同的 Wi‑Fi")
                step(2, "用手机相机扫描左侧二维码")
                step(3, "在打开的页面停留约 10 秒，结果会同时显示在这里")
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("等待手机扫码…")
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                    ShieldChip(text: "\(Self.mmss(model.remainingSeconds)) 后失效", icon: "clock", tone: model.remainingSeconds < 60 ? .warn : .neutral, palette: palette)
                }
                .padding(.top, 4)
                Text("如果 macOS 询问是否允许 Claude Shield 接受传入连接，请选择“允许”。")
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.subtleLabelColor)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func step(_ n: Int, _ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text("\(n)")
                .font(ShieldType.caption2Semibold)
                .foregroundColor(palette.titaniumAccent)
                .frame(width: 20, height: 20)
                .background(Circle().fill(palette.recessedTray))
            Text(text)
                .font(ShieldType.body2Medium)
                .foregroundColor(palette.inkPrimary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func progressView(title: String, detail: String) -> some View {
        HStack(spacing: 12) {
            ProgressView().controlSize(.small)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(ShieldType.body2Semibold).foregroundColor(palette.inkPrimary)
                Text(detail).font(ShieldType.captionRegular).foregroundColor(palette.labelColor)
            }
        }
        .frame(maxWidth: .infinity, minHeight: 120, alignment: .leading)
    }

    private func retryView(icon: String, title: String, detail: String) -> some View {
        ShieldEmptyState(icon: icon, title: title, detail: detail, actionTitle: "重新生成二维码", palette: palette) {
            model.start()
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 8)
    }

    /// Fits without scrolling at the Console's default size; scrolls only in a very short window.
    @ViewBuilder
    private func resultView(listMaxHeight: CGFloat) -> some View {
        if let r = model.session?.result {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 12) {
                    Image(systemName: Self.overallIcon(r.overall))
                        .font(.system(size: 22, weight: .semibold))
                        .foregroundColor(palette.color(for: Self.overallTone(r.overall)))
                    VStack(alignment: .leading, spacing: 2) {
                        Text(r.summary).font(ShieldType.bodyMedium).foregroundColor(palette.inkPrimary)
                        Text(Self.exitLine(r)).font(ShieldType.monoCaption).foregroundColor(palette.labelColor).textSelection(.enabled)
                    }
                }
                ViewThatFits(in: .vertical) {
                    resultRows(r)
                    ScrollView { resultRows(r) }
                }
                .frame(maxHeight: listMaxHeight)
                HStack {
                    Text("手机设置建议已显示在手机页面上。").font(ShieldType.caption2Medium).foregroundColor(palette.subtleLabelColor)
                    Spacer()
                    ShieldSecondaryButton(title: "再测一次", icon: "arrow.clockwise", height: 34, palette: palette) { model.start() }
                    ShieldPrimaryButton(title: "完成", height: 34, palette: palette, action: onClose)
                }
            }
        }
    }

    private func resultRows(_ r: PhoneCheckResultModel) -> some View {
                    VStack(spacing: 0) {
                        ForEach(Array(r.items.enumerated()), id: \.element.key) { idx, it in
                            if idx > 0 { Rectangle().fill(palette.dividerColor).frame(height: 1) }
                            HStack(alignment: .top, spacing: 12) {
                                VStack(alignment: .leading, spacing: 1) {
                                    Text(it.title).font(ShieldType.body2Semibold).foregroundColor(palette.inkPrimary)
                                    Text(it.detail).font(ShieldType.captionRegular).foregroundColor(palette.labelColor)
                                        .fixedSize(horizontal: false, vertical: true)
                                        .textSelection(.enabled)
                                }
                                Spacer(minLength: 8)
                                ShieldChip(text: Self.statusLabel(it.status), tone: Self.statusTone(it.status), palette: palette)
                            }
                            .padding(.vertical, 7)
                        }
                    }
                    .padding(.horizontal, 16)
                    .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(palette.recessedTray.opacity(0.5)))
    }

    static func mmss(_ s: Int) -> String { String(format: "%d:%02d", s / 60, s % 60) }

    static func statusLabel(_ s: String) -> String {
        switch s {
        case "pass": return "通过"
        case "warn": return "注意"
        case "fail": return "风险"
        default: return "无法检测"
        }
    }

    static func statusTone(_ s: String) -> ShieldTone {
        switch s {
        case "pass": return .good
        case "warn": return .warn
        case "fail": return .danger
        default: return .neutral
        }
    }

    static func overallTone(_ s: String) -> ShieldTone {
        switch s {
        case "good": return .good
        case "warn": return .warn
        case "danger": return .danger
        default: return .neutral
        }
    }

    static func overallIcon(_ s: String) -> String {
        switch s {
        case "good": return "checkmark.shield.fill"
        case "warn": return "exclamationmark.shield.fill"
        case "danger": return "xmark.shield.fill"
        default: return "questionmark.circle.fill"
        }
    }

    static func exitLine(_ r: PhoneCheckResultModel) -> String {
        let phone = [r.phone_ip, r.phone_country].compactMap { $0 }.joined(separator: " · ")
        let mac = [r.mac_ip, r.mac_country].compactMap { $0 }.joined(separator: " · ")
        return "手机 \(phone.isEmpty ? "未知" : phone)   Mac \(mac.isEmpty ? "未知" : mac)"
    }
}
