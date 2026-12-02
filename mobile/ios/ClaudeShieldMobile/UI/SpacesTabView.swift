import SwiftUI

public struct SpacesTabView: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    @Environment(\.colorScheme) private var colorScheme

    @State private var editingSpace: MobileSpaceConfig?
    @State private var isPresentingNewSpace = false
    @State private var purifyTarget: MobileSpaceConfig?
    @State private var exportedQR: ExportedQRDisplay?

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    public init(viewModel: ShieldMobileViewModel) {
        self.viewModel = viewModel
    }

    public var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 14) {
                    ForEach(viewModel.spacesSnapshot.spaces) { space in
                        spaceCard(space)
                    }

                    // Scan Desktop Space Benchmark Card
                    ShieldCard(palette: palette, padding: 16) {
                        HStack(spacing: 12) {
                            ZStack {
                                RoundedRectangle(cornerRadius: 12, style: .continuous)
                                    .fill(palette.accentPillBg)
                                    .frame(width: 42, height: 42)
                                Image(systemName: "qrcode.viewfinder")
                                    .font(.system(size: 20, weight: .semibold))
                                    .foregroundColor(palette.claudeCoral)
                            }
                            VStack(alignment: .leading, spacing: 3) {
                                Text("扫码导入桌面端空间基准")
                                    .font(ShieldMobileType.subheadSemibold)
                                    .foregroundColor(palette.inkPrimary)
                                Text("仅同步出口 IP、时区与门槛，绝不传密钥或 Cookie。")
                                    .font(ShieldMobileType.captionRegular)
                                    .foregroundColor(palette.labelColor)
                                    .lineSpacing(1.5)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            Spacer(minLength: 6)
                            ShieldPillButton(title: "扫码", icon: "camera.viewfinder", filled: true, palette: palette) {
                                viewModel.isPresentingQRScanner = true
                            }
                        }
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
            }
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationTitle("身份空间")
            .navigationBarTitleDisplayMode(.large)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        isPresentingNewSpace = true
                    } label: {
                        Image(systemName: "plus")
                            .font(.system(size: 16, weight: .semibold))
                            .foregroundColor(palette.inkPrimary)
                    }
                    .accessibilityLabel("新建身份空间")
                }
            }
            .sheet(isPresented: $isPresentingNewSpace) {
                SpaceFormSheet(viewModel: viewModel, existing: nil)
            }
            .sheet(item: $editingSpace) { space in
                SpaceFormSheet(viewModel: viewModel, existing: space)
            }
            .sheet(item: $exportedQR) { item in
                SpaceQRExportSheet(item: item)
            }
            .confirmationDialog(
                "确认执行空间净尘？",
                isPresented: Binding(
                    get: { purifyTarget != nil },
                    set: { if !$0 { purifyTarget = nil } }
                ),
                titleVisibility: .visible
            ) {
                Button("销毁旧容器并轮换全新 UUID", role: .destructive) {
                    if let target = purifyTarget {
                        Task { await viewModel.purifySpace(target) }
                    }
                    purifyTarget = nil
                }
                Button("取消", role: .cancel) { purifyTarget = nil }
            } message: {
                Text("将清空「\(purifyTarget?.name ?? "")」在 Aegis 中的独立物理存储并分配新容器 ID，其他空间不受影响。")
            }
        }
    }

    private func spaceCard(_ space: MobileSpaceConfig) -> some View {
        let isActive = space.id == viewModel.activeSpace?.id
        let accent = palette.spaceColor(space.color)

        return ShieldCard(palette: palette, padding: 16, tintBorder: isActive ? accent.opacity(0.55) : nil) {
            VStack(alignment: .leading, spacing: 13) {
                // Header
                HStack(spacing: 9) {
                    Circle()
                        .fill(accent)
                        .frame(width: 11, height: 11)
                    Text(space.name)
                        .font(ShieldMobileType.title3)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                    if space.is_primary {
                        ShieldChip(text: "主力", tone: .good, palette: palette)
                    }
                    if isActive {
                        ShieldChip(text: "当前激活", tone: .good, bold: true, palette: palette)
                    }
                    Spacer()
                }

                // Key-value Recessed Metadata Tray
                VStack(spacing: 7) {
                    infoLine("绑定出口 IP", value: space.expected_ip.isEmpty ? "不限（跟随当前代理）" : space.expected_ip)
                    Divider().background(palette.dividerColor)
                    infoLine("目标时区 / 地区", value: "\(space.target_tz) · \(space.country_code)")
                    Divider().background(palette.dividerColor)
                    infoLine("完整体检门槛", value: "≥ \(space.min_purity_score) 分")
                    Divider().background(palette.dividerColor)
                    infoLine("上游出口通道", value: upstreamSummary(space))
                    Divider().background(palette.dividerColor)
                    infoLine("物理容器 UUID", value: String(space.container_uuid.prefix(13)) + "…")
                }
                .padding(12)
                .background(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .fill(palette.recessedTray)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                )

                // Equal-width single-line Primary Action Row
                HStack(spacing: 10) {
                    if isActive {
                        ShieldPrimaryButton(
                            title: "用 Aegis 打开",
                            icon: "safari.fill",
                            height: 44,
                            palette: palette
                        ) {
                            Task { await viewModel.openAegisBrowser() }
                        }
                    } else {
                        ShieldPrimaryButton(
                            title: "切换至此空间",
                            icon: "arrow.left.arrow.right",
                            height: 44,
                            palette: palette
                        ) {
                            Task { await viewModel.switchSpace(to: space) }
                        }
                    }

                    ShieldSecondaryButton(
                        title: "空间净尘",
                        icon: "sparkles",
                        height: 44,
                        tint: palette.claudeCoral,
                        borderColor: palette.accentPillBorder,
                        palette: palette
                    ) {
                        purifyTarget = space
                    }
                }

                // Secondary Management Pill Row
                HStack(spacing: 8) {
                    ShieldPillButton(title: "编辑配置", icon: "slider.horizontal.3", palette: palette) {
                        editingSpace = space
                    }

                    if !space.expected_ip.isEmpty {
                        ShieldPillButton(title: "空间基准码", icon: "qrcode", palette: palette) {
                            Task {
                                if let uri = await viewModel.exportSpaceQRURI(spaceId: space.id) {
                                    exportedQR = ExportedQRDisplay(spaceName: space.name, uri: uri)
                                }
                            }
                        }
                    }

                    Spacer()

                    if !space.is_primary && !isActive {
                        Button(role: .destructive) {
                            Task { await viewModel.deleteSpace(space) }
                        } label: {
                            Image(systemName: "trash")
                                .font(.system(size: 13.5, weight: .semibold))
                                .foregroundColor(palette.dangerRed)
                                .frame(width: 30, height: 30)
                                .background(Circle().fill(palette.dangerRed.opacity(palette.isDark ? 0.16 : 0.10)))
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("删除空间")
                    }
                }
            }
        }
    }

    private func infoLine(_ label: String, value: String) -> some View {
        HStack(spacing: 8) {
            Text(label)
                .font(ShieldMobileType.captionRegular)
                .foregroundColor(palette.subtleLabelColor)
                .lineLimit(1)
            Spacer(minLength: 6)
            Text(value)
                .font(ShieldMobileType.monoCaption)
                .foregroundColor(palette.inkPrimary)
                .lineLimit(1)
                .truncationMode(.middle)
        }
    }

    private func upstreamSummary(_ space: MobileSpaceConfig) -> String {
        switch space.upstream_kind {
        case "remote_http_connect":
            return "HTTP \(space.upstream_host ?? ""):\(space.upstream_port ?? 0)"
        case "remote_socks5":
            return "SOCKS5 \(space.upstream_host ?? ""):\(space.upstream_port ?? 0)"
        default:
            return "跟随系统 VPN 隧道"
        }
    }
}

