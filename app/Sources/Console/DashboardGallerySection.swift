import SwiftUI

struct DashboardGallerySection: View {
    @ObservedObject var store: ShieldEventsStore
    @ObservedObject var serialStore = GuardianSerialStore.shared
    @ObservedObject private var wardrobe = GuardianCardWardrobe.shared
    let holderLabel: String
    let wide: Bool
    var spacious: Bool = true
    var isModalBlocked: Bool = false
    let palette: ShieldPalette

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @StateObject private var selectedLevel = LocalState<Int?>(nil)
    @StateObject private var isFlipped = LocalState(false)
    @StateObject private var flipBtnHover = LocalState(false)
    @StateObject private var soundHover = LocalState(false)
    @StateObject private var keyMonitor = GalleryArrowKeyMonitor()

    private static let powerRules = "积分（近 30 天）：自动断流 +15 · 切换节点 +20 · 有记录的每一天 +12 · 巡检通过 +10 · 每次拦截 +1"

    private var snapshot: GuardianBoardSnapshot { store.boardSnapshot }
    private var tier: GuardianTier
    { snapshot.tier }

    private var activeLevel: Int {
        selectedLevel.value ?? wardrobe.displayEdition(for: tier).level
    }

    private var edition: GuardianRankEdition {
        GuardianRankEdition.all.first(where: { $0.level == activeLevel }) ?? tier.edition
    }

