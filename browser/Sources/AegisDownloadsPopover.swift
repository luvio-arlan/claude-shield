import Cocoa
import SwiftUI
import UniformTypeIdentifiers

// MARK: - Aegis Download Model, Toolbar Button & Per-Profile Download History Popover

struct AegisDownloadRecord: Codable, Equatable, Identifiable {
    enum Status: String, Codable, Equatable {
        case inProgress
        case completed
        case failed
        case cancelled
    }

    let id: UUID
    var filename: String
    var destinationPath: String
    var sourceURL: String?
    var sourceHost: String
    var totalBytes: Int64
    var receivedBytes: Int64
    var status: Status
    var errorMessage: String?
    let startedAt: Date
    var finishedAt: Date?

    var destinationURL: URL { URL(fileURLWithPath: destinationPath) }
    var fileExists: Bool { FileManager.default.fileExists(atPath: destinationPath) }
    var isActive: Bool { status == .inProgress }

    // Missing history is empty. Corrupt or unreadable history must remain
    // untouched, including when new downloads finish before it can be read.
    static func readHistory(from url: URL) -> [Self]? {
        do {
            return try JSONDecoder().decode([Self].self, from: AegisProfileFiles.read(url))
        } catch CocoaError.fileReadNoSuchFile {
            return []
        } catch {
            return nil
        }
    }

    /// Retries must never replay a signed query, a transient login path or a
    /// local URL. Older failure descriptions can contain the whole request.
    func sanitizedForHistory() -> Self {
        var safe = self
        if let raw = sourceURL, URL(string: raw).map(AegisTab.canAutoSave) != true {
            safe.sourceURL = nil
        }
        if sourceHost.contains(where: { "/?#@".contains($0) || $0.isWhitespace }) {
            safe.sourceHost = "网页下载"
        }
        if status == .failed { safe.errorMessage = "下载失败，请从原页面重试" }
        if status == .cancelled { safe.errorMessage = nil }
        return safe
    }

    func isVisible(privateRecord: Bool, owner: ObjectIdentifier?, privateViewer: ObjectIdentifier?) -> Bool {
        if let privateViewer { return privateRecord && owner == privateViewer }
        return !privateRecord
    }

    var fraction: Double {
        guard totalBytes > 0 else { return status == .completed ? 1.0 : 0.0 }
        return min(1.0, max(0.0, Double(receivedBytes) / Double(totalBytes)))
    }
}

