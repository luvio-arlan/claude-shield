# Claude Shield 架构规范

> 架构与双端对等唯一权威文档。macOS（SwiftUI + AppKit + WebKit）与 Windows x64（Tauri v2 + React/BoardUI + WebView2）保留各自原生 UI 与沙箱引擎以维持菜单栏液态玻璃、低内存与原生隔离，同时共享单一 Rust 核心（`core/`）与设计令牌源（`design/tokens.json`）。

## 1. 分层与单向依赖

依赖严格单向：**UI 表示层 → 应用状态与桥接层 → Rust 领域核心层 → 平台与基础设施适配层**，禁止跨层反向依赖与循环依赖。

```mermaid
flowchart TD
    subgraph UI["UI 表示层 (Presentation)"]
        MacUI["macOS SwiftUI / AppKit\napp/Sources/{Design,Console,Gallery,Modals,Shell}/"]
        WinUI["Windows React + BoardUI\nwindows/app/src/components/"]
        Tokens["设计令牌真源\ndesign/tokens.json"]
        Tokens -. "机检 1:1 校验" .-> MacUI
        Tokens -. "机检 1:1 校验" .-> WinUI
    end

    subgraph App["应用状态与桥接层 (Application)"]
        MacState["app/Sources/State/\nShieldViewModel · ShieldNetworkState · Updater"]
        WinState["windows/app/src/state/\nShieldContext · useAppUpdater · useMihomoNodes"]
        Bridge["类型化 IPC / FFI 边界\napp/Sources/Shell/{RustCoreBridge,CoreWorkerClient}.swift\nwindows/app/src/bridge/ + src-tauri/src/commands/"]
    end

    subgraph Domain["领域核心层 (Domain — 纯 Rust 零 UI 依赖)"]
        CoreDomain["core/src/{gate,purity,spaces,runtime,sys}/\n单目录 ≤ 14 文件 · lib.rs 保持稳定模块路径"]
    end

    subgraph Infra["基础设施与平台适配层 (Platform Adapters)"]
        MacInfra["macOS: core/src/gate/pf_guard.rs · core/src/runtime/macos_spawn.rs · browser/"]
        WinInfra["Windows: core/src/platform/windows/ · windows/aegis/ · windows/firewall-svc/"]
        SharedIO["原子存储与网络: sys/fs_atomic · purity/{http_single,probe_pool} · spaces/mihomo_ctl"]
    end

    MacUI --> MacState --> Bridge
    WinUI --> WinState --> Bridge
    Bridge --> CoreDomain
    CoreDomain --> SharedIO
    CoreDomain --> MacInfra
    CoreDomain --> WinInfra
```

## 2. 强制依赖边界（CI 机检守护）

| 层次 | 路径 | 允许依赖 | 禁止依赖 |
|---|---|---|---|
| **设计令牌真源** | `design/tokens.json` | 无 | 任意代码模块 |
| **UI 元件与页面** | `windows/app/src/components/**`、`app/Sources/{Design,Console,Gallery,Modals,Shell}/` | `state/`、`types/`、`audio/`、`components/ui/` | 直接调用 `@tauri-apps/api`、绕过 `bridge/` 或 `RustCoreBridge` |
| **应用状态与桥接** | `windows/app/src/state/**`、`src/bridge/**`、`app/Sources/State/`、`app/Sources/Shell/{RustCoreBridge,CoreWorkerClient}.swift` | `types/`、`bridge/`、`audio/` | `components/**`（严禁状态层反向依赖视图层） |
| **领域类型** | `windows/app/src/types/**` | 仅 `types/` 内部无环依赖 | `state/`、`bridge/`、`components/` |
| **Rust 核心领域** | `core/src/{gate,purity,spaces,runtime,sys}/` | `core` 内部模块、`platform/` 适配接口 | 在领域逻辑中散落未封装的平台原语（Windows 差异收敛于 `core/src/platform/windows/`） |
| **平台与沙箱浏览器** | `browser/Sources/`、`windows/aegis/`、`windows/firewall-svc/`、`core/src/platform/` | `core` 协议与共享存储契约 | UI 框架或直接修改其他平台实现 |

