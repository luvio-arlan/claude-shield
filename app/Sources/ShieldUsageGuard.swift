import SwiftUI

// MARK: - 用法守则 (Usage Guard)
// Rust (`core/src/usage_guard.rs`) detects AI-driven subscription calls and hourly usage spikes;
// this file provides ViewModel actions, the popover alert card, and the Console settings card.

extension UsageReportModel {
    static let normalOutputLimit = 600_000
    static let normalCacheLimit = 60_000_000
    static let normalTurnsLimit = 350
    static let warmupOutputLimit = 150_000
    static let warmupCacheLimit = 25_000_000
    static let warmupTurnsLimit = 150

    var allFindings: [UsageFindingModel] { findings ?? [] }
    var sessions: Int { concurrent_sessions ?? 0 }
    var isWarmupWindow: Bool { warmup_elapsed_hours != nil }
    var outputLimit: Int { isWarmupWindow ? Self.warmupOutputLimit : Self.normalOutputLimit }
    var cacheLimit: Int { isWarmupWindow ? Self.warmupCacheLimit : Self.normalCacheLimit }
    var turnsLimit: Int { isWarmupWindow ? Self.warmupTurnsLimit : Self.normalTurnsLimit }

    var isOutputElevated: Bool { (hourly_output_tokens ?? 0) >= outputLimit }
    var isCacheElevated: Bool { (hourly_cache_tokens ?? 0) >= cacheLimit }
    var isTurnsElevated: Bool { (hourly_turns ?? 0) >= turnsLimit }

    var hasStructuredHourlyMetrics: Bool {
        hourly_output_tokens != nil && (hourly_turns != nil || hourly_cache_tokens != nil)
    }

    /// Plain-Chinese hourly output, `nil` while not measured (never shown as zero).
    var hourlyOutputText: String? {
        hourly_output_tokens.map { "\(Self.formatWan($0)) token" }
    }

    var hourlyOutputCompact: String? {
        hourly_output_tokens.map(Self.formatWan)
    }

    var hourlyCacheCompact: String? {
        guard let c = hourly_cache_tokens, c > 0 else { return nil }
        return Self.formatWan(c)
    }

    var hourlyTurnsCompact: String? {
        guard let t = hourly_turns, t > 0 else { return nil }
        return "\(t) 次"
    }

    var warmupBadgeText: String? {
        guard let hours = warmup_elapsed_hours else { return nil }
        return hours == 0 ? "净尘首小时" : "观察期 \(hours)h"
    }

    static func formatWan(_ value: Int) -> String {
        if value < 10_000 { return "\(value)" }
        let wan = Double(value) / 10_000
        return wan < 10 ? String(format: "%.1f 万", wan) : "\(Int(wan.rounded())) 万"
    }
}

extension ShieldViewModel {
    var usageReport: UsageReportModel? { snapshot.defenses.usage }
    var isUsageStrict: Bool { usageStrictPending ?? usageReport?.strict ?? false }
    var visibleUsageFindings: [UsageFindingModel] {
        (usageReport?.allFindings ?? []).filter { !usageDismissed.contains($0.id) }
    }

    /// Same driver (or the hourly burst) notifies at most once per window.
    private static let usageNotifyWindow: TimeInterval = 10 * 60
    private static let burstNotifyWindow: TimeInterval = 2 * 60 * 60
    private static let burstDialogAtKey = "lastUsageBurstDialogAt"

    private static var lastBurstDialogAt: Date {
        let ts = UserDefaults.standard.double(forKey: burstDialogAtKey)
        return ts > 0 ? Date(timeIntervalSince1970: ts) : .distantPast
    }

    static func markBurstDialogShown(_ date: Date = Date()) {
        UserDefaults.standard.set(date.timeIntervalSince1970, forKey: burstDialogAtKey)
    }

