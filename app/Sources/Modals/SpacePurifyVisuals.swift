import SwiftUI

// MARK: - Shared Visual Primitives for Space Purify ("空间净尘")
// Song-porcelain celadon/jade craft × BoardUI precision. Reused verbatim by Onboarding & SpacePurifySheet.

struct PurifyClarityGauge: View {
    let score: UInt8
    let grade: String
    let palette: ShieldPalette

    private var toneColor: Color {
        switch grade {
        case "clean": return palette.safeGreen
        case "light": return palette.titaniumAccent
        case "elevated": return palette.warnAmber
        default: return palette.dangerRed
        }
    }

    private var gradeTitle: String {
        switch grade {
        case "clean": return "澄明无尘"
        case "light": return "轻度痕迹"
        case "elevated": return "存在缓存"
        default: return "发现会话"
        }
    }

    /// Clarity percentage shown as arc fill (100% = completely clean, 0% = maximum trace risk).
    private var clarityRatio: CGFloat {
        CGFloat(max(0, min(100, 100 - Int(score)))) / 100.0
    }

    var body: some View {
        ZStack {
            Circle()
                .stroke(palette.dividerColor, lineWidth: 6.5)
            Circle()
                .trim(from: 0, to: max(0.06, clarityRatio))
                .stroke(
                    AngularGradient(
                        colors: [toneColor.opacity(0.65), toneColor],
                        center: .center
                    ),
                    style: StrokeStyle(lineWidth: 6.5, lineCap: .round)
                )
                .rotationEffect(.degrees(-90))
                .animation(ShieldMotion.decelEase, value: clarityRatio)

            VStack(spacing: 1) {
                Text("\(100 - Int(score))")
                    .font(.system(size: 21, weight: .bold, design: .rounded))
                    .foregroundColor(palette.inkPrimary)
                Text(gradeTitle)
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundColor(toneColor)
            }
        }
        .frame(width: 82, height: 82)
    }
}

struct PurifyScanDetails: View {
    let scan: PurifyScanReportModel
    @ObservedObject var purify: SpacePurifyState
    let palette: ShieldPalette

    private let columns = [
        GridItem(.flexible(), spacing: 12),
        GridItem(.flexible(), spacing: 12)
    ]

    var body: some View {
        LazyVGrid(columns: columns, spacing: 12) {
            ForEach(scan.categories) { cat in
                PurifyCategoryTile(category: cat, palette: palette)
            }
        }
        PurifyPreserveOptionsBar(
            preservableAssets: scan.preservable_assets,
            bookmarkCount: scan.aegis_bookmark_count,
            preserveCLIAssets: $purify.preserveCLIAssets,
            preserveAegisBookmarks: $purify.preserveAegisBookmarks,
            palette: palette
        )
        if !scan.env_warnings.isEmpty {
            PurifyEnvWarningsCard(warnings: scan.env_warnings, palette: palette)
        }
    }
}

private struct PurifyCategoryTile: View {
    let category: PurifyCategoryModel
    let palette: ShieldPalette

    private var iconName: String {
        switch category.id {
        case "aegis": return "globe"
        case "desktop": return "macwindow"
        case "cli": return "terminal.fill"
        default: return "key.fill"
        }
    }

    private var itemCount: Int {
        Int(category.tier1_count + category.tier2_count)
    }

    private var toneColor: Color {
        if category.tier1_count > 0 { return palette.warnAmber }
        if category.tier2_count > 0 { return palette.titaniumAccent }
        return palette.safeGreen
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack(spacing: 9) {
                ZStack {
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .fill(toneColor.opacity(palette.isDark ? 0.16 : 0.10))
                        .frame(width: 30, height: 30)
                    Image(systemName: iconName)
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(toneColor)
                }

                VStack(alignment: .leading, spacing: 1.5) {
                    Text(category.title)
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                        .lineLimit(1)
                    Text(itemCount == 0 ? "未检出" : "检出 \(itemCount) 项\(category.bytes > 0 ? " · \(SpacePurifyState.formatBytes(category.bytes))" : "")")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(itemCount == 0 ? palette.safeGreen : toneColor)
                }
                Spacer(minLength: 0)
            }

            Text(category.summary)
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.labelColor)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray))
        .overlay(
            RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous)
                .strokeBorder(itemCount > 0 ? toneColor.opacity(palette.isDark ? 0.28 : 0.22) : palette.cardBorder, lineWidth: 0.8)
        )
    }
}

