import SwiftUI

struct GuardianPromotionSheet: View {
    let snapshot: GuardianBoardSnapshot
    let serialText: String
    let holderLabel: String
    let initialLevel: Int
    let palette: ShieldPalette
    let onClose: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ObservedObject private var wardrobe = GuardianCardWardrobe.shared
    @StateObject private var reversed = LocalState(false)
    @StateObject private var selectedLevel: LocalState<Int>
    @StateObject private var presented = LocalState(ShieldSnapshot.isRendering)
    @StateObject private var isDismissing = LocalState(false)
    private let tier: GuardianTier

    private static let cardWidth: CGFloat = 372
    private static var detailHeight: CGFloat { round(cardWidth * 0.625) }

    init(
        snapshot: GuardianBoardSnapshot,
        serialText: String,
        holderLabel: String,
        initialLevel: Int,
        palette: ShieldPalette,
        onClose: @escaping () -> Void
    ) {
        self.snapshot = snapshot
        self.tier = snapshot.tier
        self.serialText = serialText
        self.holderLabel = holderLabel
        self.initialLevel = initialLevel
        self.palette = palette
        self.onClose = onClose
        _selectedLevel = StateObject(wrappedValue: LocalState(initialLevel))
    }

    private var selectedEdition: GuardianRankEdition {
        GuardianRankEdition.all.first(where: { $0.level == selectedLevel.value }) ?? tier.edition
    }

