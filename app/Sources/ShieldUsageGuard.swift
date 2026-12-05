import SwiftUI

// MARK: - 用法守则 (Usage Guard)
// Rust (`core/src/usage_guard.rs`) detects AI-driven subscription calls and hourly output; the CLI
// wrapper refuses/warns at launch. This file is the app side: alerts, strict-mode enforcement for
// processes that bypassed the wrapper, and the two views (popover card, settings card).
// Never claims an account is safe (product principle 5).

extension ShieldViewModel {
    var usageReport: UsageReportModel? { snapshot.defenses.usage }
    var isUsageStrict: Bool { usageStrictPending ?? usageReport?.strict ?? false }
    var visibleUsageFindings: [UsageFindingModel] {
        (usageReport?.allFindings ?? []).filter { !usageDismissed.contains($0.id) }
    }

    /// Same driver (or the hourly burst) notifies at most once per window; an agent may spawn
    /// dozens of calls an hour and each one must not become a notification.
    private static let usageNotifyWindow: TimeInterval = 10 * 60
    private static let burstNotifyWindow: TimeInterval = 2 * 60 * 60

    func processUsageReport() {
        guard let report = usageReport else { return }
        if let pending = usageStrictPending, pending == report.strict { usageStrictPending = nil }
        let current = Set(report.allFindings.map(\.id))
        usageDismissed.formIntersection(current)
        usageBlockingIDs.formIntersection(current)

        for finding in report.allFindings {
            if finding.isAIDriven && report.strict {
                // Retry at most every 30s: a failed kill must not spin on every 3s poll.
                if usageAutoBlockAt[finding.id].map({ Date().timeIntervalSince($0) < 30 }) ?? false { continue }
                blockAIDrivenClaude(finding, automatic: true)
                continue
            }
            let key = finding.isAIDriven ? "ai:\(finding.driver ?? "")" : "burst"
            let window = finding.isAIDriven ? Self.usageNotifyWindow : Self.burstNotifyWindow
            if let last = usageNotifiedAt[key], Date().timeIntervalSince(last) < window { continue }
            usageNotifiedAt[key] = Date()
            let kind = finding.kind
            Task.detached(priority: .utility) { _ = CoreWorkerClient.shared.usageGuard("alert", kind) }
            Self.postSystemNotificationAsync(
                title: "用法提醒 · \(finding.title)",
                body: finding.isAIDriven
                    ? "订阅账号只适合本人手动使用。可在 Claude Shield 里一键结束，或开启严格模式自动拦截。"
                    : finding.detail,
                sound: nil
            )
        }
    }

    /// End AI-driven headless Claude processes; Rust re-verifies each PID before signalling.
    func blockAIDrivenClaude(_ finding: UsageFindingModel, automatic: Bool = false) {
        guard finding.isAIDriven, !usageBlockingIDs.contains(finding.id) else { return }
        usageBlockingIDs.insert(finding.id)
        if automatic { usageAutoBlockAt[finding.id] = Date() }
        let csv = finding.pidList.joined(separator: ",")
        let driver = finding.driver ?? "其他程序"
        let pad = (driver.unicodeScalars.last.map { $0.isASCII && CharacterSet.alphanumerics.contains($0) } ?? false) ? " " : ""
        Task.detached(priority: .userInitiated) {
            let killed = CoreWorkerClient.shared.usageGuard("block", csv)?.killed ?? 0
            await MainActor.run {
                self.usageBlockingIDs.remove(finding.id)
                if killed > 0 {
                    self.usageDismissed.insert(finding.id)
                    self.showToast(automatic
                        ? "严格模式已结束 \(driver)\(pad)发起的 Claude 后台调用"
                        : "已结束 \(driver)\(pad)发起的 Claude 后台调用")
                } else if !automatic {
                    // Never claim it ended: the next audit confirms whether it actually exited.
                    self.showToast("未能结束这个调用，正在重新检测")
                }
                self.auditDefensesImmediately()
            }
        }
    }

    func dismissUsageFinding(_ finding: UsageFindingModel) {
        withAnimation(ShieldMotion.decelEase) { _ = usageDismissed.insert(finding.id) }
    }

    func setUsageStrict(_ on: Bool) {
        guard usageStrictPending == nil else { return }
        usageStrictPending = on
        Task.detached(priority: .userInitiated) {
            let ok = CoreWorkerClient.shared.usageGuard("set_strict", on ? "1" : "0")?.ok ?? false
            await MainActor.run {
                if ok {
                    self.showToast(on ? "已开启严格模式：AI 代跑会被直接拦截" : "已关闭严格模式，仅提醒不拦截")
                    self.auditDefensesImmediately()
                } else {
                    self.usageStrictPending = nil
                    self.showToast("设置没有保存成功，请重试")
                }
            }
        }
    }
}

// MARK: - Popover card (only while there is something to act on)

