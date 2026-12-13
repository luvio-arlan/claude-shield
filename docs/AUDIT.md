# Claude Shield v7.0.0 全仓技术审计报告

> 审计基准：`release/v7.0`（基于 `v6.2.1` + 九景藏馆清理），覆盖 Rust 核心、IPC/FFI、macOS SwiftUI & Aegis、Windows BoardUI/Tauri/Aegis/WFP、构建与发布链路。
> **收口状态**：全部 23 项问题（P0 × 5、P1 × 8、P2 × 6、P3 × 4）已于 `v7.0.0` 全部修复，均补齐复现/回归测试或机检门禁，无遗留未修项。

## P0｜阻断级（必须全修）

| # | 位置 | 问题与复现 | 修复方案 |
|---|---|---|---|
| **A-01** | `core/src/platform/windows/ipc_win.rs:195-207`、`proxy_gate.rs:736-761` | **Windows 闸门 IPC 命名管道取消安全缺陷**：`ControlListener::accept` 在 `server.connect().await` 之前执行 `guard.take()`；`tokio::select!` 每次收到代理 TCP 连接即取消 `accept_ipc` 并丢弃唯一 `NamedPipeServer` 句柄，导致并发 `query_gate_status_brief` / `send_gate_control` / `GateWatch` 报 `ERROR_FILE_NOT_FOUND` 误判闸门停止。 | 保持 `NamedPipeServer` 在 `*guard` 内等待 `connect().await`，仅在连接成功后 `take()` 并创建下一个管道实例。 |
| **A-02** | `core/src/platform/windows/ipc_win.rs:69-80`、`pipe.rs:217-223` | **Windows `WatchPipe::open` 对 Overlapped 管道同步写失败**：以 `FILE_FLAG_OVERLAPPED` 打开管道后调用 `pipe.write_all`（`lpOverlapped = NULL`），触发 `ERROR_INVALID_PARAMETER (87)`，导致 0ms 实时推送陷入重连退避循环。 | 增加带事件/超时的 `write_overlapped_timeout`（`WriteFile` + `CreateEventW` + `WaitForSingleObject` + `CancelIoEx`）供 `WatchPipe::open` 使用。 |
| **A-03** | `core/src/platform/windows/aegis_win.rs:126-129`、`guard.rs:419-426` | **Windows OAuth `$BROWSER` 批处理注入风险**：`claude-oauth-open.cmd` 使用 `"%~1"`，含双引号或 `%VAR%` 的 URL 可逃逸引号导致 `cmd.exe` 命令执行或环境变量展开。 | 取消 `.cmd` 批处理壳；让 `claude-shield-core.exe` 直接识别单参数 `http(s)://` 作为 `aegis open-oauth --url` 入口，`$BROWSER` 直接指向原生可执行文件，彻底零 `cmd.exe`。 |
| **A-04** | `app/Sources/ThemeAndComponents.swift:441-483`、`ClawdGuardianArtwork.swift:7`、`ShieldViewModel.swift:215,691`、`DashboardEventsSection.swift:79-85` | **macOS 控制台高 CPU（3.5–7.4%）与 295 MiB RSS / 833 MiB 峰值**：实测 `PulsingOpacityView` 的 `.repeatForever` 持续以 60–120Hz 唤醒 `ViewGraph` 与 macOS 26 液态玻璃 `updateFlexEffect()`；`NSImage(named:)` 永久缓存 9 张原画永不释放；`ShieldViewModel` 每 3s 因 `checked_at` 变化强制整树重绘；防护记录页每 5s 全量轮询。 | `PulsingOpacityView` 改用受控/低频静态或仅活跃告警态；九景原画改用 `NSImage(contentsOf:)` + 有界 `NSCache` 并在隐藏控制台时清空；遥测快照比较忽略 `checked_at` 且放宽后台轮询；防护记录改为事件触发 + 降频刷新。 |
| **A-05** | `windows/app/src/App.tsx:62-66`、`ShieldContext.tsx:239,460-469`、`LaunchGuardView.tsx:63,105-145` | **Windows 独立 LaunchGuard 状态污染与弹窗卡死**：强制启动传入未初始化的 `"..."` 作为 `verified_ip` 且不隐藏窗口；窗口复用时 `useState(initialContext)` 忽略新上下文；`handleRecheck` 缺 `catch` 与定时器清理，失败后锁定按钮。 | 强制启动读取 `effectiveContext.currentIP`（过滤占位符）并成功后 `window_hide()`；同步更新 `ctx` 与重置状态；补齐 `try/catch` 与卸载清理。 |

