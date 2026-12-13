# Claude Shield v7.0.0 双平台功能与视觉对等矩阵

> 本文档逐项核对 macOS（SwiftUI + AppKit + WebKit）与 Windows x64（Tauri v2 + React/BoardUI + WebView2）的功能、设计令牌与平台惯例边界。双原生框架选型理由见 [ADR 0003](adr/0003-dual-native-ui-shared-tokens.md)。

## 1. 设计令牌与视觉统一（机检强制）

单一令牌源：[design/tokens.json](../design/tokens.json)，由 `scripts/garden_guard/visual_rules.py`（`DESIGN_TOKEN_PARITY`、`NINE_SCENES`、`CARD_ART`、`CONSOLE_NAV`）在 CI 中逐项比对 macOS `app/Sources/ShieldPalette.swift` 与 Windows `windows/app/src/styles/tokens.css`：

| 视觉维度 | 统一规范 | macOS 实现 | Windows 实现 | 机检状态 |
|---|---|---|---|---|
| 圆角体系 | sheet 22 / card 18 / subcard 14 / control 10 / small 8 | `ShieldRadius` | `--radius-*` | `DESIGN_TOKEN_PARITY` |
| 语义色彩（浅/深） | 18 组核心色（画布/侧栏/主墨/绿/琥珀/红/钛蓝/陶红/主 CTA/进度/空间） | `ShieldPalette` | `tokens.css`（三套块同步） | `DESIGN_TOKEN_PARITY` |
| 动效节奏与曲线 | 120/150/200/280ms；`cubic-bezier(0.32,0.72,0,1)` & `(0.22,1,0.36,1)` | `ShieldMotion` | `--motion-*` / `--ease-*` | `DESIGN_TOKEN_PARITY` |
| 控制台侧栏 | 宽 224px、7 项一级导航顺序与文案一致 | `DashboardView.swift` | `DashboardConsoleView.tsx` | `DESIGN_TOKEN_PARITY` + `CONSOLE_NAV` |
| 九景藏馆 | 9 幅 1024×640 原画、9 组词牌/诗句/光声名、洁净卡面、无常驻空转动画 | `GuardianRankCatalog.swift` | `guardianCatalog.ts` | `NINE_SCENES` + `CARD_ART` |

## 2. 核心功能对等矩阵

| # | 功能域 | macOS 实现 | Windows x64 实现 | 核验状态 |
|---|---|---|---|---|
| 1 | 0ms 本地出口闸门 | `core/src/proxy_gate.rs` + UDS 控制面 + TCP RST 熔断 | `core/src/proxy_gate.rs` + 命名管道（cancel-safe）+ TCP RST 熔断 | **对等**（Rust 共享核心） |
| 2 | 内核级防火墙兜底 | `pf` 锚点 (`com.claude-shield`) + 开机自恢复 | Windows Filtering Platform (WFP) 系统服务 + `BootIdentifier` 匹配 + TUN 同步 | **对等**（适配层隔离） |
| 3 | Aegis 隔离浏览器 | 原生 WebKit（`browser/`），独立数据存储、隐私窗口、HTTPS-First、受控权限 | 原生 WebView2（`windows/aegis/`），独立目录与 ACL、隐私窗口、iframe/MoTW/mDNS 防护 | **对等**（含 `self-test`/`smoke-test`） |
| 4 | 多身份空间与原子切换 | `profiles.rs` + `space_switch.rs` + 空间净化 (`SpacePurifySheet`) | 同共享 Rust 核心 + `SpacePurifyModal` + 断电自动恢复 | **对等** |
| 5 | 出口纯净度四维体检 | `purity.rs` + `dns_leak.rs` + `latency.rs` + `DashboardPuritySection` | 同共享 Rust 核心 + `DashboardPuritySection.tsx` | **对等** |
| 6 | 用量与进程审计 | `usage_guard.rs` + `proc_ancestry.rs` + 启动闸门拦截页 | 同共享 Rust 核心 + `LaunchGuardView.tsx` + 托盘告警 | **对等** |
| 7 | 局域网手机自检 | `phone_check.rs` + 局域网二维码 (`PhoneCheckSheet`) | 同共享 Rust 核心（物理网卡首选，跳过 Wintun）+ `PhoneCheckModal.tsx` | **对等** |
| 8 | 防护记录数字看板 | 4 联 KPI + 面积曲线 + 成因环形图 + 30d/24h 热力图 + 事件明细 | 同构 Bento 看板 + `eventsAnalytics.ts` / `eventsDeepAnalytics.ts` | **对等** |
| 9 | 九景藏馆 3D 卡与声景 | 3D 翻面/视差/拖拽 + 9 组原生合成声景（无卡面分值/获得时间） | 3D 翻面/视差/拖拽 + Web Audio 9 组合成声景（无卡面分值/获得时间） | **对等** |
| 10 | 一键节点切换 | `mihomo_ctl.rs` + 侧栏/概览节点选择器 | 同共享 Rust 核心 + `useMihomoNodes.ts` | **对等** |
| 11 | 自动更新与校验 | `Updater.swift`（GitHub Release + `SHA256SUMS.txt` + 6h 周期） | `updater.rs`（GitHub Release + `SHA256SUMS-Windows.txt` + 6h 周期） | **对等** |
| 12 | 一键完整卸载 | `uninstall.rs` + 移除锚点/LaunchAgent/注入环境变量 | `uninstall.rs` + 共享 `SHIELD_SETTINGS_ENV_KEYS` 清理 + 移除计划任务/WFP | **对等** |

## 3. 平台系统惯例差异（严格隔离在适配层）

| 惯例项 | macOS 惯例 | Windows 惯例 | 所在适配层 |
|---|---|---|---|
| 常驻入口 | 顶部菜单栏图标 + 液态玻璃 Popover + 右键菜单 | 右下角系统托盘图标 + 浮窗 Popover + 托盘右键菜单 | `StatusBarController.swift` / `tray.rs` |
| 窗口控件与材质 | 左上角红黄绿交通灯；macOS 26+ 原生液态玻璃（含通透度滑块） | 右上角最小化/最大化/关闭；经典瓷白与深色板岩高对比表面 | `DashboardView.swift` / `tauri.conf.json` |
| 快捷键修饰键 | `⌘`（如 `⌘,` 设置、`⌘W` 隐藏） | `Ctrl` / `Alt+F4` 隐藏至托盘 | 各壳层窗口控制器 |
| 提权与开机守护 | 系统授权弹窗 + `LaunchAgent` / `LaunchDaemon` | UAC 提权 + Windows 计划任务（`CREATE_NO_WINDOW`）/ WFP 服务 | `setup_mac.rs` / `setup_win.rs` |

## 4. 视觉核验说明

- **自动化契约核验（双平台）**：`python3 scripts/garden-guard.py` 校验 `DESIGN_TOKEN_PARITY`、`NINE_SCENES`、`CARD_ART`、`CONSOLE_NAV`；`windows/app` 的 Vitest（`views.test.tsx`、`soundEngine.test.ts`）校验 7 页视图、洁净九景卡面、深浅色与错误边界渲染。
- **实机视觉核验**：macOS 实机于阶段 11 升级 `/Applications/Claude Shield.app` 至 v7.0.0 后完成真实运行与 Aegis 冒烟核验；Windows 实机界面未在当前 macOS 主机上截图，已通过 GitHub Actions `windows-latest` 的 Tauri 构建、`Aegis.exe --self-test`（6/6）与前端组件测试覆盖（诚实记录，不伪造截图）。
