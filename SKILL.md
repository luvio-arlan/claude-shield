---
name: claude-shield
description: >-
  macOS 与 Windows 原生 Claude Shield v4.5 防封安全套件（共享 Rust 内核 + SwiftUI / Tauri BoardUI 控制台与托盘雷达 + 0ms 断线保护 + 内核级 pf / WFP 防泄露 + Aegis 专属浏览器 + 空间净尘 + 多账号身份空间 + 防护记录看板）的配置与诊断工作流。
  当用户需要配置 Claude Desktop / Claude Code CLI / Claude 网页端网络防封、隔离多账号、检测 IP 纯净度或防止休眠/断网裸连真实 IP 时激活。
---

# Claude Shield v4.5 — macOS · Windows 原生网络安全套件

单进程内嵌 Rust 内核，统一守护 **网页端（Aegis 专属浏览器）+ 终端（Claude Code CLI）+ 桌面端（Claude Desktop）**。退出状态栏 UI 不撤除底层防护。

> **能力边界**：Claude Shield 只负责「网络与运行环境」这一层（出口纯净与稳定、休眠/断网/漂移不裸连、DNS/IPv6/QUIC/WebRTC 不旁路、时区语言一致、多账号隔离）。付款卡与账单地址、注册手机号、账号使用行为、账号间支付关联及违反 Anthropic 使用政策的内容，不在任何网络工具能力范围内，需用户自行把关。

## 核心防线

| 模块 | 机制 |
| --- | --- |
| **0ms 断线保护闸门** | 本地 Rust 闸门（无锁 CAS、断流即发 TCP `RST`、绑定开机 UUID 原子落盘）；首次启动/状态损坏/未验证开机均 fail-closed；确认出口漂移或受限时自动关闭全部 Claude 桌面版与 CLI 进程。 |
| **内核级 `pf` / WFP 防泄露** | macOS：root 独立 helper + `pfctl -E/-X` 引用计数 + 开机 LaunchDaemon；Windows：LocalSystem 系统服务 `ClaudeShieldFirewall` + 原生 WFP 原子事务与实时枚举校验；两平台均在 TUN 放行前阻断公网 IPv6 / QUIC / WebRTC STUN/TURN / 直连 DNS（53/853）。 |
| **Aegis 专属浏览器** | macOS 原生 WebKit / Windows 原生 Win32 + WebView2，每身份独立物理数据容器与标签会话；引擎层锁定目标时区与 `en-US` 语言、禁用非代理 WebRTC、绝不回落直连、原生拦截本地端口扫描与追踪（零 JS 魔改注入）；支持 HTTPS-First、原生下载与闲置休眠。 |
| **空间净尘与身份空间** | 5 步首次引导前置净尘 + 身份空间「净尘换新」；加权痕迹体检 + 符号链接安全路径监狱清理，无损保留 `CLAUDE.md`/`skills/`/`commands/`/`agents/`，Aegis 轮换全新容器并复检；多空间独立出口/节点/数据目录/程序坞图标，切换走原子事务。 |
| **纯净度与延迟监测** | 4 源风控（Scamalytics / ProxyCheck / IPQuery / IPPure）对称 Huber IRLS 加权 + 双通道 EDNS DNS / IPv6 检测，唤醒半就绪定向复核；HTTP/2 热连接直测 API，Hampel-MAD + CUSUM + 真实 P95。 |
| **本地记录与扩展能力** | 本机 `shield-events.jsonl` 仅记录类别与次数；守护者通行证通过本地加盐 SHA-256 领取唯一编号（零 PII）；支持局域网一次性二维码手机体检（共用 S–F 风险等级）与同地区自动换节点（默认仅提醒）。 |

## 安装与部署

### 方式 A：安装包（推荐）

- **macOS**：从 GitHub Releases 下载 **`Claude-Shield-v4.5.8-macOS-arm64.dmg`** 拖入 `/Applications`（首次未公证提示执行 `xattr -cr "/Applications/Claude Shield.app"`），按 **5 步引导向导** 完成前置净尘、代理端口/出口探测与一键部署。
- **Windows x64**：从 GitHub Releases 下载 **`Claude-Shield-v4.5.8-Windows-x64-Setup.exe`** 运行安装（自动安装应用、Aegis 与 `ClaudeShieldFirewall` WFP 系统服务），通过 **5 步引导向导** 一键部署。

### 方式 B：源码部署或命令行

```bash
./scripts/dev-reload.sh
~/.local/bin/claude-shield-core setup --ip "<DEDICATED_IP>" --port "7897" --tz "America/Los_Angeles" --app-path "/Applications/Claude Shield.app"
sudo ~/.local/bin/claude-shield-core pf-guard enable --port 7897
```

## 代理客户端建议（Clash Verge Rev / Mihomo）

1. 开启 TUN 模式（`gvisor` 或 `system` 栈 + `dns-hijack`），保证代理与全局出口一致。
2. 关闭 IPv6（`ipv6: false`），配合 `pf` 杜绝原生 IPv6 旁路。
3. 使用 Fake-IP + 海外加密 DNS（DoH/DoT）。

## 常用诊断与验收命令

```bash
~/.local/bin/claude-shield-core --version
~/.local/bin/claude-shield-core gate --json
~/.local/bin/claude-shield-core telemetry --json
~/.local/bin/claude-shield-core purity --json
~/.local/bin/claude-shield-core purify --json              # 加 --apply 执行净尘与复检
~/.local/bin/claude-shield-core pf-guard status --json
"/Applications/Aegis.app/Contents/MacOS/Aegis" --smoke-test https://claude.ai/cdn-cgi/trace
"/Applications/Aegis.app/Contents/MacOS/Aegis" --smoke-test https://claude.ai/login --smoke-settle 25
~/.local/bin/claude-shield-core uninstall --remove-app     # 一键无损卸载还原
```