## P1｜高严重度（必须全修）

| # | 位置 | 问题与复现 | 修复方案 |
|---|---|---|---|
| **A-06** | `windows/app/src-tauri/src/commands/telemetry.rs:64-112` | **Windows 退出租约复活竞态 + 反应堆同步 `fsync`**：未在探针启动前采样 `(observed_ms, lease_epoch)`，并发撤销租约后过期探针可复活旧租约，且在单线程探针反应堆上同步写盘。 | 探针前捕获 `(observed_ms, lease_epoch)`，在 `spawn_blocking` 中调用 `_at(..., observed_ms, Some(lease_epoch))` 与 `!is_timestamp_revoked` 写盘（对齐 macOS `ffi.rs`）。 |
| **A-07** | `windows/aegis/src/win_tabs.rs:283-353,426-494` | **Windows Aegis `RefCell` 重入 panic 与 WebView2 控制器泄漏**：`NavigationStarting` 持有 `borrow_mut` 调用 `Navigate`；异步创建标签期间重入 `materialize_active_tab` 会覆盖并泄漏旧 `ICoreWebView2Controller` HWND。 | `Navigate` 前先 `drop(st)`；增加 `creating_tabs: HashSet<u64>` 去重，并在回调发现标签已关闭时 `ctrl.Close()`。 |
| **A-08** | `core/src/phone_check.rs:94-103` | **Windows TUN 模式下局域网检测失效/绑定虚拟 IP**：`lan_ipv4()` 通过 UDP 探测路由在 Clash/sing-box TUN 下返回 `198.18.0.1`（`None`）或不可达虚拟 `172.19.0.1`。 | Windows 下通过 `GetAdaptersAddresses` 枚举物理网卡（Ethernet / Wi-Fi 且排除虚拟/TUN 及 `198.18.0.0/15`）获取真实局域网 IPv4。 |
| **A-09** | `core/src/platform/windows/setup_win.rs:211-240`、`core/src/aegis.rs:488-493` | **Windows 子进程未加 `CREATE_NO_WINDOW` 导致每 3s 闪黑框**：`schtasks.exe` 与 `clip.exe` 缺少 `0x0800_0000` 标志且巡检状态每 3s 重复查询。 | 统一附加 `CREATE_NO_WINDOW`，并对 `is_daily_patrol_task_registered` 增加可失效 TTL 缓存。 |
| **A-10** | `windows/app/src-tauri/src/updater.rs:426`、`useAppUpdater.ts:299`、`AppUpdateView.tsx:138` | **Windows 更新页 `html_url` 未校验可信主机**：未校验 GitHub Releases 域名即 `window.open`。 | Rust `updater.rs` 校验 `https://github.com/luvio-arlan/claude-shield/`（异常回退默认发布页），前端补充 `isTrustedGitHubUrl()` 守卫。 |
| **A-11** | `windows/app/src/main.tsx`、`App.tsx`、`routing.ts`、`ShieldContext.tsx`、`useAppUpdater.ts`、`useMihomoNodes.ts`、`PhoneCheckSheet.tsx`、`OnboardingWizardView.tsx`、`soundEngine.ts` | **前端缺 ErrorBoundary、11 处未捕获 Promise、9 处空 `catch`、向导 UAC 取消误中断**：懒加载或异常数据直接白屏；订阅/轮询/音频恢复缺错误处理；取消 WFP UAC 导致已完成的 `run_setup` 报错中断。 | 新增根级 `ErrorBoundary`；补齐所有 Promise `.catch` 与显式非空错误处置（记 `console.warn` 或状态回退）；校验 `routing.ts` 上下文结构；隔离向导内 `toggle_firewall` 异常。 |
| **A-12** | `windows/app/vite.config.ts:27-31`、`tauri.ts:36`、`ShieldContext.tsx:29`、`useMihomoNodes.ts:71` | **前端入口 `index-*.js` 膨胀至 300.7 KB（gzip 102.8 KB）+ 热路径数组扫描**：静态 `manualChunks` 漏掉 `react-dom/client` 与 `scheduler`；生产包静态打入 `mockAdapter`（691 行）；4 个窗口均预加载分析引擎；循环内重建数组 `.includes()`。 | 函数式 `manualChunks` 正确拆分 React 生态；仅非 Tauri 环境懒加载 `mockAdapter`；按需加载 `eventsAnalytics`；用模块级 `Set` 消除 `js.loop-scan`。 |
| **A-13** | `browser/Sources/AegisAppDelegate.swift:66-108` | **macOS Aegis 启动会话恢复竞态导致重复开窗**：`sessionRestored = true` 在 `await restoreProfileSession` 完成前即置位，触发收件箱 URL 抢占首窗后再开第二窗。 | 拆分 `sessionRestoreStarted` 与 `sessionRestored`，仅在恢复完成后置位。 |

