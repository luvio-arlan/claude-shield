import SwiftUI

// MARK: - 6-Level Collectible Card Edition Catalog & 晋升之路 Modal Gallery

struct GuardianRankEdition: Identifiable, Equatable {
    let level: Int
    let title: String
    let editionName: String
    let gearDescription: String
    let minPower: Int

    var id: Int { level }

    static let all: [GuardianRankEdition] = [
        GuardianRankEdition(
            level: 1,
            title: "静默哨兵",
            editionName: "晨雾瓷白",
            gearDescription: "原版像素小 C · 晨雾初阳和纸卡面",
            minPower: 0
        ),
        GuardianRankEdition(
            level: 2,
            title: "巡夜守卫",
            editionName: "岚山夜露",
            gearDescription: "招手小 C · 钛青护目镜 · 远山弯月夜色",
            minPower: 40
        ),
        GuardianRankEdition(
            level: 3,
            title: "铁壁卫士",
            editionName: "翡翠林岚",
            gearDescription: "微笑小 C · 手持翡翠像素盾 · 翡色丝绸流光",
            minPower: 120
        ),
        GuardianRankEdition(
            level: 4,
            title: "暗夜执盾",
            editionName: "暗夜流金",
            gearDescription: "墨镜小 C · 鎏金像素盾 · 黑曜金缮流纹",
            minPower: 300
        ),
        GuardianRankEdition(
            level: 5,
            title: "苍穹壁垒",
            editionName: "暮霞赤铜",
            gearDescription: "皇冠墨镜小 C · 欢呼双臂 · 赤铜落霞天际",
            minPower: 750
        ),
        GuardianRankEdition(
            level: 6,
            title: "永恒神盾",
            editionName: "极光星穹",
            gearDescription: "星瞳皇冠小 C · 辉光翡翠盾 · 星穹极光典藏",
            minPower: 1800
        )
    ]
}

// MARK: - 晋升之路 · Collectible Card Gallery Modal

struct GuardianPromotionSheet: View {
    let snapshot: GuardianBoardSnapshot
    let serialText: String
    let holderLabel: String
    let initialLevel: Int
    let palette: ShieldPalette
    let onClose: () -> Void

    @StateObject private var selectedLevel: LocalState<Int>

    init(
        snapshot: GuardianBoardSnapshot,
        serialText: String,
        holderLabel: String,
        initialLevel: Int,
        palette: ShieldPalette,
        onClose: @escaping () -> Void
    ) {
        self.snapshot = snapshot
        self.serialText = serialText
        self.holderLabel = holderLabel
        self.initialLevel = initialLevel
        self.palette = palette
        self.onClose = onClose
        _selectedLevel = StateObject(wrappedValue: LocalState(initialLevel))
    }

    private var selectedEdition: GuardianRankEdition {
        GuardianRankEdition.all.first(where: { $0.level == selectedLevel.value }) ?? snapshot.tier.edition
    }