struct AegisDownloadsToolbarButton: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject private var downloads = AegisDownloads.shared
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette
    @StateObject private var hover = AegisLocal(false)

    var body: some View {
        let s = settings.strings
        let activeCount = downloads.activeCount(for: model)
        let progress = downloads.aggregateProgress(for: model)
        let showUnread = !model.isPrivate && downloads.hasUnreadCompletion
        Button(action: {
            if !model.isPrivate { downloads.markRead() }
            model.downloadsPanelVisible.toggle()
        }) {
            ZStack {
                if activeCount > 0 {
                    Circle()
                        .stroke(palette.safeGreen.opacity(palette.isDark ? 0.24 : 0.16), lineWidth: 2)
                        .frame(width: 22, height: 22)
                    if let p = progress, p >= 0 {
                        Circle()
                            .trim(from: 0, to: CGFloat(p))
                            .stroke(palette.safeGreen, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                            .rotationEffect(.degrees(-90))
                            .frame(width: 22, height: 22)
                            .animation(.easeOut(duration: 0.18), value: p)
                    } else {
                        Circle()
                            .trim(from: 0, to: 0.35)
                            .stroke(palette.safeGreen, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                            .rotationEffect(.degrees(-90))
                            .frame(width: 22, height: 22)
                    }
                    Image(systemName: "arrow.down")
                        .font(.system(size: 10.5, weight: .bold))
                        .foregroundColor(palette.safeGreen)
                } else {
                    Image(systemName: "arrow.down.circle")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundColor(
                            showUnread
                                ? palette.safeGreen
                                : (hover.value || model.downloadsPanelVisible ? palette.inkPrimary : palette.inkPrimary.opacity(0.76))
                        )
                }
            }
            .frame(width: 32, height: 32)
            .background(
                RoundedRectangle(cornerRadius: 8.5, style: .continuous)
                    .fill(
                        model.downloadsPanelVisible
                            ? palette.recessedHover
                            : (hover.value ? palette.recessedTray : Color.clear)
                    )
            )
            .overlay(alignment: .topTrailing) {
                if showUnread && activeCount == 0 {
                    Circle()
                        .fill(palette.safeGreen)
                        .frame(width: 7, height: 7)
                        .overlay(Circle().strokeBorder(palette.canvasBg, lineWidth: 1.5))
                        .offset(x: -4, y: 4)
                }
            }
            .contentShape(RoundedRectangle(cornerRadius: 8.5, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
        .help(activeCount > 0 ? s.downloadsActiveHelp(activeCount) : s.downloadsHelp)
        .popover(isPresented: $model.downloadsPanelVisible, arrowEdge: .bottom) {
            AegisDownloadsPopover(model: model, downloads: downloads, palette: palette)
        }
    }
}

struct AegisDownloadsPopover: View {
    @ObservedObject var model: AegisWindowModel
    @ObservedObject var downloads: AegisDownloads
    @ObservedObject private var settings = AegisSettings.shared
    let palette: ShieldPalette
    @StateObject private var searchText = AegisLocal("")
    @StateObject private var folderHover = AegisLocal(false)

    private var visibleItems: [AegisDownloadRecord] {
        downloads.visibleItems(for: model)
    }

    private var filteredItems: [AegisDownloadRecord] {
        let q = searchText.value.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !q.isEmpty else { return visibleItems }
        return visibleItems.filter {
            $0.filename.lowercased().contains(q) || $0.sourceHost.lowercased().contains(q)
        }
    }

    private var hasFinishedHistory: Bool {
        visibleItems.contains { !$0.isActive }
    }

    var body: some View {
        let s = settings.strings
        let activeCount = downloads.activeCount(for: model)
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 7) {
                        Text(s.downloadsTitle)
                            .font(ShieldType.headline)
                            .foregroundColor(palette.inkPrimary)
                        if activeCount > 0 {
                            ShieldTitleBadge(text: s.downloadsInProgressChip(activeCount), tone: .good, palette: palette)
                        } else if !visibleItems.isEmpty {
                            Text("\(visibleItems.count)")
                                .font(ShieldType.monoCaption)
                                .foregroundColor(palette.subtleLabelColor)
                                .padding(.horizontal, 6.5)
                                .padding(.vertical, 1.5)
                                .background(Capsule().fill(palette.recessedTray))
                        }
                    }
                    Text(s.downloadsSubtitle)
                        .font(.system(size: 11.5))
                        .foregroundColor(palette.subtleLabelColor)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }

                Spacer(minLength: 8)

                Button(action: {
                    downloads.openDownloadsFolder()
                    model.downloadsPanelVisible = false
                }) {
                    Image(systemName: "folder")
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundColor(folderHover.value ? palette.inkPrimary : palette.labelColor)
                        .frame(width: 28, height: 28)
                        .background(RoundedRectangle(cornerRadius: 7.5, style: .continuous).fill(folderHover.value ? palette.recessedHover : palette.recessedTray))
                        .contentShape(RoundedRectangle(cornerRadius: 7.5, style: .continuous))
                }
                .buttonStyle(ShieldTonalPressStyle())
                .onHover { h in withAnimation(ShieldMotion.hoverEase) { folderHover.value = h } }
                .help(s.downloadsOpenFolderHelp)

                if hasFinishedHistory {
                    ShieldGhostButton(title: s.clear, palette: palette) {
                        downloads.clearHistory(for: model)
                    }
                    .fixedSize()
                    .help(s.downloadsClearHelp)
                }
            }

            if visibleItems.count >= 5 {
                HStack(spacing: 7) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 11.5, weight: .medium))
                        .foregroundColor(palette.subtleLabelColor)
                    TextField(s.downloadsSearchPlaceholder, text: $searchText.value)
                        .textFieldStyle(.plain)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.inkPrimary)
                    if !searchText.value.isEmpty {
                        Button(action: { searchText.value = "" }) {
                            Image(systemName: "xmark.circle.fill")
                                .font(.system(size: 11.5))
                                .foregroundColor(palette.subtleLabelColor)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 10)
                .frame(height: 30)
                .background(RoundedRectangle(cornerRadius: 8.5, style: .continuous).fill(palette.recessedTray))
                .overlay(RoundedRectangle(cornerRadius: 8.5, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.7))
            }

            if filteredItems.isEmpty {
                VStack(spacing: 10) {
                    ZStack {
                        Circle()
                            .fill(palette.recessedTray)
                            .frame(width: 44, height: 44)
                        Image(systemName: visibleItems.isEmpty ? "arrow.down.doc" : "magnifyingglass")
                            .font(.system(size: 18, weight: .semibold))
                            .foregroundColor(palette.subtleLabelColor)
                    }
                    Text(visibleItems.isEmpty ? s.downloadsEmptyTitle : s.downloadsNoMatchTitle)
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(palette.inkPrimary)
                    Text(visibleItems.isEmpty ? s.downloadsEmptyDetail : s.downloadsNoMatchDetail)
                        .font(ShieldType.captionRegular)
                        .foregroundColor(palette.subtleLabelColor)
                        .multilineTextAlignment(.center)
                        .frame(maxWidth: 268)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 28)
            } else {
                ScrollView(.vertical, showsIndicators: true) {
                    LazyVStack(spacing: 6) {
                        ForEach(filteredItems) { item in
                            AegisDownloadRow(
                                item: item,
                                fileExists: !downloads.isFileMissing(item),
                                strings: s,
                                palette: palette,
                                onOpen: {
                                    downloads.openFile(item)
                                    model.downloadsPanelVisible = false
                                },
                                onReveal: {
                                    downloads.revealInFinder(item)
                                    model.downloadsPanelVisible = false
                                },
                                onCancel: { downloads.cancel(id: item.id) },
                                onRetry: {
                                    model.downloadsPanelVisible = false
                                    downloads.retry(item, in: model)
                                },
                                onRemove: { downloads.removeRecord(id: item.id) }
                            )
                        }
                    }
                    .padding(.vertical, 2)
                }
                .frame(maxHeight: 356)
            }
        }
        .padding(16)
        .frame(width: 392)
        .onAppear {
            if !model.isPrivate { downloads.markRead() }
            downloads.refreshFileAvailability()
        }
    }
}

