<p align="center">
  <img src="./assets/icon.png" width="128" height="128" alt="Claude Shield Icon" />
</p>

<h1 align="center">Claude Shield</h1>

<p align="center">
  <strong>下载即用的 macOS · Windows 原生 Claude 网络安全套件</strong><br/>
  Rust 共享内核 · Aegis 专属浏览器（WebKit / WebView2）· 空间净尘 · 多账号身份空间 · 内核级 pf / WFP 防泄露 · 托盘雷达与控制台
</p>

<p align="center">
  <a href="https://github.com/luvio-arlan/claude-shield/releases/latest">
    <img src="https://img.shields.io/github/v/release/luvio-arlan/claude-shield?style=for-the-badge&color=D97655&label=Download%20Latest" alt="Download Latest Release" />
  </a>
  <a href="https://claudeshield.cn/">
    <img src="https://img.shields.io/badge/Website-claudeshield.cn-1F2937?style=for-the-badge" alt="Official Website" />
  </a>
  <img src="https://img.shields.io/badge/macOS-13.0%2B%20Apple%20Silicon-111111?style=for-the-badge&logo=apple" alt="macOS 13+" />
  <img src="https://img.shields.io/badge/Windows-10%2F11%20x64-0078D4?style=for-the-badge&logo=windows11" alt="Windows 10/11 x64" />
  <img src="https://img.shields.io/badge/Core-Rust%20%2B%20SwiftUI%20%2F%20Tauri-000000?style=for-the-badge&logo=rust" alt="Rust + SwiftUI / Tauri" />
  <img src="https://img.shields.io/badge/License-MIT-3B82F6?style=for-the-badge" alt="MIT License" />
</p>

<p align="center">
  <img src="./assets/showcase-hero.png" width="100%" alt="Claude Shield — macOS 原生 Studio 控制台与菜单栏雷达" />
</p>

---

## 界面预览

<table>
  <tr>
    <td width="64%" align="center">
      <img src="./assets/screenshot-console-radar.png" alt="Studio 控制台 — 实时雷达" /><br/>
      <sub><b>Studio 控制台 · 实时雷达</b>（双通道出口监控 + API 实时延迟曲线 + 防线矩阵）</sub>
    </td>
    <td width="36%" align="center">
      <img src="./assets/screenshot-menubar-radar.png" alt="菜单栏即时雷达 Popover" /><br/>
      <sub><b>菜单栏雷达</b>（缓存瞬开 · 一键启动桌面版 / Aegis / 测速）</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="./assets/screenshot-console-purity.png" width="84%" alt="Studio 控制台 — 多源 IP 纯净度体检" /><br/>
      <sub><b>多源 IP 纯净度体检</b>（4 源风控加权融合 + 双通道 EDNS DNS / IPv6 零泄露检测）</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="./assets/screenshot-console-events.png" alt="防护记录 — 本机自动保护时间线" /><br/>
      <sub><b>防护记录</b>（自动断流与恢复、拦截计数、纯净度变化 · 仅存本机，不记网址）</sub>
    </td>
    <td width="50%" align="center">
      <img src="./assets/screenshot-phone-check.png" alt="扫码给手机体检" /><br/>
      <sub><b>扫码给手机体检</b>（与 Mac 共用 S–F 风险等级，逐项扣分可见）</sub>
    </td>
  </tr>
</table>

---

## 为什么需要 Claude Shield？

使用 **Claude Desktop**、**Claude Code CLI** 与 **Claude 网页端** 时，网络风险通常来自容易忽略的系统细节：

- **休眠唤醒裸连**：Mac 唤醒时物理网卡先于 TUN 恢复，后台进程瞬间用真实 IP 重连。
- **时区与语言冲突**：出口在海外，但进程时区为 `Asia/Shanghai`、语言为中文，且遥测持续上报。
- **误触原版图标**：桌面端自动更新后在 `/Applications` 重新生成原版 `Claude.app`，点击即绕过代理参数。
- **旁路泄露**：IPv6、QUIC/UDP、WebRTC 或明文 DNS 绕过代理直连。
- **多账号串号与节点劣化**：共享 Cookie/数据目录，或出口风控分升高却未察觉。

Claude Shield 以 **共享原生 Rust 安全内核** 分别搭配 **macOS（SwiftUI + WebKit Aegis + `pf`）** 与 **Windows x64（Tauri v2 BoardUI + Win32/WebView2 Aegis + 原生 WFP 系统服务）**，统一覆盖三端且零虚拟机损耗；通过 **5 步引导向导** 30 秒完成净尘与部署，不需要时可 **一键无损卸载还原**。

---

## 能力边界：我们只做一件事，并把它做到极致

> [!IMPORTANT]
> **Claude Shield 只负责「网络与运行环境」这一层。** 它确保请求从干净、稳定、前后一致的出口发出，绝不因系统细节暴露真实环境；网络之外的账号风控因素不在任何网络工具的能力范围内。

