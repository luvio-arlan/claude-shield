import SwiftUI
import UIKit
import UserNotifications

final class ShieldMobileAppDelegate: NSObject, UIApplicationDelegate, UNUserNotificationCenterDelegate {
    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        UNUserNotificationCenter.current().delegate = self
        _ = MobileCoreBridge.shared.ensureInitialized()
        return true
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        [.banner, .sound]
    }
}

@main
struct ClaudeShieldMobileApp: App {
    @UIApplicationDelegateAdaptor(ShieldMobileAppDelegate.self) private var appDelegate
    @StateObject private var viewModel = ShieldMobileViewModel()

    var body: some Scene {
        WindowGroup {
            TabView(selection: $viewModel.selectedTab) {
                RadarTabView(viewModel: viewModel)
                    .tabItem {
                        Label("雷达", systemImage: "dot.radiowaves.left.and.right")
                    }
                    .tag(MobileTab.radar)

                PurityTabView(viewModel: viewModel)
                    .tabItem {
                        Label("纯净度", systemImage: "checkmark.shield")
                    }
                    .tag(MobileTab.purity)

                RulesTabView(viewModel: viewModel)
                    .tabItem {
                        Label("规则", systemImage: "slider.horizontal.3")
                    }
                    .tag(MobileTab.rules)

                SpacesTabView(viewModel: viewModel)
                    .tabItem {
                        Label("空间", systemImage: "square.stack.3d.up")
                    }
                    .tag(MobileTab.spaces)

                EventsTabView(viewModel: viewModel)
                    .tabItem {
                        Label("记录", systemImage: "shield.lefthalf.filled")
                    }
                    .tag(MobileTab.events)
            }
            .tint(Color("AccentColor"))
            .task {
                await viewModel.bootstrapIfNeeded()
            }
            .onOpenURL { url in
                Task { await viewModel.handleDeepLink(url) }
            }
            .fullScreenCover(isPresented: $viewModel.isPresentingAegis) {
                AegisBrowserView(viewModel: viewModel)
            }
            .fullScreenCover(isPresented: $viewModel.isPresentingQRScanner) {
                QRScannerSheet { scanned in
                    Task { await viewModel.handleScannedQRCode(scanned) }
                }
            }
            .sheet(item: $viewModel.phoneCheckLive) { live in
                PhoneCheckLiveSheet(liveState: live) {
                    viewModel.phoneCheckLive = nil
                }
            }
            .alert(
                "确认发送到非官方接收主机？",
                isPresented: Binding(
                    get: { viewModel.pendingUntrustedPhoneCheck != nil },
                    set: { if !$0 { viewModel.cancelPendingUntrustedPhoneCheck() } }
                ),
                presenting: viewModel.pendingUntrustedPhoneCheck
            ) { target in
                Button("确认发送", role: .destructive) {
                    let confirmed = target
                    viewModel.clearPendingUntrustedPhoneCheck()
                    Task { await viewModel.confirmUntrustedPhoneCheck(confirmed) }
                }
                Button("取消", role: .cancel) {
                    viewModel.cancelPendingUntrustedPhoneCheck()
                }
            } message: { target in
                Text("目标主机「\(target.recipient_host)」不在官方中继（check.claudeshield.cn）或私有局域网白名单内。仅在你明确信任该接收方时再发送本机网络体检结果。")
            }
        }
    }
}