private struct PurifyPreserveOptionsBar: View {
    let preservableAssets: [String]
    let bookmarkCount: UInt32
    @Binding var preserveCLIAssets: Bool
    @Binding var preserveAegisBookmarks: Bool
    let palette: ShieldPalette

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                Image(systemName: "shield.lefthalf.filled.badge.checkmark")
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(preserveCLIAssets ? palette.safeGreen : palette.subtleLabelColor)
                VStack(alignment: .leading, spacing: 2.5) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text("无损保留我的终端工程资产")
                            .font(ShieldType.body2Semibold)
                            .foregroundColor(palette.inkPrimary)
                        ShieldTitleBadge(text: "可选保留", tone: .good, dot: false, palette: palette)
                    }
                    Text(
                        preservableAssets.isEmpty
                            ? "若存在 CLAUDE.md、skills/、commands/ 或 agents/，将自动无损保全"
                            : "已识别：\(preservableAssets.joined(separator: "、"))，重置时尝试保留，请先备份"
                    )
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                    .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 8)
                ShieldSwitch(isOn: preserveCLIAssets, palette: palette) {
                    preserveCLIAssets.toggle()
                }
            }
            .padding(.horizontal, 15)
            .padding(.vertical, 12)

            Rectangle().fill(palette.dividerColor).frame(height: 1).padding(.leading, 44)

            HStack(spacing: 12) {
                Image(systemName: "bookmark.fill")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(preserveAegisBookmarks ? palette.titaniumAccent : palette.subtleLabelColor)
                VStack(alignment: .leading, spacing: 2) {
                    Text("保留 Aegis 书签与搜索引擎")
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                    Text(
                        bookmarkCount > 0
                            ? "重置 Cookie、登录状态与浏览历史，保留 \(bookmarkCount) 条本地书签"
                            : "重置 Cookie、登录状态与浏览历史，仅保留搜索引擎偏好"
                    )
                    .font(ShieldType.captionRegular)
                    .foregroundColor(palette.labelColor)
                }
                Spacer(minLength: 8)
                ShieldSwitch(isOn: preserveAegisBookmarks, palette: palette) {
                    preserveAegisBookmarks.toggle()
                }
            }
            .padding(.horizontal, 15)
            .padding(.vertical, 12)
        }
        .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray))
        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.8))
    }
}

struct PurifyEnvWarningsCard: View {
    let warnings: [EnvSecretWarningModel]
    let palette: ShieldPalette

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(palette.warnAmber)
                Text("检出 \(warnings.count) 处终端配置文件环境变量（只读提醒）")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.inkPrimary)
            }
            Text("下列终端变量可能影响配置。这里只列文件名、变量名和行号，需要时请手动检查。")
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.labelColor)
                .fixedSize(horizontal: false, vertical: true)

            VStack(alignment: .leading, spacing: 5) {
                ForEach(warnings) { w in
                    HStack(spacing: 8) {
                        Text(w.var_name)
                            .font(ShieldType.monoCaption)
                            .foregroundColor(palette.warnAmber)
                        Spacer()
                        Text("\(w.file_label) · 第 \(w.line_number) 行")
                            .font(ShieldType.monoCaption)
                            .foregroundColor(palette.subtleLabelColor)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(palette.cardSurface))
                }
            }
        }
        .padding(14)
        .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.amberBannerBg))
        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.amberBannerBorder, lineWidth: 0.85))
    }
}

/// Emotional centerpiece: celadon-porcelain light sweep + pixel 小 C mascot + 6 live choreographed steps.
/// Strictly zero `repeatForever`; uses visibility- and reduce-motion-gated `TimelineView`.
struct PurifyChoreographyCard: View {
    @ObservedObject var purify: SpacePurifyState
    let palette: ShieldPalette

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var isVisible = LocalState(false)

