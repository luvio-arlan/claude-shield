<p align="center">
  <img src="./assets/icon.png" width="128" height="128" alt="Claude Shield Icon" />
</p>

<h1 align="center">Claude Shield</h1>

<p align="center">
  <strong>下载即用的 macOS 原生 Claude 防封安全套件（v4.1）</strong><br/>
  Rust 原生内核 · Aegis 专属浏览器 · 多账号身份空间 · 内核级 pf 防泄露 · BoardUI 控制台与菜单栏雷达
</p>

<p align="center">
  <a href="https://github.com/luvio-arlan/claude-shield/releases/latest">
    <img src="https://img.shields.io/github/v/release/luvio-arlan/claude-shield?style=for-the-badge&color=D97655&label=Download%20macOS%20App" alt="Download Latest Release" />
  </a>
  <img src="https://img.shields.io/badge/macOS-13.0%2B%20Apple%20Silicon-111111?style=for-the-badge&logo=apple" alt="macOS 13+" />
  <img src="https://img.shields.io/badge/Core-Rust%20%2B%20SwiftUI-000000?style=for-the-badge&logo=rust" alt="Rust + SwiftUI" />
  <img src="https://img.shields.io/badge/Memory-%3C%2020MB-16A34A?style=for-the-badge" alt="Memory < 20MB" />
  <img src="https://img.shields.io/badge/License-MIT-3B82F6?style=for-the-badge" alt="MIT License" />
</p>

<p align="center">
  <img src="./assets/showcase-hero.png" width="100%" alt="Claude Shield v4.1 — macOS 原生 Studio 控制台与菜单栏雷达" />
</p>

---

## 界面预览

<table>
  <tr>
    <td width="64%" align="center">
      <img src="./assets/screenshot-console-radar.png" alt="Studio 控制台 — 实时雷达（浅色主题）" /><br/>
      <sub><b>Studio 控制台 · 实时雷达</b>（双通道出口监控 + API 实时延迟曲线 + 8 项防线矩阵）</sub>
    </td>
    <td width="36%" align="center">
      <img src="./assets/screenshot-menubar-radar.png" alt="菜单栏即时雷达 Popover" /><br/>
      <sub><b>菜单栏雷达</b>（&lt;5ms 缓存瞬开 · 一键安全启动 / Aegis / 测速）</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <img src="./assets/screenshot-console-purity.png" width="84%" alt="Studio 控制台 — 多源 IP 纯净度深度体检（深色主题）" /><br/>
      <sub><b>深色主题 · 多源 IP 纯净度体检</b>（4 源风控加权融合 + 双通道 EDNS DNS / IPv6 零泄露检测）</sub>
    </td>
  </tr>
</table>

---

## 为什么需要 Claude Shield？

对于长期使用 **Claude Desktop**、**Claude Code CLI** 与 **Claude 网页端** 的开发者而言，封号往往不是“忘了开代理”，而是死于更隐蔽的系统细节：

- **休眠唤醒瞬间裸连**：MacBook 合盖唤醒时，物理网卡先于 TUN 虚拟网卡恢复，后台挂着的 Claude 进程瞬间以真实 IP 发起重连。
- **时区与语言冲突**：出口 IP 在洛杉矶，进程时区却是 `Asia/Shanghai`、系统语言是中文，外加遥测与后台更新请求频繁上报。
- **手滑点开原版图标**：桌面版自动更新后会在 `/Applications` 重新生成原版 `Claude.app`，误触直接绕过代理参数裸跑。
- **隐蔽的 DNS / IPv6 / QUIC / WebRTC 泄露**：Node.js 默认优先 IPv6、Electron 默认启用 QUIC/UDP，即使开了代理仍可能发生旁路泄露。
- **多账号串号与节点劣化**：多个账号共享浏览器 Cookie 与配置目录，或节点风控分悄悄升高而毫无察觉。

**Claude Shield v4.1** 用 **单进程内嵌 Rust FFI 内核 + 原生 SwiftUI 菜单栏雷达 & Studio 控制台 + 0ms 断线保护 + 内核级 `pf` 防火墙 + Aegis 专属浏览器** 彻底解决这些问题：无需虚拟机（零 2–4GB 内存损耗），下载拖入应用程序即可通过 **4 步引导向导** 30 秒完成部署；不需要时支持 **一键卸载并 100% 无损还原**。

