# Claude Shield v4.3 执行计划（交给新会话执行）

> 新会话只需读：`AGENTS.md` + 本文件。按 Phase 顺序做，**每个 Phase 结束跑 `./scripts/check.sh` 全绿后单独提交一次**（`feat(v4.3.0): ...`）。
> 目标版本：`4.3.0`（`core/Cargo.toml`、`Updater.swift` 兜底版本、README 下载文件名、SKILL.md `v4.3` 必须同步，`check_version_parity` 会强制检查）。

## 已核实的代码现状（省去重新探索）

| 事实 | 位置 |
|---|---|
| 签名只有 ad-hoc：`codesign --force --deep --sign -` | `scripts/toolchain.sh:142`（`assemble_shield_bundle`） |
| 发布脚本产出 dmg/zip + SHA256SUMS，无公证 | `scripts/build-release.sh` |
| CI 只跑 `./scripts/check.sh`（macos-latest） | `.github/workflows/ci.yml` |
| 已有带上限的 JSONL 追加工具 `append_jsonl_capped(name, &value, max)` | `core/src/config.rs:229`（巡检记录已在用：`patrol.rs:168` → `patrol-history.jsonl`） |
| mihomo 控制器发现：只认回环地址，从 Clash Verge 等 yaml 读取 `external-controller` + `secret` | `app/Sources/KernelWatchers.swift`（`MihomoEventMonitor`，约 247–300 行） |
| 控制台 Tab：`radar / browser / profiles / purity / settings` | `app/Sources/DashboardState.swift:255` |
| 行数上限：Swift/Rust 单文件 800 行（`LINE_RATCHET` 可单独放宽，但不要放宽） | `scripts/garden-guard.py:30` |
| 已接近上限、**不能再往里加代码**的文件：`pf_guard.rs` 792、`proxy_gate.rs` 778、`ShieldViewModel.swift` 768、`proc_audit.rs` 765、`ShieldViewModelActions.swift` 722 | 新功能一律新建文件 |
| `garden-guard.py` 已 825 行 | 新增检查超过 ~950 行时，拆成 `scripts/garden_guard/` 包，`garden-guard.py` 只做入口（保持“单一门禁”） |

---

## Phase 1 — README 刷新 + 能力边界说明（先做，最便宜）

1. 版本号统一升到 `4.3.0`（见顶部）。
2. README 「为什么需要 Claude Shield？」之后插入下面这一节（文案已定稿，可微调排版，不要改含义）：

```markdown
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
```

3. 把所有新功能（Phase 3–5）写进「核心技术亮点」和「界面预览」说明文字；截图在 Phase 5 完成后用 `./scripts/dev-reload.sh` 实机重拍（`assets/screenshot-*.png`）。
4. 同步刷新 `SKILL.md`（v4.3 表格新增：防护记录、手机体检、同地区自动换节点）和 `promo/index.html` 中的版本号与功能列表。
5. **沉淀规则**（`garden-guard.py` 新增 `check_readme_boundary`）：README 必须包含 `## 能力边界` 标题和 `只做一件事` 字样；规则说明：营销文案不得承诺网络层以外的效果。

---

## Phase 2 — Developer ID 签名 + 公证（可选开启，不改变无证书时的现有行为）

> 需要用户自备 Apple Developer 账号（每年 99 美元）。**不要把任何证书、密码或 Apple ID 写进仓库**，只通过环境变量和钥匙串配置文件读取。

1. `scripts/toolchain.sh`：`assemble_shield_bundle` 读 `SHIELD_SIGN_IDENTITY`（例如 `Developer ID Application: XXX (TEAMID)`）。
   - 未设置 → 保持现在的 ad-hoc `--sign -`（本地开发和 CI 不受影响）。
   - 已设置 → 由内而外签名，不用 `--deep`：先签 `Contents/Helpers/Aegis.app`，再签内嵌二进制 / helper，最后签主 App；参数 `--options runtime --timestamp`，并传入各自的 entitlements 文件（新建 `app/Shield.entitlements`、`browser/Aegis.entitlements`，最小权限；WebKit 需要 `com.apple.security.cs.allow-jit` 时只给 Aegis）。
2. `scripts/build-release.sh`：设置了 `SHIELD_NOTARY_PROFILE`（`xcrun notarytool store-credentials` 创建的钥匙串配置名）时，执行 `notarytool submit --wait` → `stapler staple`（dmg 和 .app 都要）→ `spctl -a -vv` 和 `stapler validate`，任何一步失败就退出（fail closed，绝不发布半公证的包）。之后再算 SHA256SUMS。
3. root pf helper（`/Library/PrivilegedHelperTools/com.local.claude.shield.pf`）也要用同一身份签名；`pf_guard.rs` 安装前用 `codesign -v` 校验签名（只在 Developer ID 构建下强制，ad-hoc 构建只记录一条警告）。新逻辑写到新文件 `core/src/pf_sign_verify.rs`，`pf_guard.rs` 不能再变长。
4. README「下载安装」：公证版直接双击打开，删除“右键打开 / 系统设置放行”的说明（如果有）；保留一行“从源码自行构建为 ad-hoc 签名”的提示。
5. **沉淀规则**：garden-guard 新增 `RELEASE_NOTARIZE_FAIL_CLOSED`（build-release.sh 中 `notarytool` 之后必须有 `stapler validate`，且脚本带 `set -euo pipefail`）；新增 `NO_SIGNING_SECRETS`（仓库内禁止出现 `-p 密码`、`--password`、`.p12`、`AC_PASSWORD` 字样）。

---

## Phase 3 — 防护记录时间线（让用户“看见”保护在工作）

**核心**：新建 `core/src/shield_events.rs`（不超过 400 行）。
- 记录到 `shield-events.jsonl`，复用 `append_jsonl_capped`，上限 2000 行。
- 事件结构 `ShieldEvent { ts, kind, profile_id, detail }`，`kind` 取值：
  `gate_trip`（detail：`wake | drift | offline | unknown_exit`）、`gate_restore`、`leak_blocked`（按分钟聚合计数，**不逐条写请求**）、`telemetry_blocked`（聚合计数）、`purity_change`（分数前后值）、`node_switch`（Phase 5）、`profile_switch`、`patrol_result`。
- 写入点：`gate_policy.rs` 闸门状态 CAS 切换成功之后（只调用一行 `shield_events::record(...)`，不能拖慢 0ms 路径：先放进内存环形缓冲，由 worker 线程每 5 秒批量写盘）；`proxy_gate.rs` 拦截计数用 `AtomicU64`，由 worker 定期清零并写入一条聚合事件；`patrol.rs` 巡检结果。
- **隐私**：只记录类别和计数，**绝不记录**用户访问的域名、URL、请求内容；只保存在本地，不上传。
- FFI：`shield_events_json(since_ts) -> *mut c_char` 和 `shield_events_weekly_summary_json()`，同步镜像到 `ClaudeShieldCore.h`；Swift DTO 加到 `Models.swift`（DTO 一致性检查会自动比对）。
- 单元测试：环形缓冲溢出、聚合计数、上限轮转、隐私字段（序列化结果中不含 `host` / `url`）。

**界面**：
- 控制台新增 Tab `case events`，标题「防护记录」，图标 `clock.arrow.circlepath`；新建 `DashboardEventsSection.swift`：顶部 4 张统计卡（本周自动断流 / 拦截泄露 / 拦截遥测 / 纯净度变化），下方按天分组的时间线，复用 `ShieldCard`、`ShieldChip`、`ShieldEmptyState`。
- Popover 雷达加一行小字：“本周已自动保护 N 次”（字号 ≥ 11pt）。
- 每周一首次唤醒时发一条本地通知“上周 Shield 为你拦截了 N 次风险”，可在「防护设置」里关闭。
- 文案：平实的中文，例如“电脑唤醒时自动暂停访问 · 已恢复”，不要出现 `gate_trip` 这类内部名称。

**沉淀规则**：`EVENTS_NO_URL_FIELDS`（`shield_events.rs` 里不能出现 `url`、`host`、`path` 字段名）、`EVENTS_OFF_HOT_PATH`（`proxy_gate.rs` 中禁止调用 `append_jsonl`）。

---

## Phase 4 — 扫码给手机体检（不做原生 App）

**流程**：控制台「纯净度体检」页 →「给手机体检」按钮 → 弹窗显示二维码 → 手机（与 Mac 在同一局域网）扫码 → 手机浏览器打开体检页，自动检测 → 结果同时显示在手机和 Mac 上。

