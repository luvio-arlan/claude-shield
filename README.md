<p align="center"><img src="./assets/icon.png" width="112" height="112" alt="Claude Shield Icon" /></p>

<h1 align="center">Claude Shield</h1>
<p align="center"><strong>macOS 与 Windows x64 本地网络诊断、进程环境隔离与出口防护工具 · MIT</strong></p>

> [!NOTE]
> 本项目为纯本地系统工程与开源技术分享工具，**不提供、不内置、也不推荐任何代理、VPN、节点或联网通道**，仅在用户自身合法合规的本地网络环境之上运行。

## 6.0 · 防护记录与九景
在「防护记录」按时段或类型查看事件。打开卡册后，用方向键选卡，点击卡片翻面查看本机记录的解锁时间。旧卡缺少日期时会注明。积分取自近 30 天的活动，仅用于解锁卡面。声音在本机合成，可在设置中关闭。

<picture><source media="(prefers-color-scheme: dark)" srcset="./docs/images/gallery-dark.jpg"><img src="./docs/images/gallery.jpg" alt="九景守护卡册，含题句、试听、翻面及佩戴操作"></picture>

[查看九张卡面](./docs/images/nine-scenes.jpg) · macOS 界面使用演示数据，原画由 AI 辅助创作。

## 架构概览

```text
Claude Desktop / Claude Code CLI / Aegis (WebKit · WebView2)
        │  (en-US · 目标时区 · 独立过程组 / 数据容器 · 无 WebRTC)
        ▼
  0ms Fail-Closed 本地闸门 (127.0.0.1:17897 · 16 KiB TLS 对齐缓冲 · 漂移即 TCP RST)
        │
        ├──▶ 用户本地上游端口 (:7897) ──▶ 实测一致出口
        └──▶ macOS pf / Windows WFP 内核防旁路 ──▶ 放行前阻断全球 IPv6 / QUIC / WebRTC / 明文 DNS 旁路
```

## 核心能力（macOS Apple Silicon & Windows x64 双端同等体验）

| 模块 | 实现 | 说明 |
|---|---|---|
| **0ms Fail-Closed 出口闸门** | Rust Tokio 单线程反应堆 | 启动前与唤醒后强制核验出口，单调代次防竞态；路由漂移或休眠切换时 `SO_LINGER(1,0)` 毫秒级断流，兼顾实时语音 WebSocket 低抖动与零泄漏。 |
| **内核级协议防旁路** | macOS `pf` / Windows WFP 服务 | 放行前阻断全局 IPv6、QUIC（UDP/443）、WebRTC STUN/TURN 与物理网卡 DoH/DNS 旁路；Windows 支持 TUN 网卡热变更自动对齐与崩溃自愈，一键无损还原。 |
| **Aegis 独立沙箱浏览器** | WebKit (macOS) / WebView2 (Win) | 单一引擎零 JS 注入：原生时区锁定、语言锁定、强制绑定闸门、iframe/弹窗/权限/本地端口防探测与无痕自动清理，按工作区隔离登录态与缓存。 |
| **多工作区与环境重置** | Rust 原子事务 + 独立工作区 | 双端一致的事务式空间切换与自动回滚、同地区劣化自动换节点与一键切回绑定节点；环境重置严格收敛目录边界并保留 `CLAUDE.md` / `skills/` 个人资产。 |
| **轻量极速与双端自动更新** | 缓存秒开 + 4 源 Hampel-MAD RTT | 瞬态抖动温和复测、控制台按需分包懒加载与托盘缓存秒开；本地进程与调用频次自查（API Key 放行）；GitHub Releases SHA-256 校验与直连容灾自动更新。 |

## 能力边界：只做一件事——本地网络与运行环境配置

| ✅ 本工具负责（本地网络与环境层） | ⚠️ 不在本工具范围内（由使用者自行负责） |
|---|---|
| 校验出口一致性；休眠、断网、路由漂移时不意外直连 | 账号注册信息、付款卡与账单地区等资料 |
| 拦截本机 DNS / IPv6 / QUIC / WebRTC 协议旁路 | 注册与验证相关的手机号等个人凭据 |
| 对齐工作区时区、语言、麦克风 TCC 归属与网络配置 | 遵守所在地法律法规与目标平台使用政策 |
| 隔离多工作区浏览器 Cookie、本地配置与缓存 | 任何上游网络通道的合法性与稳定性 |

## 快速开始与命令行

> macOS 源码构建需 Rust 与 Xcode 命令行工具，Windows x64 构建需 Rust、pnpm 与 NSIS（见 `windows/installer/build-release.ps1`；`mobile/` 已冻结归档）。

```bash
./scripts/check.sh              # 统一门禁（AI 护栏 / Rust clippy & tests / Swift / Windows UI lint & tests）
./scripts/dev-reload.sh         # 本机编译并热重载 macOS 应用

claude-shield detect            # 检测本地出口、端口与时区配置
claude-shield purity            # 出口质量与双通道 DNS / IPv6 旁路体检
claude-shield patrol            # 全链路巡检与环境自愈
claude-shield purify [--apply]  # 工作区残留扫描 / 环境重置
claude-shield usage-guard       # 本地进程与调用频次自查
claude-shield pf-guard status   # 内核防旁路锚点 / WFP 规则状态
claude-shield profile list      # 多工作区配置查看
claude-shield run -- <命令>     # 在 0ms 闸门与隔离环境下运行任意工具
```

## 合法合规与免责声明

1. **技术学习与个人环境配置**：本项目按 MIT 协议开源，仅用于网络工程学习、系统安全研究与个人合法开发环境配置，不提供任何商业服务或托管网站。
2. **无代理与合规要求**：本项目不提供任何联网通道或规避能力。使用者必须遵守所在地法律法规及目标平台服务条款，严禁用于任何违法违规用途；因使用本项目产生的全部风险与责任由使用者自行承担。
3. **非官方声明**：本项目为独立开源实验项目，与 Anthropic PBC 无任何隶属、授权或背书关系；"Claude" 为其注册商标，仅用于描述技术兼容场景。

> AI Agent 协作规范请先读 [AGENTS.md](./AGENTS.md)；界面设计令牌见 [docs/DESIGN_SYSTEM.md](./docs/DESIGN_SYSTEM.md)。
