import SwiftUI

// MARK: - Start page: brand · search · favourites · live protection status

struct AegisStartPage: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette
    @StateObject private var query = AegisLocal("")
    @FocusState private var searchFocused: Bool

    private struct Favorite: Identifiable {
        let id: String
        let title: String
        let url: String
        let symbol: String
    }

    private let favorites: [Favorite] = [
        Favorite(id: "claude", title: "Claude", url: "https://claude.ai/", symbol: "sparkle"),
        Favorite(id: "console", title: "Console", url: "https://console.anthropic.com/", symbol: "terminal"),
        Favorite(id: "docs", title: "文档", url: "https://docs.claude.com/", symbol: "book"),
        Favorite(id: "status", title: "服务状态", url: "https://status.claude.com/", symbol: "waveform.path.ecg"),
        Favorite(id: "google", title: "Google", url: "https://www.google.com/", symbol: "magnifyingglass")
    ]

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                Spacer(minLength: 64)
                AegisEmblem(size: 68)
                Text("Aegis")
                    .font(.system(size: 34, weight: .semibold, design: .rounded))
                    .foregroundColor(palette.inkPrimary)
                    .padding(.top, 16)
                Text("纯净 · 隔离 · 专属身份")
                    .font(.system(size: 13.5))
                    .foregroundColor(palette.labelColor)
                    .padding(.top, 6)
                searchField
                    .padding(.top, 30)
                favoritesRow
                    .padding(.top, 26)
                AegisProtectionCard(guardian: guardian, palette: palette)
                    .padding(.top, 34)
                Spacer(minLength: 48)
            }
            .frame(maxWidth: .infinity)
            .padding(.horizontal, 32)
        }
        .background(palette.canvasBg)
    }

    private var searchField: some View {
        HStack(spacing: 10) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 14, weight: .medium))
                .foregroundColor(palette.subtleLabelColor)
            TextField("搜索 Google 或输入网址", text: $query.value)
                .textFieldStyle(.plain)
                .font(.system(size: 15))
                .foregroundColor(palette.inkPrimary)
                .focused($searchFocused)
                .disableAutocorrection(true)
                .onSubmit {
                    model.navigate(query.value)
                    query.value = ""
                }
        }
        .padding(.horizontal, 18)
        .frame(width: 560, height: 48)
        .background(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .fill(palette.cardSurface)
                .shadow(color: palette.cardShadow, radius: searchFocused ? 10 : 6, y: 2)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(searchFocused ? palette.safeGreen.opacity(0.5) : palette.cardBorder, lineWidth: searchFocused ? 1.2 : 0.8)
        )
        .animation(.easeOut(duration: 0.15), value: searchFocused)
    }

    private var favoritesRow: some View {
        HStack(spacing: 14) {
            ForEach(favorites) { fav in
                Button(action: {
                    if let url = URL(string: fav.url) { model.selected?.load(url) }
                }) {
                    VStack(spacing: 8) {
                        ZStack {
                            RoundedRectangle(cornerRadius: 13, style: .continuous)
                                .fill(palette.cardSurface)
                                .shadow(color: palette.cardShadow, radius: 4, y: 1.5)
                            RoundedRectangle(cornerRadius: 13, style: .continuous)
                                .strokeBorder(palette.cardBorder, lineWidth: 0.75)
                            Image(systemName: fav.symbol)
                                .font(.system(size: 18, weight: .medium))
                                .foregroundColor(fav.id == "claude" ? Color(red: 0.85, green: 0.46, blue: 0.33) : palette.titaniumAccent)
                        }
                        .frame(width: 56, height: 56)
                        Text(fav.title)
                            .font(.system(size: 12))
                            .foregroundColor(palette.labelColor)
                    }
                    .frame(width: 76)
                }
                .buttonStyle(AegisPressStyle())
                .help(fav.url)
            }
        }
    }
}

struct AegisProtectionCard: View {
    @ObservedObject var guardian: AegisGuard
    let palette: ShieldPalette

    var body: some View {
        let tint: Color = guardian.isReady ? palette.safeGreen : (guardian.phase == .verifying || guardian.phase == .preparing ? palette.titaniumAccent : palette.warnAmber)
        let tz = guardian.identity?.timezone ?? "—"
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 10) {
                ZStack {
                    Circle().fill(tint.opacity(0.13)).frame(width: 30, height: 30)
                    Image(systemName: guardian.isReady ? "checkmark.shield.fill" : "shield.lefthalf.filled")
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(tint)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(guardian.statusTitle)
                        .font(.system(size: 13.5, weight: .semibold))
                        .foregroundColor(palette.inkPrimary)
                    Text(guardian.statusDetail)
                        .font(.system(size: 12))
                        .foregroundColor(palette.labelColor)
                        .lineLimit(2)
                }
                Spacer(minLength: 0)
            }
            HStack(spacing: 8) {
                chip("clock", tz.replacingOccurrences(of: "_", with: " "))
                chip("character.bubble", "English (US)")
                chip("antenna.radiowaves.left.and.right.slash", "WebRTC 已屏蔽")
                chip("lock.square.stack", "独立存储")
            }
        }
        .padding(18)
        .frame(width: 560, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(palette.cardSurface)
                .shadow(color: palette.cardShadow, radius: 7, y: 2)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(palette.cardSpecularBorder, lineWidth: 0.85)
        )
    }

    private func chip(_ icon: String, _ text: String) -> some View {
        HStack(spacing: 5) {
            Image(systemName: icon).font(.system(size: 10.5, weight: .semibold))
            Text(text).font(.system(size: 11.5, weight: .medium)).lineLimit(1)
        }
        .foregroundColor(palette.labelColor)
        .padding(.horizontal, 9)
        .frame(height: 24)
        .background(Capsule().fill(palette.recessedTray))
    }
}