**核心**：新建 `core/src/phone_check.rs`。
- 只在弹窗打开时启动一个极简 HTTP 服务（std `TcpListener`，参照 `proxy_gate.rs` 的手写解析方式，不引入新依赖），绑定局域网地址、随机端口。
- 路径中带 128 位 CSPRNG 一次性令牌（`/c/<token>`），**5 分钟自动关闭**，提交一次结果后令牌失效，关闭弹窗立即停止；除此之外的路径一律返回 404；只提供 `GET` 页面和 `POST` 结果两个接口，绝不转发流量。
- 页面写在 `core/assets/phone-check.html`，用 `include_str!` 打包；纯原生 JS，无第三方脚本。
- 手机页面检测项：
  1. 出口 IP：调用一个支持 CORS 的 IP 回显服务（实现前先用 `curl -sI` 确认返回 `Access-Control-Allow-Origin`）；取不到就显示“无法检测”，**不准显示绿色**。
  2. WebRTC 泄露：`RTCPeerConnection` + STUN 收集 srflx 候选地址，与出口 IP 对比。
  3. 时区与语言：`Intl.DateTimeFormat().resolvedOptions().timeZone`、`navigator.languages`，与出口地区对比。
  4. 是否与 Mac 同出口：对比当前 Mac 身份空间的出口 IP 和地区（同 IP 最好；同地区可以接受；不同国家 → 高风险）。
  5. DNS 泄露：浏览器内无法可靠检测，**明确显示“手机浏览器无法检测，请在代理软件里开启远程 DNS”**，不能伪造结果。
- 结果 POST 回 Mac 后，用 `purity_intel` 对手机出口 IP 打分（先确认它是否支持指定 IP；如果只能查本机出口，就新增 `score_ip(ip)` 入口，复用缓存和 429 熔断）。
- 手机端还要给一份**固定的设置清单**（静态文案）：系统语言、关闭“自动设置时区”并手动设置为出口城市、Claude App 走代理规则、代理软件关闭 IPv6、开启远程 DNS。

**界面**：新建 `PhoneCheckSheet.swift`，二维码用 CoreImage `CIQRCodeGenerator` 生成（不引入新依赖），显示倒计时和“等待手机扫码…” → 结果卡片。

**沉淀规则**：`PHONE_CHECK_TTL`（`phone_check.rs` 必须包含 TTL 常量 ≤ 300 秒，且令牌由 CSPRNG 生成）、`PHONE_CHECK_NO_FAKE_GREEN`（页面 JS 中“无法检测”分支不能映射到通过状态，用固定的 `status: "unknown"` 字面量检查）。

---

## Phase 5 — 同地区自动换节点（从“发现问题”到“自动修复”）

**原则（必须写进代码注释和 AGENTS.md）**：
- **只在同一国家 / 地区内切换**。同一账号的出口在不同国家之间跳动，本身就是风控信号，比节点稍差更危险。
- 切换期间闸门保持断开，新出口三点核验通过后才放行（fail closed）；出口租约（`exit_lease.rs`）立即作废。
- 频率限制：每个身份空间 30 分钟内最多 1 次，每天最多 3 次；超出后只提醒，不再切换。
- 默认「仅提醒」，用户在「防护设置」里开启「同地区自动切换」后才会自动切换（因为这会改动用户代理软件的选择）。

**实现**：新建 `app/Sources/MihomoNodeSwitcher.swift`（复用 `MihomoEventMonitor` 已发现的回环控制器地址和 secret，**只连回环地址**）。
- 找到 Claude 流量所在的策略组：调用 `GET /connections`，找出目标是 anthropic / claude 的连接，取它的 `chains`；找不到时让用户在设置里手动选。
- 候选节点：`GET /proxies/<group>`，按名称或已缓存的出口地区筛出同地区节点 → `GET /proxies/<name>/delay` 测延迟 → 按“历史纯净度缓存（按节点名记录）+ 延迟”排序。
- 触发条件（Rust 侧判断，通过现有 worker 事件通知 Swift）：纯净度低于阈值、CUSUM 判定延迟持续劣化、出口无法核验。
- 切换：`PUT /proxies/<group>` → 等待 mihomo 事件 → 重新核验 → 写入 `node_switch` 事件（Phase 3）。
- 节点纯净度缓存：新建 `core/src/node_reputation.rs`，记录 `{node_name, exit_ip, country, score, ts}`，上限 200 条。

**界面**：「防护设置」新增开关行（`ShieldSwitchRow`）「同地区自动切换节点」，说明文字：“节点变差时自动换到同一地区的更好节点，不会跨国切换”；雷达页显示最近一次切换。

**沉淀规则**：`NODE_SWITCH_SAME_REGION`（`MihomoNodeSwitcher.swift` 的切换函数里必须调用同地区过滤函数）、`NODE_SWITCH_RATE_LIMIT`（必须存在 30 分钟 / 每天 3 次两个常量）、`MIHOMO_LOOPBACK_ONLY`（新文件同样拒绝非回环地址）。

---

## Phase 6 — 收尾与沉淀

1. `AGENTS.md` 第 1 节「架构地图」补上新文件：`shield_events.rs`、`phone_check.rs`、`node_reputation.rs`、`pf_sign_verify.rs`、`DashboardEventsSection.swift`、`PhoneCheckSheet.swift`、`MihomoNodeSwitcher.swift`；第 3 节「人类原则」新增第 6 条：**只管网络环境，并诚实说明边界**；第 7 条：**自动修复不能制造新的风控信号（同地区、限频、切换期间断流）**。
2. 实机验证：`./scripts/dev-reload.sh` → 用 Aegis 冒烟测试（AGENTS.md 第 2 节的两条命令）→ 合盖唤醒一次，确认「防护记录」里出现断流和恢复两条事件 → 用手机扫码完成一次体检。
3. 重拍 README 截图，加上「防护记录」和「手机体检」两张图。
4. 本文件末尾追加「执行记录」：每个 Phase 的完成情况、踩过的坑。凡是能写成确定性检查的，都写进 `garden-guard.py`，不要只留文字说明。

---

## 不在 v4.3 范围内（单独立项）

- **Windows 版**：需要单独开会话做可行性评估。第一步只做两件事：① `cargo check --target x86_64-pc-windows-msvc`，统计哪些模块只能在 macOS 上用（pf、launchctl、vnode 等），给它们加 `cfg` 隔离；② 写 `docs/WINDOWS-PORT.md`，确定 pf → WFP、LaunchAgent → Windows 服务、SwiftUI → WinUI 3 / Tauri 的替代方案。UI 层需要重写，工作量远大于 v4.3 整体。
- **原生 iOS App**：不做（无法控制其他 App，国区 App Store 不允许 VPN 类 App 上架）。手机端由 Phase 4 的网页体检覆盖。

---

## 执行记录

### Phase 1 — 已完成（2026-11-29）

- 版本统一升到 `4.3.0`：`core/Cargo.toml` + `Cargo.lock`、`Updater.swift` 兜底版本、README 下载文件名与 `build-release.sh 4.3.0` 示例、SKILL.md `v4.3`。
- README 在「为什么需要 Claude Shield？」之后插入定稿的「能力边界」一节；SKILL.md 同步加一段能力边界说明。
- 新增 `check_readme_boundary`（`README_BOUNDARY`）：README 必须有 `## 能力边界` 和 `只做一件事`；README 与 SKILL.md 都必须列出 `付款卡` / `手机号` / `使用政策` 这几项用户自担因素。
- **刻意推迟**：第 3 步（「核心技术亮点」「界面预览」写入 Phase 3–5 新功能）和第 4 步中 SKILL.md 的新功能表格行，挪到对应 Phase 落地之后再写——提前写进去就是在宣传还不存在的功能，违反「零虚标」原则。
- `promo/index.html` 是 60 秒动画宣传片，页面内没有版本号或功能列表，无需改动。
- 踩坑：`check.sh` 中 `proxy_gate` 的两个回环端口测试在 Claude Code 沙盒内会因禁止绑定本地端口而失败（`Operation not permitted`），在沙盒外运行全部通过；不是代码问题。
- 踩坑：macOS 自带的 BSD `sed` 不支持 `\b`，批量替换版本号改用 `perl -pi`。

### Phase 2 — 已完成（2026-11-29，Developer ID 路径待用户证书实测）