| ✅ Claude Shield 负责 | ⚠️ 需要你自己把关 |
|---|---|
| 出口 IP 纯净度与稳定性 | 付款卡的发卡地区与账单地址 |
| 休眠唤醒、断网、节点漂移瞬间的裸连 | 注册与验证用的手机号 |
| DNS / IPv6 / QUIC / WebRTC 旁路泄露 | 账号使用行为（频繁切换、共享、批量注册） |
| 时区、语言与出口地区一致 | 多个账号之间的支付与身份关联 |
| 多账号之间的 Cookie 与配置隔离 | 违反 Anthropic 使用政策的内容 |

---

## 核心能力

| 模块 | 机制与亮点 |
| --- | --- |
| **0ms 断线保护闸门** | 无锁 CAS 控制字；断网先发 TCP `RST` 再原子落盘；首次启动、状态损坏或未验证的开机状态一律保持关闭（fail-closed）；确认出口漂移或受限时自动关闭全部 Claude 桌面版与 CLI 进程。 |
| **内核级 `pf` / WFP 防泄露** | macOS：root 独立 helper + `pfctl -E/-X` 引用计数 + 开机 LaunchDaemon；Windows：LocalSystem 系统服务 `ClaudeShieldFirewall` + 原生 WFP 原子事务与实时枚举校验。两平台均在 TUN 放行前阻断 IPv6 / QUIC / WebRTC / 直连 DNS，控制台实时可查、一键还原。 |
| **Aegis 专属浏览器** | macOS 原生 WebKit / Windows 原生 Win32 + Edge WebView2，每空间独立物理数据容器与标签会话；引擎层锁定时区与 `en-US` 语言、禁用非代理 WebRTC、绝不回落直连、原生拦截本地端口扫描与追踪（零 JS 魔改注入）；支持 HTTPS-First、原生下载与闲置休眠。 |
| **空间净尘与身份空间** | 内置加权痕迹体检与 6 工序崩溃安全清理，无损保留 `CLAUDE.md` / `skills/` / `commands/` / `agents/`，Aegis 轮换全新容器并二次独立复检；多账号空间独立出口、节点绑定、数据目录与专属程序坞图标，切换走原子事务。 |
| **纯净度与延迟监测** | 4 源风控（Scamalytics / ProxyCheck / IPQuery / IPPure）对称 Huber IRLS 加权 + 双通道 EDNS DNS / IPv6 检测，唤醒半就绪定向复核不虚标绿灯；HTTP/2 热连接直测 API，Hampel-MAD + CUSUM + 真实 P95。 |
| **后台低耗架构** | 仅向界面传输代理组当前选择（不复制整张节点表）；窗口被遮挡时自动降回后台低频节奏；安装包校验采用 256 KiB 分块流式 SHA-256；支持同地区自动换节点（默认仅提醒）。 |
| **防护记录与手机体检** | 本机 `shield-events.jsonl` 仅记事件类别与次数；3D 像素小 C 守护者通行证通过本地加盐 SHA-256 领取全球唯一顺号（零 PII，`server/guardian-registry/` 开源可审）；局域网一次性二维码支持给手机体检，共用 S–F 风险等级。 |

---

## 30 秒开箱即用

### 1. 下载安装