struct UsageGuardAlertCard: View {
    @ObservedObject var vm: ShieldViewModel
    let palette: ShieldPalette
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let findings = vm.visibleUsageFindings
        if let first = findings.first {
            VStack(alignment: .leading, spacing: 9) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: first.isAIDriven ? "person.crop.circle.badge.exclamationmark" : "gauge.with.dots.needle.67percent")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(palette.warnAmber)
                    Text(first.title)
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 0)
                    if findings.count > 1 {
                        ShieldTitleBadge(text: "共 \(findings.count) 项", tone: .warn, dot: false, palette: palette)
                    }
                }
                Text(first.detail)
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(palette.labelColor)
                    .lineSpacing(2)
                    .fixedSize(horizontal: false, vertical: true)
                HStack(spacing: 8) {
                    if first.isAIDriven {
                        ShieldSecondaryButton(
                            title: "结束这个调用",
                            icon: "stop.circle",
                            tone: .warn,
                            isLoading: vm.usageBlockingIDs.contains(first.id),
                            height: 28,
                            palette: palette
                        ) { vm.blockAIDrivenClaude(first) }
                        ShieldGhostButton(title: "这次忽略", palette: palette) { vm.dismissUsageFinding(first) }
                    } else {
                        ShieldGhostButton(title: "知道了", palette: palette) { vm.dismissUsageFinding(first) }
                    }
                    Spacer(minLength: 0)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 11)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(palette.warnAmber.opacity(palette.isDark ? 0.10 : 0.06))
            )
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(palette.warnAmber.opacity(palette.isDark ? 0.30 : 0.22), lineWidth: 0.8)
            )
            .transition(reduceMotion ? .opacity : .opacity.combined(with: .move(edge: .top)))
            .accessibilityElement(children: .contain)
        }
    }
}

// MARK: - Settings card (Studio console · 系统设置)

struct UsageGuardSettingsCard: View {
    @ObservedObject var vm: ShieldViewModel
    let palette: ShieldPalette

    var body: some View {
        let report = vm.usageReport
        let strict = vm.isUsageStrict
        let unmeasured = report == nil
        let flagged = !(report?.allFindings.isEmpty ?? true)
        ShieldCard(palette: palette, padding: 0, radius: 18) {
            VStack(spacing: 0) {
                HStack(spacing: 14) {
                    iconTile(system: "person.badge.shield.checkmark.fill", tint: unmeasured ? palette.subtleLabelColor : (flagged ? palette.warnAmber : palette.safeGreen))
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text("用法守则")
                                .font(ShieldType.bodyMedium)
                                .foregroundColor(palette.inkPrimary)
                            ShieldTitleBadge(
                                text: unmeasured ? "检测中" : (flagged ? "需要注意" : (strict ? "严格拦截" : "守护中")),
                                tone: unmeasured ? .neutral : (flagged ? .warn : .good),
                                dot: !unmeasured,
                                palette: palette
                            )
                        }
                        Text("发现其他程序或 AI 在后台用订阅账号调用 Claude 时提醒你")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 22)
                .padding(.vertical, 15)

                HStack(spacing: 0) {
                    stat(title: "最近一小时输出", value: report?.hourlyOutputText ?? "统计中")
                    Rectangle().fill(palette.dividerColor).frame(width: 1, height: 26)
                    stat(title: "正在运行的会话", value: report.map { "\($0.sessions) 个" } ?? "统计中")
                }
                .padding(.vertical, 11)
                .background(palette.recessedTray.opacity(0.45))

                Rectangle().fill(palette.dividerColor).frame(height: 1)

                HStack(spacing: 14) {
                    iconTile(system: "hand.raised.fill", tint: strict ? palette.safeGreen : palette.subtleLabelColor)
                    VStack(alignment: .leading, spacing: 2.5) {
                        Text("严格模式")
                            .font(ShieldType.bodyMedium)
                            .foregroundColor(palette.inkPrimary)
                        Text("直接拦截 AI 代跑，不只提醒；设置了 API Key 的调用照常放行")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 14)
                    ShieldSwitch(isOn: strict, palette: palette) { vm.setUsageStrict(!strict) }
                        .disabled(vm.usageStrictPending != nil)
                }
                .padding(.horizontal, 22)
                .padding(.vertical, 15)

                Text("这些规则只能避开明显的高风险用法，无法保证账号不被封禁。")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.subtleLabelColor)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 22)
                    .padding(.bottom, 14)
            }
            .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
        }
    }

    private func iconTile(system: String, tint: Color) -> some View {
        ZStack {
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .fill(palette.recessedTray)
                .frame(width: 34, height: 34)
            Image(systemName: system)
                .font(.system(size: 14, weight: .semibold))
                .foregroundColor(tint)
        }
    }

    private func stat(title: String, value: String) -> some View {
        VStack(spacing: 3) {
            Text(value)
                .font(ShieldType.body2Semibold)
                .foregroundColor(palette.inkPrimary)
                .monospacedDigit()
            Text(title)
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.labelColor)
        }
        .frame(maxWidth: .infinity)
    }
}