- `toolchain.sh`：新增 `sign_shield_bundle`。未设置 `SHIELD_SIGN_IDENTITY` 时仍是 ad-hoc `--deep --sign -`；设置后由内而外签名（`Aegis.app` → `claude-shield-core` → 主 App），带 `--options runtime --timestamp`，不用 `--deep`，最后 `codesign --verify --strict --deep`。新增 `signing_team_id`，从身份字符串里解析 `(TEAMID)`。
- Entitlements：`app/Shield.entitlements` 刻意留空（osascript 只用自身的 StandardAdditions 发通知、弹管理员授权框，不向其他 App 发 Apple Events）；`browser/Aegis.entitlements` 只给 `device.audio-input` / `device.camera`。开启 hardened runtime 后没有这两项，网页麦克风和摄像头会直接失效。**不给 `allow-jit`**：WKWebView 的 JIT 跑在 Apple 签名的 WebContent 进程里。
- `build-release.sh`：设置了 `SHIELD_NOTARY_PROFILE` 但没有签名身份时直接报错退出。公证顺序是：App 打 zip → 提交并等待 → staple → validate → `spctl`；**再**用 staple 过的 App 生成 DMG → 签名 DMG → 公证 → staple → validate → `spctl`；最后才算 SHA256SUMS。一开始写成“只公证 DMG 再给 App staple”，这样 DMG 里装的 App 副本永远不会被 staple，已改正。
- `pf_sign_verify.rs`：发布构建在编译期写入 `SHIELD_EXPECTED_TEAM_ID`（`option_env!`）。写入期望 TeamID 的构建里，安装后的 root helper 必须通过 `codesign --verify --strict`、带 `Developer ID Application` 证书、且 TeamID 一致，否则删除文件、安装失败（fail closed），被重签或剥成 ad-hoc 的二进制也会被拒绝。ad-hoc 构建只打印一条警告。`pf_guard.rs` 从 792 行降到 791 行。
- README / SKILL.md：公证版直接双击打开；删除“右键 → 打开”的说明；保留一行“源码自建或未公证的包为 ad-hoc 签名，用 `xattr -cr` 放行”。新增可选的签名 + 公证构建命令示例。
- 沉淀规则：`RELEASE_NOTARIZE_FAIL_CLOSED`（`set -euo pipefail`、`notarytool submit` 之后必须有 `stapler validate`、SHA256SUMS 必须最后算）、`RELEASE_SIGN_OPT_IN`、`RELEASE_SIGN_INSIDE_OUT`（Developer ID 分支除 `--verify` 外不能出现 `--deep`）、`PF_HELPER_SIGNATURE`、`NO_SIGNING_SECRETS`（扫描 git 跟踪文件；本文件和 guard 自身豁免）。每条规则都用“故意改坏”的方式验证过会报错。
- 踩坑：`--deep` 规则第一版只匹配 `--deep --sign`，漏掉了 `--force --deep --options runtime`，改为按行检查。
- 踩坑：在 zsh 里直接 `source scripts/toolchain.sh` 时，`BASH_SOURCE` / `BASH_REMATCH` 都不生效，必须用 `bash -c`。
- **未验证**：本机没有 Developer ID 证书（`security find-identity` 结果为 0）。真正的签名 → 公证 → staple 链路需要用户配好证书后跑一次 `SHIELD_SIGN_IDENTITY=… SHIELD_NOTARY_PROFILE=… bash scripts/build-release.sh 4.3.0`，然后在另一台 Mac 上双击确认不弹安全提示。

### Phase 3 — 已完成（2026-11-29，界面待实机查看）

- 核心 `core/src/shield_events.rs`（368 行）：
  - `record()` 只写进程内环形缓冲（512 条），不碰磁盘。`flush()` 批量写入 `shield-events.jsonl`，上限 2000 行，超出后 tmp + rename 轮转。
  - 守护进程、App（FFI）、CLI 巡检都会写这个文件，所以用 `File::lock` 文件锁串行化（Rust 1.89+）。
  - 没有用 `append_jsonl_capped`：它每写一行都要重读整个文件，而且没有跨进程锁。
- 闸门写入点：`GateRuntime::update_ctrl` 改为返回 CAS 之前的模式（不增加行数）。`set_mode` 在落盘之后调用一次 `record_gate_transition(prev_open, now_open, reason)`，断流先于落盘的顺序不变。守护进程里由 `spawn_gate_flusher` 每 5 秒写一次盘。
- 拦截计数：**没有改成“定期清零”**。原来的 `blocked_fail_closed` / `blocked_telemetry` 是累计值，状态页还在用；flusher 每 60 秒取一次增量，写成一条 `leak_blocked` / `telemetry_blocked` 聚合事件。这样 `proxy_gate.rs` 的转发热路径一行都没改。
- 断流原因映射（`trip_detail`）：`system_sleep`→`wake`，`ip_drift` / `region_banned`→`drift`，`upstream_down` / `tun_lost`→`offline`，其他→`unknown_exit`。`profile_switch` / `manual_pause` / `shutdown` / `uninstall` 不算断流（身份切换单独记成 `profile_switch`）；这类断流之后的“恢复”也不记，避免时间线上出现没有原因的“已恢复”。
- 纯净度：只有完整报告（`combined_fraud_score` 有值）才参与比较，分数变化 ≥ 10 分或等级变化时记录 `purity_change`（detail 格式 `旧:新`）。离线或兜底报告不会写入记录，保持零虚标。
- 巡检写 `patrol_result`（`passed` 或 `alerts:N`），身份切换写 `profile_switch`。`node_switch` 常量已预留给 Phase 5。
- 事件结构比计划多了一个 `count` 字段（聚合事件需要）。
- FFI：`claude_shield_events_json(since_ts)` 和 `claude_shield_events_weekly_summary_json()`，读之前先 `flush`。头文件、`Models.swift` DTO 和 DTO 一致性检查的对照表都已同步。
- 界面：
  - 控制台新增「防护记录」Tab（`DashboardEventsSection.swift`）：4 张统计卡 + 最近 30 天按天分组的时间线 + 空状态 + 隐私说明。
  - 菜单栏雷达在防线矩阵下方显示“本周已自动保护 N 次”（11pt）。N = 断流次数 + 拦截的泄露尝试；遥测拦截数量太大，只在统计卡里单独显示。
  - `ShieldEventsStore.swift`：周一首次唤醒（或启动）时，如果上周有风险事件，发一条本地通知，每周最多一次；上周是 0 次时不发。「防护设置」新增开关「每周一发送防护报告通知」（默认开启）。
  - 用户看到的文案全部是平实中文，不出现 `gate_trip` 这类内部名称。
- 单元测试 6 个：环形缓冲溢出、2000 行上限轮转、按周汇总计数、原因映射与纯净度阈值、序列化结果不含 host / url / path / domain，以及端到端测试（真实 `GateRuntime` 休眠断流 → 恢复 → flush → 读回，且文件里不含原始原因）。
- 沉淀规则：`EVENTS_NO_URL_FIELDS`（字段名正则）、`EVENTS_OFF_HOT_PATH`（`proxy_gate.rs` 禁止 `append_jsonl` / `flush` / `record_now` / `OpenOptions`，且必须保留环形缓冲和 2000 行上限）。两条都用“故意改坏”验证过会报错。
- 踩坑：溢出测试一开始直接操作全局环形缓冲，会和其他测试的 `flush` 互相 drain 导致结果不稳定。改为把溢出逻辑抽成纯函数 `push_bounded` 单独测试。
- **未验证**：还没用 `./scripts/dev-reload.sh` 实机看新 Tab 和 Popover 小字；合盖唤醒产生断流 / 恢复事件的实机验证按计划留到 Phase 6。

### Phase 3 打磨（2026-11-29，按用户实机截图反馈）

