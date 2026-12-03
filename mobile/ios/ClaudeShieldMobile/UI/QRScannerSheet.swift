import AVFoundation
import CoreImage.CIFilterBuiltins
import SwiftUI
import UIKit

/// Full-screen QR scanner (mirrors Android `QrScannerOverlay`): viewfinder cutout with a caption
/// under it, torch, haptic lock-on, and paste / manual-link fallbacks.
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

    private static let coral = Color(red: 0.90, green: 0.55, blue: 0.43)
    private static let jade = Color(red: 0.22, green: 0.84, blue: 0.60)

    public var body: some View {
        ZStack {
            Color(red: 0.04, green: 0.04, blue: 0.05).ignoresSafeArea()

            if let cameraError {
                cameraUnavailableCard(cameraError)
            } else {
                QRCameraPreviewView(
                    torchEnabled: torchEnabled,
                    onCodeDetected: { code in triggerLock(code) },
                    onError: { err in cameraError = err }
                )
                .ignoresSafeArea()
            }

            PrecisionIOSViewfinderOverlay(locked: lockedCode != nil, reduceMotion: reduceMotion)
                .ignoresSafeArea()
                .allowsHitTesting(false)

            // Caption pinned just under the viewfinder (same geometry as the overlay canvas).
            GeometryReader { geo in
                let side = min(geo.size.width * 0.68, 260)
                let captionY = geo.size.height / 2 - 28 + side / 2 + 44
                VStack(spacing: 6) {
                    if lockedCode != nil {
                        Image(systemName: "checkmark.circle.fill")
                            .font(.system(size: 30, weight: .bold))
                            .foregroundColor(Self.jade)
                            .transition(.scale(scale: 0.6).combined(with: .opacity))
                    } else {
                        Text("对准电脑上的二维码")
                            .font(.system(size: 16, weight: .semibold))
                            .foregroundColor(.white)
                        Text("支持手机体检码和空间码")
                            .font(.system(size: 13))
                            .foregroundColor(.white.opacity(0.6))
                    }
                }
                .frame(width: geo.size.width)
                .position(x: geo.size.width / 2, y: captionY)
            }
            .ignoresSafeArea()
            .allowsHitTesting(false)

            VStack {
                HStack {
                    hudCircleButton(icon: "xmark", active: false, label: "关闭") { dismiss() }
                    Spacer()
                    Text("扫一扫")
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundColor(.white)
                    Spacer()
                    hudCircleButton(
                        icon: torchEnabled ? "flashlight.on.fill" : "flashlight.off.fill",
                        active: torchEnabled,
                        label: "手电筒"
                    ) {
                        guard cameraError == nil else { return }
                        torchEnabled.toggle()
                        UIImpactFeedbackGenerator(style: .light).impactOccurred()
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, 10)

                Spacer()

                bottomControlDock
            }
        }
    }

    private func hudCircleButton(icon: String, active: Bool, label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 16, weight: .semibold))
                .foregroundColor(active ? Color(red: 0.09, green: 0.08, blue: 0.07) : .white)
                .frame(width: 42, height: 42)
                .background(Circle().fill(active ? AnyShapeStyle(Self.coral) : AnyShapeStyle(.ultraThinMaterial)))
                .environment(\.colorScheme, .dark)
        }
        .accessibilityLabel(label)
    }

    private func cameraUnavailableCard(_ message: String) -> some View {
        VStack(spacing: 10) {
            Image(systemName: "camera.fill")
                .font(.system(size: 26))
                .foregroundColor(Self.coral)
            Text("相机暂不可用")
                .font(.system(size: 16, weight: .bold))
                .foregroundColor(.white)
            Text(message)
                .font(.system(size: 13))
                .foregroundColor(.white.opacity(0.76))
                .multilineTextAlignment(.center)
        }
        .padding(20)
        .frame(width: 260)
        .background(RoundedRectangle(cornerRadius: 18, style: .continuous).fill(Color(red: 0.10, green: 0.09, blue: 0.08).opacity(0.92)))
    }

    @ViewBuilder
    private var bottomControlDock: some View {
        if showManualInput {
            HStack(spacing: 8) {
                TextField("粘贴链接", text: $manualInput)
                    .font(.system(size: 14))
                    .foregroundColor(.white)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled(true)
                    .padding(.horizontal, 14)
                    .frame(height: 48)
                    .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Color.white.opacity(0.12)))
                Button {
                    let clean = manualInput.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard !clean.isEmpty else { return }
                    triggerLock(clean)
                } label: {
                    Text("识别")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(Color(red: 0.09, green: 0.08, blue: 0.07))
                        .padding(.horizontal, 18)
                        .frame(height: 48)
                        .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Self.coral))
                }
            }
            .padding(12)
            .background(RoundedRectangle(cornerRadius: 22, style: .continuous).fill(.ultraThinMaterial))
            .environment(\.colorScheme, .dark)
            .padding(.horizontal, 16)
            .padding(.bottom, 16)
            .transition(.move(edge: .bottom).combined(with: .opacity))
        } else {
            HStack(spacing: 56) {
                dockButton(icon: "doc.on.clipboard", title: "粘贴链接") {
                    let clip = UIPasteboard.general.string?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                    if !clip.isEmpty {
                        triggerLock(clip)
                    } else {
                        withAnimation(ShieldMobileMotion.easeOut) { showManualInput = true }
                    }
                }
                dockButton(icon: "keyboard", title: "手动输入") {
                    withAnimation(ShieldMobileMotion.easeOut) { showManualInput = true }
                }
            }
            .padding(.bottom, 28)
        }
    }

    private func dockButton(icon: String, title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(spacing: 8) {
                Image(systemName: icon)
                    .font(.system(size: 20, weight: .medium))
                    .foregroundColor(.white)
                    .frame(width: 56, height: 56)
                    .background(Circle().fill(.ultraThinMaterial))
                    .environment(\.colorScheme, .dark)
                Text(title)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundColor(.white.opacity(0.85))
            }
        }
        .buttonStyle(.plain)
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
