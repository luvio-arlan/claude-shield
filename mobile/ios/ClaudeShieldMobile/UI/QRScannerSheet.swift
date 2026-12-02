import AVFoundation
import CoreImage.CIFilterBuiltins
import SwiftUI
import UIKit

/// Flagship BoardUI Precision Camera QR Scanner Sheet + Local CoreImage QR Renderer.
/// Features dark-room optical aperture cutout, breathing terracotta -> jade corner brackets,
/// 60fps volumetric laser scan curtain, real AVCaptureDevice torch toggle, haptic lock-on
/// celebration, and 1-tap clipboard / manual link recognition.
public struct QRScannerSheet: View {
    public let onScanned: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    @State private var manualInput = ""
    @State private var showManualInput = false
    @State private var cameraError: String?
    @State private var torchEnabled = false
    @State private var lockedCode: String?

    public init(onScanned: @escaping (String) -> Void) {
        self.onScanned = onScanned
    }

    public var body: some View {
        ZStack {
            Color(red: 0.04, green: 0.04, blue: 0.05).ignoresSafeArea()

            if let cameraError {
                cameraUnavailableCard(cameraError)
            } else {
                QRCameraPreviewView(
                    torchEnabled: torchEnabled,
                    onCodeDetected: { code in
                        triggerLock(code)
                    },
                    onError: { err in
                        cameraError = err
                    }
                )
                .ignoresSafeArea()
            }

            PrecisionIOSViewfinderOverlay(
                locked: lockedCode != nil,
                reduceMotion: reduceMotion
            )
            .ignoresSafeArea()
            .allowsHitTesting(false)

            // Top Frosted HUD
            VStack {
                HStack {
                    Button { dismiss() } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 16, weight: .bold))
                            .foregroundColor(.white)
                            .frame(width: 40, height: 40)
                            .background(Circle().fill(Color.black.opacity(0.48)))
                            .overlay(Circle().strokeBorder(Color.white.opacity(0.16), lineWidth: 1))
                    }

                    Spacer()

                    HStack(spacing: 6) {
                        Image(systemName: "qrcode.viewfinder")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(Color(red: 0.90, green: 0.55, blue: 0.43))
                        Text("扫码协同 · 空间 / 体检")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(.white)
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 8)
                    .background(Capsule().fill(Color.black.opacity(0.52)))
                    .overlay(Capsule().strokeBorder(Color.white.opacity(0.14), lineWidth: 1))

                    Spacer()

                    Button {
                        guard cameraError == nil else { return }
                        torchEnabled.toggle()
                        UIImpactFeedbackGenerator(style: .light).impactOccurred()
                    } label: {
                        Image(systemName: torchEnabled ? "flashlight.on.fill" : "flashlight.off.fill")
                            .font(.system(size: 16, weight: .semibold))
                            .foregroundColor(torchEnabled ? Color(red: 0.09, green: 0.08, blue: 0.07) : .white)
                            .frame(width: 40, height: 40)
                            .background(
                                Circle().fill(
                                    torchEnabled ? Color(red: 0.90, green: 0.55, blue: 0.43) : Color.black.opacity(0.48)
                                )
                            )
                            .overlay(
                                Circle().strokeBorder(
                                    torchEnabled ? Color(red: 1.0, green: 0.84, blue: 0.76) : Color.white.opacity(0.16),
                                    lineWidth: 1
                                )
                            )
                    }
                    .accessibilityLabel("手电筒")
                }
                .padding(.horizontal, 16)
                .padding(.top, 14)

                Spacer()

                if lockedCode != nil {
                    HStack(spacing: 8) {
                        Image(systemName: "checkmark.circle.fill")
                            .font(.system(size: 17, weight: .bold))
                            .foregroundColor(Color(red: 0.22, green: 0.84, blue: 0.60))
                        Text("已锁定二维码")
                            .font(.system(size: 14, weight: .bold))
                            .foregroundColor(.white)
                    }
                    .padding(.horizontal, 18)
                    .padding(.vertical, 10)
                    .background(Capsule().fill(Color(red: 0.07, green: 0.15, blue: 0.11).opacity(0.94)))
                    .overlay(Capsule().strokeBorder(Color(red: 0.22, green: 0.84, blue: 0.60), lineWidth: 1.2))
                    .transition(.scale(scale: 0.85).combined(with: .opacity))
                }

                Spacer()

