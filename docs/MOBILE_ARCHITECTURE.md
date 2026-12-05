# Claude Shield 手机端（Android & iOS）

> Android 9+（API 28）为主，iOS 17+（SwiftUI，冻结）；共享 `core/` Rust 内核，由 `scripts/garden_guard/mobile_rules.py`、`mobile_onetap_rules.py` 与 `.github/workflows/build-mobile.yml` 守护。

## 1. 定位：不抢 VPN

手机系统只允许一个 VPN 在线，第三方应用也无法修改官方 Claude App。手机端**不占用 VPN 槽位**，与 Shadowrocket / Clash / Surge / Loon / Sing-box 共存：

- **雷达与隔离浏览器**：伴侣雷达提供 4 源纯净度、DNS / IPv6 泄露（区分「已暴露 / 不可达 / 无法判断」）、API 延迟、防护记录与「一键配置」；Aegis 隔离浏览器每空间独立数据容器（Android `ProfileStore`），流量只经进程内 Rust 0ms 断流闸门。

## 2. 进程内 0ms 断流闸门

Aegis WebView 经系统代理指向本机 `MobileProxyGate`（127.0.0.1 随机端口）：未验证 / VPN 断开 / 出口漂移一律立即 TCP RST；遥测域名、自环、QUIC 在拨号前丢弃；只有已验证才走系统 VPN（TUN）或空间专属上游。

- 默认关闭；每次启动、冻结、熔断、换绑都递增代号，只有 `(空间, 代号)` 匹配的验证结果才放行，迟到探测无法重开闸门。
- 放行后仍拦截回环、内网、CGNAT、链路本地地址；带凭据上游只在系统 VPN 加密下可用。切换空间：冻结 → 断开全部连接 → 换绑 → 重新验证。
- 上游凭据只存 Android Keystore，绝不明文落盘或写日志；Clash Fake-IP `198.18.0.0/15` 视为正常，`AegisNetworkTransitionGuard` 去抖网络切换。

## 3. 一键配置（保留用户节点，诚实回报）

- 只写**完整 mihomo 配置**（用户订阅 + Claude 组排除港/中/俄 + fake-ip DNS + MATCH）；规则片段只能「复制并打开」。
- 经 `127.0.0.1` 一次性地址 + 深链（flclash:// / clashmeta:// / clash:// / stash://install-config）投递；客户端确认下载完才「已导入」，超时如实显示「没有完成导入」。
- 模块类客户端（Shadowrocket / Surge / Loon）装附加模块不动原节点；「检测是否生效」= 重体检：支持地区 + 无 DNS / IPv6 泄露才算通过。

## 4. 代码布局

| 路径 | 内容 |
|---|---|
| `core/src/mobile/` | 闸门、上游、规则生成、扫码协同、手机探测（复用桌面 `purity` / `purity_score` / `gate_policy`） |
| `mobile/core-ffi/` | 防 panic 的 C ABI 与 Android JNI；`mobile/shared/ClaudeShieldMobileCore.h` 与 `lib.rs` 一一对应 |
| `mobile/android/` | Kotlin + Jetpack Compose + AndroidX WebKit；跟手液态玻璃底栏、4 步引导、全屏扫码层 |
| `mobile/ios/` | SwiftUI + WKWebView + App Intents + WidgetKit（XcodeGen；冻结） |
