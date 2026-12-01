<p align="center">
  <img src="./assets/icon.png" width="128" height="128" alt="Claude Shield Icon" />
</p>

<h1 align="center">Claude Shield</h1>

<p align="center">
  <strong>下载即用的 macOS 原生 Claude 防封安全套件</strong><br/>
  Rust 原生内核 · Aegis 专属浏览器 · 空间净尘 · 多账号身份空间 · 内核级 pf 防泄露 · BoardUI 控制台与菜单栏雷达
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
  <img src="./assets/showcase-hero.png" width="100%" alt="Claude Shield — macOS 原生 Studio 控制台与菜单栏雷达" />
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
  <tr>
    <td width="50%" align="center">
      <img src="./assets/screenshot-console-events.png" alt="防护记录 — 本机自动保护时间线" /><br/>
      <sub><b>防护记录</b>（每次自动断流与恢复、拦截计数、纯净度变化 · 只存本机，不记录网址）</sub>
    </td>
    <td width="50%" align="center">
      <img src="./assets/screenshot-phone-check.png" alt="扫码给手机体检 — 结果" /><br/>
      <sub><b>扫码给手机体检</b>（与 Mac 共用 S–F 风险等级，问题优先、扣分可见）</sub>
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

**Claude Shield** 用 **单进程内嵌 Rust FFI 内核 + 原生 SwiftUI 菜单栏雷达 & Studio 控制台 + 0ms 断线保护 + 内核级 `pf` 防火墙 + Aegis 专属浏览器 + 空间净尘** 彻底解决这些问题：无需虚拟机（零 2–4GB 内存损耗），下载拖入应用程序即可通过 **5 步引导向导** 30 秒完成净尘与部署；不需要时支持 **一键卸载并 100% 无损还原**。

---

## 能力边界：我们只做一件事，并把它做到极致

> [!IMPORTANT]
> **Claude Shield 专注于「网络与运行环境」这一层。** 它确保你的每一个请求都从干净、稳定、前后一致的出口发出，绝不因系统细节暴露真实环境；但网络之外的账号风控因素，不在任何网络工具的能力范围内。

| ✅ Claude Shield 全权负责 | ⚠️ 需要你自己把关 |
|---|---|
| 出口 IP 纯净度与稳定性 | 付款卡的发卡地区与账单地址 |
| 休眠唤醒、断网、节点漂移瞬间的裸连 | 注册与验证用的手机号 |
| DNS / IPv6 / QUIC / WebRTC 旁路泄露 | 账号使用行为（频繁切换、共享、批量注册） |
| 时区、语言与出口地区一致 | 多个账号之间的支付与身份关联 |
| 多账号之间的 Cookie 与配置隔离 | 违反 Anthropic 使用政策的内容 |

**一句话：Shield 让「网络环境」不再成为短板，其余交给良好的使用习惯。**

---

## 核心技术亮点

