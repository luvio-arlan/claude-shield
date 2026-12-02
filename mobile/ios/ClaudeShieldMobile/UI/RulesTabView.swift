import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

public struct RulesTabView: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    @Environment(\.colorScheme) private var colorScheme
    @State private var copiedFeedback = false

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    public init(viewModel: ShieldMobileViewModel) {
        self.viewModel = viewModel
    }

    private var matchedInstalledApp: InstalledIOSProxyApp? {
        viewModel.installedProxyApps.first(where: { $0.ruleClientId == viewModel.selectedRuleClientId })
    }

    public var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 14) {
                    installedProxyAppsCard
                    clientSelectorCard
                    ruleOptionsCard
                    if let bundle = viewModel.currentRuleBundle {
                        rulePreviewCard(bundle)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
            }
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationTitle("防泄露规则")
            .navigationBarTitleDisplayMode(.large)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        viewModel.refreshInstalledProxyApps()
                        Task { await viewModel.regenerateRules() }
                    } label: {
                        Image(systemName: "arrow.clockwise")
                            .foregroundColor(palette.inkPrimary)
                    }
                    .accessibilityLabel("刷新客户端与规则")
                }
            }
            .onAppear {
                viewModel.refreshInstalledProxyApps()
            }
        }
    }

    // MARK: - Locally Installed Proxy Apps Quick Auto-Import

    private var installedProxyAppsCard: some View {
        ShieldCard(
            palette: palette,
            padding: 16,
            tintBorder: viewModel.installedProxyApps.isEmpty ? nil : palette.safeGreen.opacity(0.32)
        ) {
            VStack(alignment: .leading, spacing: 11) {
                HStack(spacing: 8) {
                    Image(systemName: viewModel.installedProxyApps.isEmpty ? "app.dashed" : "bolt.horizontal.circle.fill")
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundColor(viewModel.installedProxyApps.isEmpty ? palette.subtleLabelColor : palette.safeGreen)
                    Text(viewModel.installedProxyApps.isEmpty ? "本机代理客户端检测" : "已检测到本机代理客户端")
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                    Spacer()
                    ShieldPillButton(title: "重新扫描", icon: "arrow.clockwise", palette: palette) {
                        viewModel.refreshInstalledProxyApps()
                    }
                }

                if viewModel.installedProxyApps.isEmpty {
                    Text("未检测到常见代理 App（Shadowrocket / Surge / Loon / Stash / sing-box / Clash）。安装后可一键拉起客户端并自动载入防泄露规则，也可直接在下方复制或导出文件。")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .lineSpacing(2)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    Text("通过本机 127.0.0.1 一次性加密回环通道直推规则，不经过任何外部服务器，点按即可自动跳转写入。")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .lineSpacing(2)
                        .fixedSize(horizontal: false, vertical: true)

                    VStack(spacing: 8) {
                        ForEach(viewModel.installedProxyApps) { app in
                            HStack(spacing: 10) {
                                ZStack {
                                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                                        .fill(palette.safeGreen.opacity(palette.isDark ? 0.18 : 0.12))
                                        .frame(width: 36, height: 36)
                                    Image(systemName: "paperplane.fill")
                                        .font(.system(size: 14, weight: .semibold))
                                        .foregroundColor(palette.safeGreen)
                                }
                                VStack(alignment: .leading, spacing: 2) {
                                    HStack(spacing: 5) {
                                        Text(app.displayName)
                                            .font(ShieldMobileType.subheadSemibold)
                                            .foregroundColor(palette.inkPrimary)
                                            .lineLimit(1)
                                        Circle()
                                            .fill(palette.safeGreen)
                                            .frame(width: 6, height: 6)
                                    }
                                    Text(app.importModeLabel)
                                        .font(.system(size: 11.5))
                                        .foregroundColor(palette.subtleLabelColor)
                                        .lineLimit(1)
                                }
                                Spacer(minLength: 6)
                                ShieldPillButton(
                                    title: "一键配置",
                                    icon: "arrow.up.right",
                                    filled: true,
                                    palette: palette
                                ) {
                                    Task { await viewModel.importRulesToInstalledProxy(app) }
                                }
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 10)
                            .background(
                                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                    .fill(palette.recessedTray)
                            )
                            .overlay(
                                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                    .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                            )
                        }
                    }
                }
            }
        }
    }

    // MARK: - 5-Client Format Selector

    private var clientSelectorCard: some View {
        let installedRuleIds = Set(viewModel.installedProxyApps.map(\.ruleClientId))
        return ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 11) {
                HStack {
                    Text("选择规则格式")
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    Text("5 大客户端原生语法")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                }

                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(viewModel.ruleClients) { client in
                            let selected = client.client_id == viewModel.selectedRuleClientId
                            let isInstalled = installedRuleIds.contains(client.client_id)
                            Button {
                                withAnimation(ShieldMobileMotion.easeOut) {
                                    viewModel.selectedRuleClientId = client.client_id
                                }
                                Task { await viewModel.regenerateRules() }
                            } label: {
                                HStack(spacing: 6) {
                                    if isInstalled {
                                        Circle()
                                            .fill(selected ? palette.primaryCTAForeground : palette.safeGreen)
                                            .frame(width: 6, height: 6)
                                    }
                                    Text(client.display_name)
                                        .font(ShieldMobileType.captionSemibold)
                                        .lineLimit(1)
                                }
                                .foregroundColor(selected ? palette.primaryCTAForeground : palette.inkPrimary)
                                .padding(.horizontal, 14)
                                .frame(height: 36)
                                .background(
                                    Capsule().fill(
                                        selected ? AnyShapeStyle(palette.primaryCTAFill) : AnyShapeStyle(palette.recessedTray)
                                    )
                                )
                                .overlay(
                                    Capsule().strokeBorder(
                                        selected ? Color.clear : palette.cardBorder,
                                        lineWidth: 0.8
                                    )
                                )
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
    }

    // MARK: - Strategy Group & Toggle Options

    private var ruleOptionsCard: some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    Text("策略组与防泄露选项")
                        .font(ShieldMobileType.headline)
                        .foregroundColor(palette.inkPrimary)
                    Spacer()
                    ShieldPillButton(title: "重新生成", icon: "sparkles", palette: palette) {
                        Task { await viewModel.regenerateRules() }
                    }
                }

                VStack(alignment: .leading, spacing: 6) {
                    Text("出口策略组名称")
                        .font(ShieldMobileType.captionSemibold)
                        .foregroundColor(palette.labelColor)
                    TextField("Claude", text: $viewModel.ruleProxyGroup)
                        .font(ShieldMobileType.monoBody)
                        .foregroundColor(palette.inkPrimary)
                        #if canImport(UIKit)
                        .textInputAutocapitalization(.never)
                        #endif
                        .autocorrectionDisabled(true)
                        .padding(.horizontal, 12)
                        .frame(height: 42)
                        .background(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                .fill(palette.recessedTray)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                .strokeBorder(palette.cardBorderStrong, lineWidth: 0.85)
                        )
                        .onSubmit {
                            Task { await viewModel.regenerateRules() }
                        }
                }

                Divider().background(palette.dividerColor)

                ruleToggleRow(
                    title: "拦截 QUIC / UDP 443",
                    subtitle: "防止浏览器静默降级 UDP 直连绕过代理",
                    isOn: $viewModel.ruleBlockQuic
                )
                Divider().background(palette.dividerColor)
                ruleToggleRow(
                    title: "阻断 IPv6 旁路直连",
                    subtitle: "丢弃 ::/0 IPv6 流量避免真实家庭宽带暴露",
                    isOn: $viewModel.ruleBlockIPv6
                )
                Divider().background(palette.dividerColor)
                ruleToggleRow(
                    title: "屏蔽遥测与异常上报",
                    subtitle: "阻断 Statsig、Sentry 与 Datadog 遥测域名",
                    isOn: $viewModel.ruleBlockTelemetry
                )
            }
        }
    }

    private func ruleToggleRow(title: String, subtitle: String, isOn: Binding<Bool>) -> some View {
        Toggle(isOn: isOn) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(ShieldMobileType.subheadSemibold)
                    .foregroundColor(palette.inkPrimary)
                Text(subtitle)
                    .font(.system(size: 11.5))
                    .foregroundColor(palette.subtleLabelColor)
            }
        }
        .tint(palette.safeGreen)
        .onChange(of: isOn.wrappedValue) { _, _ in
            Task { await viewModel.regenerateRules() }
        }
    }

    // MARK: - Rule Code Box & Clean Export Actions

    private func rulePreviewCard(_ bundle: MobileRuleBundle) -> some View {
        let exportFileURL = LocalIOSProxyDetector.exportTempRuleFileURL(for: bundle)

        return ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 13) {
                HStack(alignment: .center, spacing: 8) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(bundle.filename)
                            .font(ShieldMobileType.monoBody)
                            .foregroundColor(palette.inkPrimary)
                            .lineLimit(1)
                            .truncationMode(.middle)
                        Text(bundle.display_name)
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 6)
                    ShieldChip(text: "\(bundle.rules_count) 条规则", tone: .good, palette: palette)
                }

                // Precision Code Viewport (Left-aligned, zero left clipping, full Claude domain highlight)
                VStack(spacing: 0) {
                    HStack(spacing: 6) {
                        Circle().fill(palette.claudeCoral.opacity(0.75)).frame(width: 7, height: 7)
                        Circle().fill(palette.warnAmber.opacity(0.75)).frame(width: 7, height: 7)
                        Circle().fill(palette.safeGreen.opacity(0.75)).frame(width: 7, height: 7)
                        Spacer()
                        Text("左右滑动查看完整规则")
                            .font(.system(size: 10.5, weight: .medium))
                            .foregroundColor(palette.subtleLabelColor)
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(palette.codeHeaderSurface)

                    Divider().background(palette.dividerColor)

                    ScrollView(.horizontal, showsIndicators: true) {
                        Text(RuleSyntaxHighlighter.highlight(bundle.content, palette: palette))
                            .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                            .lineSpacing(4)
                            .fixedSize(horizontal: true, vertical: false)
                            .textSelection(.enabled)
                            .padding(.horizontal, 13)
                            .padding(.vertical, 12)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .background(palette.codeSurface)
                }
                .clipShape(RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                        .strokeBorder(palette.cardBorderStrong, lineWidth: 0.85)
                )

                // Direct 1-Tap Import CTA when matching proxy client is installed locally
                if let matched = matchedInstalledApp {
                    ShieldPrimaryButton(
                        title: "一键跳转并导入到 \(matched.displayName)",
                        icon: "paperplane.fill",
                        trailingIcon: "arrow.up.right",
                        height: 48,
                        accentFill: palette.claudeCoral,
                        palette: palette
                    ) {
                        Task { await viewModel.importRulesToInstalledProxy(matched) }
                    }
                }

                // Equal-width, single-line, zero-clip Copy & Real-File Export Row
                HStack(spacing: 10) {
                    ShieldSecondaryButton(
                        title: copiedFeedback ? "已复制规则" : "复制规则",
                        icon: copiedFeedback ? "checkmark" : "doc.on.doc",
                        height: 46,
                        tint: copiedFeedback ? palette.safeGreen : palette.inkPrimary,
                        borderColor: copiedFeedback ? palette.safeGreen.opacity(0.45) : palette.cardBorderStrong,
                        palette: palette
                    ) {
                        #if canImport(UIKit)
                        UIPasteboard.general.string = bundle.content
                        #endif
                        copiedFeedback = true
                        viewModel.showBanner("已复制 \(bundle.filename) 规则内容。", tone: .good)
                        Task {
                            try? await Task.sleep(nanoseconds: 1_800_000_000)
                            copiedFeedback = false
                        }
                    }

                    if let fileURL = exportFileURL {
                        ShareLink(item: fileURL, subject: Text(bundle.filename)) {
                            exportShareButtonLabel
                        }
                        .buttonStyle(.plain)
                    } else {
                        ShareLink(item: bundle.content, subject: Text(bundle.filename)) {
                            exportShareButtonLabel
                        }
                        .buttonStyle(.plain)
                    }
                }

                // Clean commercial Chinese import hint
                HStack(alignment: .top, spacing: 8) {
                    Image(systemName: "info.circle.fill")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(palette.claudeCoral)
                        .padding(.top, 1)
                    Text(bundle.install_hint)
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .lineSpacing(2.5)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .fill(palette.recessedTray)
                )
            }
        }
    }

    private var exportShareButtonLabel: some View {
        HStack(spacing: 6) {
            Image(systemName: "square.and.arrow.up")
                .font(.system(size: 13.5, weight: .semibold))
            Text("导出文件")
                .font(.system(size: 14, weight: .semibold))
                .lineLimit(1)
                .minimumScaleFactor(0.85)
        }
        .foregroundColor(palette.primaryCTAForeground)
        .padding(.horizontal, 14)
        .frame(maxWidth: .infinity)
        .frame(height: 46)
        .background(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                .fill(palette.primaryCTAFill)
        )
    }
}