    private func dismissAnimated() {
        guard !isDismissing.value else { return }
        isDismissing.value = true
        ShieldSoundEngine.shared.stopCardSound()
        ShieldSoundEngine.shared.play(.sheetClose)
        presented.value = false
        if reduceMotion || ShieldSnapshot.isRendering {
            onClose()
            return
        }
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 195_000_000)
            onClose()
        }
    }

    var body: some View {
        GeometryReader { geo in
            let modalW = min(860, max(540, geo.size.width - 48))
            let wide = modalW >= 788
            ZStack {
                Button(action: dismissAnimated) {
                    ShieldModalBackdropScrim(palette: palette)
                }
                .buttonStyle(.plain)
                .opacity(presented.value ? 1 : 0)
                .animation(presented.value ? .easeOut(duration: 0.24) : .easeIn(duration: 0.18), value: presented.value)

                Group {
                    if ShieldSnapshot.isRendering {
                        sheet(wide: wide).frame(width: modalW)
                    } else {
                        ScrollView(.vertical, showsIndicators: false) {
                            sheet(wide: wide)
                        }
                        .frame(width: modalW)
                        .frame(maxHeight: max(360, geo.size.height - 40))
                    }
                }
                .opacity(presented.value ? 1 : 0)
                .scaleEffect(presented.value || reduceMotion ? 1.0 : (isDismissing.value ? 0.968 : 0.952))
                .offset(y: presented.value || reduceMotion ? 0 : (isDismissing.value ? 6 : 12))
                .animation(
                    presented.value
                        ? .timingCurve(0.16, 1.0, 0.30, 1.0, duration: 0.30)
                        : .easeIn(duration: 0.18),
                    value: presented.value
                )
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
        .onAppear {
            guard !ShieldSnapshot.isRendering, !presented.value else { return }
            ShieldSoundEngine.shared.play(.sheetOpen)
            presented.value = true
        }
        .focusable()
        .onMoveCommand { direction in
            guard direction == .left || direction == .right else { return }
            select((selectedLevel.value + (direction == .left ? 7 : 9)) % 9 + 1)
        }
        .onDisappear {
            ShieldSoundEngine.shared.stopCardSound()
        }
    }

    private func select(_ level: Int) {
        reversed.value = false
        let item = GuardianRankEdition.all[level - 1]
        ShieldSoundEngine.shared.playCardSignature(level: level, unlocked: tier.power >= item.minPower)
        withAnimation(reduceMotion ? nil : ShieldMotion.hoverEase) { selectedLevel.value = level }
    }

    private func sheet(wide: Bool) -> some View {
        let edition = selectedEdition
        return VStack(alignment: .leading, spacing: 22) {
            header

            if wide {
                HStack(alignment: .top, spacing: 28) {
                    preview(edition: edition)
                    detail(edition: edition)
                }
            } else {
                VStack(alignment: .leading, spacing: 20) {
                    preview(edition: edition).frame(maxWidth: .infinity)
                    detail(edition: edition)
                }
            }

            Rectangle().fill(palette.dividerColor).frame(height: 1)
            gallery(wide: wide)
        }
        .padding(28)
        .shieldModalSheetSurface(radius: ShieldRadius.sheet, shadowRadius: 40, shadowY: 18, palette: palette)
    }

    private var header: some View {
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: 3) {
                Text("九景 · 守护卡册")
                    .font(ShieldType.title2)
                    .foregroundColor(palette.inkPrimary)
                Text("第 \(tier.level) 级 · \(tier.title)   /   近 30 天积分 \(tier.power)")
                    .font(ShieldType.captionMedium)
                    .foregroundColor(palette.subtleLabelColor)
                    .monospacedDigit()
            }
            Spacer(minLength: 10)
            ShieldCloseButton(size: 28, palette: palette, action: dismissAnimated)
                .keyboardShortcut(.cancelAction)
        }
    }

    // MARK: Card

    private func preview(edition: GuardianRankEdition) -> some View {
        Button {
            withAnimation(reduceMotion ? nil : ShieldMotion.modalEase) { reversed.value.toggle() }
        } label: {
            ZStack {
                if reversed.value {
                    GuardianCardReverse(edition: edition, unlocked: tier.power >= edition.minPower, serial: serialText)
                } else {
                    GuardianIdCardView(edition: edition, serialText: serialText, holderLabel: holderLabel,
                                       isLocked: tier.power < edition.minPower, cardWidth: Self.cardWidth)
                }
            }
            .id(edition.level)
            .frame(width: Self.cardWidth, height: Self.detailHeight)
            .transition(.opacity)
        }
        .buttonStyle(.plain)
        .help(reversed.value ? "查看正面" : "翻面查看获得时间")
        .accessibilityLabel(reversed.value ? "查看正面" : "翻面查看获得时间")
        .accessibilityValue(reversed.value ? GuardianAcquisitions.label(for: edition, unlocked: tier.power >= edition.minPower) : edition.title)
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.20), value: edition.level)
    }

    // MARK: Detail (fixed height, single-line rows)

    private func detail(edition: GuardianRankEdition) -> some View {
        let unlocked = tier.power >= edition.minPower
        let wearing = unlocked && wardrobe.isWearing(edition.level, tier: tier)
        let accent = GuardianCardFinish.surfaceAccent(forLevel: edition.level, palette: palette)

        return VStack(alignment: .leading, spacing: 0) {
            Text(edition.realm.name + "    /    " + edition.soundName)
                .font(ShieldType.captionSemibold)
                .foregroundColor(accent)
                .frame(height: 16)

            HStack(alignment: .center, spacing: 10) {
                Text(edition.title)
                    .font(.custom("Songti SC", size: 28).weight(.heavy))
                    .foregroundColor(palette.inkPrimary)
                    .lineLimit(1)
                    .fixedSize()
                Button {
                    ShieldSoundEngine.shared.playCardSignature(level: edition.level, unlocked: unlocked)
                } label: {
                    Image(systemName: "speaker.wave.2")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(palette.subtleLabelColor)
                        .frame(width: 24, height: 24)
                        .background(Circle().fill(palette.recessedTray))
                        .contentShape(Circle())
                }
                .buttonStyle(ShieldTonalPressStyle())
                .accessibilityLabel("试听\(edition.soundName)")
                .help("试听 · \(edition.soundName)")
                Spacer(minLength: 0)
                statusChip(unlocked: unlocked, wearing: wearing, isCurrentLevel: tier.level == edition.level)
            }
            .frame(height: 46)

            VStack(alignment: .leading, spacing: 5) {
                ForEach(edition.inscription.components(separatedBy: "，"), id: \.self) { line in
                    Text(line).tracking(3)
                }
            }
            .font(.custom("Songti SC", size: 20).weight(.medium))
            .foregroundColor(palette.labelColor)
            .padding(.top, 6)
            Spacer()
            Button {
                withAnimation(reduceMotion ? nil : ShieldMotion.modalEase) { reversed.value.toggle() }
            } label: {
                Label(reversed.value ? "查看正面" : "查看卡背", systemImage: "arrow.triangle.2.circlepath")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(palette.labelColor)
            }
            .buttonStyle(.plain)
            .padding(.bottom, 12)
            Group {
                if unlocked {
                    wearRow(edition: edition, wearing: wearing)
                } else {
                    progressRow(edition: edition, accent: accent)
                }
            }
            .frame(height: 38)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .frame(height: Self.detailHeight, alignment: .top)
    }

    private func statusChip(unlocked: Bool, wearing: Bool, isCurrentLevel: Bool) -> some View {
        if wearing {
            ShieldChip(text: "佩戴中", icon: "checkmark", tone: .good, palette: palette)
        } else if !unlocked {
            ShieldChip(text: "未解锁", icon: "lock.fill", tone: .neutral, palette: palette)
        } else if isCurrentLevel {
            ShieldChip(text: "当前等级", tone: .neutral, palette: palette)
        } else {
            ShieldChip(text: "已解锁", tone: .neutral, palette: palette)
        }
    }

    private static let powerRules = "积分（近 30 天）：自动断流 +15 · 切换节点 +20 · 有记录的每一天 +12 · 巡检通过 +10 · 每次拦截 +1"

    private func wearRow(edition: GuardianRankEdition, wearing: Bool) -> some View {
        HStack(spacing: 10) {
            if wearing && wardrobe.followsLevel {
                Text("自动跟随等级").font(ShieldType.captionMedium).foregroundColor(palette.labelColor)
            } else if !wearing {
                ShieldPrimaryButton(title: "佩戴此卡面", icon: "sparkles", palette: palette) {
                    ShieldSoundEngine.shared.play(.equipChime)
                    withAnimation(ShieldMotion.snappySpring) { wardrobe.equip(edition.level, tier: tier) }
                }
            }
            if !wardrobe.followsLevel {
                ShieldGhostButton(title: "跟随等级", palette: palette) {
                    withAnimation(ShieldMotion.snappySpring) { wardrobe.equip(nil, tier: tier) }
                }
                .help("以后晋升时自动换上最新卡面")
            }
            Spacer(minLength: 0)
            Image(systemName: "info.circle")
                .font(.system(size: 13, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
                .help("只换卡面，等级与积分不变。\n" + Self.powerRules)
        }
    }

    private func progressRow(edition: GuardianRankEdition, accent: Color) -> some View {
        let frac = min(1.0, Double(tier.power) / Double(max(1, edition.minPower)))
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("积分 \(edition.minPower) 解锁")
                    .font(ShieldType.captionMedium)
                    .foregroundColor(palette.subtleLabelColor)
                Spacer()
                Text("还差 \(max(0, edition.minPower - tier.power))")
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(accent)
                    .monospacedDigit()
            }
            ShieldMeterBar(value: frac, tint: accent, palette: palette, height: 5)
        }
        .help(Self.powerRules)
    }

    // MARK: Gallery

    private func gallery(wide: Bool) -> some View {
        let owned = GuardianRankEdition.all.filter { tier.power >= $0.minPower }.count
        let columns = wide ? 9 : 3
        return VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text("已解锁")
                    .font(ShieldType.body2Semibold)
                    .foregroundColor(palette.inkPrimary)
                Text("\(owned) / \(GuardianRankEdition.all.count)")
                    .font(ShieldType.captionMedium)
                    .foregroundColor(palette.subtleLabelColor)
                    .monospacedDigit()
                Spacer()
            }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: columns), spacing: 10) {
                ForEach(GuardianRankEdition.all) { item in
                    let unlocked = tier.power >= item.minPower
                    PromotionEditionThumb(
                        edition: item,
                        unlocked: unlocked,
                        isWearing: unlocked && wardrobe.isWearing(item.level, tier: tier),
                        isSelected: selectedLevel.value == item.level,
                        palette: palette
                    ) {
                        select(item.level)
                    }
                }
            }
        }
    }
}