- **空间净尘与换号护航（v4.5）**：首次配置前与「身份空间」工作台均内置一键净尘——按跨账号关联实害权重（强身份锚点 / 追踪缓存 / Shell 环境变量只读审计）体检本机，通过 6 工序崩溃安全事务清净桌面端缓存、剥离终端 `~/.claude.json` 与钥匙串凭据、无损保鲜你的 `CLAUDE.md` / `skills/` / `commands/` / `agents/` 工程资产并重钉英文环境与 Seatbelt 沙盒；Aegis 立即签发全新 CSPRNG `store_uuid` 物理空容器并静默销毁旧 `WKWebsiteDataStore`；二次独立复检 0 残留后引导切换全新出口 IP，附 4 项诚实外部风控自查清单。
- **出口异常秒退 Claude（v4.4.2）**：一旦确认出口 IP 变化或落入受限地区，先由 0ms 闸门断网，再立即关闭所有 Claude 桌面版与终端（CLI）进程并发送系统通知，不再只弹提示、把一个已断网的会话留在屏幕上；出口恢复后重新打开即可。由「异常与唤醒自动保护」开关控制（默认开启），关闭后只断网、不关进程。关闭的是进程，未保存的输入会丢失。
- **0ms 断线保护（无锁 CAS 闸门）**：闸门状态打包在单个原子字中，所有切换走 compare-and-swap，任何并发重载都无法把「已断开」覆盖回「放行」；断网指令先广播 TCP `RST` 再落盘，状态文件绑定本次开机 UUID 并原子写入（`0600` tmp + rename），即使崩溃或文件损坏也只会保持断开。`Interactive` QoS LaunchAgent + 64KB 转发缓冲，杜绝直连原代理端口绕过。
- **Aegis 极速秒开与引擎级加固**：雷达每次三点核验通过即写入与本次开机绑定、45 秒有效的出口租约，Aegis 启动首帧即就绪并后台静默复核；WebKit 引擎层锁定时区与 `en-US` 语言、禁用 WebRTC、`allowFailover = false`、C++ `rules.v7` O(1) 域名规则 0ms 拦截本地端口扫描与追踪；支持 HTTPS-First 自动升级与 HTTP 回退、原生下载管理（含 Gatekeeper Quarantine 标记）、多标签零闪屏切换与后台闲置休眠，严控 OAuth 回调并按空间彻底隔离历史/书签/会话。
- **内核级 `pf` 防泄露**：root 独立 helper（`/Library/PrivilegedHelperTools/com.local.claude.shield.pf`）+ `pfctl -E/-X` 引用计数锚点 + 开机 LaunchDaemon（保留既有锚点、安装前暂存验签）；IPv6 / QUIC / WebRTC 阻断规则位于 `utun` 放行之前，完整堵死旁路泄露，规则可在控制台实时查看、一键还原。
- **真实可信的延迟测量**：HTTP/2 热连接直测 `api.anthropic.com`，Hampel-MAD 抗毛刺 + CUSUM 跃迁快切 + RFC 3550 抖动；P95 采用线性插值分位（不再被单个重传钉成窗口最大值）；控制台曲线使用单调三次样条，平滑但绝不虚构波谷。
- **多源 IP 纯净度融合（v4.5.3 唤醒自愈加固）**：流式并行 + 完整情报才入 15 分钟缓存 + 429 熔断保护；4 大风控源对称 Huber IRLS 抗离群加权，双通道（代理 + TUN）EDNS 均验证通过才标记零 DNS 泄露，低覆盖率自动封顶扣分，绝不虚标高分。唤醒半就绪时自动对失败分支执行单次定向复核，区分“TUN 暂未连通”与“真实 IP 漂移”，实时雷达恢复安全后自动刷新陈旧降级报告。
- **防护记录看板与守护者通行证（v4.4 / v4.5.2）**：休眠唤醒、出口变化、断网时的每一次自动断流与恢复都会留下本机记录；控制台呈现 **3D 像素小 C 守护者通行证**、三境九品宋韵晋升卡册（定窑月白、米家烟雨、孤山疏影、汝窑天青、建窑曜变、溪山行旅、赤壁夜游、千里青绿、瑞鹤祥云）、24h/14天/30天拦截脉冲图、6 项守护功业与极简时间线。每台 Mac 通过本地 `IOPlatformUUID` 不可逆加盐 `SHA-256` 一次性领取全球唯一顺号（含历史下载基线顺延，重装/换 IP 编号不变，不上传原始设备码、IP 或浏览记录；服务端代码位于 `server/guardian-registry/` 完全开源可审计）。
- **统一的暴露风险评分**：电脑端纯净度体检和手机体检共用一套 S / A / B / C / F 等级（极低风险 → 高风险）与一句话结论；每一项扣了几分都看得见，红线问题直接封顶，测不出来的项目绝不算通过。
- **扫码给手机体检**：控制台生成一次性二维码（128 位随机令牌、5 分钟自动失效、只在局域网开放），手机扫码后自动检测出口 IP、地区、与 Mac 是否同出口、纯净度、WebRTC / IPv6 泄露、时区与语言，结果同时显示在手机和 Mac 上，并附手机推荐设置。
- **同地区自动换节点（可选）**：节点纯净度变差、延迟持续劣化或出口无法核验时，只在**同一个国家**内找更好的节点；切换全程断流，新出口三点核验通过才放行；每个身份 30 分钟最多 1 次、每天最多 3 次。默认只提醒，开启后才自动切换。支持 Clash Verge Rev 服务模式的本机控制接口。
- **多账号身份空间（v4.4）**：专属「身份空间」工作台，创建/编辑统一核验真实出口 IP 与节点绑定，禁止跨空间共用出口；切换全程走原子事务（暂停闸门 → 关闭旧空间 Claude/Aegis → 切换节点 → 三点核验 → 放行，失败自动回滚），每个空间拥有独立 Claude 桌面版数据目录、Aegis 容器、CLI `CLAUDE_CONFIG_DIR` 与可固定到程序坞的专属空间图标。

---

## 30 秒开箱即用

### 1. 下载安装

