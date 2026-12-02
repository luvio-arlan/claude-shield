import SwiftUI

// MARK: - 守护者卡册 Sheet (Pure SwiftUI, mirrors macOS GuardianPromotionSheet.swift)

public struct MobileGuardianGallerySheet: View {
    public let currentRank: MobileGuardianRank
    public let power: Int
    public let serialText: String
    public let guardedDays: UInt64
    public let equippedLevel: Int?
    public let initialLevel: Int
    public let onEquipLevel: (Int?) -> Void

    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme
    @StateObject private var selectedLevelBox: ShieldMobileLocal<Int>

    private var palette: ShieldMobilePalette { ShieldMobilePalette(colorScheme: colorScheme) }

    public init(
        currentRank: MobileGuardianRank,
        power: Int,
        serialText: String,
        guardedDays: UInt64,
        equippedLevel: Int?,
        initialLevel: Int,
        onEquipLevel: @escaping (Int?) -> Void
    ) {
        self.currentRank = currentRank
        self.power = power
        self.serialText = serialText
        self.guardedDays = guardedDays
        self.equippedLevel = equippedLevel
        self.initialLevel = initialLevel
        self.onEquipLevel = onEquipLevel
        _selectedLevelBox = StateObject(wrappedValue: ShieldMobileLocal(max(1, min(9, initialLevel))))
    }

    private var selectedEdition: MobileGuardianRank {
        MobileGuardianRank.all.first(where: { $0.level == selectedLevelBox.value }) ?? currentRank
    }

    private var activeWornLevel: Int {
        if let eq = equippedLevel, eq <= currentRank.level { return eq }
        return currentRank.level
    }

    public var body: some View {
        let edition = selectedEdition
        let unlocked = power >= edition.minPower
        let wearing = unlocked && activeWornLevel == edition.level
        let owned = MobileGuardianRank.all.filter { power >= $0.minPower }.count

        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    VStack(spacing: 8) {
                        MobileGuardianIdCardView(
                            edition: edition,
                            serialText: serialText,
                            holderLabel: "累计守护 \(guardedDays) 天",
                            holderLevel: edition.level,
                            isLocked: !unlocked,
                            interactiveTilt: true
                        )
                        Text("手指在卡面滑动可体验宋韵釉面流光与 3D 视差")
                            .font(.system(size: 11))
                            .foregroundColor(palette.subtleLabelColor)
                    }

                    // Editorial Detail Block
                    VStack(alignment: .leading, spacing: 10) {
                        HStack(alignment: .center) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(edition.realmName)
                                    .font(ShieldMobileType.captionSemibold)
                                    .foregroundColor(palette.claudeCoral)
                                HStack(alignment: .firstTextBaseline, spacing: 8) {
                                    Text(edition.title)
                                        .font(.system(size: 25, weight: .heavy, design: .serif))
                                        .foregroundColor(palette.inkPrimary)
                                    Text("LV.\(edition.level)")
                                        .font(ShieldMobileType.monoCaption)
                                        .foregroundColor(palette.subtleLabelColor)
                                }
                            }
                            Spacer()
                            ShieldChip(
                                text: wearing ? "佩戴中" : (!unlocked ? "未解锁" : (edition.level == currentRank.level ? "当前等级" : "已解锁")),
                                icon: wearing ? "checkmark" : (!unlocked ? "lock.fill" : nil),
                                tone: wearing ? .good : .unknown,
                                palette: palette
                            )
                        }

                        Text("「\(edition.inscription)」 · \(edition.inscriptionSource)")
                            .font(.system(size: 13.5, weight: .medium, design: .serif))
                            .foregroundColor(palette.labelColor)

