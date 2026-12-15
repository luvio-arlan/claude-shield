<p align="center"><img src="./assets/icon.png" width="112" height="112" alt="Claude Shield Icon" /></p>

<h1 align="center">Claude Shield</h1>
<p align="center"><strong>macOS Apple Silicon 与 Windows x64 本地网络诊断、进程环境隔离与出口防护工具 · MIT</strong></p>
<p align="center">
  <a href="https://github.com/luvio-arlan/claude-shield/releases/latest">下载最新版本</a> ·
  <a href="./CHANGELOG.md">更新日志</a> ·
  <a href="./docs/ARCHITECTURE.md">架构规范</a> ·
  <a href="./AGENTS.md">AI 协作入口</a>
</p>

> [!NOTE]
> 本项目为纯本地系统工程与开源技术分享工具，**不提供、不内置、也不推荐任何代理、VPN、节点或联网通道**，仅在用户自身合法合规的本地网络环境之上运行。

## 控制台、防护记录与九景藏馆

macOS（原生 SwiftUI + AppKit 液态玻璃）与 Windows x64（Tauri v2 + React/BoardUI）共享单一 Rust 核心与设计令牌源（`design/tokens.json`），空闲零 CPU 占用。在「防护记录」可按时段查看稳定度状态胶囊、面积曲线、成因分布与事件明细；在「九景藏馆」可通过方向键切换卡面并点击翻面鉴赏诗句与本地合成声景（积分仅源于近 30 天本地记录，仅用于解锁卡面，可在设置中静音）。

<picture><source media="(prefers-color-scheme: dark)" srcset="./docs/images/gallery-dark.jpg"><img src="./docs/images/gallery.jpg" alt="九景守护卡册，含题句、试听、翻面及佩戴操作"></picture>

[查看九张卡面](./docs/images/nine-scenes.jpg) · 界面展示使用演示数据，原画由 AI 辅助创作。

## 架构概览

```text
Claude Desktop / Claude Code CLI / Aegis (WebKit · WebView2)
        │  (en-US · 目标时区 · 独立进程组 / 数据容器 · 无 WebRTC)
        ▼
  0ms Fail-Closed 本地闸门 (默认 127.0.0.1:17897 · 冲突自动避让 · 漂移即 TCP RST)
        │
        ├──▶ 用户本地上游端口 (:7897) ──▶ 实测一致出口
        └──▶ macOS pf / Windows WFP 内核防旁路 ──▶ 放行前阻断全球 IPv6 / QUIC / WebRTC / 明文 DNS 旁路
```

## 核心能力（macOS Apple Silicon & Windows x64 双端对等）

| 模块 | 实现 | 说明 |
|---|---|---|
| **0ms Fail-Closed 出口闸门** | Rust Tokio 单线程反应堆 | 启动与唤醒前强制核验出口，单调代次防竞态；漂移或休眠切换时 `SO_LINGER(1,0)` 毫秒级断流，并支持本地端口冲突自动避让与无感自愈。 |
| **内核级协议防旁路** | macOS `pf` / Windows WFP 服务 | 放行前阻断全局 IPv6、QUIC（UDP/443）、WebRTC STUN/TURN 与物理网卡 DoH/DNS 旁路；Windows 支持 TUN 网卡热变更自动对齐与崩溃自愈，一键无损还原。 |
| **Aegis 独立沙箱浏览器** | WebKit (macOS) / WebView2 (Win) | 零 JS 注入原生隔离：时区/语言锁定、强制绑定闸门、iframe/弹窗/权限/本地端口防探测、隐私窗口无痕清理与按工作区物理隔离数据存储。 |
| **多工作区与原子环境净尘** | Rust 原子事务 + 独立工作区 | 事务式空间切换与断电自动回滚、同地区劣化换节点与一键回切；环境重置严格收敛目录边界并保留 `CLAUDE.md` / `skills/` 等个人资产。 |
| **轻量极速与双端自动更新** | 零空转渲染 + 4 源 Hampel-MAD RTT | macOS 静置 0.0% CPU、Windows 隐藏窗口销毁 WebView 回收内存；GitHub Releases 双端 `SHA256SUMS` 强校验自动更新。 |

