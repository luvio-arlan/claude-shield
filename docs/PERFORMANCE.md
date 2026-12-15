# Claude Shield 性能基线与预算

> 性能与工程基线唯一权威文档。硬性阈值统一维护于 [`perf/budget.json`](../perf/budget.json) 并由 `scripts/check-perf-budget.py` 与 `scripts/garden-guard.py` 在 CI 强制门禁；下表记录 v7 实测基线（对照 `v6.2.1` 历史参照；无 Windows 本机实测项注明来自 GitHub Actions `windows-latest` 或架构估算）。

## 1. 构建与产物体积

| 指标 | macOS (arm64) v6.2.1 | macOS v7 实测 | Windows (x64) v6.2.1 | Windows v7 实测 | CI 预算上限 |
|---|---:|---:|---:|---:|---:|
| 全量门禁 + 打包耗时 | 2m15s（热缓存） | 2m16s 热缓存 / 4m11s 从零 / 15m49s CI | 17m20s（CI 含 E2E） | **16m32s**（CI 含实机 E2E） | — |
| 前端生产构建耗时 | — | — | 1.18s（`vite build`） | **0.76s**（-35.6%） | — |
| 安装包（DMG / Setup.exe） | 13.90 MiB | **12.56 MiB** 本机 / **12.73 MiB** CI | 8.47 MiB | **7.11 MiB**（-16.0%） | mac ≤13.5 / Win ≤12.0 MiB |
| 便携包（ZIP） | 13.72 MiB | **12.39 MiB** 本机 / **12.56 MiB** CI | 10.95 MiB | **9.64 MiB**（-11.9%） | mac ≤13.5 MiB |
| 前端入口 JS（raw / gzip） | — | — | 300.7 KB / 102.79 KB | **46.3 KB / 17.83 KB**（-82.7% gz） | ≤60 KB / ≤25 KB gz |
| 前端总 JS / CSS gz | — | — | 654.4 KB / 10.6 KB | **642.8 KB（206.8 KB gz）/ 10.53 KB** | ≤660 KB（215 gz）/ ≤13 KB |
| 九景原画（9 × 1024×640 JPEG） | 2,505.9 KB | **1,161.6 KB**（-53.6%） | 同源 | **1,161.6 KB** | ≤1,300 KB |
| 应用 PNG 图标总量 | 1,088.1 KB | **717.9 KB**（-34.0%） | 同源 | **717.9 KB** | ≤800 KB |

## 2. 运行时冷启动与空闲资源

| 指标 | macOS v6.2.1 | macOS v7 实测 | Windows v7（估算） | 目标预算 |
|---|---:|---:|---:|---:|
| 核心 CLI 冷启动（`--version`） | 9.1 ms | **3.41 ms**（10 次均值，3.0–4.0 ms） | ~10–20 ms（同 Rust 核心） | ≤50 ms |
| 闸门守护进程空闲 RSS / CPU | 7.2 MiB / 0.1% | **7.3 MiB / 0.0%–0.1% CPU** | ~8–12 MiB / ~0.1% CPU | ≤15 MiB |
| 桌面端托盘/菜单栏静置 RSS / CPU | 243–295 MiB / 3.6–7.5% | **90.6 MiB / 0.0% CPU**（-69% RSS） | ~50–90 MiB（销毁隐藏 WebView） | ≤1.0% CPU |
| 控制台开启稳态 RSS / CPU | 294.7 MiB（峰值 833） | **158.7–162.5 MiB / 0.0% CPU**（-45% RSS） | ~75–120 MiB | ~160 MiB |

## 3. 工程质量与代码健康度

| 维度 | 当前状态 |
|---|---|
| 自动化测试套件 | **371 项全绿**（core 267 + Win-FW 4 + Win-Aegis 55 + Win-UI 28 + Win-Tauri 14 + Mobile-FFI 1 + macOS Aegis 集成脚本 2） |
| 静态检查与守卫 | `0 errors / 0 warnings`（`scripts/garden-guard.py`、`clippy -D warnings`、`swiftc`、`tsc`、`eslint --max-warnings 0`） |
| `audit-slop.py` 静态基线债 | **0 项**（`.garden-baseline.json` 为空，零存量 + 零新增双门禁） |
| 模块目录平坦度 | `core/src/` 5 领域子目录（≤14 文件/目录）· `app/Sources/` 6 领域子目录（≤15 文件/目录）· `windows/app/src/` ≤20 文件/目录 |
| 锁定工具链 | Rust `1.100.1`（`rust-toolchain.toml`）· Node `22`（`.nvmrc`）· pnpm `12.4.1` |