                bottomControlDock
            }
        }
    }

    private func cameraUnavailableCard(_ message: String) -> some View {
        VStack(spacing: 10) {
            Image(systemName: "camera.fill")
                .font(.system(size: 26))
                .foregroundColor(Color(red: 0.90, green: 0.55, blue: 0.43))
            Text("相机暂不可用")
                .font(.system(size: 16, weight: .bold))
                .foregroundColor(.white)
            Text(message)
                .font(.system(size: 12.5))
                .foregroundColor(.white.opacity(0.76))
                .multilineTextAlignment(.center)
                .lineSpacing(2.5)
        }
        .padding(20)
        .frame(width: 260)
        .background(RoundedRectangle(cornerRadius: 18, style: .continuous).fill(Color(red: 0.10, green: 0.09, blue: 0.08).opacity(0.92)))
        .overlay(RoundedRectangle(cornerRadius: 18, style: .continuous).strokeBorder(Color.white.opacity(0.14), lineWidth: 1))
    }

    private var bottomControlDock: some View {
        VStack(spacing: 12) {
            HStack(spacing: 8) {
                scannerHintPill("局域网手机体检码")
                scannerHintPill("桌面端空间基准码")
            }

            Text("将二维码置于取景框内，自动对焦并实时完成体检或空间导入")
                .font(.system(size: 12))
                .foregroundColor(.white.opacity(0.72))
                .multilineTextAlignment(.center)

            if showManualInput {
                HStack(spacing: 8) {
                    TextField("粘贴 claudeshield:// 或体检链接", text: $manualInput)
                        .font(.system(size: 12.5, design: .monospaced))
                        .foregroundColor(.white)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled(true)
                        .padding(.horizontal, 12)
                        .frame(height: 44)
                        .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(Color.white.opacity(0.10)))
                        .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(Color.white.opacity(0.20), lineWidth: 1))

                    Button {
                        let clean = manualInput.trimmingCharacters(in: .whitespacesAndNewlines)
                        guard !clean.isEmpty else { return }
                        triggerLock(clean)
                    } label: {
                        Text("解析")
                            .font(.system(size: 13.5, weight: .bold))
                            .foregroundColor(Color(red: 0.09, green: 0.08, blue: 0.07))
                            .padding(.horizontal, 16)
                            .frame(height: 44)
                            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(Color(red: 0.90, green: 0.55, blue: 0.43)))
                    }
                }
            } else {
                HStack(spacing: 10) {
                    Button {
                        let clip = UIPasteboard.general.string?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                        if !clip.isEmpty {
                            triggerLock(clip)
                        } else {
                            withAnimation(ShieldMobileMotion.easeOut) { showManualInput = true }
                        }
                    } label: {
                        Label("剪贴板识别", systemImage: "doc.on.clipboard")
                            .font(.system(size: 13, weight: .semibold))
                            .lineLimit(1)
                            .foregroundColor(.white)
                            .frame(maxWidth: .infinity)
                            .frame(height: 44)
                            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(Color.white.opacity(0.10)))
                            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(Color.white.opacity(0.18), lineWidth: 1))
                    }

                    Button {
                        withAnimation(ShieldMobileMotion.easeOut) { showManualInput = true }
                    } label: {
                        Label("手动粘贴链接", systemImage: "keyboard")
                            .font(.system(size: 13, weight: .semibold))
                            .lineLimit(1)
                            .foregroundColor(.white)
                            .frame(maxWidth: .infinity)
                            .frame(height: 44)
                            .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(Color.white.opacity(0.10)))
                            .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(Color.white.opacity(0.18), lineWidth: 1))
                    }
                }
            }
        }
        .padding(16)
        .background(RoundedRectangle(cornerRadius: 22, style: .continuous).fill(Color(red: 0.09, green: 0.08, blue: 0.07).opacity(0.92)))
        .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).strokeBorder(Color.white.opacity(0.12), lineWidth: 1))
        .padding(.horizontal, 16)
        .padding(.bottom, 16)
    }

    private func scannerHintPill(_ text: String) -> some View {
        Text(text)
            .font(.system(size: 11, weight: .medium))
            .foregroundColor(.white.opacity(0.88))
            .padding(.horizontal, 10)
            .padding(.vertical, 4)
            .background(Capsule().fill(Color.white.opacity(0.09)))
            .overlay(Capsule().strokeBorder(Color.white.opacity(0.14), lineWidth: 0.8))
    }

    private func triggerLock(_ code: String) {
        guard lockedCode == nil else { return }
        UINotificationFeedbackGenerator().notificationOccurred(.success)
        withAnimation(ShieldMobileMotion.easeOut) {
            lockedCode = code
        }
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 340_000_000)
            dismiss()
            onScanned(code)
        }
    }
}