- 「防护记录」顶栏去掉「重新测速」（与本页无关）。本页改为可见时每 5 秒自动刷新，所以也不加刷新按钮。规则 `EVENTS_TAB_NO_SPEEDTEST`。
- 自动刷新用 `.task { while !Task.isCancelled { … } }`，视图消失时自动取消。第一版写成了 `static Timer.publish(...).autoconnect()`，它永远不会停，控制台关掉后仍每 5 秒唤醒，违反“0% 空闲 CPU”，已改正。规则 `EVENTS_LIVE_REFRESH_CANCELLABLE`。
- 暂停和对应的恢复折叠成一行（`ShieldTimelineRow.build`），右侧显示绿色标签「已恢复 · 暂停 20 秒 / 40 分钟」。时间线按磁盘上的时间顺序配对，同一秒内先暂停后恢复的顺序也不会错。
- 「暂停中 · 等待出口核验」只在**闸门实时状态**（`vm.gateStatus.mode != open`）确实是断开、且它是最新一次未恢复的暂停时才显示，不只凭记录推断（零虚标）。
- 4 张统计卡各加一行说明（例如“暂停期间被挡下的连接尝试”）；首次加载显示骨架屏，不再闪一下空状态。
- 后端：守护进程如果在断流状态下重启，flusher 启动时会根据当前闸门状态重新标记“有待恢复的暂停”，之后的恢复不会漏记。
- 验证方式：用 `ImageRenderer` 小程序加模拟数据，渲染了浅色 / 深色、宽 / 窄、有记录 / 无记录、暂停中几种状态；然后 `dev-reload` 安装到本机。
- 时间显示修复（用户反馈“按美国时间显示”）：原因是 shell 配置里为 Claude Code 注入了 `TZ=America/Los_Angeles`，`dev-reload.sh` 或终端用 `open -a` 启动 App 时把它继承了过去，于是 `DateFormatter`、`Calendar` 和 Rust 的 `chrono::Local` 都显示成洛杉矶时间（开机自启时则不会，所以表现不稳定）。修复：`main.swift` 启动时先 `unsetenv("TZ")` 再 `NSTimeZone.resetSystemTimeZone()`。Claude 桌面版（`guard.rs` 显式设置 `TZ`）和 Aegis（`AegisEngine` 从配置读取时区）不依赖这个继承，不受影响。规则 `UI_USER_LOCAL_CLOCK`。

### Phase 4 — 已完成（2026-11-29）

- 核心：
  - `core/src/phone_check.rs`（368 行）：手写的 std `TcpListener`，只绑定本机局域网私有 IPv4（`ipconfig getifaddr en0…en8`，过滤 `is_private`，不会用到 TUN 地址），随机端口。
  - 令牌是 `/dev/urandom` 生成的 128 位随机数，读不到随机源就拒绝启动，没有弱随机兜底；比较令牌时用常数时间比较。
  - 只有 `GET /c/<token>`（页面）和 `POST /c/<token>`（提交结果）两个接口，其余一律 404。一律 `Connection: close`，并带严格的 CSP（`connect-src` 只允许自身和 ipify）。
  - 收到一次结果后令牌立刻作废、服务关闭；5 分钟后自动过期；关闭弹窗立即停止（`generation` 计数，服务线程 100ms 内退出）。
- 判断逻辑：`core/src/phone_check_verdict.rs`（315 行）是纯函数 `evaluate`，共 9 项：出口 IP、出口地区、与 Mac 出口一致（同 IP 最好；同国家可以接受；跨国判为高风险）、IP 纯净度、WebRTC、IPv6、时区、语言、DNS。DNS 固定为“无法检测”。手机没测到的项一律是 `unknown`；关键项无法检测时，总结论是“不完整”，不会是“安全”。
- 纯净度：把 `purity.rs` 里内联的情报拉取抽成 `fetch_phase2_intel(client, ip)`，Mac 体检和手机体检共用同一份 15 分钟缓存和 429 熔断。手机 IP 通过 Mac 的代理查询（`score_ip`，15 秒超时）。
- CORS 实测：只有 `api.ipify.org` / `api64.ipify.org` 返回 `access-control-allow-origin: *` 且能稳定使用。`ipinfo.io` 503、`ipapi.co` 429、`freeipapi` 307、`ip.sb` 403。所以手机端只负责取 IP，地区、风控分、时区都在 Mac 端查。`api64` 用来发现手机是否还有 IPv6 出口。
- 页面：`core/assets/phone-check.html`（`include_str!`），纯原生 JS、无外部脚本，跟随浅色 / 深色，附带固定的手机设置清单。结果发不回 Mac 时，整页显示“无法检测”。
- FFI：`claude_shield_phone_check_start_json` / `_status_json` / `_stop`，DTO 一致性检查新增 3 组对照。
- 界面：「纯净度体检」页新增「给手机体检」按钮 → 控制台内模态层 `PhoneCheckSheet.swift`。
  - 二维码用 `CIQRCodeGenerator` 生成，并**一次性栅格化为 CGImage**：延迟计算的 `NSCIImageRep` 在部分渲染路径下会是空白。
  - 有倒计时、步骤说明、macOS 防火墙提示。结果列表在默认窗口下直接显示，窗口很矮时才滚动（`ViewThatFits` + 按 `GeometryReader` 计算高度上限）。
- 验证：
  - 9 个单元测试，其中一个在回环地址上跑真实服务：404 / 200 / 400 / 只能用一次。
  - 端到端：FFI 在真实局域网 IP 上开启 → curl 扮演手机 → 真实情报打分。
  - 内置浏览器用手机尺寸打开真实局域网链接，页面 JS 全流程跑通，WebRTC 超时如实显示“无法检测”。
  - 弹窗 4 种状态用 `ImageRenderer` 在浅色 / 深色下渲染检查过。
- 踩坑：
  - Claude Code 沙盒里 CoreImage 无法栅格化（连软件渲染器都失败），沙盒外正常，跟代码无关。
  - 沙盒内外的 `$TMPDIR` 不同，后台跑的程序要用绝对路径。
- 沉淀规则：`PHONE_CHECK_TTL`（≤ 300 秒、令牌只能来自 `/dev/urandom` 且没有时间种子兜底、服务端不能发起对外连接、只有 GET / POST 两个接口）、`PHONE_CHECK_NO_FAKE_GREEN`（页面兜底分支必须是 `status: "unknown"`、不能引用外部脚本、DNS 必须固定为 unknown）。两条都用“故意改坏”验证过会报错。
- 待办：`garden-guard.py` 已到 940 行。Phase 5 再加规则前，按计划拆成 `scripts/garden_guard/` 包。README 新功能文案按 Phase 1 的决定，留到 Phase 6 统一补。

### 统一暴露风险等级 + 手机体检分 + 结果页重排（2026-11-29，用户反馈插入，Phase 5 暂停）

- **一套等级**：新建 `core/src/risk_level.rs`，作为电脑端纯净度体检和手机体检共同的唯一等级来源：
  - 分界线：S ≥ 90 / A ≥ 78 / B ≥ 60 / C ≥ 40 / F。
  - 标签：极低风险 / 低风险 / 中等风险 / 较高风险 / 高风险 / 无法评分。
  - 颜色语义（good / warn / danger / unknown）、短文案、一句话结论都从这里出。
  - `purity_score.rs` 不再自己写等级文案，改为调用 `level_for`。原来的“99% 安全环境”属于过度承诺，已删除。`PurityReport` 新增 `risk_headline`。
- **文案原则**：只判断网络这一层，可以让人安心，但绝不承诺“不会封号”（S 级：“从网络这一层看，被风控的可能性很低”）。
- **手机体检分**（`apply_score`，确定、可解释）：
  - 100 分起扣，每项扣分都写进 `penalty` 并显示给用户。
  - 红线封顶：地区不受支持 ≤ 20、跨国 ≤ 35、WebRTC 暴露另一个公网地址 ≤ 35、风控分 ≥ 75 时 ≤ 45。
  - 覆盖不足封顶：地区、Mac 比对或风控情报任一项没测到时 ≤ 77，不会被评为“低风险”。没拿到出口 IP 时不打分。DNS 不参与计分。
  - 权重：同国不同 IP −8；风控分 f 扣 ⌈f / 2⌉；IPv6 出口 −10；时区不一致 −10；中文首选语言 −5；各项无法检测时扣 1–3。
  - 用户真实扫码的结果：Asia/Shanghai 时区 + 中文系统，其余干净 → 85 分 A「低风险」。
- **结果页重排**（用户反馈“排版太丑”）：改为问题优先。顶部是总览带（分数环 + 等级徽章 + 一句话结论 + 出口比对），下面依次是“需要处理”醒目卡片（带扣分 / 红线）、“已通过”三列小方块、“浏览器无法检测”虚线说明。手机页面结构一致，出口比对在窄屏上改为竖排。
- 共享组件 `RiskScaleViews.swift`（`ShieldScoreRing`、`ShieldRiskBadge`），电脑端纯净度页也改用它们。
- 踩坑：弹窗卡片把 `.shadow` 加在整个容器上，导致里面每个子视图都带一圈光晕（截图里看起来“脏”的主要原因），已改为只加在背景形状上。
- 踩坑：拆分 guard 时 `NO_SIGNING_SECRETS` 的豁免名单没有跟着更新，规则文件本身被误判为泄密。拆分那次 guard 能通过，是因为新文件当时还没被 git 跟踪；已把 `garden_guard/contracts.py` 加入豁免名单。
- 沉淀规则：`RISK_SCALE_PARITY`（Swift 分界线和颜色阈值必须与 Rust 一致；电脑端和手机端都必须调用 `level_for`；文案禁止“不会封号 / 99% 安全 / 100% 安全 / 永不封”），已用“故意改坏”验证过会报错。
- 验证：
  - 92 个测试通过。
  - 电脑端结果弹窗在浅色 / 深色、低风险 / 高风险、最小窗口几种情况下渲染检查过。
  - 内置浏览器用手机尺寸跑真实局域网体检：98 分 S 级，出口比对完整显示，扣分可以对上。