前往 **[GitHub Releases 最新版本](https://github.com/luvio-arlan/claude-shield/releases/latest)** 下载：
- **`Claude-Shield-v4.5.4-macOS-arm64.dmg`**（双击打开并拖入 `Applications` 文件夹；Aegis 浏览器已内置，自动同步安装）

> **首次打开提示**：开源版本采用本地签名（暂未进行 Apple 公证），首次打开如遇 macOS 安全提示，执行一次即可永久放行：
> ```bash
> xattr -cr "/Applications/Claude Shield.app"
> ```

### 2. 五步引导向导一键部署

首次启动 `Claude Shield.app` 自动进入 **5 步引导向导**（欢迎 → 空间净尘 → 出口与身份 → 防护策略 → 准备就绪；之后随时可在「系统设置 → 向导与卸载」重放）：

1. **欢迎页**：概览 0ms 断线保护、Aegis 专属浏览器与系统级防泄露，并在后台静默体检本机历史 Claude 痕迹。
2. **前置空间净尘（按需可选）**：若旧号曾被封禁或准备启用新号，可先一键清净本机关联痕迹并换发全新 Aegis 容器（无损保留你的 `CLAUDE.md` 与 `skills/`）；若当前账号正常则一键跳过。
3. **自动扫描本地代理端口与出口身份**（并发探测 Clash Verge Rev `7897`、ClashX `7890`、Surge `6152` 等常见端口，同步核对代理与 TUN 一致性，自动匹配目标地区时区如 `America/Los_Angeles`、`Asia/Tokyo`）。
4. **透明确认系统级防泄露与本地防护**：明确列示涉及的系统路径，点击「一键开启防护」自动完成：
   - ✅ 绑定专属出口 IP、代理端口与进程/桌面版英文时区环境（`TZ` / `en-US`）
   - ✅ 自动将原版 `/Applications/Claude.app` 移入安全隐藏目录并注销启动台/Spotlight/Dock（防误触裸连）
   - ✅ 部署 Claude Code CLI 代理门禁与 IPv4-Only 包装器（自动配置 `~/.zshrc`）
   - ✅ 自动安装 **Aegis 专属浏览器**并开启系统级 Claude 登录接管（桌面版与终端授权直达 Aegis，非 Claude 链接透明转发回日常浏览器）
   - ✅ 自动启动 0ms 断线保护守护进程与内核级 `pf` 防泄露规则（重启后由 root LaunchDaemon 自动恢复）
   - ✅ 加固 `~/.claude/settings.json`（开启官方 macOS Seatbelt 沙盒、关闭遥测与后台自动更新）
   - ✅ 开启登录自启状态栏雷达与每日 09:30 自动安全巡检
5. **准备就绪**：展示逐项部署结果，可直接一键打开 Aegis 浏览器或安全启动 Claude 桌面版。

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
| **原生 C++ 防探测与极速体验** | 引擎层彻底关闭 WebRTC（`peerConnectionEnabled = false`），并通过编译期 C++ `WKContentRuleList`（`rules.v7` O(1) 域名规则）0ms 拦截跨站扫描 `127.0.0.1`/局域网端口与第三方追踪脚本；支持 HTTPS-First 自动升级与 HTTP 回退、原生下载管理（带 Gatekeeper Quarantine）、多标签零闪屏切换与智能休眠；地址栏自动补全 100% 本地完成，零按键泄露。 |

---

## 一键无损卸载与完整还原

支持在 App 内「系统设置 → 向导与卸载 → **卸载并还原**」，或通过终端一键无损还原：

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
claude-shield purify                 # 体检本机旧号痕迹指数（加 --apply 执行净尘与复检）
claude-shield aegis open --url https://claude.ai/   # 在 Aegis 浏览器中打开
claude-shield uninstall --remove-app # 一键卸载并完整还原系统环境
```

---

## 开发者：源码编译、质检与打包

> 环境要求：macOS 13+（编译 Aegis 需 macOS 14 SDK）、Xcode Command Line Tools（`swiftc`）、Rust 工具链（推荐通过 `rustup` 安装：`https://rustup.rs`）

```bash
git clone https://github.com/luvio-arlan/claude-shield.git
cd claude-shield

# 运行全套确定性质量门禁（Garden Guardrails + Clippy -D warnings + Rust 单测 + 双 App Swift 类型检查）
./scripts/check.sh

# 本地快速编译并热更新到 /Applications
./scripts/dev-reload.sh

# 一秒查看实时去重设备数与 GitHub 下载统计
./scripts/stats.sh

# 打包独立的 macOS .app / .dmg / .zip 与 SHA256SUMS.txt（输出至 dist/）
bash scripts/build-release.sh 4.5.4

# 可选：Developer ID 签名 + Apple 公证（凭据只存在钥匙串，绝不写进仓库）
xcrun notarytool store-credentials claude-shield-notary   # 仅首次，交互式输入
SHIELD_SIGN_IDENTITY="Developer ID Application: 你的名字 (TEAMID)" \
SHIELD_NOTARY_PROFILE=claude-shield-notary \
bash scripts/build-release.sh 4.5.4
```

> 支持作为 AI Agent Skill 集成使用：将根目录 [SKILL.md](./SKILL.md) 同步至 `~/.gemini/config/skills/claude-shield/SKILL.md` 或 `~/.claude/skills/claude-shield/SKILL.md` 即可。

## License

MIT
