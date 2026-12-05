<p align="center"><img src="./assets/icon.png" width="128" height="128" alt="Claude Shield Icon" /></p>

<h1 align="center">Claude Shield</h1>

**个人自用的 macOS · 安卓 Claude 网络安全套件（私有仓库，不对外发布）。** 守护 **Claude 桌面版、Claude Code 命令行和网页端**：解决休眠唤醒真实 IP 抢先重连、时区语言与出口不一致、IPv6 / QUIC / WebRTC / 明文 DNS 旁路、多账号串号与节点劣化，30 秒部署，一键无损卸载。

## 能力边界：我们只做一件事，并把它做到极致

> [!IMPORTANT]
> Claude Shield 只负责「网络与运行环境」：请求从干净、稳定、前后一致的出口发出。网络之外的风控因素不在任何网络工具的能力范围内。

| ✅ Claude Shield 负责 | ⚠️ 需要你自己把关 |
|---|---|
| 出口 IP 纯净稳定；休眠、断网、漂移瞬间不裸连 | 付款卡的发卡地区与账单地址 |
| DNS / IPv6 / QUIC / WebRTC 不旁路 | 注册与验证用的手机号 |
| 时区、语言与出口地区一致 | 账号使用行为与账号间支付关联 |
| 多账号 Cookie 与配置隔离 | 违反 Anthropic 使用政策的内容 |

## 核心能力

- **0ms 断线保护**：出口未验证不放行；确认漂移即刻断开连接并关闭 Claude 进程。
- **内核级防泄露**：macOS `pf` / Windows WFP 在放行前拦截 IPv6、QUIC、WebRTC 与直连 DNS，可查、可一键还原。
- **Aegis 专属浏览器**：每空间独立数据容器，锁定时区与语言，绝不回落直连，零 JS 注入。
- **身份空间**：独立保存浏览器、桌面版与终端登录；支持独立出口，或在独享干净 IP 下串行轮换（切换时自动关闭旧空间进程）；净尘换新深度清理 `Claude-3p`、设备标识与终端缓存并无损保留 `CLAUDE.md` / `skills/` 等资产，同时记录烧脏 IP 与 `/24` 网段防短期同段重开。
- **诚实体检与用法守则**：4 源风控融合 + 双通道 DNS / IPv6 检测，未就绪时如实标注；用法守则识别外部 AI 后台代跑订阅账号与异常爆量，净尘后 72 小时自动收紧新号养号期用量/缓存/调用频次提醒，支持严格模式直接拦截（API Key / 公司网关调用自动放行）。

## 安装到自己的设备（只自用，不发布安装包，见 [AGENTS.md](./AGENTS.md) §0）

| 设备 | 怎么装 |
|---|---|
| Mac（Apple Silicon） | `./scripts/dev-reload.sh` 本机编译并安装 |
| 安卓手机 | `gh workflow run build-mobile.yml` 云端编译，再 `gh run download -n claude-shield-android-apk` 装 APK |

## 命令行

```bash
claude-shield detect                  # 代理端口、出口 IP 与时区
claude-shield purity                  # 纯净度与 DNS / IPv6 泄露体检
claude-shield patrol                  # 全链路巡检与自愈
claude-shield purify [--apply]        # 旧号痕迹体检 / 净尘
claude-shield-core usage-guard        # 用法守则审计
claude-shield pf-guard status         # 内核防泄露状态
claude-shield profile list            # 身份空间管理
claude-shield run -- <命令>           # 在 0ms 闸门与硬代理下运行任意工具
```

## 源码开发（需要 Rust 与 Xcode 命令行工具；安卓只在 GitHub Actions 编译）

```bash
./scripts/check.sh              # 统一质量门禁
./scripts/dev-reload.sh         # 本机编译并热重载
```

AI Agent 先读 [AGENTS.md](./AGENTS.md)；界面规范见 [docs/DESIGN_SYSTEM.md](./docs/DESIGN_SYSTEM.md)。
