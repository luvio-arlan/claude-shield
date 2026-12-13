# Claude Shield 性能与工程基线（v6.2.1 → v7.0.0）

> 记录升级前（`v6.2.1` / commit `04a3d6d`）与升级后（`v7.0.0`）的实测数据；无 Windows 真机项注明估算来源（GitHub Actions `windows-latest` 日志与 `gh release` 产物）。

## 1. 构建与产物体积

| 指标 | macOS (arm64) v6.2.1 基线 | macOS v7.0.0 | Windows (x64) v6.2.1 基线 | Windows v7.0.0 |
|---|---:|---:|---:|---:|
| 全量门禁 + 打包耗时 | 2m15s（热缓存 `build-release.sh`） | 待测 | 17m20s（`windows-latest` CI 含 E2E） | 待测 |
| 前端生产构建耗时 | — | — | 1.18s（`vite build`） | 待测 |
| 安装包体积（DMG / Setup.exe） | 13.90 MiB（14,571,814 B） | 待测 | 8.47 MiB（8,884,271 B） | 待测 |
| 便携包体积（ZIP） | 13.72 MiB（14,390,107 B） | 待测 | 10.95 MiB（11,481,838 B） | 待测 |
| 前端入口 JS（raw / gzip） | — | — | 300.7 KB / 102.79 KB | 待测 |
| 前端全部 JS / CSS / 九景原画 | — | — | 654.4 KB / 48.7 KB / 2,505.9 KB | 待测 |

## 2. 运行时冷启动与空闲资源

| 指标 | macOS v6.2.1 基线 | macOS v7.0.0 | Windows v6.2.1 基线 | Windows v7.0.0 |
|---|---:|---:|---:|---:|
| 核心 CLI 冷启动（`--version`） | 9.1 ms | 待测 | 估算 ~15–25 ms（同 Rust 核心） | 待测 |
| 桌面控制台冷启动至就绪 | 待干净测（打开控制台首帧） | 待测 | 估算 ~800–1200 ms（WebView2 + 300KB 入口） | 待测 |
| 闸门守护进程空闲 RSS / CPU | 7.2 MiB / 0.1% CPU | 待测 | 估算 ~8–12 MiB / ~0.1%（同 Tokio 反应堆） | 待测 |
| 桌面端前台/常驻 RSS / CPU | 294.7 MiB / 3.6%–7.5%（控制台常开+图片永驻缓存） | 待测 | 估算 ~60–110 MiB（WebView2 托盘模式） | 待测 |

## 3. 质量、测试与依赖规模

| 维度 | v6.2.1 基线 | v7.0.0 |
|---|---:|---:|
| 生产代码总量（非冻结） | ~116,489 LOC（Rust/Swift/TS/Scripts） | 待测 |
| 自动化测试通过数 | 356 项全绿（core 256 + Win-FW 4 + Win-Aegis 55 + Win-UI 26 + Win-Tauri 13 + Mobile-FFI 1 + Aegis sh 2） | 待测 |
| Lint / Typecheck 错误与警告 | 0 errors / 0 warnings | 待测 |
| `audit-slop.py` 基线项 | 219 项（冻结于 `.garden-baseline.json`），L1 15/100 | 待测 |
| 前端直接依赖（prod / dev） | 5 / 20（`windows/app/package.json`） | 待测 |
| Rust 锁文件包总数（core / win-fw / win-aegis / tauri / mobile） | 152 / 45 / 54 / 486 / 173 | 待测 |
| 九景原画素材总大小（9 × 1024×640 JPEG） | 2,566,043 B（2.45 MiB） | 待测 |