    func processUsageReport() {
        guard let report = usageReport else { return }
        if let pending = usageStrictPending, pending == report.strict { usageStrictPending = nil }
        let current = Set(report.allFindings.map(\.id))
        usageDismissed.formIntersection(current)
        usageBlockingIDs.formIntersection(current)

        for finding in report.allFindings {
            if finding.isAIDriven && report.strict {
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
            if !finding.isAIDriven,
               !ShieldSnapshot.isRendering,
               !isSystemAsleep,
               !isScreenOff,
               !spaceTransitionActive,
               !RustCoreBridge.needsInitialSetup,
               !usageDismissed.contains(finding.id),
               Date().timeIntervalSince(Self.lastBurstDialogAt) >= Self.burstNotifyWindow {
                Self.markBurstDialogShown()
                onShowUsageAdvice?(finding, false)
            }
        }
    }

    func openUsageAdvice(_ finding: UsageFindingModel) {
        onShowUsageAdvice?(finding, true)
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
                    self.showToast("未能结束这个调用，正在重新检测")
                }
                self.auditDefensesImmediately()
            }
        }
    }

    func dismissUsageFinding(_ finding: UsageFindingModel) {
        if !finding.isAIDriven {
            Self.markBurstDialogShown()
        }
        withAnimation(ShieldMotion.decelEase) { _ = usageDismissed.insert(finding.id) }
        onStatusChange?(snapshot, purity)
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

// MARK: - Popover card (redesigned structured layout + advice dialog entry)

struct UsageGuardAlertCard: View {
    @ObservedObject var vm: ShieldViewModel
    let palette: ShieldPalette
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let findings = vm.visibleUsageFindings
        if let first = findings.first {
            let report = vm.usageReport
            let isDark = palette.isDark
            let badgeText: String = {
                if findings.count > 1 { return "共 \(findings.count) 项" }
                if first.isAIDriven { return "后台调用" }
                if let warmup = report?.warmupBadgeText { return warmup }
                return "建议放缓"
            }()

            ZStack(alignment: .top) {
                LinearGradient(
                    colors: [
                        palette.warnAmber.opacity(isDark ? 0.13 : 0.075),
                        palette.warnAmber.opacity(isDark ? 0.03 : 0.018),
                        .clear
                    ],
                    startPoint: .top,
                    endPoint: .bottom
                )
                .frame(height: 84)
                .allowsHitTesting(false)

                LinearGradient(
                    colors: [
                        palette.warnAmber.opacity(isDark ? 0.30 : 0.20),
                        palette.warnAmber.opacity(isDark ? 0.85 : 0.72),
                        palette.warnAmber.opacity(isDark ? 0.30 : 0.20)
                    ],
                    startPoint: .leading,
                    endPoint: .trailing
                )
                .frame(height: 2)
                .allowsHitTesting(false)

                VStack(alignment: .leading, spacing: 10) {
                    HStack(alignment: .center, spacing: 9) {
                        ZStack {
                            RoundedRectangle(cornerRadius: 8.5, style: .continuous)
                                .fill(palette.warnAmber.opacity(isDark ? 0.18 : 0.11))
                                .frame(width: 28, height: 28)
                            Image(systemName: first.isAIDriven ? "person.crop.circle.badge.exclamationmark" : "gauge.with.dots.needle.67percent")
                                .font(.system(size: 13, weight: .semibold))
                                .foregroundColor(palette.warnAmber)
                        }

                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            Text(first.isAIDriven ? first.title : (report?.isWarmupWindow == true ? "新环境观察期用量偏高" : "最近一小时用量偏高"))
                                .font(ShieldType.body2Semibold)
                                .foregroundColor(palette.inkPrimary)
                                .lineLimit(1)
                                .truncationMode(.tail)
                            ShieldTitleBadge(text: badgeText, tone: .warn, dot: true, palette: palette)
                        }

                        Spacer(minLength: 4)

                        ShieldCloseButton(size: 21, helpText: first.isAIDriven ? "这次忽略" : "暂不提醒", palette: palette) {
                            vm.dismissUsageFinding(first)
                        }
                    }

                    if !first.isAIDriven, let report, report.hasStructuredHourlyMetrics {
                        metricsStrip(report)
                        Text(compactBurstGuidance(report))
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineSpacing(2)
                            .fixedSize(horizontal: false, vertical: true)
                    } else {
                        Text(first.detail)
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.labelColor)
                            .lineSpacing(2.5)
                            .fixedSize(horizontal: false, vertical: true)
                    }

                    HStack(spacing: 8) {
                        if first.isAIDriven {
                            ShieldSecondaryButton(
                                title: "结束这个调用",
                                icon: "stop.circle",
                                tone: .warn,
                                isLoading: vm.usageBlockingIDs.contains(first.id),
                                height: 30,
                                palette: palette
                            ) { vm.blockAIDrivenClaude(first) }
                            ShieldSecondaryButton(
                                title: "调节建议",
                                icon: "cup.and.saucer",
                                tone: .neutral,
                                height: 30,
                                palette: palette
                            ) { vm.openUsageAdvice(first) }
                            Spacer(minLength: 0)
                            ShieldGhostButton(title: "忽略", height: 30, palette: palette) { vm.dismissUsageFinding(first) }
                        } else {
                            ShieldSecondaryButton(
                                title: "查看调节建议",
                                icon: "cup.and.saucer.fill",
                                tone: .warn,
                                height: 30,
                                palette: palette
                            ) { vm.openUsageAdvice(first) }
                            Spacer(minLength: 0)
                            ShieldGhostButton(title: "知道了", height: 30, palette: palette) { vm.dismissUsageFinding(first) }
                        }
                    }
                }
                .padding(.horizontal, 12)
                .padding(.top, 11)
                .padding(.bottom, 10)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .clipShape(RoundedRectangle(cornerRadius: 13, style: .continuous))
            .background(
                ZStack(alignment: .top) {
                    RoundedRectangle(cornerRadius: 13, style: .continuous)
                        .fill(palette.popoverCardSurface)
                        .shadow(color: palette.cardShadow, radius: 6, y: 2)
                    if palette.isGlassActive {
                        RoundedRectangle(cornerRadius: 13, style: .continuous)
                            .fill(palette.cardGlassSheen)
                    }
                }
            )
            .overlay(
                RoundedRectangle(cornerRadius: 13, style: .continuous)
                    .strokeBorder(palette.warnAmber.opacity(isDark ? 0.34 : 0.25), lineWidth: 0.85)
            )
            .transition(reduceMotion ? .opacity : .opacity.combined(with: .move(edge: .top)))
            .accessibilityElement(children: .contain)
        }
    }

    private func metricsStrip(_ report: UsageReportModel) -> some View {
        HStack(spacing: 6.5) {
            if let out = report.hourlyOutputCompact {
                metricCell(label: "输出 token", value: out, elevated: report.isOutputElevated)
            }
            if let turns = report.hourlyTurnsCompact {
                metricCell(label: "模型调用", value: turns, elevated: report.isTurnsElevated)
            }
            if let cache = report.hourlyCacheCompact {
                metricCell(label: "缓存读写", value: cache, elevated: report.isCacheElevated)
            }
        }
    }

    private func metricCell(label: String, value: String, elevated: Bool) -> some View {
        let tint = elevated ? palette.warnAmber : palette.inkPrimary
        return VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 4) {
                Text(label)
                    .font(ShieldType.caption2Medium)
                    .foregroundColor(elevated ? palette.warnAmber.opacity(0.92) : palette.subtleLabelColor)
                    .lineLimit(1)
                if elevated {
                    Circle().fill(palette.warnAmber).frame(width: 4.5, height: 4.5)
                }
            }
            Text(value)
                .font(.system(size: 13, weight: .bold, design: .rounded))
                .foregroundColor(tint)
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.85)
        }
        .padding(.horizontal, 9)
        .padding(.vertical, 6.5)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .fill(elevated ? palette.warnAmber.opacity(palette.isDark ? 0.16 : 0.10) : palette.recessedTray.opacity(0.85))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 9, style: .continuous)
                .strokeBorder(elevated ? palette.warnAmber.opacity(palette.isDark ? 0.34 : 0.24) : palette.cardBorder, lineWidth: 0.65)
        )
    }

    private func compactBurstGuidance(_ report: UsageReportModel) -> String {
        if report.isWarmupWindow {
            return "新环境前 72 小时建议轻度交互与小步编辑，减少连续压缩。"
        }
        if report.isCacheElevated {
            return "缓存读写偏高，建议先歇一会，阶段完成后开新会话更轻快。"
        }
        if report.sessions >= 3 {
            return "当前有 \(report.sessions) 个会话并行，建议放慢节奏并收拢到 1–2 个窗口。"
        }
        return "高于正常手动节奏，建议先歇 15–30 分钟或放缓提问频率。"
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
                    Spacer(minLength: 8)
                    if let first = report?.allFindings.first {
                        ShieldSecondaryButton(title: "调节建议", icon: "cup.and.saucer", tone: .warn, height: 30, palette: palette) {
                            vm.openUsageAdvice(first)
                        }
                    }
                }
                .padding(.horizontal, 22)
                .padding(.vertical, 15)

                HStack(spacing: 0) {
                    stat(title: "最近一小时输出", value: report?.hourlyOutputText ?? "统计中")
                    if let turns = report?.hourlyTurnsCompact {
                        Rectangle().fill(palette.dividerColor).frame(width: 1, height: 26)
                        stat(title: "最近一小时调用", value: turns)
                    }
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
