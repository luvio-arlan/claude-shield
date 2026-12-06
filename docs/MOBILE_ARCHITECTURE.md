# Claude Shield 移动端架构归档（已冻结）

> 状态：**冻结 / 停止扩展**（见 [AGENTS.md](../AGENTS.md) §0），仍由 `./scripts/check.sh` 守护基础构建与跨端契约。

- **定位**：不占用系统 VPN 槽位，作为本机网络诊断与沙箱浏览器伴侣共存于既有网络配置之上。
- **共享内核**：`core/src/mobile/` 复用桌面端 `purity` / `purity_score` / `gate_policy` / `http_single`，经 `mobile/core-ffi/`（`mobile/shared/ClaudeShieldMobileCore.h`）向 Android/iOS 提供防 panic C ABI。
- **进程内闸门**：`MobileProxyGate` 监听本地回环端口，未验证或网络切换时立即 TCP RST；支持 Clash / Shadowrocket / Surge / Loon / Sing-box 规则生成。
- **客户端目录**：`mobile/android/`（Kotlin + Compose）、`mobile/ios/`（SwiftUI + WKWebView，XcodeGen）。
