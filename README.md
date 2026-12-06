<p align="center"><img src="./assets/icon.png" width="128" height="128" alt="Claude Shield Icon" /></p>

<h1 align="center">Claude Shield</h1>

**面向极客与开发者的开源 macOS 本地网络诊断、进程隔离与运行环境配置实验工具（MIT 协议）。** 探索用 Rust + Swift 实现系统级 `pf` 防旁路规则、Fail-Closed 本地出口闸门、独立 WebKit 沙箱容器与多工作区环境对齐，适用于 Claude 桌面端、Claude Code 命令行及网页开发环境的本地一致性调试；支持 GitHub Releases 自动更新与一键无损还原。

> [!NOTE]
> 本项目为纯本地系统工具与开源技术分享，**不提供、不内置、也不推荐任何代理、VPN、节点或联网通道**，仅在用户自身合法合规的网络环境之上运行。

## 能力边界：只做一件事——本地网络与运行环境配置

Claude Shield 只负责本机网络出口一致性与运行环境隔离，不涉及任何网络之外的账号或合规因素：

| ✅ 本工具负责（本地网络与环境层） | ⚠️ 不在本工具范围内（由使用者自行负责） |
|---|---|
| 校验出口一致性；休眠、断网、路由漂移时不意外直连 | 账号注册信息、付款卡与账单地区等资料 |
| 拦截本机 DNS / IPv6 / QUIC / WebRTC 协议旁路 | 注册与验证相关的手机号等个人凭据 |
| 对齐工作区时区、语言与网络环境配置 | 遵守所在地法律法规与目标平台使用政策 |
| 隔离多工作区浏览器 Cookie、本地配置与缓存 | 任何代理/VPN 通道的合法性与稳定性 |

## 技术特性（macOS 极客实验模块）

- **0ms Fail-Closed 出口闸门**：出口状态未验证不放行；检测到路由漂移或休眠唤醒切换时立即阻断非预期连接并中止受管进程。
- **内核级协议防旁路**：通过 macOS `pf` 锚点规则在放行前拦截 IPv6、QUIC、WebRTC 与明文 DNS 旁路，规则透明可查、支持一键还原。
- **Aegis 独立沙箱浏览器**：每个工作区拥有独立 WebKit 数据容器，对齐时区与语言，绝不回落直连，零 JS 注入。
- **多工作区隔离与环境重置**：独立管理浏览器、桌面端与终端配置，支持独立或串行切换出口；环境重置可清理本地缓存与旧设备标识并无损保留 `CLAUDE.md` / `skills/` 等资产，同时记录历史异常网段以防重复配置。
- **网络体检、调用自查与自动更新**：多源出口状态检测 + 双通道 DNS / IPv6 泄露验证；本地进程与调用频次自查，协助开发者遵守上游使用规范（API Key / 内部网关自动放行）；内置 GitHub Releases 自动检查与 SHA-256 校验更新。

## 获取与源码构建（macOS Apple Silicon）

- **GitHub Releases**：下载 macOS 安装包后可在应用内自动检查并校验更新（当前仅维护 macOS 发布；`windows/` 保留跨平台适配供后续迁移）。
- **源码构建**（需要 Rust 与 Xcode 命令行工具）：

```bash
./scripts/check.sh              # 统一质量门禁（Rust / Swift / Guardrails）
./scripts/dev-reload.sh         # 本机编译并热重载 macOS 应用
claude-shield detect            # 检测本机出口、端口与时区配置
claude-shield purity            # 出口质量与 DNS / IPv6 旁路体检
claude-shield patrol            # 全链路巡检与环境自愈
claude-shield purify [--apply]  # 工作区缓存检查 / 环境重置
claude-shield-core usage-guard  # 本地进程与调用频次自查
claude-shield pf-guard status   # 内核防旁路规则状态
claude-shield profile list      # 多工作区配置管理
claude-shield run -- <命令>     # 在 0ms 闸门与隔离环境下运行任意工具
```

## 合法合规与免责声明

1. **技术学习与个人环境配置**：本项目按 MIT 协议开源，仅用于网络工程学习、系统安全研究与个人合法开发环境配置，不提供任何商业服务或托管网站。
2. **无代理与合规要求**：本项目不提供任何联网通道或规避能力。使用者必须遵守所在地法律法规及目标平台服务条款，严禁用于任何违法违规用途；因使用本项目产生的全部风险与责任由使用者自行承担。
3. **非官方声明**：本项目为独立开源实验项目，与 Anthropic PBC 无任何隶属、授权或背书关系；"Claude" 为其注册商标，仅用于描述技术兼容场景。

AI Agent 先读 [AGENTS.md](./AGENTS.md)；界面规范见 [docs/DESIGN_SYSTEM.md](./docs/DESIGN_SYSTEM.md)。