                        VStack(spacing: 0) {
                            factRow("卡面工艺", edition.editionName)
                            Divider().background(palette.dividerColor)
                            factRow("专属光效", edition.lightName)
                            Divider().background(palette.dividerColor)
                            factRow("小 C 装扮", edition.gearDescription)
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 4)
                        .background(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                                .fill(palette.recessedTray)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: ShieldMobileRadius.subcard, style: .continuous)
                                .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                        )

                        if unlocked {
                            HStack(spacing: 10) {
                                if wearing {
                                    ShieldSecondaryButton(
                                        title: "正在佩戴此卡面",
                                        icon: "checkmark",
                                        tint: palette.safeGreen,
                                        palette: palette,
                                        action: {}
                                    )
                                    .disabled(true)
                                } else {
                                    ShieldPrimaryButton(
                                        title: "佩戴此卡面",
                                        icon: "sparkles",
                                        palette: palette
                                    ) {
                                        onEquipLevel(edition.level)
                                    }
                                }
                                if equippedLevel != nil {
                                    ShieldSecondaryButton(title: "跟随等级", palette: palette) {
                                        onEquipLevel(nil)
                                    }
                                    .frame(width: 104)
                                }
                            }
                        } else {
                            let frac = min(1.0, max(0.04, Double(power) / Double(max(1, edition.minPower))))
                            VStack(alignment: .leading, spacing: 6) {
                                HStack {
                                    Text("守护值 \(edition.minPower) 解锁")
                                        .font(ShieldMobileType.captionSemibold)
                                        .foregroundColor(palette.labelColor)
                                    Spacer()
                                    Text("还差 \(max(0, edition.minPower - power))")
                                        .font(ShieldMobileType.monoCaption)
                                        .foregroundColor(palette.claudeCoral)
                                }
                                ShieldProgressBar(progress: frac, palette: palette)
                            }
                        }
                    }

                    Divider().background(palette.dividerColor)

                    // 3×3 Miniature Gallery
                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            Text("全部九品卡面")
                                .font(ShieldMobileType.headline)
                                .foregroundColor(palette.inkPrimary)
                            Spacer()
                            Text("已解锁 \(owned) / 9")
                                .font(ShieldMobileType.monoCaption)
                                .foregroundColor(palette.subtleLabelColor)
                        }

                        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 10), count: 3), spacing: 12) {
                            ForEach(MobileGuardianRank.all) { item in
                                let itemUnlocked = power >= item.minPower
                                let itemWearing = itemUnlocked && activeWornLevel == item.level
                                galleryThumb(
                                    item: item,
                                    unlocked: itemUnlocked,
                                    wearing: itemWearing,
                                    selected: selectedLevelBox.value == item.level
                                )
                            }
                        }
                    }

                    Text("仅替换卡面装扮，真实守护等级与守护值不变 · 守护一天 +12 · 主动守护 +15 · 拦截遥测 +1/4次")
                        .font(.system(size: 11))
                        .foregroundColor(palette.subtleLabelColor)
                        .lineSpacing(2)
                }
                .padding(.horizontal, 18)
                .padding(.vertical, 14)
            }
            .background(palette.canvasBg.ignoresSafeArea())
            .navigationTitle("守护者卡册")
            #if canImport(UIKit)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("完成") { dismiss() }
                }
            }
        }
    }

    private func factRow(_ label: String, _ value: String) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Text(label)
                .font(ShieldMobileType.captionRegular)
                .foregroundColor(palette.subtleLabelColor)
            Spacer()
            Text(value)
                .font(ShieldMobileType.captionSemibold)
                .foregroundColor(palette.inkPrimary)
                .multilineTextAlignment(.trailing)
        }
        .padding(.vertical, 8)
    }

    private func galleryThumb(
        item: MobileGuardianRank,
        unlocked: Bool,
        wearing: Bool,
        selected: Bool
    ) -> some View {
        let fin = MobileGuardianCardFinish.forLevel(item.level)
        return Button {
            withAnimation(ShieldMobileMotion.easeOut) {
                selectedLevelBox.value = item.level
            }
        } label: {
            VStack(spacing: 5) {
                ZStack {
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(LinearGradient(colors: fin.bgGradient, startPoint: .topLeading, endPoint: .bottomTrailing))
                    MobileGuardianSceneLayer(level: item.level)
                        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                    MobileClawdPixelMascot(level: item.level, pixelSize: 1.8, showShadow: false)
                        .offset(y: 3)
                    if !unlocked {
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(Color.black.opacity(0.30))
                    }
                }
                .aspectRatio(1.6, contentMode: .fit)
                .overlay(alignment: .topTrailing) {
                    if wearing {
                        Image(systemName: "checkmark.circle.fill")
                            .font(.system(size: 13, weight: .bold))
                            .foregroundStyle(.white, palette.safeGreen)
                            .padding(4)
                    } else if !unlocked {
                        Image(systemName: "lock.fill")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundColor(.white.opacity(0.9))
                            .padding(5)
                    }
                }
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .strokeBorder(selected ? palette.inkPrimary : palette.cardBorder, lineWidth: selected ? 1.8 : 0.7)
                )

                Text("\(item.sealGlyph)·\(item.title)")
                    .font(.system(size: 11, weight: selected ? .bold : .medium))
                    .foregroundColor(selected ? palette.inkPrimary : (unlocked ? palette.labelColor : palette.subtleLabelColor))
                    .lineLimit(1)
            }
        }
        .buttonStyle(.plain)
    }
}
