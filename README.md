<p align="center">
  <img src="./assets/icon.png" width="128" height="128" alt="Claude Shield Icon" />
</p>

<h1 align="center">Claude Shield</h1>

<p align="center">
  <strong>下载即用的 macOS · Windows · 手机端 Claude 网络安全套件</strong><br/>
  Rust 共享内核 · Aegis 专属浏览器 · 0ms 断线保护 · 内核级防泄露 · 多账号身份空间 · 空间净尘
</p>

<p align="center">
  <a href="https://github.com/luvio-arlan/claude-shield/releases/latest"><img src="https://img.shields.io/github/v/release/luvio-arlan/claude-shield?style=for-the-badge&color=D97655&label=Download%20Latest" alt="Download Latest Release" /></a>
  <a href="https://claudeshield.cn/"><img src="https://img.shields.io/badge/Website-claudeshield.cn-1F2937?style=for-the-badge" alt="Official Website" /></a>
  <img src="https://img.shields.io/badge/License-MIT-3B82F6?style=for-the-badge" alt="MIT License" />
</p>

<p align="center"><img src="./assets/showcase-hero.png" width="100%" alt="Claude Shield — Studio 控制台与菜单栏雷达" /></p>

<table>
  <tr>
    <td width="50%" align="center"><img src="./assets/screenshot-console-radar.png" alt="实时雷达" /><br/><sub><b>实时雷达</b> · 双通道出口 + API 延迟曲线</sub></td>
    <td width="50%" align="center"><img src="./assets/screenshot-console-purity.png" alt="纯净度体检" /><br/><sub><b>纯净度体检</b> · 4 源风控融合 + DNS / IPv6 泄露检测</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="./assets/screenshot-console-events.png" alt="防护记录" /><br/><sub><b>防护记录</b> · 仅存本机，不记网址</sub></td>
    <td align="center"><img src="./assets/screenshot-phone-check.png" alt="扫码给手机体检" /><br/><sub><b>扫码给手机体检</b> · 与电脑共用 S–F 风险等级</sub></td>
  </tr>
</table>

## 它解决什么

休眠唤醒时真实 IP 抢先重连、时区语言与出口不一致、自动更新后误点原版 `Claude.app`、IPv6 / QUIC / WebRTC / 明文 DNS 旁路、多账号串号与节点悄悄劣化。Claude Shield 用一套 Rust 内核同时守护 **Claude 桌面版、Claude Code 命令行和网页端**，5 步引导 30 秒部署，随时一键无损卸载。

## 能力边界：我们只做一件事，并把它做到极致

> [!IMPORTANT]
> Claude Shield 只负责「网络与运行环境」：请求从干净、稳定、前后一致的出口发出。网络之外的风控因素不在任何网络工具的能力范围内。

| ✅ Claude Shield 负责 | ⚠️ 需要你自己把关 |
|---|---|
| 出口 IP 纯净与稳定；休眠、断网、漂移瞬间不裸连 | 付款卡的发卡地区与账单地址 |
| DNS / IPv6 / QUIC / WebRTC 不旁路 | 注册与验证用的手机号 |
| 时区、语言与出口地区一致 | 账号使用行为与账号间支付关联 |
| 多账号 Cookie 与配置隔离 | 违反 Anthropic 使用政策的内容 |

## 核心能力

- **0ms 断线保护**：出口未验证一律不放行；确认漂移即刻断开所有连接并关闭 Claude 进程。
- **内核级防泄露**：macOS `pf` / Windows WFP 在代理放行前拦截 IPv6、QUIC、WebRTC 与直连 DNS，控制台可查、一键还原。
- **Aegis 专属浏览器**：每个身份空间独立数据容器，引擎层锁定时区与语言，绝不回落直连，零 JS 注入。
- **空间净尘与多身份**：清理旧号痕迹并无损保留 `CLAUDE.md` / `skills/` 等个人资产；空间之间出口、节点、数据完全隔离。
- **诚实的纯净度与延迟**：4 源风控加权融合 + 双通道 DNS / IPv6 检测；唤醒未就绪时如实标注，不虚标绿灯。
- **手机端**：Android / iOS 伴侣应用不抢占现有 VPN，提供纯净度雷达、5 款代理客户端防泄露规则与隔离浏览器。

## 安全与隐私

- **管理员权限只交给应用本体**：开启系统防火墙时，只运行签在应用包内的组件，从不执行用户目录里可被替换的文件。
- **更新从不盲装**：只接受 GitHub 官方地址的安装包，缺少或对不上 SHA-256 校验文件即中止，替换前再校验代码签名。
- **不收集身份**：守护者编号只上传本机硬件标识的单向摘要；服务端不存 IP、不写访问日志，限流盐值只在内存。
- **手机体检用完即焚**：中转只在内存里保留最长 5 分钟，提交即销毁，打分仍在你的电脑上完成。
- **规则写进门禁**：以上承诺都由 `scripts/garden_guard/` 的确定性规则守护，任何改动违背即无法合入。

## 下载安装

从 **[GitHub Releases](https://github.com/luvio-arlan/claude-shield/releases/latest)** 下载：

| 系统 | 文件 | 说明 |
|---|---|---|
| macOS 13+ (Apple Silicon) | `Claude-Shield-v5.0.9-macOS-arm64.dmg` | 拖入「应用程序」；未公证提示时运行 `xattr -cr "/Applications/Claude Shield.app"` |
| Windows 10/11 x64 | `Claude-Shield-v5.0.9-Windows-x64-Setup.exe` | 同时安装 Aegis 与防火墙服务；另有便携 `.zip` |
| Android 9+ | `Claude-Shield-v5.0.9-Android.apk` | 直装 |
| iOS 17+ | `Claude-Shield-v5.0.9-iOS-unsigned.ipa` | 用 AltStore / SideStore / TrollStore 自签，见 [手机端说明](./docs/MOBILE_ARCHITECTURE.md) |

首次打开进入 **5 步引导**：自动识别代理端口与出口地区 → 可选空间净尘 → 确认并一键部署全部防线。关闭菜单栏界面不会撤除底层防护。

卸载：「系统设置 → 向导与卸载 → 卸载并还原」，或运行 `claude-shield uninstall --remove-app`。

## 命令行

```bash
claude-shield detect                  # 探测代理端口、出口 IP 与时区
claude-shield purity                  # 纯净度与 DNS / IPv6 泄露体检
claude-shield patrol                  # 全链路巡检与自愈
claude-shield purify [--apply]        # 旧号痕迹体检 / 执行净尘
claude-shield pf-guard status         # 内核防泄露状态
claude-shield profile list            # 身份空间管理
claude-shield run -- <命令>           # 在 0ms 闸门与硬代理环境下运行任意 SDK/工具/脚本
```

## 源码开发

需要 Rust、Xcode 命令行工具（macOS），或 VS C++ Build Tools + Node 22 + pnpm + NSIS（Windows）。

```bash
./scripts/check.sh              # 统一质量门禁（Windows：./scripts/check.ps1）
./scripts/dev-reload.sh         # 本机编译并热重载
bash scripts/build-release.sh 5.0.9
bash scripts/publish-release.sh 5.0.9   # 标签 CI 通过后：发布六个安装包 + 校验文件，并验证下载
```

贡献者与 AI Agent 请先读 [AGENTS.md](./AGENTS.md)；界面规范见 [docs/DESIGN_SYSTEM.md](./docs/DESIGN_SYSTEM.md)；运维见 [docs/OPS.md](./docs/OPS.md)；Agent Skill 见 [SKILL.md](./SKILL.md)。

## License

MIT
