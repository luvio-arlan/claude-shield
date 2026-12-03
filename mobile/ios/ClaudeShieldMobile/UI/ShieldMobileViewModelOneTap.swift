import Foundation
#if canImport(UIKit)
import UIKit
#endif

/// Honest progress of the one-tap "write protection into my proxy app" flow (mirrors Android
/// `OneTapSetupState.kt`). Every stage reflects something actually confirmed.
public enum OneTapStage: Equatable {
    case preparing
    case waitingClient
    case received
    case notConfirmed
    case failed
}

public enum OneTapVerify: Equatable {
    case idle, running, passed, failed
}

public struct OneTapSetupState: Equatable {
    public var appName: String
    public var stage: OneTapStage
    public var airportHost: String = ""
    public var rulesCount: Int = 0
    public var message: String = ""
    public var verify: OneTapVerify = .idle
    public var verifyDetail: String = ""
}

/// Host part only — the full subscription token is never rendered.
public func subscriptionHost(_ url: String?) -> String {
    guard let raw = url?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else { return "" }
    let afterScheme = raw.components(separatedBy: "://").last ?? raw
    let host = afterScheme.split(separator: "/").first.map(String.init) ?? afterScheme
    let noQuery = host.split(separator: "?").first.map(String.init) ?? host
    return noQuery.components(separatedBy: "@").last ?? noQuery
}

/// Pass = Claude-supported exit, no DNS leak, no IPv6 leak; anything unmeasured is not a pass.
public func judgeOneTapVerification(_ report: MobileAuditReport) -> (passed: Bool, detail: String) {
    let place = [report.country, report.city].filter { !$0.isEmpty }.joined(separator: " · ")
    let where_ = place.isEmpty ? report.country_code : place
    if report.grade == "?" { return (false, "检测没有完成，请确认代理已开启后重试") }
    if !report.region_supported { return (false, "当前出口在 \(where_)，不在 Claude 支持地区，请在代理软件里换一个节点") }
    if report.dns_leak || report.dns_ecs_leak { return (false, "域名解析仍走本地网络，请确认已切换到「Claude Shield 防护版」配置") }
    if report.ipv6_leak { return (false, "检测到 IPv6 直连，请在代理软件中开启 IPv6 拦截") }
    return (true, "出口 \(where_) · 纯净度 \(report.grade) 级 · 无泄露")
}

extension ShieldMobileViewModel {
    public var managedProxyApps: [InstalledIOSProxyApp] {
        installedProxyApps.filter { LocalIOSProxyDetector.managedProfileAppIds.contains($0.id) }
    }

    public func startOneTapSetup(target: InstalledIOSProxyApp, subscriptionInput: String) {
        #if canImport(UIKit)
        oneTapTask?.cancel()
        lastOneTapTarget = target
        let typed = subscriptionInput.trimmingCharacters(in: .whitespacesAndNewlines)
        let url = typed.isEmpty ? (airportSubscription ?? "") : typed
        oneTap = OneTapSetupState(appName: target.displayName, stage: .preparing, airportHost: subscriptionHost(url))
        oneTapTask = Task { @MainActor [weak self] in
            guard let self else { return }
            let bundle: MobileRuleBundle
            do {
                bundle = try await bridge.generateClashProfile(
                    subscriptionURL: url,
                    blockTelemetry: ruleBlockTelemetry,
                    blockIPv6: ruleBlockIPv6,
                    blockQuic: ruleBlockQuic
                )
            } catch {
                oneTap?.stage = .failed
                oneTap?.message = error.localizedDescription
                return
            }
            if (try? keychain.save(UpstreamCredential(username: "", secret: url), forAlias: Self.airportSubscriptionAlias)) != nil {
                airportSubscription = url
            }
            oneTap?.rulesCount = bundle.rules_count
            guard let handoff = await LocalIOSProxyDetector.launchManagedImport(app: target, bundle: bundle) else {
                oneTap?.stage = .failed
                oneTap?.message = "没能打开 \(target.displayName)，请更新到最新版后重试"
                return
            }
            oneTap?.stage = .waitingClient
            for _ in 0..<300 {
                if Task.isCancelled { return }
                if LocalRuleHandoffServer.shared.isDelivered(handoff) {
                    oneTap?.stage = .received
                    return
                }
                try? await Task.sleep(nanoseconds: 500_000_000)
            }
            oneTap?.stage = .notConfirmed
            oneTap?.message = "\(target.displayName) 没有下载配置，可能在导入弹窗点了取消"
        }
        #endif
    }

    public func verifyOneTapSetup() async {
        guard let current = oneTap, current.verify != .running else { return }
        oneTap?.verify = .running
        oneTap?.verifyDetail = ""
        let before = auditReport?.checked_at
        await runFullAudit()
        guard let report = auditReport, report.checked_at != before else {
            oneTap?.verify = .failed
            oneTap?.verifyDetail = "检测没有完成，请确认代理已开启后重试"
            return
        }
        let verdict = judgeOneTapVerification(report)
        oneTap?.verify = verdict.passed ? .passed : .failed
        oneTap?.verifyDetail = verdict.detail
    }

    /// Retry with the saved subscription; if it never saved (invalid link) let the user fix it.
    public func retryOneTapSetup() {
        guard let target = lastOneTapTarget, let saved = airportSubscription, !saved.isEmpty else {
            dismissOneTapSetup()
            return
        }
        startOneTapSetup(target: target, subscriptionInput: "")
    }

    public func dismissOneTapSetup() {
        oneTapTask?.cancel()
        oneTap = nil
    }

    /// Manual path for rule fragments: copy and open the app. Fragments reference a policy group
    /// the user's own config must define, so they are never installed as a standalone profile.
    public func copyRulesAndOpenApp(_ target: InstalledIOSProxyApp) async {
        #if canImport(UIKit)
        guard let bundle = currentRuleBundle else {
            showBanner("规则尚未就绪，请稍后再试。", tone: .warn)
            return
        }
        UIPasteboard.general.string = bundle.content
        if let url = URL(string: "\(target.scheme)://"), await UIApplication.shared.open(url) {
            showBanner("规则已复制，在 \(target.displayName) 里粘贴即可。", tone: .good)
        } else {
            showBanner("规则已复制，请手动打开 \(target.displayName) 粘贴。", tone: .warn)
        }
        #endif
    }
}