### Phase 5 — 已完成（2026-11-29，真实切换流程待有多节点的环境实测）

- 策略：`core/src/node_switch.rs`（纯函数，可测试）。
  - 触发条件：纯净度低于 B 级（只认完整报告）、延迟持续变差 5 分钟（C 级或 ≥ 1000ms）、出口持续 2 分钟无法核验。
  - 同地区过滤 `same_region_candidates`：国家从节点名识别（国旗 emoji、中英文地名、整词 ISO 代码；名字里出现多个国家视为无法判断），识别不出时用已核验过的节点信誉记录。国家无法确定的节点**一律排除**。同时排除当前节点、订阅里的伪节点（剩余流量 / 到期等）、超时节点和已知纯净度差的节点。排序是已知优质节点优先，其次按延迟。
  - 限频：每个身份空间 30 分钟最多 1 次、24 小时最多 3 次（`MIN_SWITCH_INTERVAL_SECS` / `MAX_SWITCHES_PER_DAY`）。**所有提醒**也统一限频为 30 分钟一次，包括“同地区没有可用节点”这一条（实测发现：专属 IP 用户的节点组只有一个节点，不限频会被反复提醒）。
  - 分两步决策：`check` 阶段只判断是否触发、并列出同地区候选（最多 12 个），不测速；只有确实触发了，才通过 mihomo 给这些候选测延迟，然后 `decide`。这样避免每分钟产生真实的测速流量。
- 执行：`core/src/node_switch_exec.rs`。
  - `begin`：先限频，再登记这次尝试（失败也计入，防止反复切换），写入“进行中”标记，**用 `pause` 断开闸门**（雷达不会自动放行 `Paused` 状态，避免在旧 IP 下被抢先放行），并作废出口租约。
  - `complete`：重新做三点探测，`verify_new_exit` 要求三点一致、地区受支持、且**与原来是同一个国家**。通过后才更新身份空间的绑定 IP、写入 `node_switch` 事件、放行。
  - `restore`：切换失败（Swift 已切回原节点）或 App 中途崩溃时，按原绑定 IP 重新核验，通过就放行，否则改为 `trip`，交给雷达的常规流程。
  - App 启动时如果发现“进行中”标记，会自动执行 `restore`。
- 节点信誉：`core/src/node_reputation.rs`，每次完整的纯净度体检后，按节点名记录出口 IP、国家、分数，上限 200 条。
- 重要发现（实测）：新版 Clash Verge Rev 以 root 服务模式运行 mihomo，TCP 控制端口被关闭（`external-controller: ''`），只通过命令行参数 `-ext-ctl-unix` 暴露一个当前用户的 Unix 套接字（`/var/run/clash-verge-service/users/<uid>/verge-mihomo.sock`，响应是 chunked）。URLSession 无法走 Unix 套接字，所以新增 `core/src/mihomo_ctl.rs`：
  - 只连接当前用户所有的 Unix 套接字或回环 TCP；
  - 只允许 GET 和 PUT，只允许 `/version` / `/proxies…` / `/connections`；
  - 支持 chunked 解码，响应上限 4 MiB。
  - Swift 端 `MihomoNodeSwitcher` 完全不自己发网络请求，统一通过 FFI 调用 `mihomoRequest`。
  - **遗留问题**：现有的 `MihomoEventMonitor`（雷达里的 mihomo 实时监听）在这种配置下同样连不上，是之前就存在的问题，建议单独修复，改为复用 `mihomo_ctl`。
- 实测（只读）：通过 Unix 套接字连上了用户本机的 mihomo v1.19.33。`DELETE /connections` 被白名单拒绝；从 8 条正在进行的 Claude 连接里准确识别出节点组。这个组只有 2 个成员、没有同地区候选，所以对专属 IP 用户只会提醒、不会切换，符合预期。**没有实际执行 PUT 切换**，避免改动用户的代理设置。
- 界面：
  - 「防护设置」新增「同地区自动切换节点」（默认关闭，只提醒），以及「Claude 使用的节点组」（自动识别，或从 Selector 组里手动选择）。
  - 雷达页显示「最近一次自动换节点：今天 14:02 · 切到「…」」（数据来自本周汇总新增的 `last_node_switch_*` 字段）。
- AGENTS.md：架构地图补上了 v4.3 的全部新文件，第 3 节新增原则 6（只管网络层并诚实说明边界）和原则 7（自动修复不能制造新的风控信号）。
- 沉淀规则：
  - `NODE_SWITCH_SAME_REGION`：决策必须经过同地区过滤；新出口必须通过同国家复核；Swift 只能切换到 Rust 方案给出的 `decision.target`。
  - `NODE_SWITCH_RATE_LIMIT`：常量固定为 30 分钟 / 3 次，放在实际执行限频的 Rust 端，而不是 Swift。
  - `NODE_SWITCH_FAIL_CLOSED`：`begin` 必须先限频、暂停闸门、作废租约；`complete` 只能在核验通过后放行。
  - `MIHOMO_LOOPBACK_ONLY`：Swift 不能出现 URLSession；`mihomo_ctl.rs` 必须保留回环 / 本人套接字 / 白名单检查。
  - `NODE_SWITCH_OPT_IN`：默认关闭。
  - 以上规则都用“故意改坏”验证过会报错。第一版 `NODE_SWITCH_SAME_REGION` 把函数定义也当成了调用点，误报，已修正。
- 测试：106 个全部通过，新增 node_switch 7 个、node_switch_exec 2 个、node_reputation 2 个、mihomo_ctl 5 个（其中一个是真实的 Unix 套接字通信）。

### 修复：雷达的 mihomo 实时监听在 Clash Verge 服务模式下失效（2026-11-29）

- 原因：`MihomoEventMonitor` 自己解析 yaml、用 URLSession 访问 TCP 控制端口。新版 Clash Verge Rev 在 `clash-verge.yaml` 里写的是 `external-controller: ''`，旧代码读到空值就直接放弃，所以控制器轮询从来没有启动过（只剩配置文件变动监听，而服务模式下真正的运行配置在 root 目录里，用户目录的文件不一定会变）。
- 修复：发现和轮询都改为复用 `core/src/mihomo_ctl.rs`（新增 FFI `claude_shield_mihomo_available`，白名单新增只读的 `GET /configs`）。指纹（模式 / TUN / 端口 / 各组当前节点）和失败退避逻辑保持不变；连续失败时会重新发现控制器，mihomo 重启或套接字换了位置也能自动恢复。`KernelWatchers.swift` 从 495 行减到 381 行。
- 实测：用户本机上 `mihomoAvailable: true`，`GET /configs` 返回 200（规则模式、TUN 已开启），`hasRealtimeWatch: true`。
- 沉淀规则：`MIHOMO_LOOPBACK_ONLY` 扩展到 `MihomoEventMonitor`，监听代码里不能出现 URLSession / URLRequest，必须通过 `mihomoRequest` / `mihomoAvailable` 访问。

### 身份空间重做 + 纯净度顶部重设计（2026-11-29，用户反馈插入，Phase 6 暂停）

- 用户反馈：身份空间“鸡肋”（设置里已经有同样的出口配置）、“好像有 bug”、提示不清晰；纯净度顶部太臃肿，“综合风险 6”看不懂，希望家宽有标签。
- 根因：
  - 「防护设置 → 出口节点与时区」和「身份空间 → 编辑」改的是同一份当前身份配置，有两个入口。
  - 新建身份时出口 IP 默认填当前 IP，而且允许两个身份共用同一个出口 IP。这样两个账号就会关联，恰恰违背了身份空间存在的意义。
  - 切换身份后会立刻断流等待新的出口，但没有任何提示告诉用户去切节点，于是雷达报“出口 IP 变化”，看起来像故障。
- 修复：
  - 去掉单独的「身份空间」页。设置里的卡片改为「出口与身份空间」：顶部是身份芯片，切换前有一行说明会发生什么的确认；「+ 新增身份」打开内联编辑器，出口 IP 不预填，并写明必须使用另一个节点的出口；右键芯片可以删除身份，删除前同样有确认。
  - Rust 端 `upsert_profile` 拒绝和其他身份重复的出口 IP，并说明会造成关联。设置页保存时也先做同样的检查。
  - 身份可以绑定一个 mihomo 节点（`mihomo_group` / `mihomo_node`）。切换身份时自动在代理软件里选中该节点（走 `mihomo_ctl`），出口核验通过后放行；同地区自动换节点成功后，会把绑定更新为新节点。切换提示改为说明具体下一步：已绑定时说明正在切到哪个节点；未绑定时提示去代理软件里选中哪个出口的节点。
