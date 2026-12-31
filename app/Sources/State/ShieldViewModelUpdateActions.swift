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
    var silentCheckTask: Task<Void, Never>?
    var updateOpID: UInt64 = 0
    var lastAttemptedUpdate: AppUpdateInfo?

    func cancelAutomaticCheck() {
        deferredCheckTask?.cancel()
        deferredCheckTask = nil
        silentCheckTask?.cancel()
        silentCheckTask = nil
    }

    func cancelAll() {
        cancelAutomaticCheck()
        upToDateResetTask?.cancel(); upToDateResetTask = nil
        activeUpdateTask?.cancel(); activeUpdateTask = nil
    }
}

extension ShieldViewModel {
    private nonisolated static let upToDateDisplayDurationNs: UInt64 = 10_000_000_000
    private nonisolated static let lastUpdateCheckKey = "lastUpdateCheckAt"

    static func loadLastUpdateCheckAt() -> Date? {
        let ts = UserDefaults.standard.double(forKey: lastUpdateCheckKey)
        return (0...Date().timeIntervalSince1970).contains(ts) && ts > 0 ? Date(timeIntervalSince1970: ts) : nil
    }

    var formattedLastUpdateCheck: String? {
        guard let last = lastUpdateCheckAt else { return nil }
        let age = max(0, Int(Date().timeIntervalSince(last)))
        if age < 60 { return "刚刚" }
        if age < 3600 { return "\(age / 60) 分钟前" }
        if age < 86_400 { return "\(age / 3600) 小时前" }
        return "\(age / 86_400) 天前"
    }

    private var updateRoute: UpdateRoute? {
        guard exitReady else { return nil }
        return UpdateRoute(gate: gateStatus, upstreamPort: snapshot.proxy_port)
    }

    private var routeUnavailableMessage: String {
        "防护线路尚未就绪，已暂停应用内更新。请先在防护概览核验线路。"
    }

    var updateCadenceLabel: String {
        let frequency = automaticUpdateChecks ? "约每 6 小时自动检查" : "仅手动检查"
        return formattedLastUpdateCheck.map { "\(frequency) · 上次\($0)" } ?? frequency
    }

    var updateCheckHelpText: String {
        switch updatePhase {
        case .downloading, .installing:
            return "点击查看实时更新进度"
        case .available(let info):
            if info.zipDownloadURL == nil { return "在发布页核验并下载更新" }
            return "点击下载并安全升级至 \(info.tagName)"
        default:
            guard updateRoute != nil else { return routeUnavailableMessage }
            return "\(updateCadenceLabel)，点击立即检查"
        }
    }