private struct PrecisionIOSViewfinderOverlay: View {
    let locked: Bool
    let reduceMotion: Bool

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 60.0, paused: reduceMotion || locked)) { tl in
            let t = tl.date.timeIntervalSinceReferenceDate
            let beamPhase = (sin(t * 2.6) + 1.0) * 0.5
            let breathe: CGFloat = (reduceMotion || locked) ? 1.0 : (1.0 + 0.015 * CGFloat(sin(t * 2.0)))
            let scale: CGFloat = locked ? 0.94 : breathe
            let bracketColor: Color = locked ? Color(red: 0.22, green: 0.84, blue: 0.60) : Color(red: 0.90, green: 0.55, blue: 0.43)

            Canvas { ctx, size in
                let baseBox = min(size.width * 0.68, 260)
                let side = baseBox * scale
                let left = (size.width - side) / 2
                let top = (size.height - side) / 2 - 28
                let corner: CGFloat = 24
                let rect = CGRect(x: left, y: top, width: side, height: side)

                var cutout = Path()
                cutout.addRect(CGRect(origin: .zero, size: size))
                cutout.addRoundedRect(in: rect, cornerSize: CGSize(width: corner, height: corner))
                ctx.fill(cutout, with: .color(Color.black.opacity(0.56)), style: FillStyle(eoFill: true))

                ctx.stroke(
                    Path(roundedRect: rect, cornerRadius: corner, style: .continuous),
                    with: .color(Color.white.opacity(locked ? 0.35 : 0.16)),
                    lineWidth: 1
                )

                if !locked {
                    let pad: CGFloat = 16
                    let y = top + pad + (side - pad * 2) * CGFloat(beamPhase)
                    let curtainH: CGFloat = 44
                    let curtainRect = CGRect(x: left + 10, y: max(top + 4, y - curtainH / 2), width: side - 20, height: curtainH)
                    ctx.fill(
                        Path(curtainRect),
                        with: .linearGradient(
                            Gradient(colors: [.clear, bracketColor.opacity(0.28), .clear]),
                            startPoint: CGPoint(x: 0, y: curtainRect.minY),
                            endPoint: CGPoint(x: 0, y: curtainRect.maxY)
                        )
                    )
                    var beam = Path()
                    beam.move(to: CGPoint(x: left + 12, y: y))
                    beam.addLine(to: CGPoint(x: left + side - 12, y: y))
                    ctx.stroke(
                        beam,
                        with: .linearGradient(
                            Gradient(colors: [.clear, bracketColor, .white, bracketColor, .clear]),
                            startPoint: CGPoint(x: left + 12, y: y),
                            endPoint: CGPoint(x: left + side - 12, y: y)
                        ),
                        style: StrokeStyle(lineWidth: 2.2, lineCap: .round)
                    )
                }

                let arm: CGFloat = 28
                let bracketStyle = StrokeStyle(lineWidth: 3.8, lineCap: .round, lineJoin: .round)
                let glowStyle = StrokeStyle(lineWidth: 8.0, lineCap: .round, lineJoin: .round)

                var tl = Path()
                tl.move(to: CGPoint(x: left, y: top + arm))
                tl.addLine(to: CGPoint(x: left, y: top + corner))
                tl.addQuadCurve(to: CGPoint(x: left + corner, y: top), control: CGPoint(x: left, y: top))
                tl.addLine(to: CGPoint(x: left + arm, y: top))

                var tr = Path()
                tr.move(to: CGPoint(x: left + side - arm, y: top))
                tr.addLine(to: CGPoint(x: left + side - corner, y: top))
                tr.addQuadCurve(to: CGPoint(x: left + side, y: top + corner), control: CGPoint(x: left + side, y: top))
                tr.addLine(to: CGPoint(x: left + side, y: top + arm))

                var bl = Path()
                bl.move(to: CGPoint(x: left, y: top + side - arm))
                bl.addLine(to: CGPoint(x: left, y: top + side - corner))
                bl.addQuadCurve(to: CGPoint(x: left + corner, y: top + side), control: CGPoint(x: left, y: top + side))
                bl.addLine(to: CGPoint(x: left + arm, y: top + side))

                var br = Path()
                br.move(to: CGPoint(x: left + side - arm, y: top + side))
                br.addLine(to: CGPoint(x: left + side - corner, y: top + side))
                br.addQuadCurve(to: CGPoint(x: left + side, y: top + side - corner), control: CGPoint(x: left + side, y: top + side))
                br.addLine(to: CGPoint(x: left + side, y: top + side - arm))

                for p in [tl, tr, bl, br] {
                    ctx.stroke(p, with: .color(bracketColor.opacity(0.28)), style: glowStyle)
                    ctx.stroke(p, with: .color(bracketColor), style: bracketStyle)
                }
            }
        }
    }
}

