---
name: claude-shield
description: >-
  macOS 原生轻量级 Claude Shield v4.5 防封安全套件（单进程内嵌 Rust FFI 核心 + BoardUI 原生 SwiftUI 控制台与状态栏雷达 + 0ms 断线保护 + 内核级 pf 防泄露 + Aegis 专属 WebKit 浏览器 + 空间净尘 + 多账号身份空间 + 防护记录看板，零虚拟机损耗）全套配置指南与自动化部署工作流。
  覆盖 Aegis 专属浏览器（WebKit 引擎层锁定时区/语言/WebRTC、独立容器与每身份会话、C++ 0ms 防端口扫描、Claude 登录接管）、内核级 pf 防火墙（root 独立 helper、重启自动保持、阻断 IPv6/QUIC/WebRTC/直连 DNS）、
  4 源鲁棒融合 IP 纯净度体检、Hampel-MAD API 延迟校准、Claude Code CLI 与 Claude Desktop 硬代理绑定、原版图标隐藏防误触、开机自启雷达、每日巡检与一键无损卸载。
  当用户需要配置 Claude Code / Claude 桌面版 / Claude 网页端防封号、隔离多账号环境、检测 IP 纯净度或防止误裸连真实 IP 时激活。
---

# Claude Shield v4.5 — macOS 原生防封安全套件

一套 **零虚拟机内存损耗、Rust 静态链接内核、100% 原生速度** 的 macOS Claude 防封隔离架构，统一守护 **网页端（Aegis 专属浏览器）+ 终端（Claude Code CLI）+ 桌面端（Claude Desktop）** 三端闭环，支持 **多账号身份空间**、**内核级 `pf` 防泄露**、**4 源加权融合纯净度体检** 与 **一键无损卸载还原**。

> **核心设计原则**：关闭 `Claude Shield` 状态栏界面 **不会** 撤除底层防护——0ms 断线保护、系统 `pf` 防火墙、桌面版代理参数、CLI 安全门禁、原版隐藏隔离、Seatbelt 沙盒与每日定时巡检均独立生效。

> **能力边界**：Claude Shield 只负责「网络与运行环境」这一层（出口纯净与稳定、断网/唤醒/漂移不裸连、DNS/IPv6/QUIC/WebRTC 不旁路、时区语言与出口一致、多账号隔离）。付款卡与账单地址、注册手机号、账号使用行为、账号间支付关联以及违反 Anthropic 使用政策的内容，不在任何网络工具的能力范围内，需要用户自行把关。

---

## 核心防护体系（v4.5）

