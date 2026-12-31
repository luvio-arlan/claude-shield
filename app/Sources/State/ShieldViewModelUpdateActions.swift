import Cocoa
import SwiftUI

// MARK: - ShieldViewModel Update Actions & Mainstream Auto-Check Cadence

@MainActor
final class UpdateProgressState: ObservableObject {
    @Published var fraction: Double = 0
}

final class UpdateScheduleState {
    var upToDateResetTask: Task<Void, Never>?
    var deferredCheckTask: Task<Void, Never>?
    var activeUpdateTask: Task<Void, Never>?
    var lastAttemptAt: Date = .distantPast
    var isSilentCheckInFlight: Bool = false
    var updateOpID: UInt64 = 0
    var lastAttemptedUpdate: AppUpdateInfo?

    func cancelAll() {
        upToDateResetTask?.cancel(); upToDateResetTask = nil
        deferredCheckTask?.cancel(); deferredCheckTask = nil
        activeUpdateTask?.cancel(); activeUpdateTask = nil
    }
}

extension ShieldViewModel {
    nonisolated static let autoUpdateCheckInterval: TimeInterval = 6 * 3600
    nonisolated static let launchUpdateCheckInterval: TimeInterval = 15 * 60
    nonisolated static let settingsOpenRecheckInterval: TimeInterval = 3600
    nonisolated static let silentUpdateRetryCooldown: TimeInterval = 10 * 60
    private nonisolated static let upToDateDisplayDurationNs: UInt64 = 10_000_000_000
    private nonisolated static let lastUpdateCheckKey = "lastUpdateCheckAt"

    static func loadLastUpdateCheckAt() -> Date? {
        let ts = UserDefaults.standard.double(forKey: lastUpdateCheckKey)
        return ts > 0 ? Date(timeIntervalSince1970: ts) : nil
    }

    var formattedLastUpdateCheck: String? {
        guard let last = lastUpdateCheckAt else { return nil }
        let age = max(0, Int(Date().timeIntervalSince(last)))
        if age < 60 { return "刚刚" }
        if age < 3600 { return "\(age / 60) 分钟前" }
        if age < 86_400 { return "\(age / 3600) 小时前" }
        return "\(age / 86_400) 天前"
    }

    var updateCheckHelpText: String {
        switch updatePhase {
        case .downloading, .installing:
            return "点击查看实时更新进度"
        case .available(let info):
            if info.zipDownloadURL == nil { return "在发布页核验并下载更新" }
            return "点击下载并安全升级至 \(info.tagName)"
        default:
            if let rel = formattedLastUpdateCheck {
                return "每 6 小时自动检查更新 · 上次检查：\(rel)，点击立即检查"
            }
            return "每 6 小时自动检查更新，点击立即检查"
        }
    }

    func checkForUpdatesIfStale(
        minInterval: TimeInterval = ShieldViewModel.autoUpdateCheckInterval,
        delaySeconds: Double = 0
    ) {
        if delaySeconds > 0 {
            updateScheduler.deferredCheckTask?.cancel()
            updateScheduler.deferredCheckTask = Task { @MainActor [weak self] in
                try? await Task.sleep(nanoseconds: UInt64(delaySeconds * 1_000_000_000))
                guard !Task.isCancelled, let self else { return }
                self.checkForUpdatesIfStale(minInterval: minInterval, delaySeconds: 0)
            }
            return
        }
        guard !updatePhase.isBusy, !updateScheduler.isSilentCheckInFlight, !isSystemAsleep, isPathSatisfied else { return }
        let now = Date()
        guard now.timeIntervalSince(updateScheduler.lastAttemptAt) >= Self.silentUpdateRetryCooldown else { return }
        if let last = lastUpdateCheckAt, now.timeIntervalSince(last) < minInterval {
            return
        }
        checkForUpdates(manual: false)
    }

    private func recordSuccessfulUpdateCheck() {
        let now = Date()
        lastUpdateCheckAt = now
        UserDefaults.standard.set(now.timeIntervalSince1970, forKey: Self.lastUpdateCheckKey)
    }