---

## v4.1 核心升级亮点

- **内核级 `pf` 防泄露安全加固**：根权限独立 helper（`/Library/PrivilegedHelperTools/com.local.claude.shield.pf`，`0:0 0755`）、基于 `pfctl -E/-X` 引用计数的安全锚点重载、保留本地局域网/Bonjour 与代理节点 UDP/443，同时阻断公网全局 IPv6、QUIC、WebRTC STUN/TURN 与直连 DNS/DoT（53/853）泄露；所有规则可在控制台实时查看与一键还原。
- **0ms 断线保护全面提速**：LaunchAgent 升级至 `Interactive` QoS（不限频 E 核）、热路径无锁原子状态 + 64KB 转发缓冲、断流瞬发 TCP `RST`（`SO_LINGER(1,0)`）、异常断网状态跨崩溃持久化，彻底封堵直连原代理端口绕过。
- **科学级延迟与纯净度算法**：
  - **Claude API 延迟校准**：16 样本滑动窗口 + **Hampel-MAD** 抗毛刺滤波 + 2-sample CUSUM 跃迁快切 + RFC 3550 抖动 + 真实 P95 + 24 点趋势曲线（BoardUI `area-chart-card`）。
  - **多源 IP 纯净度融合**：流式并行管道 + 15 分钟 SWR 缓存 + 429 熔断保护；4 大风控源（Scamalytics / IPPure / ProxyCheck / IPQuery）采用**对称 Huber IRLS** 抗离群加权融合，低覆盖率自动扣分封顶，绝不虚标高分。
- **多账号身份空间（Multi-Identity Spaces）**：开箱默认 1 个主力身份（平滑保留 v4.0 登录态），按需新增多个隔离空间——各自拥有独立出口 IP、时区、Aegis 数据容器、独立标签会话与 `CLAUDE_CONFIG_DIR`。
- **Aegis 浏览器 & BoardUI 交互全面升级**：统一无暗号的中文搜索引擎选择、地址栏键盘 `↑`/`↓` 导航、点击复制出口 IP、自适应快捷方式网格、全量自然中文文案与暗色模式高对比度修正。

---

## 30 秒开箱即用

### 1. 下载安装