前往 **[GitHub Releases 最新版本](https://github.com/luvio-arlan/claude-shield/releases/latest)** 按系统下载：

- **macOS (Apple Silicon, macOS 13+)**：
  - **`Claude-Shield-v4.5.8-macOS-arm64.dmg`**（双击拖入 `Applications`，内置 Aegis 浏览器会自动同步安装）
  - 首次未公证提示放行一次即可：`xattr -cr "/Applications/Claude Shield.app"`
- **Windows (Win10 2004+ / Win11 x64)**：
  - **`Claude-Shield-v4.5.8-Windows-x64-Setup.exe`**（推荐：完整安装应用、Aegis 与 `ClaudeShieldFirewall` WFP 内核防泄露服务）
  - 或 **`Claude-Shield-v4.5.8-Windows-x64.zip`**（便携压缩包）
  - 首次运行如遇 Windows SmartScreen 提示，点击「更多信息 → 仍要运行」即可。
- **移动端（Android 9+ / iOS 17+，开源直发 · 不抢占现有 VPN 槽位）**：
  - **Android**：正式签名 Release 为 `Claude-Shield-v4.5.8-Android.apk`（需配置发布签名密钥并通过 `apksigner verify` 后方可直装；PR/未签名构建显式标注 `-unsigned.apk`；含 4 源纯净度雷达、5 大客户端防泄露规则导出、低功耗通知栏切网雷达、Aegis 多号隔离浏览器与 0ms 本地断流闸门、桌面扫码协同）
  - **iOS 17+**：`Claude-Shield-v4.5.8-iOS-unsigned.ipa`（未签名开源包供 AltStore / SideStore / TrollStore 自签；含原生 SwiftUI 控制台、iOS 17 `WKWebsiteDataStore` 物理多容器 Aegis、Apple 快捷指令「先检后开」门禁与打开官方 Claude 即时提醒、WidgetKit 桌面小组件；普通 iOS 用户仍可继续免安装使用桌面端「扫码给手机体检」）
  - 移动端架构与 OS 能力边界见 [docs/MOBILE_ARCHITECTURE.md](./docs/MOBILE_ARCHITECTURE.md)。

### 2. 五步引导向导

首次打开自动进入 **5 步引导向导**（欢迎 → 空间净尘 → 出口与身份 → 防护策略 → 准备就绪），之后可随时在「系统设置 → 向导与卸载」重放：

1. 自动扫描本机代理端口（Clash Verge Rev `7897`、ClashX `7890`、Surge `6152` 等）、核验代理/TUN 一致性并匹配地区时区。
2. 按需一键「空间净尘」，清理旧号关联痕迹并无损保留个人工程资产。
3. 透明确认并部署：原版 `Claude.app` 隐藏、CLI 门禁与 IPv4 优先、Aegis 浏览器与登录接管、0ms 断线保护、内核级 `pf` 防泄露、Seatbelt 沙盒与定时巡检。

> **关闭状态栏 UI 不会撤除底层防护**：0ms 闸门、`pf` 防火墙、CLI 门禁、原版隐藏与定时巡检均独立运行。

### 3. 一键无损卸载

在 App 内「系统设置 → 向导与卸载 → **卸载并还原**」，或终端运行：

```bash
claude-shield uninstall --remove-app
# 或 bash scripts/uninstall.sh
```

完整还原原版 `Claude.app`、系统默认浏览器、`~/.claude/settings.json`、`pf` 规则与 LaunchDaemon/LaunchAgents、Shell PATH 注入块及本地配置。

---

## 终端命令 (`claude-shield`)

```bash
claude-shield detect                  # 探测本地代理端口、出口 IP 与归属时区
claude-shield purity                  # 4 源风控融合 + 双通道 DNS/IPv6 纯净度体检
claude-shield patrol                  # 全链路安全巡检与防线自愈
claude-shield purify                  # 体检本机旧号痕迹（加 --apply 执行净尘与复检）
claude-shield pf-guard status         # 查看内核级 pf 防泄露实时状态与规则
claude-shield profile list            # 查看与管理多账号身份空间
claude-shield aegis open --url https://claude.ai/
claude-shield uninstall --remove-app  # 一键无损卸载还原
```

---

## 源码编译与开发

> 环境要求：
> - **macOS**：macOS 13+（编译 Aegis 需 macOS 14 SDK）、Xcode Command Line Tools、Rust 工具链（`rustup`）。
> - **Windows**：Windows 10/11 x64、Visual Studio C++ Build Tools、Rust MSVC 工具链、Node 22 + pnpm 12、NSIS（用于打包 `Setup.exe`）。
> - 架构与运维细节见 [AGENTS.md](./AGENTS.md) 与 [docs/OPS.md](./docs/OPS.md)。

```bash
git clone https://github.com/luvio-arlan/claude-shield.git
cd claude-shield

# macOS
./scripts/check.sh                 # 统一质量门禁（Guardrails + 注册服务单测 + Clippy + Rust 单测 + 双 App 类型检查）
./scripts/dev-reload.sh            # 本地编译并热重载到 /Applications
./scripts/stats.sh                 # 查看去重设备数与 Release 下载统计
bash scripts/build-release.sh 4.5.8 # 打包 macOS .app / .dmg / .zip 与 SHA256SUMS.txt

# Windows (PowerShell)
./scripts/check.ps1                         # Windows 统一质量门禁（Guardrails + Rust + WFP + Aegis + Tauri + 前端）
./windows/installer/build-release.ps1       # 打包 Windows Setup.exe + 便携 ZIP 与 SHA256SUMS-Windows.txt

# 移动端（Android & iOS — CI 自动出包：.github/workflows/build-mobile.yml）
bash mobile/android/scripts/build-rust-android.sh   # 编译 Android JNI（需 Android NDK + cargo-ndk）
bash mobile/ios/scripts/build-rust-ios.sh           # 编译 iOS Staticlib（需 Xcode + XcodeGen）
```

> 可选 Developer ID 签名与公证（凭据仅存钥匙串）：
> ```bash
> xcrun notarytool store-credentials claude-shield-notary
> SHIELD_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" \
> SHIELD_NOTARY_PROFILE=claude-shield-notary \
> bash scripts/build-release.sh 4.5.8
> ```
>
> AI Agent Skill：同步根目录 [SKILL.md](./SKILL.md) 至 `~/.claude/skills/claude-shield/SKILL.md` 即可。

## License

MIT
