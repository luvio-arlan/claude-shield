import AppIntents
import SwiftUI

/// App Intent exposing「Claude 出行前门禁体检」to Apple Shortcuts:
/// - Always probes the **system network route** (`.systemTunDirect`), because the official Claude iOS App
///   never inherits Aegis's private HTTP/SOCKS upstream.
/// - Checks live `NWPathMonitor` state so missing system VPN triggers an immediate warning.
/// - Recommended usage: pin as a「先检后开快捷入口」(check first, open Claude only on pass).
///   iOS Shortcuts "打开 App 时" automation runs concurrently and serves as an immediate advisory alert.
public struct CheckClaudeExitIntent: AppIntent {
    public static var title: LocalizedStringResource = "Claude 出行前门禁体检"
    public static var description = IntentDescription(
        "核验系统网络出口 IP、活跃系统 VPN、合规地区与空间锚点。建议作为「先检后开快捷入口」固定到桌面，或配合快捷指令作为即时预警提醒。"
    )
    public static var openAppWhenRun: Bool = false

    @Parameter(title: "预期固定出口 IP（可选）", description: "留空则自动读取当前激活空间的锚点 IP")
    public var expectedIPOverride: String?

    public init() {}

    public func perform() async throws -> some IntentResult & ReturnsValue<Bool> & ProvidesDialog & ShowsSnippetView {
        let bridge = MobileCoreBridge.shared
        _ = bridge.ensureInitialized()

        let snapshot = try? await bridge.listSpaces()
        let activeSpace = snapshot?.activeSpace
        let targetExpectedIP: String? = {
            let override = expectedIPOverride?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            if !override.isEmpty { return override }
            let anchored = activeSpace?.expected_ip.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            return anchored.isEmpty ? nil : anchored
        }()

        let pathSnapshot = await NetworkPathWatcher.sampleCurrentPath()
        let vpnActive = pathSnapshot.hasVPNInterface

        // ALWAYS probe system network route because official Claude iOS App cannot use Aegis's private proxy.
        let check = try await bridge.quickGateCheck(
            expectedIP: targetExpectedIP,
            upstream: .systemTunDirect
        )

        let passed = vpnActive && check.ok
        let tone: MobileRiskTone = {
            if passed { return .good }
            if !vpnActive || check.isConfirmedBannedRegion { return .danger }
            return .warn
        }()

        let alertReason: String? = {
            if !vpnActive {
                return "未检测到活跃系统 VPN 通道（请先开启小火箭/Clash/Surge），直接打开官方 Claude App 将走普通 Wi-Fi/蜂窝直连并暴露真实网络出口。"
            }
            if !check.reachable {
                return check.reason ?? "当前系统网络无法连通 Claude 边缘节点，请检查 VPN 节点连通性后重试。"
            }
            if check.isConfirmedBannedRegion {
                return check.reason ?? "当前系统出口地区 \(check.country_code ?? "未知") 不在 Claude 合规范围内。"
            }
            if !check.ip_matched {
                return check.reason ?? "当前系统出口 IP \(check.exit_ip) 与空间锚点不一致。"
            }
            return check.ok ? nil : (check.reason ?? "系统出口未通过快速核验。")
        }()

        // Preserve last real full-audit grade/score; always publish the live observed gate mode
        // (including "stopped" when the gate is not running) instead of preserving a stale "open".
        let previous = SharedWidgetSnapshotStore.load()
        let observedGate = bridge.gateStatus()
        let updatedSnapshot = SharedWidgetSnapshot(
            exitIP: previous.exitIP,
            countryCode: check.reachable ? (check.country_code ?? previous.countryCode) : previous.countryCode,
            grade: previous.grade,
            score: previous.score,
            checkedAt: previous.checkedAt,
            gateMode: SharedWidgetSnapshot.observedGateMode(running: observedGate.running, mode: observedGate.mode),
            spaceName: activeSpace?.name ?? previous.spaceName,
            lastExitIP: check.reachable ? check.exit_ip : previous.lastExitIP,
            quickReachable: check.reachable,
            lastQuickCheckAt: check.checked_at
        )
        SharedWidgetSnapshotStore.save(updatedSnapshot)

        let dialogText: String
        if passed {
            let cc = check.country_code ?? "合规地区"
            let lat = check.latency_ms.map { "，延迟 \($0)ms" } ?? ""
            dialogText = "系统 VPN 出口核验通过：\(check.exit_ip)（\(cc)）\(lat)。仅校验网络层，可继续打开 Claude。"
        } else {
            dialogText = "出行前门禁预警：\(alertReason ?? "未检测到合规系统 VPN 出口，请先检查代理设置。")"
        }

        return .result(
            value: passed,
            dialog: IntentDialog(stringLiteral: dialogText),
            view: CheckExitSnippetView(
                check: check,
                spaceName: activeSpace?.name ?? "主力身份",
                vpnActive: vpnActive,
                passed: passed,
                alertReason: alertReason,
                tone: tone
            )
        )
    }
}