    func checkForUpdatesIfStale(delaySeconds: Double = 0) {
        guard automaticUpdateChecks else { return }
        if delaySeconds > 0 {
            updateScheduler.deferredCheckTask?.cancel()
            updateScheduler.deferredCheckTask = Task { @MainActor [weak self] in
                try? await Task.sleep(nanoseconds: UInt64(delaySeconds * 1_000_000_000))
                guard !Task.isCancelled, let self else { return }
                self.checkForUpdatesIfStale()
            }
            return
        }
        guard !updatePhase.isBusy, updateScheduler.silentCheckTask == nil, !isSystemAsleep, isPathSatisfied else { return }
        let now = Date()
        guard UpdatePreferences.isDue(now: now, lastAttempt: updateScheduler.lastAttemptAt,
                                      lastSuccess: lastUpdateCheckAt) else { return }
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
        guard manual || (automaticUpdateChecks && updateScheduler.silentCheckTask == nil) else { return }
        if manual { updateScheduler.cancelAutomaticCheck() }
        let previousAvailable = availableUpdate
        guard let route = updateRoute else {
            if manual {
                if previousAvailable == nil {
                    updateScheduler.lastAttemptedUpdate = nil
                    updatePhase = .failed(routeUnavailableMessage)
                }
                showToast(routeUnavailableMessage)
            }
            return
        }
        if manual { updateScheduler.lastAttemptedUpdate = nil }
        updateScheduler.upToDateResetTask?.cancel()
        updateScheduler.lastAttemptAt = Date()
        updateScheduler.updateOpID &+= 1
        let opID = updateScheduler.updateOpID
        if manual { updatePhase = .checking }
        let check = Task.detached(priority: manual ? .userInitiated : .utility) {
            do {
                try Task.checkCancellation()
                let info = try await GitHubUpdater.checkLatestRelease(route: route)
                try await MainActor.run {
                    guard opID == self.updateScheduler.updateOpID, !Task.isCancelled else { return }
                    guard self.updateRoute == route else { throw GitHubUpdater.UpdateError.routeChanged }
                    if !manual { self.updateScheduler.silentCheckTask = nil }
                    self.recordSuccessfulUpdateCheck()
                    if !manual && self.updatePhase.isBusy { return }
                    if let info = info {
                        let advanced = previousAvailable.map { AppReleaseConfig.isVersion(info.version, newerThan: $0.version) } ?? false
                        if manual || advanced {
                            self.dismissedUpdateVersion = nil
                        }
                        self.updatePhase = .available(info)
                        self.onStatusChange?(self.snapshot, self.purity)
                        if manual {
                            let action = info.zipDownloadURL == nil ? "请前往发布页核验并下载" : "可在应用内更新"
                            self.showToast("发现新版本 \(info.tagName)，\(action)")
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
                    guard opID == self.updateScheduler.updateOpID, !Task.isCancelled else { return }
                    if !manual { self.updateScheduler.silentCheckTask = nil }
                    if manual {
                        let msg = (error as? LocalizedError)?.errorDescription ?? "检查更新失败，请确认网络连接"
                        self.updatePhase = previousAvailable.map { .available($0) } ?? .failed(msg)
                        self.showToast(msg)
                    }
                }
            }
        }
        if !manual { updateScheduler.silentCheckTask = check }
    }

    var retryableUpdate: AppUpdateInfo? {
        availableUpdate ?? updateScheduler.lastAttemptedUpdate
    }

    func performUpdate(_ info: AppUpdateInfo) {
        guard !updatePhase.isBusy else { return }
        guard info.zipDownloadURL != nil, GitHubUpdater.currentAppTeamID() != nil else {
            showToast("请在发布页手动核验并安装")
            openReleasePage(info.htmlURL)
            return
        }
        updateScheduler.upToDateResetTask?.cancel()
        guard let route = updateRoute else {
            showToast(routeUnavailableMessage)
            return
        }
        updateScheduler.cancelAutomaticCheck()
        updateScheduler.activeUpdateTask?.cancel()
        updateScheduler.lastAttemptedUpdate = info
        updateScheduler.updateOpID &+= 1
        let opID = updateScheduler.updateOpID
        updateProgress.fraction = 0.0
        updatePhase = .downloading(info, 0.0)
        AppUpdateOverlayState.shared.present()
        updateScheduler.activeUpdateTask = Task.detached(priority: .userInitiated) {
            let resolved: AppUpdateInfo
            do {
                let result = try await GitHubUpdater.checkLatestRelease(route: route)
                guard await MainActor.run(body: { self.updateRoute == route && opID == self.updateScheduler.updateOpID }) else {
                    throw GitHubUpdater.UpdateError.routeChanged
                }
                guard let latest = result else {
                    await MainActor.run {
                        guard opID == self.updateScheduler.updateOpID else { return }
                        self.recordSuccessfulUpdateCheck()
                        self.updatePhase = .upToDate(AppReleaseConfig.shortDisplayVersion)
                        self.scheduleUpToDateReset()
                        AppUpdateOverlayState.shared.dismiss()
                        self.showToast("当前已是最新版本（v\(AppReleaseConfig.currentVersion)）")
                    }
                    return
                }
                resolved = latest
                await MainActor.run {
                    guard opID == self.updateScheduler.updateOpID else { return }
                    self.recordSuccessfulUpdateCheck()
                    self.updateScheduler.lastAttemptedUpdate = latest
                    if latest.version != info.version {
                        self.dismissedUpdateVersion = nil
                    }
                    self.updateProgress.fraction = 0.0
                    self.updatePhase = .downloading(latest, 0.0)
                }
            } catch {
                await MainActor.run {
                    guard opID == self.updateScheduler.updateOpID else { return }
                    let message = (error as? LocalizedError)?.errorDescription ?? "无法确认最新版本，请检查防护线路后重试"
                    self.updatePhase = .failed(message)
                    self.showToast(message)
                }
                return
            }
            if resolved.zipDownloadURL == nil {
                await MainActor.run {
                    guard opID == self.updateScheduler.updateOpID else { return }
                    self.updatePhase = .available(resolved)
                    AppUpdateOverlayState.shared.dismiss()
                    self.showToast("本版需手动核验，请点击「前往下载」打开发布页")
                }
                return
            }
            do {
                try await GitHubUpdater.downloadAndInstall(
                    info: resolved,
                    route: route,
                    routeIsCurrent: { self.updateRoute == route && opID == self.updateScheduler.updateOpID },
                    onProgress: { progress in
                        Task { @MainActor in
                            guard opID == self.updateScheduler.updateOpID else { return }
                            guard case .downloading = self.updatePhase else { return }
                            self.updateProgress.fraction = max(self.updateProgress.fraction, progress)
                        }
                    },
                    onStage: { stage in
                        Task { @MainActor in
                            guard opID == self.updateScheduler.updateOpID, self.updatePhase.isBusy else { return }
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
                    let msg = (error as? GitHubUpdater.UpdateError)?.errorDescription ?? "更新失败，请检查防护线路和磁盘空间后重试"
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