@MainActor
private enum AegisDownloadRowCache {
    static let icons: NSCache<NSString, NSImage> = {
        let c = NSCache<NSString, NSImage>()
        c.countLimit = 128
        return c
    }()
    static let todayFmt: DateFormatter = {
        let f = DateFormatter(); f.dateFormat = "HH:mm"; return f
    }()
    static let olderZhFmt: DateFormatter = {
        let f = DateFormatter(); f.dateFormat = "M月d日 HH:mm"; return f
    }()
    static let olderEnFmt: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "MMM d HH:mm"
        return f
    }()

    static func icon(for path: String, ext: String, exists: Bool) -> NSImage {
        let key = (exists ? "f:\(path)" : "e:\(ext.lowercased())") as NSString
        if let cached = icons.object(forKey: key) { return cached }
        let img: NSImage
        if exists {
            img = NSWorkspace.shared.icon(forFile: path)
        } else if !ext.isEmpty, let ut = UTType(filenameExtension: ext) {
            img = NSWorkspace.shared.icon(for: ut)
        } else {
            img = NSWorkspace.shared.icon(for: .data)
        }
        icons.setObject(img, forKey: key)
        return img
    }
}

private struct AegisDownloadRow: View {
    let item: AegisDownloadRecord
    let fileExists: Bool
    let strings: AegisStrings
    let palette: ShieldPalette
    let onOpen: () -> Void
    let onReveal: () -> Void
    let onCancel: () -> Void
    let onRetry: () -> Void
    let onRemove: () -> Void
    @StateObject private var hover = AegisLocal(false)

    private var fileIcon: NSImage {
        AegisDownloadRowCache.icon(for: item.destinationPath, ext: item.destinationURL.pathExtension, exists: fileExists)
    }

