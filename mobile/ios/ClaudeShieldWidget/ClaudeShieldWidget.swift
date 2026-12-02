import SwiftUI
import WidgetKit

struct ShieldWidgetEntry: TimelineEntry {
    let date: Date
    let snapshot: SharedWidgetSnapshot
}

struct ShieldWidgetProvider: TimelineProvider {
    func placeholder(in context: Context) -> ShieldWidgetEntry {
        ShieldWidgetEntry(date: Date(), snapshot: .placeholder)
    }

    func getSnapshot(in context: Context, completion: @escaping (ShieldWidgetEntry) -> Void) {
        completion(ShieldWidgetEntry(date: Date(), snapshot: SharedWidgetSnapshotStore.load()))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<ShieldWidgetEntry>) -> Void) {
        let entry = ShieldWidgetEntry(date: Date(), snapshot: SharedWidgetSnapshotStore.load())
        let nextRefresh = Calendar.current.date(byAdding: .minute, value: 15, to: Date()) ?? Date().addingTimeInterval(900)
        completion(Timeline(entries: [entry], policy: .after(nextRefresh)))
    }
}

struct ShieldWidgetEntryView: View {
    let entry: ShieldWidgetEntry
    @Environment(\.widgetFamily) private var family
    @Environment(\.colorScheme) private var colorScheme

    private var isDark: Bool { colorScheme == .dark }
    private var appGroupAvailable: Bool { SharedWidgetSnapshotStore.isAppGroupSharedAvailable }
    private var level: MobileRiskLevel { entry.snapshot.riskLevel }
    private var toneColor: Color { MobileRiskScale.toneColor(for: level.tone, isDark: isDark) }
    private var bgSurface: Color {
        isDark ? Color(red: 0.118, green: 0.110, blue: 0.102) : Color(red: 0.984, green: 0.976, blue: 0.961)
    }
    private var inkPrimary: Color {
        isDark ? Color(red: 0.965, green: 0.957, blue: 0.945) : Color(red: 0.086, green: 0.078, blue: 0.071)
    }
    private var inkSecondary: Color {
        isDark ? Color(red: 0.690, green: 0.675, blue: 0.655) : Color(red: 0.388, green: 0.369, blue: 0.349)
    }

    var body: some View {
        Group {
            if !appGroupAvailable {
                unsignedFallbackLayout
            } else {
                switch family {
                case .systemMedium:
                    mediumLayout
                default:
                    smallLayout
                }
            }
        }
        .widgetURL(URL(string: "claudeshield-mobile://audit"))
        .containerBackground(bgSurface, for: .widget)
    }

    private var unsignedFallbackLayout: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: "info.circle.fill")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(MobileRiskScale.toneColor(for: .warn, isDark: isDark))
                Text("Claude Shield")
                    .font(.system(size: 13, weight: .bold, design: .rounded))
                    .foregroundColor(inkPrimary)
                Spacer(minLength: 0)
            }
            Text(SharedWidgetSnapshot.unsignedAppGroupNotice)
                .font(.system(size: family == .systemMedium ? 12 : 11, weight: .medium))
                .foregroundColor(inkSecondary)
                .lineLimit(family == .systemMedium ? 3 : 4)
                .minimumScaleFactor(0.85)
            Spacer(minLength: 2)
            Text("轻点打开主应用查看实时状态")
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundColor(Color(red: 0.851, green: 0.463, blue: 0.333))
        }
        .padding(family == .systemMedium ? 4 : 2)
    }

    private var smallLayout: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Image(systemName: level.tone.iconName)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(toneColor)
                Spacer()
                Text(level.grade == "?" ? "未评" : "\(level.grade) 级")
                    .font(.system(size: 11.5, weight: .bold, design: .rounded))
                    .foregroundColor(.white)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2.5)
                    .background(Capsule().fill(toneColor))
            }

            Spacer(minLength: 2)

            Text(entry.snapshot.displayExitIP)
                .font(.system(size: 14, weight: .bold, design: .monospaced))
                .foregroundColor(inkPrimary)
                .lineLimit(1)
                .minimumScaleFactor(0.75)

            Text("\(entry.snapshot.countryCode) · \(entry.snapshot.gateLabel)")
                .font(.system(size: 11.5, weight: .medium))
                .foregroundColor(inkSecondary)
                .lineLimit(1)

            Text("点此复核")
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundColor(Color(red: 0.851, green: 0.463, blue: 0.333))
        }
        .padding(2)
    }

    private var mediumLayout: some View {
        HStack(spacing: 14) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 6) {
                    Image(systemName: level.tone.iconName)
                        .foregroundColor(toneColor)
                    Text("Claude Shield")
                        .font(.system(size: 13, weight: .bold, design: .rounded))
                        .foregroundColor(inkPrimary)
                }

                Text(entry.snapshot.displayExitIP)
                    .font(.system(size: 17, weight: .bold, design: .monospaced))
                    .foregroundColor(inkPrimary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)

                HStack(spacing: 8) {
                    Text(entry.snapshot.countryCode)
                        .font(.system(size: 12, weight: .bold))
                        .foregroundColor(toneColor)
                    Text("·")
                        .foregroundColor(inkSecondary)
                    Text(entry.snapshot.spaceName)
                        .font(.system(size: 12, weight: .medium))
                        .foregroundColor(inkSecondary)
                        .lineLimit(1)
                }

                Text("\(entry.snapshot.gateLabel) · \(entry.snapshot.lastQuickCheckAt ?? entry.snapshot.checkedAt)")
                    .font(.system(size: 10.5))
                    .foregroundColor(inkSecondary)
                    .lineLimit(1)
            }

            Spacer(minLength: 4)

            VStack(spacing: 4) {
                ZStack {
                    Circle()
                        .stroke(toneColor.opacity(0.18), lineWidth: 5)
                        .frame(width: 56, height: 56)
                    VStack(spacing: 0) {
                        Text(entry.snapshot.score.map(String.init) ?? "—")
                            .font(.system(size: 17, weight: .bold, design: .rounded))
                            .foregroundColor(toneColor)
                        Text(level.grade == "?" ? "未评" : "\(level.grade) 级")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundColor(inkSecondary)
                    }
                }
                Text("点击复核")
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundColor(Color(red: 0.851, green: 0.463, blue: 0.333))
            }
        }
        .padding(4)
    }
}

@main
struct ClaudeShieldWidget: Widget {
    let kind: String = "ClaudeShieldStatusWidget"

    var body: some WidgetConfiguration {
        StaticConfiguration(kind: kind, provider: ShieldWidgetProvider()) { entry in
            ShieldWidgetEntryView(entry: entry)
        }
        .configurationDisplayName("Claude 出口护航")
        .description("显示最近核验的出口 IP、纯净度评级与闸门状态（需配置 App Group 以跨进程实时同步），轻点进入复核。")
        .supportedFamilies([.systemSmall, .systemMedium])
    }
}