## P2｜中严重度（全部修复）

| # | 位置 | 问题与复现 | 修复方案 |
|---|---|---|---|
| **A-14** | `core/src/platform/windows/setup_win.rs:251-260` | **Windows 卸载回退路径残留小写代理变量**：仅清理大写键，残留 `http_proxy`/`https_proxy`/`all_proxy`/`no_proxy`/`NODE_OPTIONS`/`NODE_USE_ENV_PROXY`/`LANG`/`LC_ALL`/`sandbox.enabled`。 | 对齐 `core/src/uninstall.rs:170-208` 清理完整注入键集合并补单测。 |
| **A-15** | `core/src/autopilot.rs:43-65,221-228`、`core/src/gate_ipc.rs:576-580` | **Windows 同步核心二进制在守护进程运行中覆盖失败 + 双份全量读入内存**：先拷贝再重启触发 `ERROR_ACCESS_DENIED`；`fs::read` 整文件对比占双倍内存；端口变更未等闸门退出。 | 改用流式大小+哈希对比；Windows 先优雅停闸门并等待退出再覆盖；启用 `wait_until_gate_stopped`。 |
| **A-16** | `windows/app/src/state/ShieldContext.tsx:735-769`、`useAppUpdater.ts`、`useMihomoNodes.ts`、`useUsageGuard.ts` | **Context `useMemo` 每帧失效 + 多窗口重复挂更新定时器**：子 Hook 每次渲染返回新对象导致整棵树重渲染；Popover 也运行 6h 更新定时器。 | 稳定化全部 Hook 返回对象与回调引用；仅 `console` 窗口挂载周期自动更新检查。 |
| **A-17** | `windows/app/src/state/ShieldContext.tsx:611-660` | **Windows 设置开关失败不回滚**：`run_setup` 失败后本地开关停留在假成功状态。 | `applySetupPreferences` 返回 `false` 时回滚开关状态（对齐 macOS）。 |
| **A-18** | `app/Sources/ShieldViewModelActions.swift:700-745` | **macOS `enableSystemURLRouter` 读取过期异步标志**：同步读取仍在后台刷新的 `isSystemURLRouterActive`。 | 将 `refreshSystemURLRouterStatus()` 改为 `async -> Bool` 并 `await` 返回值。 |
| **A-19** | `app/Sources/Updater.swift:215,746-773`、`ShieldViewModelUpdateActions.swift:171-184` | **macOS 更新器边界缺陷**：提权替换后无权限删 `BACKUP_APP` 残留整份 `.app`；`isTrustedGitHubURL` 未禁自定义端口；`latest == nil` 或同 tag 重传资产未正确处理。 | 提权路径内部验证启动后删备份；校验 `url.port == nil`；处理 `latest == nil` 与同 tag 刷新。 |

## P3｜低严重度、死代码与工程债

| # | 位置 | 问题 | 处置 |
|---|---|---|---|
| **A-20** | `windows/aegis/src/store_io.rs:167` | 临时存储文件未施加仅当前用户可见的 Owner-Only DACL。 | 复用/对齐 `D:P(A;;GA;;;{sid})` 权限创建临时文件。 |
| **A-21** | `windows/app/src/utils/cx.ts`、`TrayContextMenuView.tsx`、未用 TS 导出、2 处 `import type` 循环引用 | `cx.ts` 无人引用；`TrayContextMenuView` 在 render 内声明组件；部分未用导出与类型环。 | 删除 `cx.ts`，提取 `MenuRow` 到模块顶层，消除环与冗余导出，并用机检防回流。 |
| **A-22** | `browser/Sources/AegisTab.swift:328`、`AegisTabDelegates.swift:374,408`、`ShieldContext.tsx:103` | 硬编码 `"新标签页"`、`retryWebView` 滞留、`toastTimerRef` 未在卸载时清理。 | 改用 `AegisStrings.current.newTabTitle`、完成后置 `nil`、补 unmount `clearTimeout`。 |
| **A-23** | 根仓库脚本 / CI / `.gitignore` / 工具链 | 缺少统一 `dev/build/test/lint/release` 入口、单源版本同步脚本、双端发布矩阵、性能预算门禁、依赖分层与提交信息校验钩子。 | 阶段 5–10 一次性收口落地并全部执行负样本验证。 |