    private var statusLine: String {
        switch item.status {
        case .inProgress:
            if item.totalBytes > 0 {
                let pct = Int(round(item.fraction * 100))
                return "\(AegisDownloads.formatBytes(item.receivedBytes)) / \(AegisDownloads.formatBytes(item.totalBytes)) · \(pct)%"
            }
            if item.receivedBytes > 0 {
                return strings.downloadsReceivedOnly(AegisDownloads.formatBytes(item.receivedBytes))
            }
            return strings.downloadsConnecting
        case .completed:
            let sizeStr = AegisDownloads.formatBytes(item.totalBytes > 0 ? item.totalBytes : item.receivedBytes)
            let timeStr = Self.relativeTime(item.finishedAt ?? item.startedAt, strings: strings)
            if !fileExists {
                return strings.downloadsFileMissing(item.sourceHost, timeStr)
            }
            return "\(sizeStr) · \(item.sourceHost) · \(timeStr)"
        case .failed:
            return strings.downloadsFailed(item.errorMessage ?? item.sourceHost)
        case .cancelled:
            return strings.downloadsCancelled(item.sourceHost)
        }
    }

    private static func relativeTime(_ date: Date, strings: AegisStrings) -> String {
        let secs = max(0, Int(Date().timeIntervalSince(date)))
        if secs < 60 { return strings.timeJustNow }
        if secs < 3600 { return strings.timeMinutesAgo(secs / 60) }
        if Calendar.current.isDateInToday(date) {
            return strings.timeToday(AegisDownloadRowCache.todayFmt.string(from: date))
        }
        let fmt = strings.language == .en ? AegisDownloadRowCache.olderEnFmt : AegisDownloadRowCache.olderZhFmt
        return fmt.string(from: date)
    }

    var body: some View {
        let canOpen = item.status == .completed && fileExists
        HStack(alignment: .center, spacing: 10) {
            Image(nsImage: fileIcon)
                .resizable()
                .interpolation(.high)
                .frame(width: 30, height: 30)
                .opacity(item.status == .completed && !fileExists ? 0.45 : 1)

            VStack(alignment: .leading, spacing: 3.5) {
                Button(action: { if canOpen { onOpen() } }) {
                    Text(item.filename)
                        .font(ShieldType.body2Semibold)
                        .foregroundColor(canOpen ? palette.inkPrimary : palette.labelColor)
                        .strikethrough(item.status == .completed && !fileExists, color: palette.subtleLabelColor)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .buttonStyle(.plain)
                .disabled(!canOpen)
                .help(canOpen ? strings.downloadsOpenFileHelp : item.filename)

                if item.isActive {
                    ShieldMeterBar(
                        value: item.totalBytes > 0 ? item.fraction : 0.35,
                        tint: palette.safeGreen,
                        palette: palette,
                        height: 4.5
                    )
                }

                Text(statusLine)
                    .font(.system(size: 11.5))
                    .foregroundColor(item.status == .failed ? palette.warnAmber : palette.subtleLabelColor)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }

            Spacer(minLength: 4)

            HStack(spacing: 4) {
                if item.isActive {
                    rowActionButton(icon: "xmark", tint: palette.labelColor, help: strings.downloadsCancelHelp, action: onCancel)
                } else {
                    if canOpen {
                        rowActionButton(icon: "magnifyingglass", tint: palette.titaniumAccent, help: strings.revealInFinder, action: onReveal)
                    } else if (item.status == .failed || item.status == .cancelled), item.sourceURL != nil {
                        rowActionButton(icon: "arrow.clockwise", tint: palette.titaniumAccent, help: strings.downloadsRetryHelp, action: onRetry)
                    }
                    if hover.value {
                        rowActionButton(icon: "trash", tint: palette.subtleLabelColor, help: strings.downloadsRemoveRecordHelp, action: onRemove)
                    }
                }
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8.5)
        .background(
            RoundedRectangle(cornerRadius: 10.5, style: .continuous)
                .fill(hover.value ? palette.recessedHover : palette.recessedTray.opacity(0.75))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10.5, style: .continuous)
                .strokeBorder(item.isActive ? palette.safeGreen.opacity(0.32) : palette.cardBorder.opacity(0.75), lineWidth: 0.75)
        )
        .onHover { h in withAnimation(ShieldMotion.hoverEase) { hover.value = h } }
    }

    private func rowActionButton(icon: String, tint: Color, help: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: icon)
                .font(.system(size: 11.5, weight: .semibold))
                .foregroundColor(tint)
                .frame(width: 26, height: 26)
                .background(RoundedRectangle(cornerRadius: 7, style: .continuous).fill(palette.cardSurface))
                .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(palette.cardBorder, lineWidth: 0.7))
                .contentShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
        }
        .buttonStyle(ShieldTonalPressStyle())
        .help(help)
    }
}