## 能力边界：只做一件事——本地网络与运行环境配置

| ✅ 本工具负责（本地网络与环境层） | ⚠️ 不在本工具范围内（由使用者自行负责） |
|---|---|
| 校验出口一致性；休眠、断网、路由漂移时不意外直连 | 账号注册信息、付款卡与账单地区等资料 |
| 拦截本机 DNS / IPv6 / QUIC / WebRTC 协议旁路 | 注册与验证相关的手机号等个人凭据 |
| 对齐工作区时区、语言、麦克风权限归属与网络配置 | 遵守所在地法律法规与目标平台使用政策 |
| 隔离多工作区浏览器 Cookie、本地配置与缓存 | 任何上游网络通道的合法性与稳定性 |

## 安装、开发与命令行

- **直接安装**：前往 [GitHub Releases](https://github.com/luvio-arlan/claude-shield/releases/latest) 下载 macOS（`.dmg` / `.zip`）或 Windows x64（`Setup.exe` / 便携 `.zip`），并按 `SHA256SUMS*.txt` 校验完整性。
- **源码构建前提**：macOS 需 Rust（见 `rust-toolchain.toml`）与 Xcode Command Line Tools；Windows x64 需 Rust、Node 22 + pnpm 与 NSIS 3（详见 [docs/RELEASE.md](./docs/RELEASE.md)；`mobile/` 已归档冻结）。

```bash
# 统一工程入口（也可使用 make dev / lint / test / build）
./scripts/shield.sh dev           # 本机编译并热重载桌面端
./scripts/shield.sh lint          # AI 护栏、clippy -D warnings、swiftc、tsc & eslint
./scripts/shield.sh test          # 全量阻断门禁与性能预算校验（scripts/check.sh / check.ps1）
./scripts/shield.sh build         # 全量门禁 + 打包发布产物

# 常用 CLI 命令
claude-shield detect              # 检测本地出口、端口与时区配置
claude-shield purity              # 出口质量与双通道 DNS / IPv6 旁路体检
claude-shield patrol              # 全链路巡检与环境自愈
claude-shield purify [--apply]    # 工作区残留扫描 / 原子环境重置
claude-shield usage-guard         # 本地进程与调用频次自查
claude-shield pf-guard status     # 内核防旁路锚点 / WFP 规则状态
claude-shield profile list        # 多工作区配置查看
claude-shield run -- <命令>       # 在 0ms 闸门与隔离环境下运行任意工具
```

## 文档导航（一个主题，一份权威文档）

| 主题 | 权威文档 |
|---|---|
| AI 协作与工程入口 | [AGENTS.md](./AGENTS.md) |
| 架构分层、双端对等与冻结边界 | [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) |
| 设计体系、令牌与九景规范 | [docs/DESIGN_SYSTEM.md](./docs/DESIGN_SYSTEM.md) · [`design/tokens.json`](./design/tokens.json) |
| 性能基线与资源预算 | [docs/PERFORMANCE.md](./docs/PERFORMANCE.md) · [`perf/budget.json`](./perf/budget.json) |
| 发版、打包、签名与回滚 | [docs/RELEASE.md](./docs/RELEASE.md) |
| 版本变更历史 | [CHANGELOG.md](./CHANGELOG.md) |

## 合法合规与免责声明

1. **技术学习与个人环境配置**：本项目按 MIT 协议开源，仅用于网络工程学习、系统安全研究与个人合法开发环境配置，不提供任何商业服务或托管网站。
2. **无代理与合规要求**：本项目不提供任何联网通道或规避能力。使用者必须遵守所在地法律法规及目标平台服务条款，严禁用于任何违法违规用途；因使用本项目产生的全部风险与责任由使用者自行承担。
3. **非官方声明**：本项目为独立开源实验项目，与 Anthropic PBC 无任何隶属、授权或背书关系；"Claude" 为其注册商标，仅用于描述技术兼容场景。
