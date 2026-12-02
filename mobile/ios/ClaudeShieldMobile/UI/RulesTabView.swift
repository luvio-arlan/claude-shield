import SwiftUI
import UIKit

public struct RulesTabView: View {
    @ObservedObject var viewModel: ShieldMobileViewModel
    @Environment(\.colorScheme) private var colorScheme
    @State private var copiedFeedback = false

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    public init(viewModel: ShieldMobileViewModel) {
        self.viewModel = viewModel
    }

    public var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 14) {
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
        }
    }

    private var clientSelectorCard: some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 10) {
                Text("选择你的代理客户端（5 大客户端原生格式）")
                    .font(ShieldMobileType.headline)
                    .foregroundColor(palette.inkPrimary)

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
                                    .foregroundColor(selected ? palette.primaryCTAForeground : palette.inkPrimary)
                                    .padding(.horizontal, 13)
                                    .padding(.vertical, 8)
                                    .background(
                                        Capsule().fill(selected ? AnyShapeStyle(palette.primaryCTAFill) : AnyShapeStyle(palette.recessedTray))
                                    )
                            }
                        }
                    }
                }
            }
        }
    }

    private var ruleOptionsCard: some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                Text("策略组与防泄露选项")
                    .font(ShieldMobileType.headline)
                    .foregroundColor(palette.inkPrimary)

                VStack(alignment: .leading, spacing: 5) {
                    Text("出口策略组名称")
                        .font(ShieldMobileType.captionSemibold)
                        .foregroundColor(palette.labelColor)
                    TextField("Claude", text: $viewModel.ruleProxyGroup)
                        .font(ShieldMobileType.monoBody)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled(true)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 10)
                        .background(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                .fill(palette.recessedTray)
                        )
                        .onSubmit {
                            Task { await viewModel.regenerateRules() }
                        }
                }

                Toggle("拦截 QUIC / UDP 443（强制走代理 TCP）", isOn: $viewModel.ruleBlockQuic)
                    .font(ShieldMobileType.subheadRegular)
                    .tint(palette.safeGreen)
                    .onChange(of: viewModel.ruleBlockQuic) { _, _ in Task { await viewModel.regenerateRules() } }

                Toggle("阻断 IPv6 旁路直连（::/0 REJECT）", isOn: $viewModel.ruleBlockIPv6)
                    .font(ShieldMobileType.subheadRegular)
                    .tint(palette.safeGreen)
                    .onChange(of: viewModel.ruleBlockIPv6) { _, _ in Task { await viewModel.regenerateRules() } }

                Toggle("屏蔽 Anthropic / Sentry / Datadog 遥测", isOn: $viewModel.ruleBlockTelemetry)
                    .font(ShieldMobileType.subheadRegular)
                    .tint(palette.safeGreen)
                    .onChange(of: viewModel.ruleBlockTelemetry) { _, _ in Task { await viewModel.regenerateRules() } }

                Button("刷新规则预览") {
                    Task { await viewModel.regenerateRules() }
                }
                .font(ShieldMobileType.captionSemibold)
                .foregroundColor(palette.claudeCoral)
            }
        }
    }

    private func rulePreviewCard(_ bundle: MobileRuleBundle) -> some View {
        ShieldCard(palette: palette, padding: 16) {
            VStack(alignment: .leading, spacing: 12) {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(bundle.filename)
                            .font(ShieldMobileType.monoBody)
                            .foregroundColor(palette.inkPrimary)
                        Text("\(bundle.display_name) · 共 \(bundle.rules_count) 条核心防泄露规则")
                            .font(ShieldMobileType.captionRegular)
                            .foregroundColor(palette.labelColor)
                    }
                    Spacer()
                }

                ScrollView(.horizontal, showsIndicators: true) {
                    Text(bundle.content)
                        .font(ShieldMobileType.monoCaption)
                        .foregroundColor(palette.inkPrimary)
                        .textSelection(.enabled)
                        .padding(12)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(palette.recessedTray)
                )

                HStack(spacing: 10) {
                    Button {
                        UIPasteboard.general.string = bundle.content
                        copiedFeedback = true
                        viewModel.showBanner("已复制 \(bundle.filename) 规则内容。", tone: .good)
                        Task {
                            try? await Task.sleep(nanoseconds: 1_800_000_000)
                            copiedFeedback = false
                        }
                    } label: {
                        Label(copiedFeedback ? "已复制" : "一键复制", systemImage: copiedFeedback ? "checkmark" : "doc.on.doc")
                            .font(ShieldMobileType.subheadSemibold)
                            .foregroundColor(palette.primaryCTAForeground)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 11)
                            .background(
                                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                    .fill(palette.primaryCTAFill)
                            )
                    }

                    ShareLink(item: bundle.content, subject: Text(bundle.filename)) {
                        Label("分享导出", systemImage: "square.and.arrow.up")
                            .font(ShieldMobileType.subheadSemibold)
                            .foregroundColor(palette.inkPrimary)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 11)
                            .background(
                                RoundedRectangle(cornerRadius: ShieldMobileRadius.control, style: .continuous)
                                    .fill(palette.recessedTray)
                            )
                    }
                }

                HStack(alignment: .top, spacing: 8) {
                    Image(systemName: "link.badge.plus")
                        .foregroundColor(palette.claudeCoral)
                        .padding(.top, 2)
                    Text("导入提示：\(bundle.install_hint)")
                        .font(ShieldMobileType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(palette.recessedTray)
                )
            }
        }
    }
}