private struct ExportedQRDisplay: Identifiable {
    let id = UUID()
    let spaceName: String
    let uri: String
}

private struct SpaceQRExportSheet: View {
    let item: ExportedQRDisplay
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    var body: some View {
        NavigationStack {
            VStack(spacing: 18) {
                VStack(spacing: 4) {
                    Text("空间基准码 · \(item.spaceName)")
                        .font(ShieldMobileType.title3)
                        .foregroundColor(palette.inkPrimary)
                    Text("桌面端或其他手机扫码即可同步此空间出口基准")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                }

                #if canImport(UIKit)
                if let image = LocalQRGenerator.makeImage(from: item.uri, scale: 9) {
                    Image(uiImage: image)
                        .interpolation(.none)
                        .resizable()
                        .scaledToFit()
                        .frame(width: 220, height: 220)
                        .padding(18)
                        .background(Color.white)
                        .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 20, style: .continuous)
                                .strokeBorder(palette.cardBorderStrong, lineWidth: 1)
                        )
                }
                #endif

                Text("仅包含空间名称、预期出口 IP、目标时区与最低纯净度阈值；不包含任何代理密码或 Cookie。")
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .multilineTextAlignment(.center)
                    .lineSpacing(2)
                    .padding(.horizontal, 24)

                ShareLink(item: item.uri) {
                    HStack(spacing: 7) {
                        Image(systemName: "square.and.arrow.up")
                            .font(.system(size: 14, weight: .semibold))
                        Text("分享空间导入链接")
                            .font(.system(size: 14, weight: .semibold))
                            .lineLimit(1)
                    }
                    .foregroundColor(palette.primaryCTAForeground)
                    .frame(maxWidth: .infinity)
                    .frame(height: 46)
                    .background(
                        RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                            .fill(palette.primaryCTAFill)
                    )
                }
                .buttonStyle(.plain)
                .padding(.horizontal, 24)

                Spacer()
            }
            .padding(.top, 20)
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("完成") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}