| 防线 | 机制与实现 | 防范风险 |
| :--- | :--- | :--- |
| **① 三点出口门禁与 0ms 断线保护** | 本机 Rust 0ms 代理闸门（`Interactive` QoS、无锁热路径、异常瞬间发送 TCP `RST`、故障状态跨崩溃持久化）+ 并行校验 Proxy / TUN / `claude.ai/cdn-cgi/trace` 出口一致性，阻断 CN/HK/MO/RU 等封禁区 | 合盖唤醒、TUN 退出或节点漂移瞬间真实 IP 泄露；杜绝绕过闸门直连原代理端口 |
| **② 内核级 macOS `pf` 防泄露** | 独立 root-owned helper（`/Library/PrivilegedHelperTools/com.local.claude.shield.pf`，`0:0 0755`）+ `pfctl -E/-X` 引用计数锚点管理 + 开机 LaunchDaemon；保留局域网/Bonjour 与代理节点 UDP/443，阻断公网全局 IPv6、QUIC、WebRTC STUN/TURN 与直连 DNS/DoT（53/853） | Electron/Node/系统组件通过 IPv6、UDP/QUIC、WebRTC 或明文 DNS 旁路直连 |
| **③ Aegis 专属 WebKit 浏览器** | 独立 Bundle ID + 每身份专属 `WKWebsiteDataStore(forIdentifier:)` + 独立标签会话；WebKit 引擎层锁定目标时区（含 iframe/Web Worker）与 `en-US` 语言、关闭 `RTCPeerConnection`、`allowFailover = false` 强制走 0ms 闸门、C++ `WKContentRuleList`（`rules.v7` O(1) 域名规则）0ms 拦截本地端口扫描与第三方追踪、HTTPS-First 自动升级与 HTTP 回退、原生下载管理（含 Gatekeeper Quarantine）、多标签零闪屏切换与后台闲置休眠、100% 本地地址栏补全 | 宿主机日常浏览器 Cookie/指纹串号、JS 伪造被检测、本地端口探测与登录授权外溢 |
| **④ 多账号身份空间** | 开箱默认 1 个主力身份（平滑继承既有 Cookie），按需创建多个独立身份空间，禁止跨空间共用出口 IP；各自隔离出口、节点绑定、时区、Claude 桌面版 `--user-data-dir`、Aegis 容器、`CLAUDE_CONFIG_DIR` 与专属程序坞启动器，切换全程走原子事务并支持失败自动回滚 | 多账号共用浏览器存储、桌面端数据目录、代理节点或 CLI 配置触发关联风控 |
| **⑤ 4 源鲁棒融合 IP 纯净度体检** | 流式并行拉取 Claude Edge + Scamalytics (34%) + ProxyCheck (30%) + IPQuery (21%) + IPPure (15%) + 双通道 EDNS DNS 泄露 + IPv6 泄露 + 时区一致性；采用**对称 Huber IRLS** 抗离群加权与覆盖率封顶评分（0–100 / S–F），内置唤醒半就绪定向复核、完整情报入缓存与雷达安全态自动刷新 | 节点风控分飙升、单源失真误判、唤醒半就绪误掉分、隐藏 DNS/IPv6 泄露或跨库地理漂移 |
| **⑥ Hampel-MAD 真实 API 延迟校准** | HTTP/2 Keep-Alive 热连接池直测 `api.anthropic.com`，16 样本滑窗 + Hampel-MAD 抗毛刺 + 2-sample CUSUM 跃迁快切 + RFC 3550 抖动 + 真实 P95 + 24 点趋势曲线 | 冷建连测速虚高、偶发毛刺干扰或节点慢请求尾部延迟不可见 |
| **⑦ 桌面版 & CLI 全谱系审计与急停** | CLI 包装器强制校验闸门并注入 `NODE_OPTIONS="--dns-result-order=ipv4first"`；桌面版绑定代理/禁 QUIC/禁非代理 WebRTC/`en-US` 偏好域锁定；实时审计 Electron 主进程与全部 `Claude Helper*` 子进程，结合 `SCDynamicStore` / `NWPathMonitor` / Mihomo 路由监听异常 0 秒断流，并在确认出口异常时立即关闭全部 Claude 进程 | 未受保护进程裸跑、代理切节点瞬间泄露或 Electron 子进程绕过代理 |
| **⑧ 原版隐藏与登录接管** | 将 `/Applications/Claude.app` 移入 `~/.local/apps/` 并注销 Spotlight/Launchpad/Dock；系统级 URL 路由（`SystemURLRouter`）+ `open` / `$BROWSER` 拦截，精准将 Claude/Anthropic 登录授权导向 Aegis，非 Claude 链接透明转发回日常浏览器 | 误点原版应用裸连、自动更新复活双图标或 OAuth 弹窗拉起宿主机浏览器 |
| **⑨ 沙盒静音与定时巡检** | 开启 `~/.claude/settings.json` 官方 macOS Seatbelt 沙盒、禁用遥测与后台自动更新；开机自启状态栏雷达 + 每日 09:30 自动安全巡检 | 多余遥测外联、Agent 越权或节点长期劣化无人察觉 |
| **⑩ 防护记录看板与守护者通行证（v4.4）** | 本机 `shield-events.jsonl`（上限 2000 条）记录自动断流 / 恢复、按分钟聚合的拦截计数、纯净度变化、巡检与身份切换；控制台呈现 3D 像素小 C 通行证、三境九品（9 品）宋韵晋升卡册、脉冲柱图与 6 项守护功业；菜单栏显示「本周已自动保护 N 次」+ 每周一本地报告；只记类别和次数 | 保护在后台默默工作、用户看不见也不放心 |
| **⑪ 扫码给手机体检（v4.3）** | 局域网一次性页面（128 位令牌、≤ 5 分钟、提交一次即失效），检测手机出口、地区、与 Mac 同出口、纯净度、WebRTC / IPv6、时区与语言；与电脑端共用 S / A / B / C / F 风险等级 | 手机端 Claude App 出口与电脑跨国、时区语言暴露 |
| **⑫ 同地区自动换节点（v4.3，可选）** | 纯净度低 / 延迟持续劣化 / 出口无法核验时只在同一国家内换节点；全程断流、三点核验后放行；30 分钟 1 次、每天 3 次；默认仅提醒；通过本机 Unix 套接字或回环地址访问 mihomo | 节点变差时手动切换不及时，或跨国切换反而触发风控 |
| **⑬ 空间净尘与换号护航（v4.5）** | 5 步首次引导前置体检与「身份空间 → 净尘换新」双入口；加权痕迹评分 + 符号链接安全路径监狱 + 6 工序崩溃安全事务；无损保留 `CLAUDE.md`/`skills/`/`commands/`/`agents/`，Aegis 先轮换全新 `store_uuid` 再静默销毁旧 WebKit 容器，二次独立复检零造假并引导换新出口与核对外部 4 项边界 | 旧号被封后残留 Cookie / `~/.claude.json` / 钥匙串凭据与旧容器导致新账号关联连坐 |

