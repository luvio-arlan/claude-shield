import Cocoa
import SwiftUI

// MARK: - ShieldViewModel Update Actions

extension ShieldViewModel {
    func checkForUpdates(manual: Bool = false) {
        guard !updatePhase.isBusy else { return }
        if manual {
            updatePhase = .checking
        }
        let proxyPort = snapshot.proxy_port
        Task.detached(priority: manual ? .userInitiated : .utility) {
            do {
                let info = try await GitHubUpdater.checkLatestRelease(proxyPort: proxyPort)
                await MainActor.run {
                    if let info = info {
                        if manual {
                            self.dismissedUpdateVersion = nil
                        }
                        self.updatePhase = .available(info)
                        self.onStatusChange?(self.snapshot, self.purity)
                        if manual {
                            self.showToast("发现新版本 \(info.tagName)，可一键更新")
                        }
                    } else if manual {
                        self.updatePhase = .upToDate(AppReleaseConfig.shortDisplayVersion)
                        self.showToast("当前已是最新版本 \(AppReleaseConfig.shortDisplayVersion)")
                    }
                }
            } catch {
                await MainActor.run {
                    if manual {
                        let msg = (error as? LocalizedError)?.errorDescription ?? "检查更新失败，请确认网络连接"
                        self.updatePhase = .failed(msg)
                        self.showToast(msg)
                    }
                }
            }
        }
    }

    func performUpdate(_ info: AppUpdateInfo) {
        guard !updatePhase.isBusy else { return }
        if info.zipDownloadURL == nil {
            NSWorkspace.shared.open(info.htmlURL); return
        }
        let proxyPort = snapshot.proxy_port
        updatePhase = .downloading(info, 0.0)
        AppUpdateOverlayState.shared.present()
        Task.detached(priority: .userInitiated) {
            do {
                try await GitHubUpdater.downloadAndInstall(
                    info: info,
                    proxyPort: proxyPort,
                    onProgress: { progress in
                        Task { @MainActor in self.updatePhase = .downloading(info, progress) }
                    },
                    onStage: { stage in
                        Task { @MainActor in self.updatePhase = .installing(info, stage) }
                    }
                )
                await MainActor.run { NSApp.terminate(nil) }
            } catch {
                await MainActor.run {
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
        NSWorkspace.shared.open(url)
    }
}