    var body: some View {
        GeometryReader { geo in
            let modalW = min(740, max(520, geo.size.width - 48))
            let wideModal = modalW >= 660
            ZStack {
                Button(action: onClose) {
                    Color.black.opacity(palette.isDark ? 0.48 : 0.34)
                        .ignoresSafeArea()
                }
                .buttonStyle(.plain)

                if ShieldSnapshot.isRendering {
                    modalCard(wide: wideModal)
                        .frame(width: modalW)
                } else {
                    ScrollView(.vertical, showsIndicators: false) {
                        modalCard(wide: wideModal)
                    }
                    .frame(width: modalW)
                    .frame(maxHeight: max(360, geo.size.height - 48))
                }
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
    }

    private func modalCard(wide: Bool) -> some View {
        let edition = selectedEdition
        let isUnlocked = snapshot.tier.power >= edition.minPower
        let isCurrent = snapshot.tier.level == edition.level
        let deficit = max(0, edition.minPower - snapshot.tier.power)
        let surfaceAccent = GuardianCardFinish.surfaceAccent(forLevel: edition.level, palette: palette)

        return VStack(alignment: .leading, spacing: 20) {
            HStack(spacing: 12) {
                ZStack {
                    RoundedRectangle(cornerRadius: 11, style: .continuous)
                        .fill(palette.recessedTray)
                        .frame(width: 40, height: 40)
                    ClawdPixelMascot(level: snapshot.tier.level, pixelSize: 1.65, showShadow: false)
                }

                VStack(alignment: .leading, spacing: 2) {
                    Text("晋升之路 · 守护者卡册")
                        .font(ShieldType.title3)
                        .foregroundColor(palette.inkPrimary)
                    Text("当前 LV.\(snapshot.tier.level) \(snapshot.tier.title) · 守护战力 \(snapshot.tier.power)")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.labelColor)
                        .monospacedDigit()
                }

                Spacer(minLength: 10)

                ShieldCloseButton(size: 28, palette: palette, action: onClose)
                    .keyboardShortcut(.cancelAction)
            }

            Group {
                if wide {
                    HStack(alignment: .center, spacing: 24) {
                        previewCardBlock(edition: edition, isUnlocked: isUnlocked, width: 320)
                        detailsBlock(edition: edition, isCurrent: isCurrent, isUnlocked: isUnlocked, deficit: deficit, surfaceAccent: surfaceAccent)
                    }
                } else {
                    VStack(alignment: .leading, spacing: 18) {
                        previewCardBlock(edition: edition, isUnlocked: isUnlocked, width: 300)
                            .frame(maxWidth: .infinity)
                        detailsBlock(edition: edition, isCurrent: isCurrent, isUnlocked: isUnlocked, deficit: deficit, surfaceAccent: surfaceAccent)
                    }
                }
            }

            Rectangle().fill(palette.dividerColor).frame(height: 1)

            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text("全阶卡面一览")
                        .font(ShieldType.captionSemibold)
                        .foregroundColor(palette.labelColor)
                    Spacer()
                    Text("点击任意等级切换预览")
                        .font(ShieldType.caption2Medium)
                        .foregroundColor(palette.subtleLabelColor)
                }

                HStack(spacing: 10) {
                    ForEach(GuardianRankEdition.all) { item in
                        PromotionEditionThumb(
                            edition: item,
                            unlocked: snapshot.tier.power >= item.minPower,
                            isCurrent: snapshot.tier.level == item.level,
                            isSelected: selectedLevel.value == item.level,
                            palette: palette
                        ) {
                            withAnimation(ShieldMotion.snappySpring) {
                                selectedLevel.value = item.level
                            }
                        }
                    }
                }
            }
        }
        .padding(24)
        .background(
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .fill(palette.cardSurface)
                .shadow(color: Color.black.opacity(0.24), radius: 32, y: 14)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .strokeBorder(palette.cardBorder, lineWidth: 0.9)
        )
    }

    private func previewCardBlock(edition: GuardianRankEdition, isUnlocked: Bool, width: CGFloat) -> some View {
        VStack(spacing: 10) {
            GuardianIdCardView(
                edition: edition,
                serialText: serialText,
                holderLabel: holderLabel,
                isLocked: !isUnlocked,
                cardWidth: width
            )

            Text("移动鼠标倾斜卡面，预览卡面光效与像素小 C")
                .font(ShieldType.caption2Medium)
                .foregroundColor(palette.subtleLabelColor)
        }
    }

    private func detailsBlock(
        edition: GuardianRankEdition,
        isCurrent: Bool,
        isUnlocked: Bool,
        deficit: Int,
        surfaceAccent: Color
    ) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 8) {
                Text("LV.\(edition.level) \(edition.title)")
                    .font(ShieldType.title2)
                    .foregroundColor(palette.inkPrimary)
                if isCurrent {
                    ShieldChip(text: "当前持有", tone: .good, palette: palette)
                } else if isUnlocked {
                    ShieldChip(text: "已解锁", tone: .neutral, palette: palette)
                } else {
                    ShieldChip(text: "未解锁", icon: "lock.fill", tone: .neutral, palette: palette)
                }
            }

            VStack(alignment: .leading, spacing: 6) {
                infoLine(label: "限定卡面", value: edition.editionName)
                infoLine(label: "小 C 装扮", value: edition.gearDescription)
                infoLine(
                    label: "解锁条件",
                    value: edition.minPower == 0 ? "部署完成即刻拥有" : "近 30 天守护战力达到 \(edition.minPower)"
                )
            }

            if !isUnlocked {
                let frac = min(1.0, Double(snapshot.tier.power) / Double(max(1, edition.minPower)))
                VStack(alignment: .leading, spacing: 5) {
                    HStack {
                        Text("晋升进度")
                            .font(ShieldType.caption2Medium)
                            .foregroundColor(palette.subtleLabelColor)
                        Spacer()
                        Text("还差 \(deficit) 战力")
                            .font(ShieldType.caption2Semibold)
                            .foregroundColor(surfaceAccent)
                            .monospacedDigit()
                    }
                    ShieldMeterBar(value: max(0.05, frac), tint: surfaceAccent, palette: palette, height: 6)
                }
                .padding(11)
                .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(palette.recessedTray))
            } else {
                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 7) {
                    rulePill(title: "自动断流", pts: "+15")
                    rulePill(title: "拦截泄露", pts: "+1")
                    rulePill(title: "拦截遥测", pts: "+1")
                    rulePill(title: "同区换节点", pts: "+20")
                    rulePill(title: "自动巡检", pts: "+10")
                    rulePill(title: "活跃守夜日", pts: "+12")
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func infoLine(label: String, value: String) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Text(label)
                .font(ShieldType.captionMedium)
                .foregroundColor(palette.subtleLabelColor)
                .frame(width: 56, alignment: .leading)
            Text(value)
                .font(ShieldType.body2Medium)
                .foregroundColor(palette.inkPrimary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func rulePill(title: String, pts: String) -> some View {
        HStack {
            Text(title)
                .font(ShieldType.caption2Medium)
                .foregroundColor(palette.labelColor)
            Spacer(minLength: 4)
            Text(pts)
                .font(ShieldType.monoCaption)
                .foregroundColor(palette.safeGreen)
        }
        .padding(.horizontal, 10)
        .frame(height: 30)
        .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(palette.recessedTray))
    }
}

