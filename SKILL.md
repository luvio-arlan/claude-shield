---
name: claude-shield
description: >-
  Claude Shield v5.0 网络安全套件（macOS / Windows / 手机端，共享 Rust 内核：0ms 断线保护、内核级 pf / WFP 防泄露、Aegis 专属浏览器、空间净尘、多账号身份空间）的安装、配置与诊断工作流。
  当用户需要为 Claude 桌面版 / Claude Code / 网页端配置网络防护、隔离多账号、检测 IP 纯净度或防止休眠断网裸连时激活。
---

# Claude Shield v5.0

一个 Rust 内核同时守护网页端（Aegis）、命令行（Claude Code）和桌面版；关闭菜单栏界面不撤除底层防护。

> **能力边界**：只负责网络与运行环境（出口纯净稳定、不裸连、不旁路、时区语言一致、多账号隔离）。付款卡与账单地址、注册手机号、账号使用行为及违反 Anthropic 使用政策的内容需用户自行把关；永远不承诺账号不会被封。

## 安装

- **macOS**：下载 `Claude-Shield-v5.0.9-macOS-arm64.dmg` 拖入「应用程序」（未公证时 `xattr -cr "/Applications/Claude Shield.app"`），按 5 步引导部署。
- **Windows**：运行 `Claude-Shield-v5.0.9-Windows-x64-Setup.exe`，按 5 步引导部署。
- **源码 / 命令行**：

```bash
./scripts/dev-reload.sh
~/.local/bin/claude-shield-core setup --ip "<DEDICATED_IP>" --port 7897 --tz "America/Los_Angeles" --app-path "/Applications/Claude Shield.app"
sudo ~/.local/bin/claude-shield-core pf-guard enable --port 7897
```

## 代理客户端建议（Clash Verge Rev / Mihomo）

开启 TUN（`gvisor` 或 `system` + `dns-hijack`）；关闭 IPv6（`ipv6: false`）；使用 Fake-IP + 海外加密 DNS。

## 诊断

```bash
~/.local/bin/claude-shield-core gate --json          # 闸门状态
~/.local/bin/claude-shield-core purity --json        # 纯净度与泄露体检
~/.local/bin/claude-shield-core purify --json        # 痕迹体检（--apply 执行净尘）
~/.local/bin/claude-shield-core pf-guard status --json
~/.local/bin/claude-shield-core uninstall --remove-app
```