- 纯净度顶部：分数环 + 风险徽章 + 一句话结论；新增出口类型标签（「家庭宽带」绿色 / 「机房 IP」琥珀、IP 类型、国旗 + 城市）；IP · ASN · ISP 单独一行等宽小字；两个按钮竖向叠放。去掉“综合风险 N”这个标签，改为在「风控评分明细」标题行写“综合风控评分 N / 100，越低越干净 · 4 家风控数据源加权”。
- 「重新测速」只在雷达页显示（规则 `EVENTS_TAB_NO_SPEEDTEST` 改为要求 `nav.selectedSection == .radar`）。
- 沉淀规则：`PROFILE_UNIQUE_EXIT`（Rust 端禁止重复出口 IP；新建身份不预填 IP）、`PROFILE_SINGLE_EDITOR`（不能再出现单独的身份空间页）。已用“故意改坏”验证过会报错。

### Phase 6 — 收尾（2026-11-29）

- AGENTS.md：架构地图补上了 v4.3 的全部新文件（含 `mihomo_ctl.rs` 和 `garden_guard/` 包），第 3 节新增原则 6 和原则 7。
- README / SKILL.md：补上“核心技术亮点”和能力表格里的 v4.3 新功能（防护记录、统一风险评分、扫码给手机体检、同地区自动换节点），“界面预览”新增两张图。
- 截图：`assets/screenshot-console-events.png` 和 `assets/screenshot-phone-check.png` 是用 `ImageRenderer` 渲染真实的 App 组件得到的，数据是示例（文档专用 IP 段 203.0.113.x），避免把用户的真实出口 IP 发到公开的 README 里。原有的三张截图（雷达 / 菜单栏 / 纯净度）还是旧版界面，纯净度顶部已经改版，需要用户实机重拍。
- 实机验证：
  - `dev-reload` 安装成功。
  - Aegis 冒烟测试两项都通过：`cdn-cgi/trace` 显示 tz=America/Los_Angeles、en-US、webrtc=false，Web Worker 内一致，出口 LAX / US；`claude.ai/login` 正常加载出登录页，没有人机验证。这也确认了清掉 App 的 `TZ` 没有影响 Aegis 的时区锁定。
  - 用户本人已用真手机扫码体检（Asia/Shanghai 时区、中文系统 → 85 分 A），并实际产生过一次「代理中断 → 已恢复 · 暂停 30 秒」的防护记录。
- 仍需用户实测：合盖唤醒后查看「防护记录」；在有多个同地区节点的订阅上开启「同地区自动切换节点」，实际切换一次；Developer ID 签名与公证（需要证书）。

### 身份空间重做：像手机分身空间一样（2026-11-29）

- 用户实测反馈的三个问题和原因：
  - 随手填一个不存在的 IP 也能创建并切过去：创建时只检查了格式。现在必须先「检测出口」，Shield 实际连一次这个节点，测到的 IP 才能保存（`space_exit::guard_upsert`）。共用出口、不支持的地区、全局出口和节点出口不一致，都会在检测时直接说清楚。
  - 切换后底部不停弹「异常」：切换期间出口本来就对不上，雷达的漂移处理每次刷新都会断开闸门、弹提示，甚至急停桌面版。现在切换走一个事务（`space_switch.rs`）：暂停闸门（雷达不会自动放开暂停）→ 关闭上一个空间的 Claude 和 Aegis → 选中绑定节点 → 三点核验 → 放行。整个过程只显示一个进度面板，期间不弹提示、不走漂移处理。
  - 切回来很慢：以前要靠雷达的完整刷新加纯净度重测才会放行。现在核验通过就立刻放行（每 0.7 秒探测一次，最多 14 秒），核验不通过会自动回到原来的空间。
- 新能力：每个非主力空间有独立的 Claude 桌面版数据目录（`--user-data-dir`，主力身份保留原目录，原有登录不受影响）；自动生成「Claude · 名称」图标（`~/Applications/Claude Shield 空间/`），可以一键放进程序坞，点图标就进入这个空间并打开 Claude；删除空间时图标和程序坞里的位置一起清掉。Aegis 工具栏切换空间也改走同一个事务。
- 坑：用户的 Claude 桌面版同时也是 Claude Code 的宿主，进入空间会关掉它（这是设计如此：新空间需要新的登录）。所以实机切换不能在 Claude 桌面版的会话里自动跑，要用户本人测试。
- 沉淀规则：`SPACE_SINGLE_TRANSITION`、`SPACE_QUIET_TRANSITION`、`SPACE_MEASURED_EXIT`、`SPACE_OWN_DESKTOP_LOGIN`（`check_space_transition`）。
- 仍需用户实测：Claude 桌面版在新数据目录下能否正常登录；CLI 在不同的 `CLAUDE_CONFIG_DIR` 下钥匙串登录是否互相独立；生成的图标在程序坞里是否显示正确。

### 发布前修复与截图（2026-11-29）

- 绑定节点时界面闪一下「异常」：只改名称、颜色或绑定节点，也走了完整的「保存出口」流程（重写配置文件、删除遥测缓存、强制重置连接池再探测）。现在 Rust 端出口 IP / 端口 / 时区都没变时不会碰网络配置（`network_changed`），Swift 端也不会重新测速，只提示一句绑定成功。规则 `PROFILE_QUIET_EDIT`。
- 「出口无法核验」这个换节点触发条件，原来接的是雷达的总体安全状态：切换身份后、等用户切节点的那段时间里，IP 本来就对不上，会被误判成节点坏了。现在只在代理连不通 Claude 时才算。
- 没有 Developer ID 证书：README / SKILL.md 的安装说明改回如实的 ad-hoc 签名说明（首次打开执行一次 `xattr -cr`）。签名 / 公证脚本仍保留为可选功能，以后有证书时直接可用。
- README 三张旧截图（雷达 / 纯净度 / 菜单栏）重拍：渲染真实的界面组件，配合一个只在离屏渲染时打开的 `ShieldSnapshot.isRendering` 开关（滚动容器和毛玻璃背景在离屏渲染时画不出来）。数据来自本机缓存，并把出口 IP 替换为 203.0.113.42。**踩坑**：App 读缓存用的是系统主目录接口、不认 `HOME` 环境变量，第一版截图带上了用户的真实 IP，已删除；改为在渲染程序里直接读取替换过的缓存文件。
- 菜单栏顶部：出现身份名称后，标题会被挤成两行。现在标题固定一行，身份名称截短显示。
- 和并行会话「身份切换体验优化」的改动合并后：113 个测试全部通过，`dev-reload` 安装成功，Aegis 两项冒烟测试通过。

### v4.4.0 全栈安全加固、性能跃升与防护看板融合（2026-11-30）

- **Aegis 浏览器加固**：`rules.v6` 锚定本地回环白名单并将非回环子资源拦截精细化（允许受信任 Claude Code OAuth 回调），`proxy.excludedDomains` 排除 loopback；无条件阻断遥测、规则编译/自检失败即 fail-closed；`.profileChanged` 终态化防覆盖；`AegisStore` 切换身份同步清零；下载前做实时闸门核验与严格 OAuth 回调判定；媒体与待机 WebView 完整回收。
- **Rust 内核深度加固**：
  - `pf` 防火墙：将 IPv6 与 QUIC/WebRTC 阻断规则移至 `pass quick on utun` 之前；`boot_reload_pf_guard` 保留 root 锚点不覆写；root helper 在 `0700` 暂存目录验签通过后再原子发布；`uninstall` 先关 `pf` 再删内核并恢复原生 `~/.local/bin/claude` 软链。
  - FFI & 原子性：`Cargo.toml` 启用 `panic = "unwind"`，所有 `extern "C"` 包裹 `catch_unwind`；新增 `c_str_opt_allow_empty` 修复无法清空节点绑定的缺陷；`fs_atomic.rs` 统一 `0600` PID+seq 原子写入；`proxy_gate` 握手写失败即 `RST`、状态绑定开机 UUID。
  - 性能与零虚标：`cmd_exec_cli` 走 `<5ms` 已核验租约快路径；合并 `ProbePool` 冗余客户端；`is_dns_verified` 要求代理 + TUN 双通道均有地理归属；`BLOCKED_CLAUDE_REGIONS` 双端同步补齐 `MM`/`YE`；`proc_audit` 拒绝明文 `socks5://` 并精确识别独立空间桌面进程。
