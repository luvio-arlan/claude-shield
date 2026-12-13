# Claude Shield v7.0.0 目标架构与演进路线

## 1. 分层与单向依赖规则

依赖严格单向：**UI 表示层 → 应用服务与状态层 → 领域核心层 → 平台与基础设施适配层**，禁止跨层反向依赖与同层循环依赖。

```mermaid
flowchart TD
    subgraph UI["UI 表示层 (Presentation)"]
        MacUI["macOS SwiftUI / AppKit\napp/Sources/{Design,Console,Gallery,Modals,Shell}/"]
        WinUI["Windows React + BoardUI\nwindows/app/src/components/"]
        Tokens["共享设计令牌真源\ndesign/tokens.json"]
        Tokens -. "机检 1:1 校验" .-> MacUI
        Tokens -. "机检 1:1 校验" .-> WinUI
    end

    subgraph App["应用服务与状态层 (Application)"]
        MacVM["ShieldViewModel · ShieldEventsStore\nSpaceTransition · SpacePurifyState · Updater"]
        WinState["windows/app/src/state/\nShieldContext · useAppUpdater · useMihomoNodes · analytics"]
        Bridge["类型化 IPC / FFI 边界\nRustCoreBridge.swift / src/bridge/ + src-tauri/commands/"]
    end

    subgraph Domain["领域核心层 (Domain — 纯 Rust 零 UI 依赖)"]
        CoreDomain["core/src/{gate,purity,spaces,runtime,sys}/\nproxy_gate · gate_policy · exit_lease · profiles\nspace_switch · space_purify · purity* · risk_level · usage_guard"]
    end

    subgraph Infra["基础设施与平台适配层 (Platform Adapters)"]
        MacInfra["macOS 适配\nmacos_spawn · pf_guard · Aegis WebKit (browser/)"]
        WinInfra["Windows 适配\ncore/src/platform/windows/ · windows/aegis/ · windows/firewall-svc/"]
        SharedIO["原子存储与网络\nfs_atomic · http_single · probe_pool · mihomo_ctl"]
    end

    MacUI --> MacVM --> Bridge
    WinUI --> WinState --> Bridge
    Bridge --> CoreDomain
    CoreDomain --> SharedIO
    CoreDomain --> MacInfra
    CoreDomain --> WinInfra
```

## 2. 强制依赖边界（由 CI 机检守护）

| 层次 | 路径 | 允许依赖 | 禁止依赖 |
|---|---|---|---|
| **设计令牌真源** | `design/tokens.json` | 无 | 任意代码模块 |
| **UI 元件与页面** | `windows/app/src/components/**`、`app/Sources/{Design,Console,Gallery,Modals,Shell}/` | `state/`、`types/`、`audio/`、`components/ui/` | 直接调用 `@tauri-apps/api`、绕过 `bridge/` 或 `RustCoreBridge` |
| **应用状态与桥接** | `windows/app/src/state/**`、`src/bridge/**`、`app/Sources/State/`、`app/Sources/Shell/{RustCoreBridge,CoreWorkerClient}.swift` | `types/`、`bridge/`、`audio/` | `components/**`（严禁状态层反向依赖视图层） |
| **领域类型** | `windows/app/src/types/**` | 仅 `types/` 内部无环依赖 | `state/`、`bridge/`、`components/` |
| **Rust 核心领域** | `core/src/{gate,purity,spaces,runtime,sys}/`（排除 `platform/`、`sys/ffi*`） | `core` 内部模块、`platform` 适配接口 | 严禁在领域逻辑中散落未封装的平台原语（Windows 差异收敛于 `core/src/platform/windows/`） |
| **平台与浏览器沙箱** | `browser/Sources/`、`windows/aegis/`、`windows/firewall-svc/`、`core/src/platform/` | `core` 协议与共享存储契约 | UI 框架或直接修改其他平台实现 |

## 3. 平台差异收敛策略

- **视觉与交互**：双端颜色、圆角、字号、间距、动效时长全部对齐 `design/tokens.json`；九景目录与原画由 `assets/guardian/scene-1..9.jpg` 与 `visual_rules.py` 锁定 1:1 一致。
- **系统惯例**：仅保留系统级原生约定——macOS 液态玻璃/菜单栏 `NSPopover`/`⌘` 快捷键/左上红黄绿灯，Windows 托盘/标题栏控件/`Ctrl` 快捷键/WFP 服务与 UAC 提权——全部隔离在各自壳层与适配层。
- **冻结区**：`mobile/` 维持归档冻结状态，仅保持版本同步与既有编译/测试绿灯，不扩展新特性。

## 4. 统一开发与工程入口

所有开发、校验、构建与发布通过根目录统一 CLI `./scripts/shield.sh`（兼提供 `Makefile` 快捷目标）驱动：

| 命令 | 职责 |
|---|---|
| `./scripts/shield.sh dev` | 本机热重载运行（macOS 编译重装 `/Applications/Claude Shield.app`；Windows 启动 Vite/Tauri） |
| `./scripts/shield.sh lint` | AI 花园护栏、Rust `clippy -D warnings`、Swift 类型检查、前端 `tsc` + `eslint --max-warnings 0`、分层与未用代码校验 |
| `./scripts/shield.sh test` | Rust 全量测试、Windows 前端单测、Aegis 持久化/净化与冒烟回归测试 |
| `./scripts/shield.sh build` | 全量门禁 + 性能预算检验 + 生产包构建（macOS DMG/ZIP 或 Windows NSIS/ZIP） |
| `./scripts/shield.sh release <X.Y.Z>` | 校验工作区干净 → 全量门禁 → 单源同步版本号 → 生成 `CHANGELOG.md` → 提交、打 tag 并推送触发双端 CI 矩阵发布 |

## 5. 从 v6.2.1 到 v7.0.0 迁移步骤

1. **P0–P1 缺陷清零（TDD）**：按 `docs/AUDIT.md` 逐项先写失败复现测试再修根因（Windows 命名管道取消安全 & Overlapped 写、OAuth 零 `cmd.exe`、macOS 零空闲 CPU & 有界图片缓存、LaunchGuard 复用与租约防复活、Aegis 竞态与重入安全、前端 ErrorBoundary 与 Promise 异常处理）。
2. **P2–P3 清理与冗余删除**：清零空 `catch`、未用文件 `cx.ts` 与冗余导出、解除类型/分析层循环引用、统一卸载清理与升级同步顺序。
3. **规则入码与 `AGENTS.md` 瘦身**：落地分层机检、未用导出检测、性能预算门禁、提交信息校验与 `git hooks`，对新守卫执行负样本红灯验证，将 `AGENTS.md` 压至 ≤ 30 行。
4. **双端令牌统一与性能优化**：建立 `design/tokens.json` 机检对齐与 `docs/PARITY.md`；压缩九景素材、修正 Vite 分包与懒加载、消除常驻轮询与动画开销，更新 `docs/baseline.md`。
5. **干净构建与自动化发版**：锁定 `rust-toolchain.toml` 与 `.nvmrc`，验证 `git clean -xdf` 从零构建，落地单源版本同步与双端草稿→冒烟→正式发布矩阵，发布 `v7.0.0` 并本机覆盖验证。