private struct PromotionEditionThumb: View {
    let edition: GuardianRankEdition
    let unlocked: Bool
    let isCurrent: Bool
    let isSelected: Bool
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        let finish = GuardianCardFinish.forLevel(edition.level)
        let labelColor: Color = finish.isLightFace ? Color(red: 0.14, green: 0.15, blue: 0.17) : .white

        return Button(action: action) {
            VStack(alignment: .leading, spacing: 6) {
                ZStack {
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .fill(LinearGradient(colors: finish.bgGradient, startPoint: .topLeading, endPoint: .bottomTrailing))
                    GuardianCardArtworkLayer(level: edition.level)
                        .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
                        .allowsHitTesting(false)
                    RoundedRectangle(cornerRadius: 9, style: .continuous)
                        .strokeBorder(finish.rimAccent.opacity(isSelected ? 0.85 : 0.35), lineWidth: isSelected ? 1.2 : 0.7)

                    VStack(spacing: 2) {
                        HStack {
                            Text("LV.\(edition.level)")
                                .font(.system(size: 10, weight: .heavy, design: .monospaced))
                                .foregroundColor(finish.isLightFace ? labelColor : finish.foilPrimary)
                            Spacer()
                            if isCurrent {
                                Circle().fill(palette.safeGreen).frame(width: 6, height: 6)
                            } else if !unlocked {
                                Image(systemName: "lock.fill")
                                    .font(.system(size: 10, weight: .semibold))
                                    .foregroundColor(labelColor.opacity(0.45))
                            }
                        }
                        Spacer(minLength: 0)
                        ClawdPixelMascot(level: edition.level, pixelSize: 1.55, showShadow: false)
                            .opacity(unlocked ? 1.0 : 0.72)
                    }
                    .padding(7)
                }
                .frame(height: 58)

                Text(edition.title)
                    .font(ShieldType.caption2Semibold)
                    .foregroundColor(isSelected ? palette.inkPrimary : palette.labelColor)
                    .lineLimit(1)
            }
            .padding(6)
            .frame(maxWidth: .infinity)
            .background(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .fill(isSelected ? palette.recessedTray : (hover.value ? palette.recessedTray.opacity(0.55) : Color.clear))
            )
            .overlay(
                RoundedRectangle(cornerRadius: 12, style: .continuous)
                    .strokeBorder(isSelected ? palette.borderHover : Color.clear, lineWidth: 0.9)
            )
            .contentShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }
}