private struct PromotionEditionThumb: View {
    let edition: GuardianRankEdition
    let unlocked: Bool
    let isWearing: Bool
    let isSelected: Bool
    let palette: ShieldPalette
    let action: () -> Void

    @StateObject private var hover = LocalState(false)

    var body: some View {
        let finish = GuardianCardFinish.forLevel(edition.level)
        return Button(action: action) {
            VStack(spacing: 7) {
                ZStack {
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(LinearGradient(colors: finish.bgGradient, startPoint: .topLeading, endPoint: .bottomTrailing))
                    GuardianCardArtworkLayer(level: edition.level)
                        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                    if !unlocked {
                        RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Color.black.opacity(0.28))
                    }
                }
                .aspectRatio(1.6, contentMode: .fit)
                .overlay(alignment: .topTrailing) {
                    if isWearing {
                        Image(systemName: "checkmark.circle.fill")
                            .font(.system(size: 13, weight: .bold))
                            .foregroundStyle(.white, palette.safeGreen)
                            .padding(4)
                    }
                    else if !unlocked {
                        Image(systemName: "lock.fill")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundColor(.white.opacity(0.9))
                            .padding(5)
                    }
                }
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .strokeBorder(isSelected ? palette.inkPrimary.opacity(0.85) : palette.cardBorder, lineWidth: isSelected ? 1.6 : 0.6)
                )
                .scaleEffect(hover.value && !isSelected ? 1.03 : 1.0)

                Text(edition.title)
                    .font(ShieldType.caption2Semibold)
                    .foregroundColor(isSelected ? palette.inkPrimary : (unlocked ? palette.labelColor : palette.subtleLabelColor))
                    .lineLimit(1)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .help(unlocked ? edition.title : "\(edition.title) · 积分 \(edition.minPower) 解锁")
    }
}
