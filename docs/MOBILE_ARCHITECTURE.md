# Claude Shield 手机端（Android & iOS）

> Android 9+（API 28，GitHub Releases 直装 APK）· iOS 17+（未签名 IPA 自签侧载）。共享 `core/` Rust 内核，由 `scripts/garden_guard/mobile_rules.py`、`mobile_onetap_rules.py` 与 `.github/workflows/build-mobile.yml` 守护。

## 1. 定位：不抢 VPN，诚实标注系统边界

手机系统只允许一个 VPN 在线，且第三方应用无法隐藏、关闭或修改官方 Claude App。因此手机端**不占用 VPN 槽位**，与 Shadowrocket / Clash / Surge / Loon / Sing-box 共存，分两条线：

- **伴侣雷达**：4 源纯净度、DNS / IPv6 泄露（区分「已暴露 / 不可达 / 无法判断」）、API 延迟、防护记录、守护者通行证、「一键配置」写入代理软件；Android 前台低功耗切网雷达；iOS 快捷指令「先检后开」与桌面小组件。
- **Aegis 隔离浏览器**：每个空间独立数据容器（iOS 17 `WKWebsiteDataStore(forIdentifier:)`，Android `ProfileStore`），流量只经进程内 Rust 0ms 断流闸门。

红线：零 JS 伪装注入；系统 WebView 不支持 `ProfileStore` 时明确标注「多容器隔离不可用」；风险等级与桌面共用 `core/src/risk_level.rs`；不上传个人信息或网址。

## 2. 进程内 0ms 断流闸门

```text
Aegis WebView ──(系统代理配置)──▶ Rust MobileProxyGate 127.0.0.1:随机端口
   ├─ 未验证 / VPN 断开 / 出口漂移 ──▶ 立即 TCP RST
   ├─ 遥测域名 / 自环 / QUIC        ──▶ 拨号前丢弃
   └─ 已验证 ──▶ 走系统 VPN（TUN）或空间专属 HTTP / SOCKS5 上游
```

- 默认关闭，每次启动、冻结、熔断、换绑都递增代号；只有 `(空间, 代号)` 匹配的验证结果才能放行，迟到的探测无法重新打开闸门。
- 即使放行也拦截回环、内网、CGNAT、链路本地地址；带凭据的远程上游必须在系统 VPN 加密保护下才可使用。
- 切换空间：冻结 → 断开全部连接 → 换绑 → 重新验证。
- 上游凭据只存 Android Keystore / iOS Keychain（仅本机、首次解锁后），绝不明文落盘或写日志。
- 系统 VPN（TUN）直连时，域名解析到 Clash Fake-IP `198.18.0.0/15` 视为正常；直接填写的保留地址与其余内网地址照旧拦截，多个解析结果先全部校验再优先 IPv4。
- 网络切换由 `AegisNetworkTransitionGuard` 去抖：Android 重复的 `onAvailable` 与 5G 信号抖动不会误触发熔断。

IPv6 泄露实测：先看内核有无 IPv6 路由，再并行探测 3 个端点（4.5 秒超时），按系统错误码区分「已暴露 / 不可达 / 无法判断」；Clash `IP-CIDR6,::/0,REJECT` 或 `dns.ipv6: false` 归为不可达。

## 3. 一键配置（保留用户节点，诚实回报结果）

```text
订阅链接（只存 Keystore / Keychain，界面只显示域名）
  └─ core::generate_clash_managed_profile ──▶ 完整 mihomo 配置「Claude Shield 防护版」
        proxy-providers「我的机场」= 用户订阅 · Claude 组（排除港/中/俄节点）· 节点选择 · fake-ip DNS · MATCH
  └─ 127.0.0.1 一次性地址 + 深链（flclash:// / clashmeta:// / clash:// / stash://install-config）
  └─ 客户端真的下载完 ──▶ isDelivered() ──▶「已导入」；超时 ──▶「没有完成导入」
  └─ 「检测是否生效」= 重新体检：支持地区 + 无 DNS / IPv6 泄露才算通过
```

- 一键只写**完整配置**：规则片段引用的策略组用户配置里未必有（v5.0.2 FlClash `proxy [Claude] not found`），片段只能「复制并打开」。
- 模块类客户端（Shadowrocket / Surge / Loon）装附加模块，不动原有节点；Shadowrocket 模块指向内置 `PROXY` 策略。
- 每一步只有确认后才变绿，绝不按时间猜成功。守护者编号领取失败显示「编号待领取 · 重试」，不显示占位符。

## 4. 代码布局

| 路径 | 内容 |
|---|---|
| `core/src/mobile/` | 闸门、上游、规则生成、扫码协同、手机探测（复用桌面 `purity` / `purity_score` / `gate_policy`） |
| `mobile/core-ffi/` + `mobile/shared/ClaudeShieldMobileCore.h` | 防 panic 的 C ABI 与 Android JNI，头文件与 `lib.rs` 一一对应 |
| `mobile/android/` | Kotlin + Jetpack Compose + AndroidX WebKit；`HorizontalPager` + 跟手液态玻璃底栏（`LiquidGlassBottomBar.kt`）、首次启动 4 步引导（`MobileOnboardingWizard.kt`，雷达顶栏可重开）、全屏扫码层与九品卡面光效 / 纯数学音效（`ui/audio/`） |
| `mobile/ios/` | SwiftUI + WKWebView + App Intents + WidgetKit（XcodeGen `project.yml`） |

构建：推送 `v*` 标签后 CI 自动产出 APK 与未签名 IPA；本地见 `mobile/android/scripts/build-rust-android.sh`、`mobile/ios/scripts/build-rust-ios.sh`。

## 5. iOS 侧载指南

1. 从 Releases 下载 `Claude-Shield-v<版本>-iOS-unsigned.ipa`。
2. 用 **AltStore / SideStore**（Apple ID 自签，免费账号需定期续签）或 **TrollStore**（仅支持的 iOS 版本，永久安装）打开 IPA 安装。
3. 自签包没有 App Group 时，小组件会如实显示「不可用」而不是假数据。
4. 不想侧载？直接用电脑端「扫码给手机体检」，无需安装任何应用。