public struct CheckExitSnippetView: View {
    let check: MobileQuickGateCheck
    let spaceName: String
    let vpnActive: Bool
    let passed: Bool
    let alertReason: String?
    let tone: MobileRiskTone
    @Environment(\.colorScheme) private var colorScheme

    public var body: some View {
        let palette = ShieldMobilePalette(colorScheme: colorScheme)
        let accent = palette.color(for: tone)

        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 10) {
                Image(systemName: tone.iconName)
                    .font(.system(size: 22, weight: .semibold))
                    .foregroundColor(accent)
                VStack(alignment: .leading, spacing: 2) {
                    Text(passed ? "系统出口核验通过" : "出行前门禁预警")
                        .font(.system(size: 16, weight: .bold, design: .rounded))
                        .foregroundColor(palette.inkPrimary)
                    Text("空间：\(spaceName) · 核验时间 \(check.checked_at)")
                        .font(.system(size: 12))
                        .foregroundColor(palette.labelColor)
                }
                Spacer()
                Text(passed ? "可继续" : "请先修复")
                    .font(.system(size: 12, weight: .bold))
                    .foregroundColor(.white)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(Capsule().fill(accent))
            }

            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text("系统出口 IP")
                        .font(.system(size: 11))
                        .foregroundColor(palette.subtleLabelColor)
                    Text(check.reachable ? check.exit_ip : "无法连通")
                        .font(.system(size: 15, weight: .bold, design: .monospaced))
                        .foregroundColor(palette.inkPrimary)
                }
                Spacer()
                VStack(alignment: .trailing, spacing: 2) {
                    Text("系统 VPN / 地区")
                        .font(.system(size: 11))
                        .foregroundColor(palette.subtleLabelColor)
                    Text("\(vpnActive ? "VPN 在线" : "无 VPN") · \(check.country_code ?? "未知")")
                        .font(.system(size: 14, weight: .bold, design: .rounded))
                        .foregroundColor(accent)
                }
            }

            if let reason = alertReason, !reason.isEmpty {
                Text(reason)
                    .font(.system(size: 12.5))
                    .foregroundColor(palette.inkPrimary)
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(palette.amberBannerBg)
                    )
            }

            Text("提示：快速体检仅验证系统路由连通性、VPN 状态与锚点，不生成纯净度评级；建议作为「先检后开快捷入口」使用。\(MobileRiskScale.networkOnlyNotice)")
                .font(.system(size: 11))
                .foregroundColor(palette.subtleLabelColor)
        }
        .padding(14)
        .background(palette.cardSurface)
    }
}

public struct ClaudeShieldShortcutsProvider: AppShortcutsProvider {
    public static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: CheckClaudeExitIntent(),
            phrases: [
                "用 \(.applicationName) 检查 Claude 出口",
                "\(.applicationName) 出行前门禁体检",
            ],
            shortTitle: "Claude 出行前门禁体检",
            systemImageName: "checkmark.shield.fill"
        )
    }
}