public enum RuleSyntaxHighlighter {
    private static let claudeDomains = [
        "claude.ai",
        "anthropic.com",
        "claudeusercontent.com",
        "claude.com",
        "api.anthropic.com",
        "console.anthropic.com",
    ]

    public static func highlight(_ source: String, palette: ShieldMobilePalette) -> AttributedString {
        var result = AttributedString()
        let lines = source.components(separatedBy: "\n")
        for (idx, line) in lines.enumerated() {
            var attr = AttributedString(line)
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.hasPrefix("#") || trimmed.hasPrefix("//") {
                attr.foregroundColor = palette.subtleLabelColor
            } else if trimmed.hasPrefix("[") && trimmed.hasSuffix("]") {
                attr.foregroundColor = palette.claudeCoral
            } else if trimmed.contains("REJECT") || trimmed.contains("\"block\"") {
                attr.foregroundColor = palette.dangerRed
            } else if claudeDomains.contains(where: { trimmed.contains($0) }) {
                attr.foregroundColor = palette.safeGreen
            } else if trimmed.contains(":") && !trimmed.hasPrefix("-") && !trimmed.hasPrefix("{") {
                attr.foregroundColor = palette.warnAmber
            } else {
                attr.foregroundColor = palette.inkPrimary
            }
            result.append(attr)
            if idx < lines.count - 1 {
                result.append(AttributedString("\n"))
            }
        }
        return result
    }
}
