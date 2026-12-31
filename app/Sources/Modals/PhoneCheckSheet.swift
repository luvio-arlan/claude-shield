import AppKit
import CoreImage
import SwiftUI

// MARK: - 扫码给手机体检 (in-Console modal; server lives in core/src/purity/phone_check.rs)

@MainActor
final class PhoneCheckModel: ObservableObject {
    @Published private(set) var session: PhoneCheckSessionModel?
    @Published private(set) var qrImage: NSImage?
    @Published private(set) var isStarting = false
    @Published private(set) var now = Date()
    private var qrForURL: String?
    private var generation: UInt64 = 0
    private var isClosed = false
    private var isPolling = false
    // A single serial lane also orders an old sheet's stop before the next
    // sheet's start. A late QR image must never stop the new listener.
    private nonisolated static let worker = DispatchQueue(label: "com.local.claude.shield.phone-check", qos: .userInitiated)
    private nonisolated static let qrContext = CIContext(options: [.useSoftwareRenderer: true])

    func start() {
        isClosed = false
        isPolling = false
        generation &+= 1
        let gen = generation
        isStarting = true
        session = nil
        qrForURL = nil
        qrImage = nil
        now = Date()
        Self.worker.async { [weak self] in
            let s = CoreWorkerClient.shared.startPhoneCheck()
            let cg = s?.url.flatMap { Self.qrCGImage(for: $0) }
            DispatchQueue.main.async { [weak self] in
                guard let self, !self.isClosed, self.generation == gen else { return }
                self.apply(s, prebuiltQR: cg)
                self.isStarting = false
            }
        }
    }

    func poll() {
        guard !isClosed, !isStarting, !isPolling,
              let phase = session?.phase, phase == "waiting" || phase == "checking" else { return }
        if phase == "waiting" {
            now = Date()
        }
        isPolling = true
        let gen = generation
        let cachedURL = qrForURL
        Self.worker.async { [weak self] in
            let s = CoreWorkerClient.shared.phoneCheckStatus()
            let cg: CGImage? = (s?.url != nil && s?.url != cachedURL) ? s?.url.flatMap { Self.qrCGImage(for: $0) } : nil
            DispatchQueue.main.async { [weak self] in
                guard let self, !self.isClosed, self.generation == gen else { return }
                self.isPolling = false
                self.apply(s, prebuiltQR: cg)
            }
        }
    }

    func stop() {
        isClosed = true
        generation &+= 1
        isStarting = false
        isPolling = false
        session = nil
        qrImage = nil
        qrForURL = nil
        Self.worker.async { CoreWorkerClient.shared.stopPhoneCheck() }
    }

    /// Seconds left, from the absolute expiry so the countdown stays smooth between polls.
    var remainingSeconds: Int {
        guard let s = session, s.phase == "waiting" else { return 0 }
        return max(0, Int(s.expires_at) - Int(now.timeIntervalSince1970))
    }

    private func apply(_ s: PhoneCheckSessionModel?, prebuiltQR: CGImage? = nil) {
        guard let s, s.phase != "idle", s.phase != "waiting" || (s.url != nil && (s.url == qrForURL || prebuiltQR != nil)) else {
            stop()
            session = PhoneCheckSessionModel(phase: "error", url: nil, expires_at: 0, remaining_secs: 0,
                error: "体检页已关闭或二维码生成失败，请重新生成。", result: nil)
            return
        }
        if s != session { session = s }
        if s.phase != "waiting" {
            qrForURL = nil
            qrImage = nil
        } else if let url = s.url, let cg = prebuiltQR {
            qrForURL = url
            qrImage = NSImage(cgImage: cg, size: NSSize(width: cg.width, height: cg.height))
        }
    }