    private var isDone: Bool { !purify.isExecuting && purify.executionReport != nil }
    private var verifiedClean: Bool { purify.executionReport?.verified_clean == true }

    private var mascotLevel: Int {
        if isDone && verifiedClean { return 3 } // 含笑眼 + 簪花
        if isDone { return 2 }
        return 4 // 专注清亮星瞳
    }

    var body: some View {
        ZStack(alignment: .top) {
            RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous)
                .fill(palette.cardSurface)

            // Celadon / jade porcelain shimmer sweep while executing (0% CPU when paused/hidden)
            TimelineView(.animation(minimumInterval: 1.0 / 30.0, paused: !purify.isExecuting || !isVisible.value || reduceMotion)) { ctx in
                let t = ctx.date.timeIntervalSinceReferenceDate
                let wave = (sin(t * 2.2) + 1.0) * 0.5
                RadialGradient(
                    colors: [
                        (verifiedClean || purify.isExecuting ? palette.safeGreen : palette.warnAmber)
                            .opacity(palette.isDark ? (0.16 + 0.08 * wave) : (0.10 + 0.05 * wave)),
                        Color(red: 0.48, green: 0.78, blue: 0.76).opacity(palette.isDark ? 0.07 : 0.05),
                        Color.clear
                    ],
                    center: UnitPoint(x: 0.25 + 0.5 * wave, y: 0.0),
                    startRadius: 12,
                    endRadius: 240
                )
            }
            .frame(height: 170)
            .allowsHitTesting(false)

            VStack(alignment: .leading, spacing: 18) {
                HStack(spacing: 16) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 16, style: .continuous)
                            .fill(palette.recessedTray)
                            .frame(width: 76, height: 64)
                        RoundedRectangle(cornerRadius: 16, style: .continuous)
                            .strokeBorder(
                                (verifiedClean ? palette.safeGreen : palette.cardBorder).opacity(verifiedClean ? 0.45 : 1),
                                lineWidth: 0.9
                            )
                            .frame(width: 76, height: 64)
                        ClawdPixelMascot(level: mascotLevel, pixelSize: 3.1, showShadow: true)
                            .frame(width: 60, height: 42)
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: 8) {
                            Text(headerTitle)
                                .font(ShieldType.title3)
                                .foregroundColor(palette.inkPrimary)
                            if isDone {
                                ShieldChip(
                                    text: verifiedClean ? "复检 0 残留" : "存在未清项",
                                    icon: verifiedClean ? "checkmark.seal.fill" : "exclamationmark.triangle.fill",
                                    tone: verifiedClean ? .good : .warn,
                                    palette: palette
                                )
                            }
                        }
                        Text(headerSubtitle)
                            .font(ShieldType.body2Regular)
                            .foregroundColor(palette.labelColor)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer(minLength: 0)
                }

                // 6-stage deterministic choreography track
                VStack(spacing: 8) {
                    ForEach(Array(SpacePurifyState.blueprintSteps.enumerated()), id: \.element.id) { idx, bp in
                        let stepResult = idx < (purify.executionReport?.steps.count ?? 0)
                            ? purify.executionReport?.steps[idx]
                            : nil
                        let revealed = idx < purify.revealedStepCount
                        let isActive = purify.isExecuting && idx == purify.revealedStepCount
                        stepRow(blueprint: bp, result: stepResult, revealed: revealed, isActive: isActive)
                    }
                }
                .padding(14)
                .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray))
                .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.75))

                if let rep = purify.executionReport, !rep.residuals.isEmpty {
                    VStack(alignment: .leading, spacing: 7) {
                        Text("以下项目受系统权限或进程占用影响未能自动清除：")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(palette.warnAmber)
                        ForEach(rep.residuals) { res in
                            VStack(alignment: .leading, spacing: 2) {
                                Text("• \(res.label)：\(res.reason)")
                                    .font(ShieldType.captionMedium)
                                    .foregroundColor(palette.inkPrimary)
                                Text("  建议：\(res.hint)")
                                    .font(ShieldType.captionRegular)
                                    .foregroundColor(palette.labelColor)
                            }
                        }
                    }
                    .padding(13)
                    .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.amberBannerBg))
                    .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(palette.amberBannerBorder, lineWidth: 0.85))
                }
            }
            .padding(20)
        }
        .clipShape(RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: ShieldRadius.card, style: .continuous)
                .strokeBorder(
                    isDone && verifiedClean ? palette.safeGreen.opacity(palette.isDark ? 0.35 : 0.28) : palette.cardBorder,
                    lineWidth: 0.95
                )
        )
        .onAppear { isVisible.value = true }
        .onDisappear { isVisible.value = false }
    }

    private var headerTitle: String {
        if purify.isExecuting { return "正在清理本地会话和缓存…" }
        if verifiedClean { return "本地清理已复查" }
        return "请核对未完成的清理项目"
    }

    private var headerSubtitle: String {
        if purify.isExecuting {
            return "将暂停相关连接、退出应用、清理缓存并更换 Aegis 容器。"
        }
        if let rep = purify.executionReport {
            if rep.verified_clean {
                let freed = rep.freed_bytes > 0 ? "预计释放 \(SpacePurifyState.formatBytes(rep.freed_bytes)) · " : ""
                return "\(freed)全新容器 \(rep.shortNewStoreID) 已创建，请核对下方结果"
            }
            return rep.summary
        }
        return ""
    }

    private func stepRow(
        blueprint: PurifyBlueprintStep,
        result: PurifyStepResultModel?,
        revealed: Bool,
        isActive: Bool
    ) -> some View {
        HStack(alignment: .center, spacing: 11) {
            Group {
                if revealed, let r = result {
                    Image(systemName: r.ok ? "checkmark.circle.fill" : "exclamationmark.circle.fill")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(r.ok ? palette.safeGreen : palette.warnAmber)
                } else if isActive {
                    ProgressView()
                        .controlSize(.small)
                        .frame(width: 14, height: 14)
                } else {
                    Circle()
                        .strokeBorder(palette.dividerColor, lineWidth: 1.5)
                        .frame(width: 13, height: 13)
                }
            }
            .frame(width: 16)

            VStack(alignment: .leading, spacing: 1.5) {
                Text(blueprint.title)
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(revealed || isActive ? palette.inkPrimary : palette.subtleLabelColor)
                Text(revealed ? (result?.detail ?? blueprint.subtitle) : blueprint.subtitle)
                    .font(ShieldType.captionRegular)
                    .foregroundColor(revealed ? palette.labelColor : palette.subtleLabelColor)
                    .lineLimit(2)
            }

            Spacer(minLength: 8)

            if revealed, let r = result, r.freed_bytes > 0 {
                Text(SpacePurifyState.formatBytes(r.freed_bytes))
                    .font(ShieldType.monoCaption)
                    .foregroundColor(palette.safeGreen)
            }
        }
        .padding(.vertical, 3)
        .opacity(revealed || isActive ? 1.0 : 0.62)
        .animation(ShieldMotion.decelEase, value: revealed)
    }
}