- **Swift 控制台、空间与防护看板融合打磨**：
  - 融合全新 3D 像素小 C 守护者通行证、6 阶晋升之路卡册、脉冲图与里程碑看板，并修复 6 项高危问题（mihomo 未就绪编辑空间误清绑定、闸门停止时误显绿灯、14/30 天 X 轴标签重叠、纯净度下跌误解锁「净土跃升」、并发探测踩踏 `spaceTransitionActive`、改端口后跳过重测）。
  - 性能优化：`ShieldEventsStore` 缓存 `boardSnapshot` 且去除冗余 `@Published isRefreshing`，最小化自动暂停 5s 轮询；`GuardianCardArtworkLayer` 拆出独立 `Equatable` + `.drawingGroup()` 视图并支持减少动态效果；`SpaceLaunchers` 缓存 Dock 状态并把 PNG 编码与串行落盘移出主线程。
  - 模态框移至根级 `ZStack` 并支持 `Esc` 关闭；更新器增加重定向域名校验与 `codesign --verify --deep --strict`；特权提权改用 `on run argv` + `quoted form of` 零 shell 拼接；`AbandonProcessGroup=true` 保障自更新重启存活。
- **AI-Native 护栏升级（`scripts/garden_guard/`）**：新增 `FFI_PANIC_SAFE`、`PF_BLOCK_BEFORE_UTUN`、`NO_SHELL_INJECTION_PRIVILEGED`、`SETUP_PRESERVES_NATIVE_SYMLINK`、`UPDATER_ABANDON_PROCESS_GROUP`、`UPDATER_VERIFY_SIGNATURE_AND_REDIRECTS`、`AEGIS_HARDENED_SECURITY`、`EVENTS_ZERO_FAKE_GATE_STATE`、`DNS_VERIFIED_BOTH_CHANNELS`，并将控制台字体/手势/术语护栏扩展到全部新增看板与弹窗文件。

### v4.4.x 内核闸门审查修复（2026-11-29）

- **accept 失败不再空转**：fd 耗尽（EMFILE/ENFILE）时 `accept()` 会立即报错，单线程闸门因此 100% CPU 空转并拖慢所有隧道；现在两个 accept 分支出错后都退避 25ms（`accept_error_backoff`）。
- **落盘先 fsync 再 rename**：`persist_mode_atomic` 与 `fs_atomic::write_atomic` 在 rename 前 `sync_all()`，断电不会再留下 0 字节的身份/设置文件；闸门状态文件本就按 `state_corrupt` 失败关闭，现在连这种情况也避免了。
- **`set_mode` 串行化**：CAS、原因、落盘三步由 `mode_write` 锁串起来，磁盘顺序永远等于内存顺序。生产守护进程是单线程，目前触发不到；但 `GateRuntime` 是 `pub` 且 `Sync`，这样以后多线程调用也不会出现「内存已熔断、磁盘仍写着 open、重启后放行」。
- **IPv6 出口规范化**：`expected_ip` 与 Cloudflare trace 的 `ip=` 都转成规范写法，手写的 `2606:4700:0:0::1111` 不会再被误判漂移而熔断。
- 护栏：新增 `GATE_SET_MODE_SERIAL`、`GATE_ACCEPT_BACKOFF`、`ATOMIC_WRITE_FSYNC`；`core/tests/gate_runtime_consistency.rs` 覆盖多线程模式竞争与 IPv6 规范化。
- **自动放行只认「断开之后才开始」的探测**（Swift 雷达 + Aegis）：探测进行中闸门被熔断时，这次探测的结果可能早于漂移发生，现在不能再用它重新放行。雷达用 `gateClosedAt` 对比探测开始时间，Aegis 在探测前先读闸门状态（`mayReopenCut`）。雷达还要求 Cloudflare 返回了出口地区（`exitRegionKnown`），和 Rust 闸门一致。
- **`Process` 启动失败不再闪退**：`try? p.run()` 之后调用 `waitUntilExit()`，一旦启动失败会抛出 Swift 捕获不了的 Objective-C 异常，整个应用崩溃（包括更新器里的 `codesign` 验签）。9 处统一换成 `Process.runAndWait()`。
- 护栏：新增 `PROCESS_WAIT_AFTER_FAILED_LAUNCH`、`GATE_REOPEN_FRESH_PROBE`。
- **防护记录：睡眠不再算成「断流 / 拦停」**：闸门是在 Mac **进入睡眠**时冻结的（`system_sleep`），旧文案写成「唤醒时自动暂停」是错的。睡眠期间 macOS 会做 DarkWake / Power Nap 维护唤醒，后台程序趁机重连，被闸门拦下，于是每分钟多出一行「暂停期间拦截了 N 次」，还被算进拦停次数；整段睡眠时长也被当成「复原时间」，平均值被拉到 1 小时以上。现在：守护进程给每次拦截带上暂停原因（`leak_cause`）；Rust 周报和 App 看板都按睡眠时段归类（老数据也能事后识别），睡眠暂停单独显示「睡眠暂停 N 次」，不计入断流、拦停、复原时间和守护战力；同一次暂停内的拦截合并到这次暂停那一行（「期间拦截 N 次」）。护栏：`SLEEP_NOT_AN_INCIDENT`。
- **切换被中断后闸门不再永久暂停**：空间编辑里「检测出口」会把闸门暂停（`space_probe`），但不留进行中标记；检测途中 App 崩溃或退出，闸门就一直停在 `paused`——雷达和 Aegis 只会自动恢复「熔断」，从不恢复「暂停」。现在检测期间写 `space-probe-inflight` 标记，`ensure_protection`（启动 / 唤醒）发现没有任何进行中切换的切换类暂停时，改成熔断：依旧不放行，出口核验通过后自动恢复。节点切换如果「新出口核验通过但重新放行失败」，会撤销身份空间的新绑定，和随后的回滚保持一致。
- **只杀仍是 Claude 的进程**：巡检先记下 PID，跑完几秒钟的纯净度检测才动手；FFI 的 PID 也来自较早的快照。现在 `kill_live_claude_pids` 动手前重新扫描，PID 已被系统复用给其他程序就不会误杀。
- **卸载不再破坏 dotfile 软链接**：卸载清理 `~/.zshrc` / `~/.bash_profile` 时，原来用原子替换写回，会把软链接（dotfile 管理器常用）换成普通文件，权限也被改成 0644；现在写回真实目标文件并保留原权限。删除身份空间改为「先保存列表，再删数据」。Aegis 快速通道的遥测兜底也要求代理端口一致。
- 护栏：`ORPHANED_SWITCH_PAUSE_RECOVERY`、`KILL_ONLY_LIVE_CLAUDE_PIDS`。
- **Aegis 下载补上隔离标记**：Aegis 下载的文件原来没有 `com.apple.quarantine`（App 也没开 `LSFileQuarantineEnabled`），下载的 App / 脚本 / 磁盘映像首次打开时完全绕过 Gatekeeper。现在下载完成时像 Safari 一样打上「来自网络」的隔离标记。切换身份空间时如果 `begin` 的回复丢失，会立即回滚，不再让闸门停在暂停状态直到下次启动。护栏：`AEGIS_DOWNLOAD_QUARANTINE`、`SPACE_SWITCH_LOST_REPLY_ROLLBACK`。
- **Rust 核心的最低系统版本**：开了 `lto = true` 之后，Rust 标准库会被重新编译进 `libclaude_shield_core.a`。本机的 Rust 来自 Homebrew，它的 std / `compiler_builtins` 是按本机系统（macOS 27）编译的，静态库里 409 个对象要求 macOS 27，而 App 声明支持 13.0+。新增 `core/.cargo/config.toml`（默认 `MACOSX_DEPLOYMENT_TARGET`，和 `SHIELD_MIN_MACOS` 保持一致），以及 `verify_core_min_macos`：本地 reload 时只警告，`build-release.sh` 里直接失败。要发布，请改用 rustup 官方工具链。护栏：`CORE_DEPLOYMENT_TARGET_PARITY`。
- 端到端：`dev-reload.sh` 后两项 Aegis 冒烟测试都通过（出口 US/LAX、时区 America/Los_Angeles、WebRTC 关闭、claude.ai 登录页正常加载），闸门守护进程已换成新二进制，状态 `open`。
- **巡检不再把「没网」报成 5 个问题，也不再因此关掉 Claude**：每天 9:30 的定时巡检碰上电脑睡眠（DarkWake 维护唤醒）时，代理连不上，所有检测都失败，旧逻辑据此报出「地区不支持（封号高危）/ IP 漂移 / DNS 未完成 / 0 分 F 级 / 时区不一致」5 条假问题，还据此强制关闭了 Claude 桌面版和正在运行的 Claude Code（当时闸门早已断开，根本不可能泄露）。现在：网络完全测不到时只记一条 `offline`「这次没有检测」，不通知、不处理；地区 / 时区 / 纯净度没测出来时不当作坏结果；闸门已经断开时不杀进程；定时巡检测不到网就每分钟重试，最多 15 分钟（睡眠时间不算在内），只记录最后一次结果。防护记录里的巡检行可以展开，看到具体发现了什么、做了什么；旧记录也会按这个规则重新解读。报告新增 `status` 和 `unix_ts`。护栏：`PATROL_OFFLINE_IS_NOT_A_FINDING`。
- **切到 rustup 官方工具链**：本机装好了 rustup（stable `rustc 1.100.1`，带 clippy），`scripts/toolchain.sh` 检测到 `~/.cargo/bin/cargo` 就优先用它，不再被 PATH 里排在前面的 Homebrew `rust` 抢走。干净重建后，静态库里 std 是 macOS 11.0、我们自己的代码是 13.0，`verify_core_min_macos strict` 通过，可以正常出发布版。

