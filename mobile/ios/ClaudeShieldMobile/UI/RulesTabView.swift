import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

/// One-tap setup first, details last. Clash-family clients (Stash / Clash) get a complete profile
/// that wraps the user's own subscription; module clients (Shadowrocket / Surge / Loon) get an
/// additive module. Raw rule fragments are only ever copied, never installed as a profile.
public struct RulesTabView: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    @Environment(\.colorScheme) private var colorScheme
    @State private var selectedAppId: String?
    @State private var subscriptionInput = ""
    @State private var editingSubscription = false
    @State private var advancedOpen = false
    @State private var copiedFeedback = false

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    public init(viewModel: ShieldMobileViewModel) {
        self.viewModel = viewModel
    }

    private static let moduleAppIds: Set<String> = ["shadowrocket", "surge", "loon"]

    private var oneTapApps: [InstalledIOSProxyApp] {
        viewModel.installedProxyApps.filter {
            LocalIOSProxyDetector.managedProfileAppIds.contains($0.id) || Self.moduleAppIds.contains($0.id)
        }
    }

    private var selectedApp: InstalledIOSProxyApp? {
        oneTapApps.first(where: { $0.id == selectedAppId }) ?? oneTapApps.first
    }

    private var matchedInstalledApp: InstalledIOSProxyApp? {
        viewModel.installedProxyApps.first(where: { $0.ruleClientId == viewModel.selectedRuleClientId })
    }

    public var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 14) {
                    oneTapCard
                    protectionCard
                    advancedCard
                }
                .padding(.horizontal, 16)
                .padding(.top, 4)
                .padding(.bottom, 24)
            }
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationTitle("一键配置")
            .navigationBarTitleDisplayMode(.large)
            .onAppear { viewModel.refreshInstalledProxyApps() }
        }
    }

    // MARK: - One-tap

    private var oneTapCard: some View {
        ShieldCard(palette: palette, padding: 18, tintBorder: oneTapApps.isEmpty ? nil : palette.claudeCoral.opacity(0.28)) {
            VStack(alignment: .leading, spacing: 16) {
                HStack(spacing: 12) {
                    ShieldBrandMark(size: 44)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(oneTapApps.isEmpty ? "还没有可写入的代理软件" : "写入 \(selectedApp?.displayName ?? "")")
                            .font(ShieldMobileType.title3)
                            .foregroundColor(palette.inkPrimary)
                            .lineLimit(1)
                            .minimumScaleFactor(0.85)
                        Text(oneTapApps.isEmpty ? "安装 Stash 或 Shadowrocket 后回到这里，一步完成" : "保留原有节点，自动加上 Claude 防护")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 0)
                }

                if oneTapApps.count > 1 {
                    appChips
                }

                if let app = selectedApp {
                    if LocalIOSProxyDetector.managedProfileAppIds.contains(app.id) {
                        subscriptionField
                        ShieldPrimaryButton(
                            title: "一键写入 \(app.displayName)",
                            icon: "bolt.fill",
                            height: 52,
                            accentFill: palette.claudeCoral,
                            palette: palette
                        ) {
                            viewModel.startOneTapSetup(target: app, subscriptionInput: subscriptionInput)
                            editingSubscription = false
                        }
                        .disabled(!canStart)
                        .opacity(canStart ? 1 : 0.5)
                    } else {
                        Label("以模块方式添加，不改动你现有的节点和规则", systemImage: "puzzlepiece.extension.fill")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                        ShieldPrimaryButton(
                            title: "一键安装到 \(app.displayName)",
                            icon: "bolt.fill",
                            height: 52,
                            accentFill: palette.claudeCoral,
                            palette: palette
                        ) {
                            Task { await viewModel.importRulesToInstalledProxy(app) }
                        }
                    }
                }
            }
        }
    }

    private var canStart: Bool {
        !subscriptionInput.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            || (!editingSubscription && !(viewModel.airportSubscription ?? "").isEmpty)
    }

    private var appChips: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(oneTapApps) { app in
                    let selected = app.id == selectedApp?.id
                    Button {
                        withAnimation(ShieldMobileMotion.easeOut) { selectedAppId = app.id }
                    } label: {
                        Text(app.displayName)
                            .font(ShieldMobileType.captionSemibold)
                            .lineLimit(1)
                            .foregroundColor(selected ? palette.primaryCTAForeground : palette.inkPrimary)
                            .padding(.horizontal, 14)
                            .frame(height: 34)
                            .background(Capsule().fill(selected ? AnyShapeStyle(palette.primaryCTAFill) : AnyShapeStyle(palette.recessedTray)))
                            .overlay(Capsule().strokeBorder(selected ? Color.clear : palette.cardBorder, lineWidth: 0.8))
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    @ViewBuilder
    private var subscriptionField: some View {
        let saved = viewModel.airportSubscription ?? ""
        if !saved.isEmpty && !editingSubscription {
            HStack(spacing: 10) {
                Image(systemName: "link")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(palette.safeGreen)
                VStack(alignment: .leading, spacing: 1) {
                    Text("已保存的订阅")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                    Text(subscriptionHost(saved))
                        .font(ShieldMobileType.subheadSemibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                Spacer(minLength: 6)
                ShieldPillButton(title: "更换", palette: palette) {
                    subscriptionInput = ""
                    editingSubscription = true
                }
            }
            .padding(12)
            .background(RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous).fill(palette.recessedTray))
        } else {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 8) {
                    TextField("粘贴机场订阅链接", text: $subscriptionInput)
                        .font(ShieldMobileType.subheadRegular)
                        .foregroundColor(palette.inkPrimary)
                        #if canImport(UIKit)
                        .textInputAutocapitalization(.never)
                        .keyboardType(.URL)
                        #endif
                        .autocorrectionDisabled(true)
                    #if canImport(UIKit)
                    Button("粘贴") {
                        subscriptionInput = UIPasteboard.general.string?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
                    }
                    .font(ShieldMobileType.captionSemibold)
                    .foregroundColor(palette.claudeCoral)
                    #endif
                }
                .padding(.horizontal, 12)
                .frame(height: 46)
                .background(RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous).fill(palette.recessedTray))
                .overlay(
                    RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                        .strokeBorder(palette.cardBorderStrong, lineWidth: 0.85)
                )
                Text("在机场官网或原代理软件里复制，只保存在本机")
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
            }
        }
    }

    // MARK: - Protection switches

    private var protectionCard: some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(spacing: 12) {
                toggleRow("拦截 QUIC", "防止 UDP 绕过代理", $viewModel.ruleBlockQuic)
                Divider().background(palette.dividerColor)
                toggleRow("拦截 IPv6", "防止运营商 IPv6 暴露位置", $viewModel.ruleBlockIPv6)
                Divider().background(palette.dividerColor)
                toggleRow("屏蔽埋点与错误上报", "少一个识别你的渠道", $viewModel.ruleBlockTelemetry)
            }
        }
    }

    private func toggleRow(_ title: String, _ subtitle: String, _ isOn: Binding<Bool>) -> some View {
        Toggle(isOn: isOn) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(ShieldMobileType.subheadSemibold)
                    .foregroundColor(palette.inkPrimary)
                Text(subtitle)
                    .font(ShieldMobileType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
            }
        }
        .tint(palette.safeGreen)
        .onChange(of: isOn.wrappedValue) { _, _ in
            Task { await viewModel.regenerateRules() }
        }
    }

    // MARK: - Advanced (manual copy)

    private var advancedCard: some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 14) {
                Button {
                    withAnimation(ShieldMobileMotion.easeOut) { advancedOpen.toggle() }
                } label: {
                    HStack(spacing: 10) {
                        Image(systemName: "chevron.left.forwardslash.chevron.right")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundColor(palette.labelColor)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("手动复制规则")
                                .font(ShieldMobileType.subheadSemibold)
                                .foregroundColor(palette.inkPrimary)
                            Text("sing-box 等，复制规则自行粘贴")
                                .font(ShieldMobileType.captionRegular)
                                .foregroundColor(palette.subtleLabelColor)
                        }
                        Spacer()
                        Image(systemName: "chevron.down")
                            .font(.system(size: 12, weight: .semibold))
                            .foregroundColor(palette.subtleLabelColor)
                            .rotationEffect(.degrees(advancedOpen ? 180 : 0))
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                if advancedOpen {
                    formatChips
                    groupField
                    if let bundle = viewModel.currentRuleBundle {
                        codePreview(bundle)
                        manualActions(bundle)
                    }
                }
            }
        }
    }

    private var formatChips: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(viewModel.ruleClients) { client in
                    let selected = client.client_id == viewModel.selectedRuleClientId
                    Button {
                        viewModel.selectedRuleClientId = client.client_id
                        Task { await viewModel.regenerateRules() }
                    } label: {
                        Text(client.display_name)
                            .font(ShieldMobileType.captionSemibold)
                            .lineLimit(1)
                            .foregroundColor(selected ? palette.primaryCTAForeground : palette.inkPrimary)
                            .padding(.horizontal, 12)
                            .frame(height: 32)
                            .background(Capsule().fill(selected ? AnyShapeStyle(palette.primaryCTAFill) : AnyShapeStyle(palette.recessedTray)))
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private var groupField: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Claude 走的策略组名")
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
                .background(RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous).fill(palette.recessedTray))
                .onSubmit { Task { await viewModel.regenerateRules() } }
            Text("填你配置里已有的组名，例如「美国」")
                .font(ShieldMobileType.captionRegular)
                .foregroundColor(palette.subtleLabelColor)
        }
    }

    private func codePreview(_ bundle: MobileRuleBundle) -> some View {
        ScrollView([.horizontal, .vertical], showsIndicators: true) {
            Text(RuleSyntaxHighlighter.highlight(bundle.content, palette: palette))
                .font(ShieldMobileType.monoCaption)
                .lineSpacing(4)
                .fixedSize(horizontal: true, vertical: true)
                .textSelection(.enabled)
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(maxHeight: 240)
        .background(palette.codeSurface)
        .clipShape(RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                .strokeBorder(palette.cardBorderStrong, lineWidth: 0.85)
        )
        .overlay(alignment: .topTrailing) {
            ShieldChip(text: "\(bundle.rules_count) 条", tone: .good, palette: palette).padding(8)
        }
    }

    @ViewBuilder
    private func manualActions(_ bundle: MobileRuleBundle) -> some View {
        HStack(spacing: 10) {
            ShieldSecondaryButton(
                title: copiedFeedback ? "已复制" : "复制规则",
                icon: copiedFeedback ? "checkmark" : "doc.on.doc",
                height: 44,
                tint: copiedFeedback ? palette.safeGreen : palette.inkPrimary,
                borderColor: copiedFeedback ? palette.safeGreen.opacity(0.45) : palette.cardBorderStrong,
                palette: palette
            ) {
                #if canImport(UIKit)
                UIPasteboard.general.string = bundle.content
                #endif
                copiedFeedback = true
                Task {
                    try? await Task.sleep(nanoseconds: 1_800_000_000)
                    copiedFeedback = false
                }
            }
            if let fileURL = LocalIOSProxyDetector.exportTempRuleFileURL(for: bundle) {
                ShareLink(item: fileURL, subject: Text(bundle.filename)) { shareLabel }
                    .buttonStyle(.plain)
            } else {
                ShareLink(item: bundle.content, subject: Text(bundle.filename)) { shareLabel }
                    .buttonStyle(.plain)
            }
        }
        if let app = matchedInstalledApp {
            ShieldSecondaryButton(
                title: "复制并打开 \(app.displayName)",
                icon: "arrow.up.forward.app",
                height: 44,
                palette: palette
            ) {
                Task { await viewModel.copyRulesAndOpenApp(app) }
            }
        }
    }

    private var shareLabel: some View {
        HStack(spacing: 6) {
            Image(systemName: "square.and.arrow.up")
                .font(.system(size: 13.5, weight: .semibold))
            Text("用其他应用打开")
                .font(.system(size: 14, weight: .semibold))
                .lineLimit(1)
                .minimumScaleFactor(0.8)
        }
        .foregroundColor(palette.inkPrimary)
        .padding(.horizontal, 12)
        .frame(maxWidth: .infinity)
        .frame(height: 44)
        .background(RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous).fill(palette.recessedTray))
        .overlay(
            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                .strokeBorder(palette.cardBorderStrong, lineWidth: 0.85)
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