## 3. 双端能力对等与平台惯例边界

所有 44 组核心 DTO、风险分档、设计令牌、侧栏导航与九景目录由 `scripts/garden-guard.py` 跨 Rust / Swift / TypeScript 三向机检强对齐。

| 能力域 | macOS 实现 | Windows x64 实现 | 共享 / 隔离方式 |
|---|---|---|---|
| **0ms 出口闸门** | `core/src/gate/proxy_gate.rs` + UDS 控制面 + TCP RST 熔断 | `core/src/gate/proxy_gate.rs` + cancel-safe 命名管道 + TCP RST 熔断 | 共享 Rust 核心 + 端口冲突自动避让与自愈 |
| **内核防旁路** | `core/src/gate/pf_guard.rs`（`pf` 锚点 `com.claude-shield`） | `windows/firewall-svc/`（WFP 系统服务 + `BootIdentifier` + TUN 同步） | 平台适配层隔离，一键无损还原 |
| **Aegis 隔离浏览器** | 原生 WebKit（`browser/Sources/`），独立数据存储与 HTTPS-First | 原生 WebView2（`windows/aegis/`），独立目录 ACL 与 `6/6` 自检 | 双端零 JS 注入，均含自动化自检/净化测试 |
| **身份空间与净尘** | `core/src/spaces/{profiles,space_switch,space_purify*}.rs` + `SpacePurifySheet` | 同共享核心 + `SpacePurifyModal` + 断电自动恢复 | 原子事务与目录边界收敛 |
| **纯净度与手机自检** | `core/src/purity/{purity*,dns_leak,latency,phone_check*}.rs` | 同共享核心（物理网卡优先跳过 Wintun） | 共享四维评分与单调风控标尺 |
| **进程审计与节点切换** | `core/src/runtime/{usage_guard,proc_ancestry}.rs` · `core/src/spaces/mihomo_ctl.rs` | 同共享核心 + `LaunchGuardView.tsx` + `useMihomoNodes.ts` | 共享核心策略 |
| **防护记录与九景藏馆** | `app/Sources/Gallery/` + `Console/Dashboard{Events,Gallery}Section.swift` | `windows/app/src/state/events*Analytics.ts` + `components/console/` | 同构指标口径、3D 翻面与本地合成声景 |
| **自动更新与卸载** | `app/Sources/State/Updater.swift` · `core/src/sys/uninstall.rs` | `windows/app/src-tauri/src/updater.rs` · `core/src/sys/uninstall.rs` | GitHub Releases + SHA-256 校验 |

**仅保留系统级原生惯例（严格隔离于壳层/适配层）**：
- **入口与窗口**：macOS 顶部菜单栏 + 液态玻璃 `NSPopover` + 左上红黄绿灯 + `⌘` 快捷键；Windows 右下系统托盘 + 浮窗 Popover + 右上窗口控件 + `Ctrl` / `Alt+F4` 隐藏托盘。
- **提权与常驻**：macOS 系统授权弹窗 + `LaunchAgent` / `LaunchDaemon`；Windows UAC + `CREATE_NO_WINDOW` 计划任务 / WFP 服务。

## 4. 冻结区边界（`mobile/`）

- `mobile/` 处于**归档冻结**状态，不扩展新特性，仅随根 `VERSION` 保持版本同步与既有 `./scripts/check.sh` 绿灯。
- 内部结构：`core/src/mobile/` 复用 `purity` / `gate_policy` / `http_single`，经 `mobile/core-ffi/`（`mobile/shared/ClaudeShieldMobileCore.h`）提供防 panic C ABI；客户端位于 `mobile/android/`（Kotlin + Compose）与 `mobile/ios/`（SwiftUI + WKWebView），通过进程内 `MobileProxyGate` 与 5 款本地代理规则生成共存于既有网络配置之上。