### v4.4.x 逐行审查：内核检测、Aegis、界面（2026-11-29）

- **DNS 检测只看到 ECS 时不再判「没有泄露」**：`edns.ip-api.com` 偶尔只返回 EDNS 子网、不返回解析服务器本身的位置，旧逻辑把子网位置当成解析位置，直接显示「零 DNS 泄露」。现在只有真正看到解析服务器时才算通过；只看到干净的子网就保持「检测未完成」；子网本身在封禁区仍然算泄露，并标成「EDNS 子网泄露」。
- **风控数据源全挂时不再缓存 15 分钟**：四家风控源都没回应、只有归属地查询成功时，旧逻辑也会把结果缓存 15 分钟，期间每次体检都显示「风险情报源暂不可达」。现在至少一家风控源有分数才缓存。
- **不再弹「安装开发者工具」**：隐藏原版 Claude 时，清理程序坞图标用的是 `/usr/bin/python3`；没装 Command Line Tools 的 Mac 上它只是个占位程序，每次巡检都会弹出安装提示。现在先用 `xcode-select -p` 确认有真正的 Python，没有就跳过这一步（只是图标整理，不影响防护）。
- **风控明细的权重写错了**：看板上 IPPure 标成 30%、ProxyCheck 21%、IPQuery 15%，内核实际是 Scamalytics 34% / ProxyCheck 30% / IPQuery 21% / IPPure 15%。已改正，副标题改成「N/4 家风控数据源已返回」。
- **时区没测出来不再显示绿色**：雷达、状态栏弹窗、纯净度页在还没有体检结果或查不到出口时区时，原来默认显示「一致 / 完全一致」并亮绿灯；现在显示灰色或「待确认」。
- **「稳如磐石」只在保护真的在运行时出现**：防护记录 0 条时，闸门停止 / 暂停 / 未读到状态也会显示「稳如磐石 · 0 次险情」；现在会写「保护未运行 / 正在核验 / 读取中 · 暂无防护记录」。纯净度页「已通过」筛选为空时不再说「所有指标均符合安全预期」。
- **体检文案改成大白话**：`TUN`、`Proxy DNS`、`EDNS 探测接口`、「三点出口 100% 一致」「注入时区 100% 匹配」「直连 IPv6 通道已完全封闭」等，改成「系统网络出口」「代理通道解析位置」「DNS 检测服务暂时没有回应」「出口与设定一致」「设定时区与出口所在地一致」「没有发现能绕过代理直连的 IPv6 出口」。
- **Aegis「隐私防线 6/6」不再提前算上 WebRTC**：原来只要系统有关闭 WebRTC 的开关就算「已关闭」；现在要等引擎内自检确认页面里确实没有 `RTCPeerConnection` 才算，未通过时显示「未能关闭 WebRTC」。不满 6 项时盾牌图标变成琥珀色（原来始终是绿色对勾）。「安全连接」改成「常见网站自动用 HTTPS」，和实际行为（只升级已知网站）一致。
- **Aegis 历史和书签不会被清空**：切到某个身份空间时，`store.json` 是后台读取的；读完之前如果先访问了网页，旧逻辑 400ms 后会把「只有这一条记录」的列表写回磁盘，覆盖掉全部历史和书签。现在读完之前不写盘，读完后把新记录合并进去再保存。会话文件改为串行写入（旧快照不会晚于新快照落盘），身份空间目录名与书签文件使用同一套过滤规则。
- **Aegis 冒烟测试**：`--smoke-settle` 的等待时间现在计入总超时（原来 45 秒总超时可能比等待时间还短，报出假的 timeout）；还没有标签页时继续等，不再直接卡到超时。
- **子进程兜底加超时**：worker 不可用时 App 会改用命令行内核（`RustCoreBridge.runCore`），原来没有超时，内核卡住时调用它的线程会一直卡住。现在默认 90 秒（安装 / 卸载 300 秒，巡检 120 秒）后结束子进程，被结束的子进程的输出不再当作结果使用。
- **端口输入框填超大数字不再闪退**：`CoreWorkerClient.detectEnvironment` 里 `Int32(port)` 遇到超出范围的数字会直接崩溃；现在只把 1–65535 的端口交给内核，其他按「自动扫描」处理。
- **评估后没改**：任何本地进程都能发 `enterSpace` 分布式通知触发切换空间。沙盒 App 发分布式通知时带不了 `userInfo`，触发不了；没有沙盒的同用户进程本来就能直接运行 `claude-shield-core`，加令牌也挡不住它，所以没有加。
- 护栏：新增 `scripts/garden_guard/honesty_rules.py`：`FRAUD_WEIGHT_LABELS`、`NO_PYTHON_SHIM_PROMPT`、`NO_TRAPPING_PORT_CAST`、`CORE_CLI_TIMEOUT`、`TZ_UNKNOWN_NOT_GREEN`、`ECS_ONLY_NOT_VERIFIED`、`AEGIS_WEBRTC_VERIFIED`、`AEGIS_STORE_LOAD_BEFORE_SAVE`。
- 验证：`./scripts/check.sh` 全部通过；`dev-reload.sh` 后两项 Aegis 冒烟测试通过（时区 America/Los_Angeles、页面与 Worker 都是 en-US、WebRTC 不存在、claude.ai 登录页正常加载）。用户在真实运行的 App 里确认了防护记录：睡眠单独成行（「电脑进入睡眠，已暂停访问 · 睡眠期间拦下 N 次后台连接」），当天标题写「断流 1 · 均 16 秒复原 · 睡眠暂停 3 次」，睡眠不计入断流和复原；没网的巡检显示「这次没有检测 · 未检测」，展开后能看到原因和旧版本当时做过的处理。

### 复查：之前「有意没改」的遗留项（2026-11-29）

- **普通 HTTP 连发绕过遥测拦截——已修**：闸门只对每条连接的第一个请求做主机 / 遥测检查，之后的数据原样转发，所以同一连接上连发的第二个请求（例如发往遥测域名）不会被检查。现在普通 HTTP 只放行「第一个请求的头 + `Content-Length` 声明的正文」，多出来的连发字节丢弃，之后客户端方向不再转发；无法确定长度的请求（`Transfer-Encoding`、重复或冲突的 `Content-Length`）直接回 501 拒绝。新模块 `http_single.rs`；测试 `pipelined_second_http_request_never_reaches_upstream`（上游故意不遵守 `Connection: close`）。
- 雷达的 mihomo 监听连不上 Clash Verge 服务模式：早已改为走 `mihomo_ctl`（见 `MihomoEventMonitor`），此条遗留已不成立。
- `enterSpace` 通知不加令牌：重新评估后结论不变（见上文「评估后没改」）。


### v4.4.1 闸门加固补丁（2026-11-29）

- 普通 HTTP 连发绕过遥测拦截已修：闸门只放行每条连接的第一个请求（头 + `Content-Length` 声明的正文），多出的连发字节丢弃；无法确定长度的请求回 501。详见上一节与 `http_single.rs`。
- 清理：版本号统一为 4.4.1（`Cargo.toml` / `Cargo.lock` / `Updater.swift` / README / SKILL）；仓库内无 TODO、调试输出和多余文件；GitHub 只保留 `main` 一个分支，没有未合并的 PR。