/// Report only the local checks that the core actually performed.
struct ResetSummary: View {
    let localVerifiedClean: Bool
    let newExitIP: String?
    let palette: ShieldPalette

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            ShieldStatusLine(
                tone: localVerifiedClean ? .good : .warn,
                text: localVerifiedClean ? "受检范围内的本地清理已复查" : "部分项目未通过复查，请查看清理记录",
                palette: palette
            )
            if let newExitIP, !newExitIP.isEmpty {
                Text("配置的出口为 \(newExitIP)，实时核验结果请查看防护概览。")
                    .font(ShieldType.body2Regular)
                    .foregroundColor(palette.inkPrimary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Text("重置仅处理本地数据，无法更改出口 IP、付款卡、手机号、邮箱或服务端记录。桌面应用仍可能发送设备信息，重置后 72 小时内用量提醒会更频繁。")
                .font(ShieldType.captionRegular)
                .foregroundColor(palette.labelColor)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray))
        .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.8))
    }
}

// MARK: - Destructive reset confirmation

struct PurifyConfirmDialog: View {
    var spaceName: String? = nil
    let palette: ShieldPalette
    let onCancel: () -> Void
    let onConfirm: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var appeared = LocalState(false)

    private func close(then action: () -> Void) {
        guard appeared.value else { return }
        appeared.value = false
        action()
    }