    private func scheduleUpToDateReset() {
        updateScheduler.upToDateResetTask?.cancel()
        updateScheduler.upToDateResetTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: Self.upToDateDisplayDurationNs)
            guard !Task.isCancelled, let self else { return }
            if case .upToDate = self.updatePhase {
                self.updatePhase = .idle
            }
        }
    }

    func checkForUpdates(manual: Bool = false) {
        guard !updatePhase.isBusy else { return }
        if !manual && updateScheduler.isSilentCheckInFlight { return }
        let previousAvailable = availableUpdate
        updateScheduler.upToDateResetTask?.cancel()
        updateScheduler.lastAttemptAt = Date()
        updateScheduler.updateOpID &+= 1
        let opID = updateScheduler.updateOpID
        if manual {
            updatePhase = .checking
        } else {
            updateScheduler.isSilentCheckInFlight = true
        }
        let proxyPort = snapshot.proxy_port
        Task.detached(priority: manual ? .userInitiated : .utility) {
            do {
                let info = try await GitHubUpdater.checkLatestRelease(proxyPort: proxyPort)
                await MainActor.run {
                    if !manual { self.updateScheduler.isSilentCheckInFlight = false }
                    self.recordSuccessfulUpdateCheck()
                    guard opID == self.updateScheduler.updateOpID else { return }
                    if !manual && self.updatePhase.isBusy { return }
                    if let info = info {
                        let advanced = previousAvailable.map { AppReleaseConfig.isVersion(info.version, newerThan: $0.version) } ?? false
                        if manual || advanced {
                            self.dismissedUpdateVersion = nil
                        }
                        self.updatePhase = .available(info)
                        self.onStatusChange?(self.snapshot, self.purity)
                        if manual {
                            if advanced {
                                self.showToast("已刷新至最新版本 \(info.tagName)，可一键更新")
                            } else if previousAvailable?.tagName == info.tagName {
                                self.showToast("已是最新可更新版本 \(info.tagName)")
                            } else {
                                self.showToast("发现新版本 \(info.tagName)，可一键更新")
                            }
                        }
                    } else if manual {
                        self.updatePhase = .upToDate(AppReleaseConfig.shortDisplayVersion)
                        self.scheduleUpToDateReset()
                        self.showToast("当前已是最新版本 \(AppReleaseConfig.shortDisplayVersion)")
                    } else {
                        self.updatePhase = .idle
                    }
                }
            } catch {
                await MainActor.run {
                    if !manual { self.updateScheduler.isSilentCheckInFlight = false }
                    guard opID == self.updateScheduler.updateOpID else { return }
                    if manual {
                        let msg = (error as? LocalizedError)?.errorDescription ?? "检查更新失败，请确认网络连接"
                        self.updatePhase = previousAvailable.map { .available($0) } ?? .failed(msg)
                        self.showToast(msg)
                    }
                }
            }
        }
    }

    var retryableUpdate: AppUpdateInfo? {
        availableUpdate ?? updateScheduler.lastAttemptedUpdate
    }

    func performUpdate(_ info: AppUpdateInfo) {
        guard !updatePhase.isBusy else { return }
        guard GitHubUpdater.currentAppTeamID() != nil else {
            showToast("当前版本没有开发者签名，请在发布页手动核验并安装")
            openReleasePage(info.htmlURL)
            return
        }
        updateScheduler.upToDateResetTask?.cancel()
        updateScheduler.activeUpdateTask?.cancel()
        updateScheduler.lastAttemptedUpdate = info
        updateScheduler.updateOpID &+= 1
        let opID = updateScheduler.updateOpID
        let proxyPort = snapshot.proxy_port
        updateProgress.fraction = 0.0
        updatePhase = .downloading(info, 0.0)
        AppUpdateOverlayState.shared.present()
        updateScheduler.activeUpdateTask = Task.detached(priority: .userInitiated) {
            let resolved: AppUpdateInfo
            do {
                guard let latest = try await GitHubUpdater.checkLatestRelease(proxyPort: proxyPort) else {
                    await MainActor.run {
                        self.recordSuccessfulUpdateCheck()
                        guard opID == self.updateScheduler.updateOpID else { return }
                        self.updatePhase = .upToDate(AppReleaseConfig.shortDisplayVersion)
                        self.scheduleUpToDateReset()
                        AppUpdateOverlayState.shared.dismiss()
                        self.showToast("当前已是最新版本（v\(AppReleaseConfig.currentVersion)）")
                    }
                    return
                }
                resolved = latest
                await MainActor.run {
                    self.recordSuccessfulUpdateCheck()
                    guard opID == self.updateScheduler.updateOpID else { return }
                    self.updateScheduler.lastAttemptedUpdate = latest
                    if latest.version != info.version {
                        self.dismissedUpdateVersion = nil
                    }
                    self.updateProgress.fraction = 0.0
                    self.updatePhase = .downloading(latest, 0.0)
                }
            } catch {
                // Keep previously discovered release info only when pre-install metadata refresh hits a transient network error.
                resolved = info
            }
            if resolved.zipDownloadURL == nil {
                await MainActor.run {
                    guard opID == self.updateScheduler.updateOpID else { return }
                    self.updatePhase = .available(resolved)
                    AppUpdateOverlayState.shared.dismiss()
                    if GitHubUpdater.isTrustedGitHubURL(resolved.htmlURL) {
                        NSWorkspace.shared.open(resolved.htmlURL)
                    }
                }
                return
            }
            do {
                try await GitHubUpdater.downloadAndInstall(
                    info: resolved,
                    proxyPort: proxyPort,
                    onProgress: { progress in
                        Task { @MainActor in
                            guard opID == self.updateScheduler.updateOpID else { return }
                            self.updateProgress.fraction = progress
                            if case .installing = self.updatePhase, progress == 0 {
                                self.updatePhase = .downloading(resolved, 0)
                            }
                        }
                    },
                    onStage: { stage in
                        Task { @MainActor in
                            guard opID == self.updateScheduler.updateOpID else { return }
                            self.updateProgress.fraction = 1.0
                            self.updatePhase = .installing(resolved, stage)
                        }
                    }
                )
                await MainActor.run {
                    guard opID == self.updateScheduler.updateOpID else { return }
                    NSApp.terminate(nil)
                }
            } catch is CancellationError {
                await MainActor.run {
                    guard opID == self.updateScheduler.updateOpID else { return }
                    self.updatePhase = .available(resolved)
                }
            } catch {
                await MainActor.run {
                    guard opID == self.updateScheduler.updateOpID else { return }
                    let msg = (error as? LocalizedError)?.errorDescription ?? "更新失败：\(error.localizedDescription)"
                    self.updatePhase = .failed(msg)
                    self.showToast(msg)
                }
            }
        }
    }

    func dismissUpdateBanner(_ version: String) {
        dismissedUpdateVersion = version
        onStatusChange?(snapshot, purity)
    }

    func dismissUpdateError() {
        if case .failed = updatePhase {
            updatePhase = .idle
        }
    }

    func openReleasePage(_ url: URL) {
        guard GitHubUpdater.isTrustedGitHubURL(url) else { return }
        NSWorkspace.shared.open(url)
    }
}