private struct SpaceFormSheet: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    let existing: MobileSpaceConfig?
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    @State private var name: String = ""
    @State private var color: String = "jade"
    @State private var expectedIP: String = ""
    @State private var targetTZ: String = "America/Los_Angeles"
    @State private var countryCode: String = "US"
    @State private var upstreamKind: String = "system_tun_direct"
    @State private var upstreamHost: String = ""
    @State private var upstreamPortText: String = ""
    @State private var proxyUsername: String = ""
    @State private var proxySecret: String = ""
    @State private var clearSavedCredentials = false
    @State private var minPurityScore: Int = 78

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("空间名称（如：主力 · 美西住宅）", text: $name)

                    VStack(alignment: .leading, spacing: 8) {
                        Text("空间标识色")
                            .font(ShieldMobileType.captionSemibold)
                            .foregroundColor(palette.labelColor)
                        HStack(spacing: 12) {
                            ForEach(ShieldMobilePalette.spaceColorTokens, id: \.id) { token in
                                let selected = color == token.id
                                Button {
                                    withAnimation(ShieldMobileMotion.easeOut) { color = token.id }
                                } label: {
                                    ZStack {
                                        Circle()
                                            .fill(palette.spaceColor(token.id))
                                            .frame(width: 28, height: 28)
                                        if selected {
                                            Image(systemName: "checkmark")
                                                .font(.system(size: 11, weight: .bold))
                                                .foregroundColor(.white)
                                        }
                                    }
                                    .padding(3)
                                    .overlay(
                                        Circle().strokeBorder(
                                            selected ? palette.inkPrimary : Color.clear,
                                            lineWidth: 1.5
                                        )
                                    )
                                }
                                .buttonStyle(.plain)
                                .accessibilityLabel(token.label)
                            }
                        }
                    }
                    .padding(.vertical, 4)

                    TextField("固定出口 IP（留空则不锁定）", text: $expectedIP)
                        #if canImport(UIKit)
                        .textInputAutocapitalization(.never)
                        .keyboardType(.numbersAndPunctuation)
                        #endif
                        .autocorrectionDisabled(true)
                    TextField("目标时区（如 America/Los_Angeles）", text: $targetTZ)
                        #if canImport(UIKit)
                        .textInputAutocapitalization(.never)
                        #endif
                        .autocorrectionDisabled(true)
                    TextField("国家/地区码（如 US / JP / GB）", text: $countryCode)
                        #if canImport(UIKit)
                        .textInputAutocapitalization(.characters)
                        #endif
                        .autocorrectionDisabled(true)
                    Stepper("完整体检准入门槛：\(minPurityScore) 分", value: $minPurityScore, in: 40...95, step: 2)
                } header: {
                    Text("基本标识")
                } footer: {
                    Text("完整纯净度体检得分低于该门槛时，本地 0ms 闸门将保持冻结；该数值也会随空间基准二维码一并导出。")
                }

                Section {
                    Picker("出口通道模式", selection: $upstreamKind) {
                        Text("跟随系统 VPN 隧道").tag("system_tun_direct")
                        Text("独立 SOCKS5 代理").tag("remote_socks5")
                        Text("独立 HTTP CONNECT 代理").tag("remote_http_connect")
                    }

                    if upstreamKind != "system_tun_direct" {
                        TextField("代理主机地址（IP 或域名）", text: $upstreamHost)
                            #if canImport(UIKit)
                            .textInputAutocapitalization(.never)
                            #endif
                            .autocorrectionDisabled(true)
                        TextField("代理端口（1~65535）", text: $upstreamPortText)
                            #if canImport(UIKit)
                            .keyboardType(.numberPad)
                            #endif
                        TextField("认证用户名（可选，存入系统钥匙串）", text: $proxyUsername)
                            #if canImport(UIKit)
                            .textInputAutocapitalization(.never)
                            #endif
                            .autocorrectionDisabled(true)
                        SecureField("认证密码（可选，存入系统钥匙串）", text: $proxySecret)
                        if existing?.credential_ref != nil {
                            Toggle("清除已保存的钥匙串认证凭据", isOn: $clearSavedCredentials)
                        }
                    }
                } header: {
                    Text("上游代理与安全凭据")
                } footer: {
                    Text("代理用户名与密码仅保存在 iOS 系统钥匙串（仅本设备解锁后可用），绝不写入明文配置文件。")
                }
            }
            .navigationTitle(existing == nil ? "新建独立身份空间" : "编辑身份空间")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("取消") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("保存") {
                        let portNum = Int(upstreamPortText.trimmingCharacters(in: .whitespaces))
                        let validPort: UInt16? = (portNum != nil && (1...65535).contains(portNum!))
                            ? UInt16(portNum!)
                            : nil
                        let input = MobileSpaceUpsertInput(
                            id: existing?.id,
                            name: name,
                            color: color,
                            expected_ip: expectedIP,
                            target_tz: targetTZ,
                            country_code: countryCode,
                            upstream_kind: upstreamKind,
                            upstream_host: upstreamKind == "system_tun_direct" ? nil : upstreamHost,
                            upstream_port: upstreamKind == "system_tun_direct" ? nil : validPort,
                            credential_ref: existing?.credential_ref,
                            min_purity_score: UInt8(clamping: minPurityScore)
                        )
                        Task {
                            let ok = await viewModel.saveSpace(
                                input: input,
                                username: proxyUsername,
                                secret: proxySecret,
                                clearCredentials: clearSavedCredentials
                            )
                            if ok { dismiss() }
                        }
                    }
                    .disabled(name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
            .onAppear {
                guard let existing else { return }
                name = existing.name
                color = existing.color
                expectedIP = existing.expected_ip
                targetTZ = existing.target_tz
                countryCode = existing.country_code
                upstreamKind = existing.upstream_kind
                upstreamHost = existing.upstream_host ?? ""
                upstreamPortText = existing.upstream_port.map(String.init) ?? ""
                minPurityScore = Int(existing.min_purity_score)
                if let cred = viewModel.loadCredentialPreview(for: existing) {
                    proxyUsername = cred.username
                    proxySecret = cred.secret
                }
            }
        }
    }
}