    var body: some View {
        ZStack {
            ShieldModalBackdropScrim(palette: palette)
                .opacity(appeared.value ? 1 : 0)

            VStack(alignment: .leading, spacing: 18) {
                HStack(alignment: .center, spacing: 13) {
                    ZStack {
                        Circle().fill(palette.warnAmber.opacity(palette.isDark ? 0.20 : 0.12))
                        Circle().strokeBorder(palette.warnAmber.opacity(0.30), lineWidth: 0.8)
                        Image(systemName: "person.crop.circle.badge.exclamationmark")
                            .font(.system(size: 19, weight: .semibold))
                            .foregroundColor(palette.warnAmber)
                    }
                    .frame(width: 44, height: 44)

                    VStack(alignment: .leading, spacing: 3) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text("确认重置本地环境？")
                                .font(ShieldType.title3)
                                .foregroundColor(palette.inkPrimary)
                            ShieldTitleBadge(text: "无法撤销", tone: .warn, dot: false, palette: palette)
                        }
                        Text("请先保存工作并备份需要保留的配置。")
                            .font(ShieldType.captionRegular)
                            .foregroundColor(palette.labelColor)
                    }
                }

                VStack(alignment: .leading, spacing: 10) {
                    Text("将清理\(spaceName.map { "「\($0)」" } ?? "此空间")的本地会话、凭据和缓存。")
                        .font(ShieldType.body2Medium)
                        .foregroundColor(palette.inkPrimary)
                        .fixedSize(horizontal: false, vertical: true)
                    consequenceRow(icon: "globe", text: "Aegis 将更换浏览器容器，清除历史和 Cookie")
                    consequenceRow(icon: "macwindow", text: "桌面版可能退出，下次使用时需重新登录")
                    consequenceRow(icon: "terminal", text: "Claude Code 的终端任务可能中断，需重新授权")
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).fill(palette.recessedTray))
                .overlay(RoundedRectangle(cornerRadius: ShieldRadius.subcard, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.8))

                HStack(alignment: .top, spacing: 8) {
                    Image(systemName: "hand.raised.fill")
                        .font(.system(size: 11.5, weight: .semibold))
                        .foregroundColor(palette.warnAmber)
                        .padding(.top, 2)
                    Text("未选择保留的本地书签和终端配置也会被删除。日常使用无需重置，若想返回检查保留项，请点「取消」。")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .fixedSize(horizontal: false, vertical: true)
                }

                HStack(spacing: 10) {
                    ShieldSecondaryButton(title: "确认重置", tone: .danger, height: 34, palette: palette) {
                        close(then: onConfirm)
                    }
                    Spacer(minLength: 8)
                    ShieldPrimaryButton(title: "取消", icon: "checkmark", height: 34, palette: palette) {
                        close(then: onCancel)
                    }
                    .keyboardShortcut(.cancelAction)
                }
            }
            .padding(22)
            .frame(width: 452)
            .shieldModalSheetSurface(radius: ShieldRadius.sheet, shadowRadius: 30, shadowY: 14, palette: palette)
            .shieldBlurCondense(appeared.value, scale: 0.96, blur: 2.5)
        }
        .animation(reduceMotion ? nil : ShieldMotion.modalEase, value: appeared.value)
        .onExitCommand { close(then: onCancel) }
        .onAppear { appeared.value = true }
    }

    private func consequenceRow(icon: String, text: String) -> some View {
        HStack(spacing: 9) {
            Image(systemName: icon)
                .font(.system(size: 12, weight: .semibold))
                .foregroundColor(palette.dangerRed.opacity(0.85))
                .frame(width: 16)
            Text(text)
                .font(ShieldType.body2Medium)
                .foregroundColor(palette.labelColor)
        }
    }
}