前往 **[GitHub Releases 最新版本](https://github.com/luvio-arlan/claude-shield/releases/latest)** 下载：
- **`Claude-Shield-v4.1.0-macOS-arm64.dmg`**（双击打开并拖入 `Applications` 文件夹；Aegis 浏览器已内置，自动同步安装）

> **首次打开提示**：开源版本采用本地签名（未购买 Apple 付费公证证书），首次打开如遇 macOS 安全提示，执行一次即可永久放行：
> ```bash
> xattr -cr "/Applications/Claude Shield.app"
> ```
> 或在「访达 → 应用程序」中 **右键点击 `Claude Shield.app` → 打开**。

### 2. 四步引导向导一键部署

首次启动 `Claude Shield.app` 自动进入 **4 步引导向导**（之后随时可在「防护设置 → 重新运行向导」重放）：

1. **自动扫描本地代理端口**（并发探测 Clash Verge Rev `7897`、ClashX `7890`、Surge `6152` 等常见端口）。
2. **自动识别出口节点与时区**（同步核对代理与 TUN 一致性，自动匹配目标地区时区如 `America/Los_Angeles`、`Asia/Tokyo`）。
3. **透明确认系统级防泄露与本地防护**：明确列示涉及的系统路径，点击「一键开启防护」自动完成：
   - ✅ 绑定专属出口 IP、代理端口与进程/桌面版英文时区环境（`TZ` / `en-US`）
   - ✅ 自动将原版 `/Applications/Claude.app` 移入安全隐藏目录并注销启动台/Spotlight/Dock（防误触裸连）
   - ✅ 部署 Claude Code CLI 代理门禁与 IPv4-Only 包装器（自动配置 `~/.zshrc`）
   - ✅ 自动安装 **Aegis 专属浏览器**并开启系统级 Claude 登录接管（桌面版与终端授权直达 Aegis，非 Claude 链接透明转发回日常浏览器）
   - ✅ 自动启动 0ms 断线保护守护进程与内核级 `pf` 防泄露规则（重启后由 root LaunchDaemon 自动恢复）
   - ✅ 加固 `~/.claude/settings.json`（开启官方 macOS Seatbelt 沙盒、关闭遥测与后台自动更新）
   - ✅ 开启登录自启状态栏雷达与每日 09:30 自动安全巡检

> **核心原则：关闭状态栏 UI，底层防护依然在线。**
> 退出菜单栏监控仅退出界面进程——0ms 断线保护、系统 `pf` 防火墙、桌面版代理参数、CLI 门禁、原版隐藏与每日定时巡检全部独立运行。

---

## Aegis 专属浏览器

**一个专门用于访问与登录 Claude 的原生 macOS WebKit 浏览器**（同时支持日常浏览任何网站），开箱即用，无需研究复杂参数：

| 核心能力 | 实现方式（全部自动生效） |
| :--- | :--- |
| **独立身份容器** | 独立 Bundle ID + 每身份专属 `WKWebsiteDataStore(forIdentifier:)` 与独立标签会话；Aegis 永不声明系统默认浏览器 URL 类型，外部应用链接绝不会误入 Claude 身份。 |
| **固定真实 Mac 身份** | WebKit 引擎层锁定出口地区时区与 `en-US` 语言，页面、iframe 与 Web Worker 完全一致（禁止可检测的 JS 注入伪造）；原生 Safari TLS/UA 指纹，稳定不乱跳。 |
| **0ms 断线自动保护** | 所有流量严格经由本机 0ms 代理闸门（`allowFailover = false`，绝不回落直连）；未通过三点出口核验前不加载任何网页，切网或出口变动瞬间暂停。 |
| **原生 C++ 防探测加固** | 引擎层彻底关闭 WebRTC（`peerConnectionEnabled = false`），并通过编译期 C++ `WKContentRuleList` 0ms 拦截跨站扫描 `127.0.0.1`/局域网端口与第三方追踪脚本；地址栏自动补全 100% 本地完成，零按键泄露。 |

---

## 一键无损卸载与完整还原

支持在 App 内「防护设置 → 引导与维护 → **卸载并还原**」，或通过终端一键无损还原：

```bash
claude-shield uninstall --remove-app
# 或运行仓库脚本
bash scripts/uninstall.sh
```

卸载会完整还原：原版 `/Applications/Claude.app` 与系统索引、系统默认浏览器与桌面版语言偏好、`~/.claude/settings.json` 原始备份字段、内核级 `pf` 防火墙锚点与 root helper / LaunchDaemon、所有 LaunchAgents、Shell PATH 注入块与本地配置，并将 `Claude Shield.app` / `Aegis.app` 清理干净。

---

## 终端诊断命令 (`claude-shield`)

```bash
claude-shield purity                 # 执行 4 源风控融合 + 双通道 DNS/IPv6 纯净度深度体检
claude-shield patrol                 # 执行全链路安全巡检与本地防线自愈
claude-shield detect                 # 并发探测本地代理端口、出口 IP 与归属时区
claude-shield pf-guard status        # 查看内核级 pf 防泄露实时校验状态与规则
claude-shield profile list           # 查看或管理多账号身份空间
claude-shield aegis open --url https://claude.ai/   # 在 Aegis 浏览器中打开
claude-shield uninstall --remove-app # 一键卸载并完整还原系统环境
```

---

## 开发者：源码编译、质检与打包

> 环境要求：macOS 13+（编译 Aegis 需 macOS 14 SDK）、Xcode Command Line Tools（`swiftc`）、Rust 工具链（`brew install rust`）

```bash
git clone https://github.com/luvio-arlan/claude-shield.git
cd claude-shield

# 运行全套确定性质量门禁（Garden Guardrails + Clippy -D warnings + Rust 单测 + 双 App Swift 类型检查）
./scripts/check.sh

# 本地快速编译并热更新到 /Applications
./scripts/dev-reload.sh

# 打包独立的 macOS .app / .dmg / .zip 与 SHA256SUMS.txt（输出至 dist/）
bash scripts/build-release.sh 4.1.0
```

> 支持作为 AI Agent Skill 集成使用：将根目录 [SKILL.md](./SKILL.md) 同步至 `~/.gemini/config/skills/claude-shield/SKILL.md` 或 `~/.claude/skills/claude-shield/SKILL.md` 即可。

## License

MIT
