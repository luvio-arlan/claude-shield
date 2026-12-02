import AVFoundation
import CoreImage.CIFilterBuiltins
import SwiftUI
import UIKit

/// Native `AVCaptureSession` QR code scanner sheet + `CoreImage` QR renderer for desktop co-op.
public struct QRScannerSheet: View {
    public let onScanned: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme
    @State private var manualInput = ""
    @State private var cameraError: String?

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    public init(onScanned: @escaping (String) -> Void) {
        self.onScanned = onScanned
    }

    public var body: some View {
        NavigationStack {
            VStack(spacing: 16) {
                if let cameraError {
                    ShieldCard(palette: palette, padding: 18, tintBorder: palette.amberBannerBorder) {
                        VStack(alignment: .leading, spacing: 8) {
                            Label("相机暂不可用", systemImage: "camera.fill")
                                .font(ShieldMobileType.headline)
                                .foregroundColor(palette.warnAmber)
                            Text(cameraError)
                                .font(ShieldMobileType.subheadRegular)
                                .foregroundColor(palette.labelColor)
                        }
                    }
                    .padding(.horizontal, 16)
                } else {
                    ZStack {
                        QRCameraPreviewView(
                            onCodeDetected: { code in
                                dismiss()
                                onScanned(code)
                            },
                            onError: { err in
                                cameraError = err
                            }
                        )
                        .clipShape(RoundedRectangle(cornerRadius: ShieldMobileRadius.card, style: .continuous))

                        RoundedRectangle(cornerRadius: 16, style: .continuous)
                            .stroke(palette.claudeCoral, lineWidth: 2.5)
                            .frame(width: 220, height: 220)
                    }
                    .frame(height: 300)
                    .padding(.horizontal, 16)
                }

                VStack(alignment: .leading, spacing: 10) {
                    Text("支持扫描桌面端 Claude Shield 空间基准码，或局域网「给手机体检」二维码。")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)

                    HStack(spacing: 8) {
                        TextField("或粘贴 claudeshield:// / http://... 链接", text: $manualInput)
                            .font(ShieldMobileType.monoCaption)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled(true)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 10)
                            .background(
                                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                    .fill(palette.recessedTray)
                            )

                        Button("解析") {
                            let clean = manualInput.trimmingCharacters(in: .whitespacesAndNewlines)
                            guard !clean.isEmpty else { return }
                            dismiss()
                            onScanned(clean)
                        }
                        .font(ShieldMobileType.subheadSemibold)
                        .foregroundColor(palette.primaryCTAForeground)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                        .background(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                .fill(palette.primaryCTAFill)
                        )
                    }
                }
                .padding(.horizontal, 16)

                Spacer()
            }
            .padding(.top, 12)
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationTitle("扫码协同")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") { dismiss() }
                }
            }
        }
    }
}

private struct QRCameraPreviewView: UIViewControllerRepresentable {
    let onCodeDetected: (String) -> Void
    let onError: (String) -> Void

    func makeUIViewController(context: Context) -> QRCameraViewController {
        QRCameraViewController(onCodeDetected: onCodeDetected, onError: onError)
    }

    func updateUIViewController(_ uiViewController: QRCameraViewController, context: Context) {}
}

private final class QRCameraViewController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    private let onCodeDetected: (String) -> Void
    private let onError: (String) -> Void
    private let session = AVCaptureSession()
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
        stopSession()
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
            onError("当前设备无可用摄像头（如模拟器），请在下方直接粘贴二维码链接测试。")
            return
        }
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