private struct QRCameraPreviewView: UIViewControllerRepresentable {
    let torchEnabled: Bool
    let onCodeDetected: (String) -> Void
    let onError: (String) -> Void

    func makeUIViewController(context: Context) -> QRCameraViewController {
        QRCameraViewController(onCodeDetected: onCodeDetected, onError: onError)
    }

    func updateUIViewController(_ uiViewController: QRCameraViewController, context: Context) {
        uiViewController.setTorch(torchEnabled)
    }
}

private final class QRCameraViewController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    private let onCodeDetected: (String) -> Void
    private let onError: (String) -> Void
    private let session = AVCaptureSession()
    private var captureDevice: AVCaptureDevice?
    private var previewLayer: AVCaptureVideoPreviewLayer?
    private var didEmit = false

    init(onCodeDetected: @escaping (String) -> Void, onError: @escaping (String) -> Void) {
        self.onCodeDetected = onCodeDetected
        self.onError = onError
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        configureCapture()
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        previewLayer?.frame = view.bounds
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        setTorch(false)
        stopSession()
    }

    func setTorch(_ on: Bool) {
        guard let device = captureDevice, device.hasTorch else { return }
        do {
            try device.lockForConfiguration()
            device.torchMode = on ? .on : .off
            device.unlockForConfiguration()
        } catch {
            // Torch unavailable on current lens; ignore gracefully.
        }
    }

    private func configureCapture() {
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized:
            startSession()
        case .notDetermined:
            AVCaptureDevice.requestAccess(for: .video) { [weak self] granted in
                DispatchQueue.main.async {
                    if granted {
                        self?.startSession()
                    } else {
                        self?.onError("未授予相机权限，请在系统设置中允许访问相机，或在下方直接粘贴链接。")
                    }
                }
            }
        default:
            onError("未授予相机权限，请在系统设置中允许访问相机，或在下方直接粘贴链接。")
        }
    }

    private func startSession() {
        guard let device = AVCaptureDevice.default(for: .video),
              let input = try? AVCaptureDeviceInput(device: device),
              session.canAddInput(input) else {
            onError("当前设备无可用摄像头，请在下方直接粘贴桌面端体检或空间基准链接。")
            return
        }
        captureDevice = device
        session.addInput(input)
        let output = AVCaptureMetadataOutput()
        guard session.canAddOutput(output) else {
            onError("无法初始化二维码识别通道。")
            return
        }
        session.addOutput(output)
        output.setMetadataObjectsDelegate(self, queue: .main)
        output.metadataObjectTypes = [.qr]

        let preview = AVCaptureVideoPreviewLayer(session: session)
        preview.videoGravity = .resizeAspectFill
        preview.frame = view.bounds
        view.layer.addSublayer(preview)
        previewLayer = preview

        let captureSession = session
        DispatchQueue.global(qos: .userInitiated).async {
            captureSession.startRunning()
        }
    }

    private func stopSession() {
        let captureSession = session
        if captureSession.isRunning {
            DispatchQueue.global(qos: .userInitiated).async {
                captureSession.stopRunning()
            }
        }
    }

    func metadataOutput(
        _ output: AVCaptureMetadataOutput,
        didOutput metadataObjects: [AVMetadataObject],
        from connection: AVCaptureConnection
    ) {
        guard !didEmit,
              let readable = metadataObjects.first as? AVMetadataMachineReadableCodeObject,
              let value = readable.stringValue,
              !value.isEmpty else { return }
        didEmit = true
        setTorch(false)
        stopSession()
        onCodeDetected(value)
    }
}

/// CoreImage QR code generator (strictly local, zero network calls).
public enum LocalQRGenerator {
    public static func makeImage(from string: String, scale: CGFloat = 8) -> UIImage? {
        let context = CIContext()
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(string.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage else { return nil }
        let transformed = output.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
        guard let cgImage = context.createCGImage(transformed, from: transformed.extent) else {
            return nil
        }
        return UIImage(cgImage: cgImage)
    }
}