---

## 一、一键安装与部署

### 方式 A：下载安装包（推荐）

从 GitHub Releases 下载 `Claude-Shield-v4.5.3-macOS-arm64.dmg` 拖入 `/Applications`，首次打开自动启动 **5 步引导向导**（欢迎 → 空间净尘 → 出口与身份 → 防护策略 → 准备就绪）：
1. **欢迎**：概览核心防线并在后台静默体检本机历史 Claude 痕迹。
2. **空间净尘（按需可选）**：若旧号曾被封禁或准备启新号，可一键先净化本机空间（无损保留个人工程资产）；正常主力号可直接跳过。
3. **出口与身份**：自动探测本机代理端口（支持 Clash Verge Rev `7897`、ClashX `7890`、Surge `6152` 等）与当前出口 IP / 时区。
4. **防护策略**：确认开启系统级防泄露（`pf` 防火墙，透明披露涉及系统路径）、原版隐藏与开机自启。
5. **准备就绪**：一键部署完成后即可直接打开 **Aegis 浏览器** 或安全启动 **Claude 桌面版**。

> 开源版本采用本地签名（暂未进行 Apple 公证），首次打开如遇提示，执行 `xattr -cr "/Applications/Claude Shield.app"` 即可放行。

### 方式 B：源码部署或命令行初始化

```bash
# 1. 从源码编译安装到 /Applications 并热重载
./scripts/dev-reload.sh

# 2. 通过 CLI 一键写入配置并部署本地防护
~/.local/bin/claude-shield-core setup \
  --ip "<YOUR_DEDICATED_IP>" \
  --port "7897" \
  --tz "America/Los_Angeles" \
  --app-path "/Applications/Claude Shield.app"

# 3. 启用系统级 pf 防泄露（需要管理员授权）
sudo ~/.local/bin/claude-shield-core pf-guard enable --port 7897
```

---

## 二、代理客户端配合建议（Clash Verge Rev / Mihomo）

为发挥 Claude Shield 全部防护效果，请在代理客户端中确认以下 3 项：
1. **开启 TUN 模式**（建议 `gvisor` 或 `system` 栈，开启 `dns-hijack`），保证代理出口与系统全局出口 IP 一致。
2. **关闭 IPv6**（`ipv6: false`），配合 `pf` 防火墙彻底杜绝原生 IPv6 绕过。
3. **DNS 使用 Fake-IP + 海外加密上游**（DoH/DoT），确保 `claude.ai` / `anthropic.com` 不经由本地明文 DNS 解析。

---

## 三、常用诊断与验收命令

```bash
# 查看版本号
~/.local/bin/claude-shield-core --version

# 实时校验三点出口与 0ms 闸门
~/.local/bin/claude-shield-core gate --json

# 完整遥测（含代理/TUN 延迟、Hampel-MAD API P50/P95/抖动、本地 8 项防线）
~/.local/bin/claude-shield-core telemetry --json

# 4 源风控融合 + 双通道 DNS/IPv6 纯净度深度体检
~/.local/bin/claude-shield-core purity --json

# 检查本机空间旧号痕迹指数（加 --apply 执行净尘与二次复检）
~/.local/bin/claude-shield-core purify --json

# 检查内核级 pf 防泄露实证状态
~/.local/bin/claude-shield-core pf-guard status --json

# Aegis 浏览器端到端冒烟验证
"/Applications/Aegis.app/Contents/MacOS/Aegis" --smoke-test https://claude.ai/cdn-cgi/trace
"/Applications/Aegis.app/Contents/MacOS/Aegis" --smoke-test https://claude.ai/login --smoke-settle 25

# 一键无损卸载并完整还原全部系统改动
~/.local/bin/claude-shield-core uninstall --remove-app
```