    private var finish: GuardianCardFinish { GuardianCardFinish.forLevel(edition.level) }

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            obsidianExhibitionVault
            threeRealmGalleryShelf
            GuardianAchievementWallCard(
                achievements: snapshot.achievements,
                unlockedCount: snapshot.unlockedCount,
                palette: palette
            )
        }
        .onAppear {
            if !store.hasLoaded { store.refreshTimeline() }
            keyMonitor.isBlocked = isModalBlocked
            keyMonitor.start(
                onStep: { delta in
                    let next = (activeLevel + (delta < 0 ? 7 : 9)) % 9 + 1
                    selectCard(next)
                },
                onFlip: {
                    ShieldSoundEngine.shared.play(.softTap)
                    isFlipped.value.toggle()
                }
            )
        }
        .onChange(of: isModalBlocked) { blocked in
            keyMonitor.isBlocked = blocked
        }
        .onDisappear {
            keyMonitor.stop()
            ShieldSoundEngine.shared.stopCardSound()
        }
    }

    private func selectCard(_ level: Int) {
        if isFlipped.value {
            var tx = Transaction()
            tx.disablesAnimations = true
            withTransaction(tx) { isFlipped.value = false }
        }
        let item = GuardianRankEdition.all[max(0, min(8, level - 1))]
        ShieldSoundEngine.shared.playCardSignature(level: level, unlocked: tier.power >= item.minPower)
        withAnimation(reduceMotion ? nil : ShieldMotion.decelEase) {
            selectedLevel.value = level
        }
    }

    // MARK: - Obsidian Spotlight Exhibition Vault

    private var obsidianExhibitionVault: some View {
        let unlocked = tier.power >= edition.minPower
        let wearing = unlocked && wardrobe.isWearing(edition.level, tier: tier)
        let cardW: CGFloat = wide ? (spacious ? 388 : 332) : 336
        let hPad: CGFloat = wide ? (spacious ? 30 : 22) : 20
        let vPad: CGFloat = wide ? (spacious ? 28 : 22) : 20
        let colGap: CGFloat = spacious ? 30 : 22

        return ZStack {
            // Deep obsidian velvet exhibition cabinet (stays obsidian even in light mode for gallery contrast)
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [
                            Color(red: 0.055, green: 0.062, blue: 0.082),
                            Color(red: 0.082, green: 0.092, blue: 0.120),
                            Color(red: 0.047, green: 0.052, blue: 0.068)
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )

            // Dynamic dual-color ambient aura derived from the active artwork finish
            GeometryReader { geo in
                ZStack {
                    RadialGradient(
                        colors: [finish.foilPrimary.opacity(0.28), finish.foilPrimary.opacity(0.06), .clear],
                        center: UnitPoint(x: 0.28, y: 0.45),
                        startRadius: 12,
                        endRadius: max(220, geo.size.width * 0.44)
                    )
                    RadialGradient(
                        colors: [finish.rimAccent.opacity(0.20), finish.foilSecondary.opacity(0.05), .clear],
                        center: UnitPoint(x: 0.72, y: 0.18),
                        startRadius: 8,
                        endRadius: max(200, geo.size.width * 0.40)
                    )
                    // Overhead gallery spotlight cone
                    LinearGradient(
                        colors: [Color.white.opacity(0.09), Color.white.opacity(0.015), .clear],
                        startPoint: .top,
                        endPoint: UnitPoint(x: 0.5, y: 0.52)
                    )
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
            .animation(reduceMotion ? nil : .easeInOut(duration: 0.45), value: edition.level)
            .allowsHitTesting(false)

            Group {
                if wide {
                    HStack(alignment: .center, spacing: colGap) {
                        cardPedestal(cardW: cardW, unlocked: unlocked)
                        obsidianPlaque(unlocked: unlocked, wearing: wearing)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                } else {
                    VStack(alignment: .leading, spacing: 24) {
                        cardPedestal(cardW: cardW, unlocked: unlocked)
                            .frame(maxWidth: .infinity, alignment: .center)
                        obsidianPlaque(unlocked: unlocked, wearing: wearing)
                    }
                }
            }
            .padding(.horizontal, hPad)
            .padding(.vertical, vPad)
        }
        .overlay(
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .strokeBorder(
                    LinearGradient(
                        colors: [
                            Color.white.opacity(0.20),
                            finish.rimAccent.opacity(0.32),
                            Color.white.opacity(0.07)
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    ),
                    lineWidth: 1.0
                )
        )
        .shadow(color: Color.black.opacity(palette.isDark ? 0.46 : 0.18), radius: 22, y: 9)
    }

    private func cardPedestal(cardW: CGFloat, unlocked: Bool) -> some View {
        ZStack(alignment: .bottom) {
            // Subtle pedestal reflection glow beneath the hovering card
            Ellipse()
                .fill(
                    RadialGradient(
                        colors: [finish.foilPrimary.opacity(0.32), finish.rimAccent.opacity(0.10), .clear],
                        center: .center,
                        startRadius: 4,
                        endRadius: cardW * 0.44
                    )
                )
                .frame(width: cardW * 0.86, height: 22)
                .blur(radius: 10)
                .offset(y: 16)
                .allowsHitTesting(false)

            GuardianFlipCard3D(
                edition: edition,
                serialText: serialStore.formattedSerial,
                holderLabel: holderLabel,
                unlocked: unlocked,
                isFlipped: $isFlipped.value,
                cardWidth: cardW
            )
        }
        .padding(.bottom, 6)
    }

    private func obsidianPlaque(unlocked: Bool, wearing: Bool) -> some View {
        let ivoryInk = Color(red: 0.96, green: 0.96, blue: 0.95)
        let mutedInk = Color.white.opacity(0.66)
        let subtleInk = Color.white.opacity(0.46)

        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Text(edition.realm.name)
                    .font(ShieldType.captionSemibold)
                    .foregroundColor(finish.rimAccent)
                Text("/")
                    .font(ShieldType.captionRegular)
                    .foregroundColor(subtleInk)
                Text("\(edition.lightName) · \(edition.soundName)")
                    .font(ShieldType.captionMedium)
                    .foregroundColor(mutedInk)
                Spacer(minLength: 6)
                obsidianStatusPill(unlocked: unlocked, wearing: wearing, isCurrentLevel: tier.level == edition.level)
            }

            HStack(alignment: .center, spacing: 12) {
                Text(edition.title)
                    .font(.custom("Songti SC", size: 32).weight(.heavy))
                    .tracking(2.5)
                    .foregroundColor(ivoryInk)
                    .lineLimit(1)
                    .fixedSize()

                Button {
                    ShieldSoundEngine.shared.playCardSignature(level: edition.level, unlocked: unlocked)
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: "speaker.wave.2.fill")
                            .font(.system(size: 11, weight: .semibold))
                        Text("试听\(edition.soundName)")
                            .font(.system(size: 11.5, weight: .medium))
                    }
                    .foregroundColor(soundHover.value ? ivoryInk : mutedInk)
                    .padding(.horizontal, 10)
                    .frame(height: 26)
                    .background(Capsule().fill(Color.white.opacity(soundHover.value ? 0.16 : 0.09)))
                    .overlay(Capsule().strokeBorder(Color.white.opacity(0.14), lineWidth: 0.7))
                    .contentShape(Capsule())
                }
                .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
                .onHover { h in withAnimation(ShieldMotion.hoverEase) { soundHover.value = h } }
                .help("试听本景声景 · \(edition.soundName)")
            }
            .padding(.top, 10)

            VStack(alignment: .leading, spacing: 5) {
                ForEach(edition.inscription.components(separatedBy: "，"), id: \.self) { line in
                    Text(line).tracking(3.5)
                }
            }
            .font(.custom("Songti SC", size: 20).weight(.medium))
            .foregroundColor(Color.white.opacity(0.84))
            .padding(.top, 12)

            Rectangle()
                .fill(Color.white.opacity(0.10))
                .frame(height: 1)
                .padding(.vertical, 16)

            if unlocked {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 10) {
                        unlockedActionControls(wearing: wearing, mutedInk: mutedInk)
                        Spacer(minLength: 0)
                    }
                    VStack(alignment: .leading, spacing: 8) {
                        HStack(spacing: 10) {
                            unlockedPrimaryControl(wearing: wearing, mutedInk: mutedInk)
                            obsidianFlipButton
                        }
                        if !wardrobe.followsLevel {
                            followLevelButton(mutedInk: mutedInk)
                        }
                    }
                }
            } else {
                VStack(alignment: .leading, spacing: 10) {
                    let frac = min(1.0, Double(tier.power) / Double(max(1, edition.minPower)))
                    HStack {
                        Text("近 30 天积分达 \(formatInt(edition.minPower)) 分解锁")
                            .font(ShieldType.captionMedium)
                            .foregroundColor(mutedInk)
                        Spacer()
                        Text("还差 \(formatInt(max(0, edition.minPower - tier.power))) 分")
                            .font(ShieldType.captionSemibold)
                            .foregroundColor(finish.rimAccent)
                            .monospacedDigit()
                    }
                    GeometryReader { g in
                        ZStack(alignment: .leading) {
                            Capsule().fill(Color.white.opacity(0.12))
                            Capsule()
                                .fill(LinearGradient(colors: [finish.foilPrimary, finish.rimAccent], startPoint: .leading, endPoint: .trailing))
                                .frame(width: min(g.size.width, max(6, g.size.width * CGFloat(frac))))
                        }
                    }
                    .frame(height: 5.5)

                    HStack {
                        obsidianFlipButton
                        Spacer()
                    }
                }
            }

            Text("当前第 \(tier.level) 级 · \(tier.title) · 近 30 天积分 \(formatInt(tier.power))")
                .font(ShieldType.caption2Medium)
                .foregroundColor(subtleInk)
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.84)
                .help("只换卡面，等级与积分不变。\n" + Self.powerRules)
                .padding(.top, 14)
        }
    }

    @ViewBuilder
    private func unlockedActionControls(wearing: Bool, mutedInk: Color) -> some View {
        unlockedPrimaryControl(wearing: wearing, mutedInk: mutedInk)
        obsidianFlipButton
        if !wardrobe.followsLevel {
            followLevelButton(mutedInk: mutedInk)
        }
    }

    @ViewBuilder
    private func unlockedPrimaryControl(wearing: Bool, mutedInk: Color) -> some View {
        if wearing && wardrobe.followsLevel {
            HStack(spacing: 6) {
                Image(systemName: "sparkles")
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundColor(finish.rimAccent)
                Text("当前自动跟随最高等级")
                    .font(ShieldType.captionMedium)
                    .foregroundColor(mutedInk)
                    .lineLimit(1)
            }
            .padding(.horizontal, 12)
            .frame(height: 34)
            .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Color.white.opacity(0.07)))
            .fixedSize(horizontal: true, vertical: false)
        } else if !wearing {
            Button {
                ShieldSoundEngine.shared.play(.equipChime)
                withAnimation(ShieldMotion.snappySpring) { wardrobe.equip(edition.level, tier: tier) }
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "sparkles")
                        .font(.system(size: 12, weight: .semibold))
                    Text("佩戴此卡面")
                        .font(.system(size: 13, weight: .semibold))
                }
                .foregroundColor(Color(red: 0.08, green: 0.09, blue: 0.11))
                .padding(.horizontal, 16)
                .frame(height: 34)
                .background(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .fill(LinearGradient(colors: [Color(red: 0.97, green: 0.96, blue: 0.94), Color(red: 0.88, green: 0.87, blue: 0.84)], startPoint: .top, endPoint: .bottom))
                )
                .contentShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
            }
            .buttonStyle(ShieldTonalPressStyle())
            .fixedSize(horizontal: true, vertical: false)
        }
    }

    private func followLevelButton(mutedInk: Color) -> some View {
        Button {
            withAnimation(ShieldMotion.snappySpring) { wardrobe.equip(nil, tier: tier) }
        } label: {
            Text("跟随等级")
                .font(ShieldType.captionSemibold)
                .foregroundColor(mutedInk)
                .padding(.horizontal, 10)
                .frame(height: 34)
                .contentShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        }
        .buttonStyle(.plain)
        .fixedSize(horizontal: true, vertical: false)
        .help("以后晋升时自动换上最新卡面")
    }

    private var obsidianFlipButton: some View {
        Button {
            ShieldSoundEngine.shared.play(.softTap)
            isFlipped.value.toggle()
        } label: {
            HStack(spacing: 5.5) {
                Image(systemName: "arrow.triangle.2.circlepath")
                    .font(.system(size: 11.5, weight: .semibold))
                Text(isFlipped.value ? "查看正面" : "翻转卡背")
                    .font(ShieldType.captionSemibold)
            }
            .foregroundColor(.white.opacity(flipBtnHover.value ? 0.96 : 0.84))
            .padding(.horizontal, 12)
            .frame(height: 34)
            .background(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .fill(Color.white.opacity(flipBtnHover.value ? 0.16 : 0.10))
            )
            .overlay(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .strokeBorder(Color.white.opacity(flipBtnHover.value ? 0.28 : 0.15), lineWidth: 0.8)
            )
            .contentShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle(pressedBrightness: -0.02))
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { flipBtnHover.value = h } }
    }

    private func obsidianStatusPill(unlocked: Bool, wearing: Bool, isCurrentLevel: Bool) -> some View {
        let (text, icon, fg, bg): (String, String?, Color, Color) = {
            if wearing {
                return ("佩戴中", "checkmark", Color(red: 0.26, green: 0.86, blue: 0.63), Color(red: 0.26, green: 0.86, blue: 0.63).opacity(0.16))
            }
            if !unlocked {
                return ("未解锁", "lock.fill", Color.white.opacity(0.62), Color.white.opacity(0.09))
            }
            if isCurrentLevel {
                return ("当前等级", nil, finish.rimAccent, finish.rimAccent.opacity(0.16))
            }
            return ("已解锁", nil, Color.white.opacity(0.80), Color.white.opacity(0.11))
        }()
        return HStack(spacing: 4) {
            if let icon {
                Image(systemName: icon).font(.system(size: 10, weight: .bold))
            }
            Text(text).font(ShieldType.caption2Semibold)
        }
        .foregroundColor(fg)
        .padding(.horizontal, 9)
        .frame(height: 22)
        .background(Capsule().fill(bg))
        .overlay(Capsule().strokeBorder(fg.opacity(0.28), lineWidth: 0.7))
        .fixedSize()
    }

    private func formatInt(_ v: Int) -> String {
        Self.numFormatter.string(from: NSNumber(value: v)) ?? "\(v)"
    }

    private static let numFormatter: NumberFormatter = {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        return f
    }()

    // MARK: - Three-Realm Gallery Shelf

    private var threeRealmGalleryShelf: some View {
        let owned = GuardianRankEdition.all.filter { tier.power >= $0.minPower }.count
        let realmGroups: [(title: String, motto: String, items: [GuardianRankEdition])] = [
            ("卷一 · 人间", "一灯一雨，守此方寸", Array(GuardianRankEdition.all[0..<3])),
            ("卷二 · 山水", "晴川星野，万壑松风", Array(GuardianRankEdition.all[3..<6])),
            ("卷三 · 云霄", "虎啸深山，龙行九霄", Array(GuardianRankEdition.all[6..<9]))
        ]
        let cols = Array(repeating: GridItem(.flexible(), spacing: 12), count: wide ? 3 : 1)

        return VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text("三卷九景")
                    .font(ShieldType.headline)
                    .foregroundColor(palette.inkPrimary)
                Text("已收集 \(owned) / \(GuardianRankEdition.all.count)")
                    .font(ShieldType.monoCaption)
                    .foregroundColor(palette.subtleLabelColor)
                Spacer()
                if let rem = tier.remaining, let next = tier.nextTitle {
                    Text("再得 \(formatInt(rem)) 分解锁「\(next)」")
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                        .monospacedDigit()
                } else {
                    Text("九景已全数集齐")
                        .font(ShieldType.captionMedium)
                        .foregroundColor(palette.safeGreen)
                }
            }

            LazyVGrid(columns: cols, spacing: 12) {
                ForEach(realmGroups, id: \.title) { group in
                    ShieldCard(palette: palette, padding: 14, radius: 16) {
                        VStack(alignment: .leading, spacing: 10) {
                            HStack(alignment: .firstTextBaseline) {
                                Text(group.title)
                                    .font(ShieldType.body2Semibold)
                                    .foregroundColor(palette.inkPrimary)
                                Spacer(minLength: 4)
                                Text(group.motto)
                                    .font(ShieldType.caption2Medium)
                                    .foregroundColor(palette.subtleLabelColor)
                                    .lineLimit(1)
                            }

                            HStack(spacing: 8) {
                                ForEach(group.items) { item in
                                    let itemUnlocked = tier.power >= item.minPower
                                    GalleryRealmThumb(
                                        edition: item,
                                        unlocked: itemUnlocked,
                                        isWearing: itemUnlocked && wardrobe.isWearing(item.level, tier: tier),
                                        isSelected: activeLevel == item.level,
                                        palette: palette
                                    ) {
                                        selectCard(item.level)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private struct GalleryRealmThumb: View {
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
            VStack(spacing: 6) {
                ZStack {
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(LinearGradient(colors: finish.bgGradient, startPoint: .topLeading, endPoint: .bottomTrailing))
                    GuardianCardArtworkLayer(level: edition.level, tier: .thumbnail)
                        .saturation(unlocked ? 1.0 : 0.25)
                        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                    if !unlocked {
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .fill(Color.black.opacity(0.32))
                    }
                }
                .aspectRatio(1.6, contentMode: .fit)
                .overlay(alignment: .topLeading) {
                    if isWearing {
                        Image(systemName: "checkmark.circle.fill")
                            .font(.system(size: 13, weight: .bold))
                            .foregroundStyle(.white, palette.safeGreen)
                            .padding(4)
                    } else if !unlocked {
                        Image(systemName: "lock.fill")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundColor(.white.opacity(0.90))
                            .padding(5)
                    }
                }
                .overlay(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .strokeBorder(
                            isSelected ? finish.rimAccent : (hover.value ? palette.borderHover : palette.cardBorder),
                            lineWidth: isSelected ? 2.0 : 0.7
                        )
                )
                .shadow(color: isSelected ? finish.foilPrimary.opacity(0.35) : .clear, radius: 6, y: 2)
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
        .help(unlocked ? "\(edition.title) · \(edition.lightName)" : "\(edition.title) · 积分 \(edition.minPower) 解锁")
    }
}

@MainActor
private final class GalleryArrowKeyMonitor: ObservableObject {
    private var token: Any?
    private var onStep: ((Int) -> Void)?
    private var onFlip: (() -> Void)?
    var isBlocked = false

    func start(onStep: @escaping (Int) -> Void, onFlip: @escaping () -> Void) {
        self.onStep = onStep
        self.onFlip = onFlip
        guard token == nil, !ShieldSnapshot.isRendering else { return }
        token = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, !self.isBlocked else { return event }
            guard let win = event.window, win is ShieldDashboardWindow, win.isKeyWindow else { return event }
            let mods = event.modifierFlags.intersection([.command, .option, .control, .shift])
            guard mods.isEmpty else { return event }
            if let responder = win.firstResponder,
               responder is NSTextView || responder is NSTextField {
                return event
            }
            if event.keyCode == 123 || event.keyCode == 124 {
                let step = event.keyCode == 123 ? -1 : 1
                Task { @MainActor [weak self] in
                    self?.onStep?(step)
                }
                return nil
            }
            if event.keyCode == 49 {
                if let responder = win.firstResponder, responder is NSControl {
                    return event
                }
                Task { @MainActor [weak self] in
                    self?.onFlip?()
                }
                return nil
            }
            return event
        }
    }

    func stop() {
        onStep = nil
        onFlip = nil
        if let token {
            NSEvent.removeMonitor(token)
            self.token = nil
        }
    }

    deinit {
        if let token {
            NSEvent.removeMonitor(token)
        }
    }
}