    private nonisolated static func qrCGImage(for text: String) -> CGImage? {
        guard let filter = CIFilter(name: "CIQRCodeGenerator") else { return nil }
        filter.setValue(Data(text.utf8), forKey: "inputMessage")
        filter.setValue("M", forKey: "inputCorrectionLevel")
        guard let output = filter.outputImage?.transformed(by: CGAffineTransform(scaleX: 12, y: 12)) else { return nil }
        return qrContext.createCGImage(output, from: output.extent)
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
                ShieldModalBackdropScrim(palette: palette)
                card(
                    width: min(760, max(560, geo.size.width - 48)),
                    listMaxHeight: max(220, geo.size.height - 190)
                )
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
        .onAppear { if autoStart { model.start() } }
        .onDisappear { if autoStart { model.stop() } }
        .task(id: model.session?.phase) {
            guard let phase = model.session?.phase, phase == "waiting" || phase == "checking" else { return }
            while !Task.isCancelled {
                do { try await Task.sleep(nanoseconds: 1_000_000_000) } catch { return }
                model.poll()
            }
        }
    }

    private func card(width: CGFloat, listMaxHeight: CGFloat) -> some View {
            VStack(alignment: .leading, spacing: 18) {
                header
                content(listMaxHeight: listMaxHeight)
            }
            .padding(24)
            .frame(width: width)
            .shieldModalSheetSurface(radius: 22, shadowRadius: 30, shadowY: 12, palette: palette)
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
                Text("对比两端的出口，检查 DNS、IPv6 和 WebRTC")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
            }
            Spacer()
            ShieldCloseButton(helpText: "关闭并停止手机体检页 (Esc)", palette: palette, action: onClose)
                .keyboardShortcut(.cancelAction)
        }
    }

    @ViewBuilder
    private func content(listMaxHeight: CGFloat) -> some View {
        switch model.session?.phase ?? "starting" {
        case "waiting": waitingView
        case "checking": progressView(title: "手机已连接，正在分析…", detail: "正在查询手机出口的纯净度，通常不超过 15 秒")
        case "done": resultView(listMaxHeight: listMaxHeight)
        case "expired": retryView(icon: "clock.badge.exclamationmark", title: "二维码已过期", detail: "为了安全，体检页只开放 5 分钟。重新生成一个即可。")
        case "error": retryView(icon: "wifi.exclamationmark", title: "暂时无法开始", detail: model.session?.error ?? "请检查网络连接后重试")
        default: progressView(title: "正在准备体检页…", detail: "正在开启局域网临时体检页，5 分钟后自动关闭")
        }
    }

    private var waitingView: some View {
        return HStack(alignment: .top, spacing: 22) {
            ZStack {
                RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.white)
                if let qr = model.qrImage {
                    Image(nsImage: qr).interpolation(.none).resizable().scaledToFit().padding(12)
                }
            }
            .frame(width: 216, height: 216)
            .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.9))

            VStack(alignment: .leading, spacing: 12) {
                step(1, "将手机和 Mac 连接到同一个可信 Wi-Fi")
                step(2, "用手机相机扫码，请勿分享二维码")
                step(3, "阅读数据说明，点「开始体检」后保持页面打开")
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("等待手机提交…")
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                    ShieldChip(text: "\(Self.mmss(model.remainingSeconds)) 后失效", icon: "clock", tone: model.remainingSeconds < 60 ? .warn : .neutral, palette: palette)
                }
                .padding(.top, 4)
                Text("体检会联系外部检测服务，手机结果通过局域网 HTTP 明文传回。关闭窗口可使链接失效并清除本次结果。")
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
        ShieldEmptyState(icon: icon, title: title, detail: detail, actionTitle: "重新生成二维码", actionIcon: "qrcode", palette: palette) {
            model.start()
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 8)
    }

    /// Problem-first layout: one overview band, then only what needs fixing (prominent),
    /// then everything that passed as compact tiles, then any items that could not be measured.
    @ViewBuilder
    private func resultView(listMaxHeight: CGFloat) -> some View {
        if let r = model.session?.result {
            VStack(alignment: .leading, spacing: 18) {
                heroBand(r)
                ViewThatFits(in: .vertical) {
                    findings(r)
                    ScrollView { findings(r) }
                }
                .frame(maxHeight: listMaxHeight, alignment: .top)
                HStack(spacing: 10) {
                    Image(systemName: "iphone.gen3")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundColor(palette.subtleLabelColor)
                    Text("手机只显示比对结果，Mac 出口地址仅在本机显示")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                    Spacer()
                    ShieldSecondaryButton(title: "再测一次", icon: "arrow.clockwise", height: 34, palette: palette) { model.start() }
                    ShieldPrimaryButton(title: "完成", height: 34, palette: palette, action: onClose)
                }
            }
        }
    }

    private func heroBand(_ r: PhoneCheckResultModel) -> some View {
        let tint = palette.color(for: r.level.shieldTone)
        return HStack(alignment: .center, spacing: 20) {
            ShieldScoreRing(score: r.score, level: r.level, size: 104, palette: palette)
            VStack(alignment: .leading, spacing: 10) {
                ShieldRiskBadge(level: r.level, palette: palette)
                Text(r.level.headline)
                    .font(.system(size: 16, weight: .semibold))
                    .foregroundColor(palette.inkPrimary)
                    .lineSpacing(3)
                    .fixedSize(horizontal: false, vertical: true)
                compareRow(r)
            }
            Spacer(minLength: 0)
        }
        .padding(20)
        .background(RoundedRectangle(cornerRadius: 18, style: .continuous).fill(tint.opacity(palette.isDark ? 0.10 : 0.06)))
        .overlay(RoundedRectangle(cornerRadius: 18, style: .continuous).strokeBorder(tint.opacity(0.18), lineWidth: 0.9))
    }

    private func compareRow(_ r: PhoneCheckResultModel) -> some View {
        let same = r.phone_ip != nil && r.phone_ip == r.mac_ip
        let sameCountry = r.phone_country != nil && r.phone_country == r.mac_country
        let unknown = r.phone_ip == nil || r.mac_ip == nil
        let differentRegion = !unknown && !sameCountry && r.phone_country != nil && r.mac_country != nil
        let tone: ShieldTone = same ? .good : (unknown ? .neutral : (differentRegion ? .danger : .warn))
        let text = same ? "同一出口" : (unknown ? "无法比对" : (differentRegion ? "地区不同" : "出口不同"))
        return HStack(spacing: 8) {
            endpoint("手机", r.phone_ip, r.phone_country)
            HStack(spacing: 4) {
                Image(systemName: same ? "equal" : (sameCountry ? "arrow.left.arrow.right" : (unknown ? "questionmark" : "exclamationmark.triangle.fill")))
                    .font(.system(size: 11, weight: .bold))
                Text(text).font(ShieldType.caption2Semibold)
            }
            .foregroundColor(palette.color(for: tone))
            .padding(.horizontal, 8)
            .frame(height: 22)
            .background(Capsule().fill(palette.color(for: tone).opacity(0.12)))
            endpoint("Mac", r.mac_ip, r.mac_country)
        }
    }

    private func endpoint(_ label: String, _ ip: String?, _ cc: String?) -> some View {
        HStack(spacing: 5) {
            Text(label).font(ShieldType.caption2Semibold).foregroundColor(palette.subtleLabelColor)
            Text([ip ?? "未知", cc].compactMap { $0 }.joined(separator: " · "))
                .font(ShieldType.monoCaption)
                .foregroundColor(palette.inkPrimary)
                .lineLimit(1)
                .textSelection(.enabled)
        }
    }

    private func findings(_ r: PhoneCheckResultModel) -> some View {
        let issues = r.items.filter { $0.status == "warn" || $0.status == "fail" }
            .sorted { ($0.status == "fail" ? 1 : 0, $0.penalty) > ($1.status == "fail" ? 1 : 0, $1.penalty) }
        let passed = r.items.filter { $0.status == "pass" }
        let unknown = r.items.filter { $0.status != "pass" && $0.status != "warn" && $0.status != "fail" }
        return VStack(alignment: .leading, spacing: 16) {
            if issues.isEmpty && unknown.isEmpty && !passed.isEmpty && r.score != nil {
                HStack(spacing: 10) {
                    Image(systemName: "checkmark.seal.fill").font(.system(size: 16, weight: .semibold)).foregroundColor(palette.safeGreen)
                    Text("没有需要处理的问题").font(ShieldType.body2Semibold).foregroundColor(palette.inkPrimary)
                }
            } else if !issues.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    sectionTitle("需要处理", count: issues.count)
                    ForEach(issues, id: \.key) { issueCard($0) }
                }
            }
            if !unknown.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    sectionTitle("未能检测", count: unknown.count)
                    ForEach(unknown, id: \.key) { unknownRow($0) }
                }
            }
            if !passed.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    sectionTitle("已通过", count: passed.count)
                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 3), spacing: 8) {
                        ForEach(passed, id: \.key) { passTile($0) }
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func sectionTitle(_ title: String, count: Int) -> some View {
        HStack(spacing: 6) {
            Text(title).font(ShieldType.captionSemibold).foregroundColor(palette.labelColor)
            Text("\(count)").font(ShieldType.caption2Semibold).foregroundColor(palette.subtleLabelColor).monospacedDigit()
        }
        .padding(.leading, 2)
    }

    private func issueCard(_ it: PhoneCheckItemModel) -> some View {
        let tone = Self.statusTone(it.status)
        let c = palette.color(for: tone)
        return HStack(alignment: .top, spacing: 12) {
            Image(systemName: Self.statusIcon(it.status))
                .font(.system(size: 17, weight: .semibold))
                .foregroundColor(c)
                .padding(.top, 1)
            VStack(alignment: .leading, spacing: 3) {
                Text(it.title).font(ShieldType.body2Semibold).foregroundColor(palette.inkPrimary)
                Text(it.detail)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .lineSpacing(2)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            Spacer(minLength: 10)
            Text(Self.trailing(it))
                .font(ShieldType.caption2Semibold)
                .foregroundColor(c)
                .monospacedDigit()
                .padding(.horizontal, 9)
                .frame(height: 22)
                .background(Capsule().fill(c.opacity(0.12)))
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(c.opacity(palette.isDark ? 0.10 : 0.06)))
        .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(c.opacity(0.22), lineWidth: 0.8))
    }

    private func passTile(_ it: PhoneCheckItemModel) -> some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: "checkmark.circle.fill")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(palette.safeGreen)
                .padding(.top, 1)
            VStack(alignment: .leading, spacing: 2) {
                Text(it.title).font(ShieldType.caption2Semibold).foregroundColor(palette.inkPrimary).lineLimit(1)
                Text(it.detail).font(ShieldType.caption2Medium).foregroundColor(palette.subtleLabelColor).lineLimit(1)
            }
            Spacer(minLength: 0)
            if it.penalty > 0 {
                Text("−\(it.penalty)")
                    .font(ShieldType.caption2Semibold)
                    .foregroundColor(palette.subtleLabelColor)
                    .monospacedDigit()
                    .help("这一项通过了，但仍扣了 \(it.penalty) 分")
            }
        }
        .padding(10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.recessedTray.opacity(0.6)))
        .help(it.detail)
    }

    private func unknownRow(_ it: PhoneCheckItemModel) -> some View {
        HStack(spacing: 10) {
            Image(systemName: "questionmark.circle")
                .font(.system(size: 14, weight: .semibold))
                .foregroundColor(palette.subtleLabelColor)
            Text(it.title).font(ShieldType.caption2Semibold).foregroundColor(palette.inkPrimary)
            Text(it.detail).font(ShieldType.caption2Medium).foregroundColor(palette.labelColor).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if it.penalty > 0 { Text(Self.trailing(it)).font(ShieldType.caption2Semibold).foregroundColor(palette.labelColor) }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
        .background(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(palette.cardBorder, style: StrokeStyle(lineWidth: 0.9, dash: [3, 3])))
    }

    /// Right-hand note: the points it cost, a red-line marker, or plain status.
    static func trailing(_ it: PhoneCheckItemModel) -> String {
        if it.penalty > 0 { return "−\(it.penalty) 分" }
        switch it.status {
        case "pass": return "通过"
        case "fail": return "红线"
        case "unknown": return "无法检测"
        default: return "注意"
        }
    }

    static func statusIcon(_ s: String) -> String {
        switch s {
        case "pass": return "checkmark.circle.fill"
        case "warn": return "exclamationmark.circle.fill"
        case "fail": return "xmark.octagon.fill"
        default: return "questionmark.circle"
        }
    }

    static func mmss(_ s: Int) -> String { String(format: "%d:%02d", s / 60, s % 60) }

    static func statusTone(_ s: String) -> ShieldTone {
        switch s {
        case "pass": return .good
        case "warn": return .warn
        case "fail": return .danger
        default: return .neutral
        }
    }
}
