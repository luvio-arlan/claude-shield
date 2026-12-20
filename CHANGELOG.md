# Changelog

All notable changes to Claude Shield are documented in this file.

## [v9.5.1] - 2026-12-20

> **全链路零盲区防护加固 · 内核级事件驱动探测 · 双端视觉质感与生命周期里程碑版（macOS / Windows）**：全面收紧数据面 0-byte 预连接围栏、TUN 路由门控双跳核验、净尘淘汰节点跨链路拦截与内核级 pf / WFP 防泄露规则，落地事件驱动网络状态监听与后台零开销渲染，并统一打磨 macOS SwiftUI / Aegis 与 Windows BoardUI 的视觉质感、防抖冷却提示及安装卸载闭环。

### 零盲区防泄漏与内核级网络守护

- **0-Byte 预连接围栏与目标识别全覆盖**：
  - 将 `fence_claude_pre_connect` 扩展至明文 HTTP 代理转发路径，收紧空闲复核新鲜窗口（`8s → 3s`），并在 `is_claude_service_host` 中补齐 IPv6 方括号剥离、`anthropic.io` 域名以及 Anthropic `AS399358` 原生 IP 段（`160.79.104.0/23`、`2607:6bc0::/48`）匹配，消除明文转发与直连 IP 字面量绕过风险。
  - 严格按活动虚拟网卡（`has_active_tun`）门控第二阶段系统直连 `claude.ai` 落地确认（`should_confirm_split_egress_claude_on_route`）：未开启 TUN 时绝不在物理网卡发送业务域名 `SNI` 或回退明文 HTTP 探测；开启 TUN 且首跳为 `HK` / `MO` 中转隧道时自动完成双跳住宅落地确认，避免误报地区异常。
- **内核级 pf / WFP 防泄露规则与事件驱动监听升级**：
  - 双端系统级防火墙同步扩展至 16 个公共 DoH 解析器 IPv4 地址，新增阻断备用 QUIC 端口 `UDP 8443` 与 RFC 5780 STUN 端口 `3479 / 5350`；移除 Windows WFP 中遮蔽规则的宽泛回环放行项，修复前缀长度 `0` 位移溢出与服务进程 `PID=0` 误判。
  - 新增 Windows `NotifyIpInterfaceChange` 内核事件 0ms 唤醒与单次 `GetAdaptersAddresses` 拓扑快照（`net_watch_win`，修复 MSVC `windows-sys 0.61` `PSTR` / `bool` 签名对齐与跨平台导入条件编译），macOS 接入 `sysctlbyname("net.inet.tcp.pcblist_n")` 亚毫秒级套接字进程归属查询并替代外部 `/sbin/ifconfig` 子进程调用。
- **净尘淘汰出口跨链路拦截与输入边界硬化**：
  - 在同地区自动换节点（`node_switch`）、身份空间新建与编辑（`space_exit::guard_upsert` / `profiles`）全路径打通 `burned-ips.json` 淘汰出口校验，自动跳过曾被净尘淘汰的节点；`adopt_current_exit` 校验未通过时立即触发 `trip_if_open` 保护。
  - 加固白名单出口 `validate_ip_input`（拒绝回环、未指定、链路本地、组播及 `198.18.0.0/15` Fake-IP 地址），补齐受限 DNS 地区关键词，并在切换身份空间时自动同步 Windows WFP 规则与 WSL2 代理脚本。

### 双端视觉质感、状态诚实度与生命周期体验

- **防抖冷却状态透明化与全端语义对齐**：
  - 跨 Rust IPC、SwiftUI、Aegis 与 Windows Tauri / React 贯通 `cooldown_remaining_secs` 字段：120 秒内连续异常断流进入 30 秒防抖冷却时，双端主横幅、菜单栏/托盘与「立即核验」提示统一呈现琥珀色冷却倒计时，补齐全部断流成因文案与陈旧出口纯净度提示条。
  - 修复 Windows 冷启动挂载覆盖缓存闸门状态、最小化窗口后台轮询及 Setup 版未启用 WFP 时的误告警；macOS 在界面隐藏期间自动合并仅计数器变化的后台推送，降低空闲唤醒开销。
- **精致卡片交互质感与模态框/浏览器细节打磨**：
  - 统一双端卡片顶部微高光（`--card-top-highlight`）、交互行悬停过渡与标题语义徽章（`ShieldTitleBadge`），移除主雷达横幅重复的空间切换胶囊与九景藏馆空格键误劫持，优化延迟折线图大数值基线排版。
  - 修复 `LaunchGuard` 采用新出口失败后的按钮锁死与 `claude_edge` 地区漏检、空间切换失败 HUD 高度裁切、macOS 应用内更新二次管理员授权弹窗、Aegis `--private` 启动会话恢复覆盖与地址栏下拉穿透，以及 Windows Aegis 身份空间窗口隔离与 NSIS 卸载配置清理闭环。

## [v9.5.0] - 2026-12-20

> **全链路零盲区防护加固 · 内核级事件驱动探测 · 双端视觉质感与生命周期里程碑版（macOS / Windows）**：全面收紧数据面 0-byte 预连接围栏、TUN 路由门控双跳核验、净尘淘汰节点跨链路拦截与内核级 pf / WFP 防泄露规则，落地事件驱动网络状态监听与后台零开销渲染，并统一打磨 macOS SwiftUI / Aegis 与 Windows BoardUI 的视觉质感、防抖冷却提示及安装卸载闭环。

### 零盲区防泄漏与内核级网络守护

- **0-Byte 预连接围栏与目标识别全覆盖**：
  - 将 `fence_claude_pre_connect` 扩展至明文 HTTP 代理转发路径，收紧空闲复核新鲜窗口（`8s → 3s`），并在 `is_claude_service_host` 中补齐 IPv6 方括号剥离、`anthropic.io` 域名以及 Anthropic `AS399358` 原生 IP 段（`160.79.104.0/23`、`2607:6bc0::/48`）匹配，消除明文转发与直连 IP 字面量绕过风险。
  - 严格按活动虚拟网卡（`has_active_tun`）门控第二阶段系统直连 `claude.ai` 落地确认（`should_confirm_split_egress_claude_on_route`）：未开启 TUN 时绝不在物理网卡发送业务域名 `SNI` 或回退明文 HTTP 探测；开启 TUN 且首跳为 `HK` / `MO` 中转隧道时自动完成双跳住宅落地确认，避免误报地区异常。
- **内核级 pf / WFP 防泄露规则与事件驱动监听升级**：
  - 双端系统级防火墙同步扩展至 16 个公共 DoH 解析器 IPv4 地址，新增阻断备用 QUIC 端口 `UDP 8443` 与 RFC 5780 STUN 端口 `3479 / 5350`；移除 Windows WFP 中遮蔽规则的宽泛回环放行项，修复前缀长度 `0` 位移溢出与服务进程 `PID=0` 误判。
  - 新增 Windows `NotifyIpInterfaceChange` 内核事件 0ms 唤醒与单次 `GetAdaptersAddresses` 拓扑快照（`net_watch_win`），macOS 接入 `sysctlbyname("net.inet.tcp.pcblist_n")` 亚毫秒级套接字进程归属查询并替代外部 `/sbin/ifconfig` 子进程调用。
- **净尘淘汰出口跨链路拦截与输入边界硬化**：
  - 在同地区自动换节点（`node_switch`）、身份空间新建与编辑（`space_exit::guard_upsert` / `profiles`）全路径打通 `burned-ips.json` 淘汰出口校验，自动跳过曾被净尘淘汰的节点；`adopt_current_exit` 校验未通过时立即触发 `trip_if_open` 保护。
  - 加固白名单出口 `validate_ip_input`（拒绝回环、未指定、链路本地、组播及 `198.18.0.0/15` Fake-IP 地址），补齐受限 DNS 地区关键词，并在切换身份空间时自动同步 Windows WFP 规则与 WSL2 代理脚本。

### 双端视觉质感、状态诚实度与生命周期体验

- **防抖冷却状态透明化与全端语义对齐**：
  - 跨 Rust IPC、SwiftUI、Aegis 与 Windows Tauri / React 贯通 `cooldown_remaining_secs` 字段：120 秒内连续异常断流进入 30 秒防抖冷却时，双端主横幅、菜单栏/托盘与「立即核验」提示统一呈现琥珀色冷却倒计时，补齐全部断流成因文案与陈旧出口纯净度提示条。
  - 修复 Windows 冷启动挂载覆盖缓存闸门状态、最小化窗口后台轮询及 Setup 版未启用 WFP 时的误告警；macOS 在界面隐藏期间自动合并仅计数器变化的后台推送，降低空闲唤醒开销。
- **精致卡片交互质感与模态框/浏览器细节打磨**：
  - 统一双端卡片顶部微高光（`--card-top-highlight`）、交互行悬停过渡与标题语义徽章（`ShieldTitleBadge`），移除主雷达横幅重复的空间切换胶囊与九景藏馆空格键误劫持，优化延迟折线图大数值基线排版。
  - 修复 `LaunchGuard` 采用新出口失败后的按钮锁死与 `claude_edge` 地区漏检、空间切换失败 HUD 高度裁切、macOS 应用内更新二次管理员授权弹窗、Aegis `--private` 启动会话恢复覆盖与地址栏下拉穿透，以及 Windows Aegis 身份空间窗口隔离与 NSIS 卸载配置清理闭环。

## [v9.0.2] - 2026-12-20

### 出口核验与身份空间

- 修复切换订阅后 Mihomo 监听端口改变（如 `7897 → 7900`）时，「新建身份空间」仍检测旧端口并报「无法连通 Claude」的问题。核心从控制器 `/configs` 读取实时 `mixed-port`（回退 `port` / `socks-port`）。
- 出口检测、净尘换新和「采用新出口」在原端口无监听时，自动改用 Mihomo 实时端口并保存实际端口，结果中提示「已自动对齐端口」。原端口仍有其他代理监听时不会改用。
- macOS / Windows 新建空间默认填入 Mihomo 实时端口；用户手动改过端口后不再覆盖。备选端口提示优先列出控制器端口，常见端口列表补充 `7900`。

### 工程与质量门禁

- 修复网关防泄漏测试在较慢的 Windows 构建机上偶发失败：出口探测恰好跨过「切换直连」的瞬间时，断流原因会记为 `ip_drift` 而非 `direct_mode`。两者都是同样的秒级断流，测试现在都接受，并保留断流时效、连接切断、拒绝放行和审计记录等全部检查。

## [v9.0.0] - 2026-12-20

> **全栈零字节预连接屏障 · 双跳分流无感确认 · 零跳变秒切里程碑版（macOS / Windows）**：彻底解决双跳分流落地节点与非 TUN / Windows 场景下的 30 秒往复熔断跳变，在数据面新增 0-byte 预连接单飞核验屏障（杜绝单连接 HTTP/2 静默切节点时的瞬时重连泄露），并在双端菜单栏、托盘与控制台提供一键「采用新出口」与一致性状态展示。

### 零字节预连接防泄漏与双跳分流核验引擎

- **0-Byte 预连接单飞屏障（Zero-Byte Pre-Connect Fence）**：
  - 在 `proxy_gate` 的 HTTP `CONNECT` 与 `SOCKS5` 数据面接入 `fence_claude_pre_connect`：每当上游单条 Claude 隧道出现提前 EOF/RST、内核路由或代理配置唤醒、或空闲超过新鲜窗口时，自动将下一次向 Claude 核心域发起的新连接置于单飞预核验屏障之后。
  - 在向本地代理发出任何 `CONNECT` 请求或 TLS `ClientHello`（`SNI`）之前完成独立新连接出口核验；若上游节点已静默切换，直接返回 `503` 并进入 `ip_drift` 熔断，实现上游代理 **0 次连接转发、0 字节泄露**。
- **两阶段 Safe-SNI 双跳分流落地确认（零跳变、零直连域名暴露）**：
  - 统一升级 `probe`、`probe_pool`、`purity`、`detect`、`gate_sentinel` 与 `gate_restore` 的系统直连核验为两阶段 Safe-SNI 探测：第一阶段仅探测无业务域名特征的 `1.1.1.1 / 1.0.0.1`（移除直连回退列表中的 `claude.ai`，确保未开 TUN 或国内网络闪断时绝不在裸 ISP 通道发送 `claude.ai` SNI）。
  - 当且仅当第一阶段确认系统默认路由已处于受支持的海外地区、但返回了双跳链路的前端中转 IP 时，自动在独立直连套接字发起第二阶段 `claude.ai/cdn-cgi/trace` 落地核验，彻底消除双跳住宅落地节点上的 30 秒 `gate_restore <-> ip_drift` 往复跳变与纯净度 `-40` 误扣分。
- **跨平台恢复策略对齐与内核事件自愈**：
  - `gate_restore` 与 `gate_sentinel` 在 Windows 及未挂载 `utun` 的 macOS 环境下同样执行两阶段系统通道校验，消除守护进程自动放行后又被前端雷达或 Aegis 立即熔断的死循环。
  - 修复 macOS `kqueue EVFILT_VNODE` 在代理客户端原子替换保存配置文件（`NOTE_DELETE | NOTE_RENAME`）后监听失效的问题，自动重新打开描述符并补齐 Clearpath（`nodes.json` / `ai_bridge.json` / `custom_config.json`）、Mihomo Party、FlClash 等配置监听；放开无绑定策略组时的全局模式与直连模式毫秒级监控。
  - 加固配置缓存失效（`ShieldConfig::invalidate_cache`）、端口冲突自动迁移等待预算、冷节点切换握手重试以及崩溃残留的 `space-probe-inflight` 进程锁级 0ms 自动自愈。

### 秒切跟手交互、UI 诚实度与 Aegis / WFP 加固

- **一键「采用新出口」与全端即时核验（macOS / Windows）**：
  - 新增内核级 `adopt_current_exit` 动作并在双端菜单栏弹窗、主控制台横幅与启动拦截窗（`LaunchGuard`）同步上线：当用户在外部代理软件切换至新的可用节点且代理与系统全局双通道一致时，支持一键更新当前身份空间白名单出口、同步活动策略组节点并在单次 RTT 内直接放行 0ms 闸门（自动拦截曾被净尘淘汰的历史出口）。
  - 双端在 `tripped_drift` / `frozen_sleep` 状态下统一提供「立即核验」按钮，并实时展示 `绑定出口 → 实际 <漂移 IP>`（断流后并发观测代理与系统双通道，优先记录偏离白名单的真实漂移出口，支持 `reason|ip` 原子上报）。
- **消除矛盾状态徽标（UI Honesty）**：
  - 当出口异常或闸门处于断流状态时，双端顶部横幅、分段标签栏、侧边栏与菜单栏悬停卡自动收起陈旧的 `100分 / S` 纯净度绿标；异常通道卡片（`!ok`）的延迟胶囊改为中性色，不再出现红点告警配绿色延迟标签的矛盾视觉。
- **Aegis 浏览器与 Windows WFP 防火墙加固**：
  - macOS Aegis 移除主世界可被脚本特征检测的 `delete window['RTCPeerConnection']` 注入兜底，严格依赖 WebKit 原生内核开关与自检闭环；Windows Aegis 在启动自检通过前暂缓首个业务标签页联网，自检失败时同步联动本地闸门断流；Windows WFP 服务白名单新增 `clearpath.exe`、`clearpath-helper.exe`、`mihomo-party.exe`、`clash-nyanpasu.exe`、`xray.exe`、`hiddify.exe`，前端包体积进一步压缩至 `212 KB` gzip。

## [v8.5.1] - 2026-12-19

### 本机防护与网络核验

- macOS `pf` 防泄露规则支持可选 `pf_ipv6_upstreams` 白名单：仅接受合法公网 IPv6 字面量，在全局 IPv6 阻断规则前仅为 `root` 身份运行的系统代理核心放行 TCP `443/8443` 端口，其余非特权应用与全局 IPv6 出站仍由内核级完全拦截。
- 哨兵实时 TUN 出口探针在单次超时时补充一次独立新连接重试（与主出口探针保持一致），降低短时网络波动导致的 `network_unverified` 误熔断，同时完整保留出口一致性和地区校验。

## [v8.5.0] - 2026-12-19

### 出口切换与状态响应

- macOS 菜单栏与 Windows 托盘直接接收闸门状态变化。过期的轮询和核验结果不会覆盖更新的断流通知，守护进程断开时撤下正常标记。
- macOS 将断流操作与耗时核验分开排队，连续变化时合并重复探测。手动核验显示进度，保留已有暂停。
- Windows 减少重复刷新和后台查询。普通端口模式的后台核验无须绑定特定网络控制器。

### 本机防护与恢复

- 断流覆盖尚未完成握手的连接。切换上游端口先停止旧连接，服务重启后重新核验，旧进程留下的放行记录不再直接生效。
- 核验使用新连接，拒绝重定向和缺少地区的结果。恢复前后核对工作区、端口、监听进程和路由，活动的 macOS 隧道也须通过一致性检查。
- 修复不同配置间核验记录互相失效、旧观测覆盖新状态以及上游断开后连接迟迟未释放的问题。
- 加强 macOS pf 规则完整性、顺序和校验记录检查，保留其他程序写入的配置。

### 升级提示

升级会重启本机守护进程，现有连接可能短暂中断。请等待当前出口核验完成。频繁异常断流时保留 30 秒自动恢复冷却。

## [v8.0.1] - 2026-12-18

> **全代理兼容出口核验与身份空间交互优化版（macOS / Windows）**：彻底解除身份空间出口检测对 Clash / Mihomo 策略组的硬依赖，修复 macOS 编辑身份空间弹窗异常留白，并在双端控制台与编辑器内直接补齐空间删除入口。

### 核心修复与优化

- **全代理客户端通用出口核验（macOS / Windows）**：
  - `space_exit::measure` 在本机不存在 Mihomo 控制器（如 Clearpath、Surge、sing-box、V2Ray、Shadowrocket 等通用本地代理）时，自动忽略空间里残留的历史策略组绑定，直接通过 `127.0.0.1:<端口>` + 系统 TUN + Claude Edge 完成三点出口核验。
  - 统一扩展多代理常见本地端口自动发现列表（`7897 / 7890 / 7891 / 6152 / 10809 / 10808 / 1087 / 1080 / 2080 / 20171 / 7899 / 9910`）；端口未连通时自动扫描并提示本机正在监听的候补代理端口，同时补齐 macOS 下 Mihomo Party / FlClash / Sparkle / ClashX Meta 控制器配置路径发现。
  - 双端「编辑身份空间」与「空间净尘」在通用代理模式下固定走端口模式，保存新测出的出口时自动清理旧的 Clash 节点绑定。
- **编辑身份空间弹窗紧凑排版与可见删除入口（macOS / Windows）**：
  - 修复 macOS `SpaceEditorSheet` 因 `.frame(maxHeight:)` 与 `PreferenceKey` 贪婪滚动导致的上下大片空白，改用 `ViewThatFits(in: .vertical)` + 外置垂直留白，弹窗高度严格贴合表单内容。
  - 双端「身份空间」列表卡片、当前活动非主空间卡片以及「编辑身份空间」底栏均直接提供删除入口；编辑主空间时明确标示「主空间不可删除」，尝试删除当前使用中的非主空间时提供一键「切回主空间」引导。

## [v8.0.0] - 2026-12-18

> **全代理无关·零信任网络哨兵大版本（macOS / Windows）**：彻底摆脱对特定代理客户端（Clash / Mihomo 控制器）的依赖，在内核 TCP PCB、全网卡拓扑、数据面断流波与自治出口心跳四个层面建立代理无关的 0ms 自动熔断与抗抖动保护。

### 核心能力升级

- **内核级代理进程与套接字代际追踪（macOS 无 Root 感知）**：
  - 新增 `core/src/gate/pcb_watch.rs`，通过非特权 `sysctl("net.inet.tcp.pcblist_n")` 单次系统调用直接识别任意用户态或 `root` 权限代理守护进程（含 Clearpath、Clash Verge Service、sing-box、Surge、自建隧道等）的真实 PID 与单调内核 `so_gencnt`，并挂载 `kqueue EVFILT_PROC NOTE_EXIT` 实现 0ms 进程重启与端口重绑熔断。
  - 将网络拓扑基线从单一 `utun*` 扩展至全活动 IPv4 网卡拓扑快照（`en*` / `utun*` / VPN 接口），任意 Wi-Fi、子网或接口变更即触发 0ms `network_changed` 熔断与强制出口复核。
- **代理无关数据面断流波检测 + 闸门自治出口哨兵 + 防抖熔断锁**：
  - 新增 `core/src/gate/gate_sentinel.rs`：在数据面精确区分上游代理主动 RST / 1.5s 内多条 Claude 隧道同步断连（代理热重载或切换节点 `close_connections` 的通用特征）与客户端正常关闭，并将 `claudeusercontent.com` / `clau.de` 纳入核心服务域跟踪；命中异常波即 0ms 切流，阻止重连落到未校验节点。
  - 闸门内置自治出口心跳哨兵（活跃会话 4s / 空闲 20s / 任意内核或上游唤醒 0ms 立即复核）：持续校验 Claude 边缘出口 IP、分流链路前端中转跳变（`transit_hop`，在不误伤稳定双跳的前提下捕获前端节点切换）与 TUN 地区一致；断流后直连观测改为仅访问 `1.1.1.1`，绝不在直连通道触碰 `claude.ai`。
  - 新增 `FlapGuard` 抗抖动熔断锁：120 秒内连续触发 3 次及以上保护性熔断时自动锁定 30 秒后台自动放行（手动验证恢复可即时解除），防止高频切节点期间持续重连。
- **防火墙规则陈旧检测与空间净尘覆盖补齐**：
  - `pf_guard_status` 检测本机已加载的 `pf` 锚点规则是否缺失新版 DNS/DoH 阻断条目并主动提示升级。
  - 空间净尘（`space_purify`）扩展清理 `.claude.json.*.bak` 第三方工具残留备份文件，并新增 `Clearpath` 配置目录的早期唤醒监听。

## [v7.2.2] - 2026-12-18

> **macOS Aegis 图标去重与同步加固版**：修复 macOS 启动台与 Spotlight 中偶尔出现两个 `Aegis` 应用图标的问题，并在启动同步时自动清理历史残留副本。

### 缺陷修复

- **macOS Aegis 应用同步去重与并发防竞态**：
  - **禁止重复副本回退**：当 `/Applications/Aegis.app` 已存在但替换失败时，不再回退复制到 `~/Applications/Aegis.app`；仅在 `/Applications/Aegis.app` 不存在的首次安装场景才回退至用户目录。
  - **自动自愈清理历史副本**：每次同步检查双路径并在确认冗余副本未运行且非共享目标后，自动调用 `lsregister -u` 注销并删除多余的 `Aegis.app`，同时用 `aegis/sync.lock` 串行化并发同步、完善兜底卸载脚本对 `~/Applications/Aegis.app` 的清理。

## [v7.2.1] - 2026-12-18

> **双端稳定性、抗误报与性能升级版（macOS / Windows）**：彻底修复分流落地节点在 Claude 边缘短暂抖动时被误判为“出口 IP 不一致 / 机房 IP”的问题，并包含自 `v7.1.2` 以来的全部内核安全加固、Aegis 隔离增强与双端 UI 性能优化。

### 缺陷修复

- **分流落地节点抗误报与单通道超时容错（macOS / Windows）**：
  - **移除非 Claude 域出口回退与中转 IP 污染**：纯净度体检在 `claude.ai/cdn-cgi/trace` 短暂失败时不再回退读取 `my.ippure.com` 的 IP；并在体检汇总阶段校验 IPPure 返回 IP 与实测出口 IP 一致，避免分流节点的中转机房 IP 污染住宅出口评分。
  - **单通道瞬时抖动复测与分级判定**：当系统全局（TUN）与绑定出口一致、仅 Claude 边缘通道短暂超时时，体检会自动等待 800ms 用全新代理客户端复测一次；若仍未连通则按“Claude 边缘通道暂未连通”警告处理（上限 85 / A 级）并纳入定时巡检重试，不再误报“出口 IP 不一致”或误停运行中的进程；任何可达通道观测到真实 IP 偏移时仍严格触发告警与急停。
- **核心守护、Aegis 隔离与 Windows 兼容加固（macOS / Windows）**：
  - 加固 0ms 闸门监管器的状态切换时序、巡检自动急停前配置重校验、空间净尘恢复流程，以及 Windows NamedPipe 断连自愈与 WFP 防火墙服务检测。
  - 增强 macOS / Windows Aegis 浏览器沙盒隔离、HTTPS-First、OAuth 登录接管回滚与状态同步可靠性。
  - 修复 Windows 核心编译与进程环境变量查询兼容性，确保双端全量质量门禁与发布产物校验通过。

### 性能优化

- **macOS SwiftUI 与 Windows BoardUI 流畅度提升**：
  - **macOS**：消除菜单栏与控制台重绘风暴，改为异步解码图库视觉资源，并修复弹窗与文件监听边界问题。
  - **Windows**：拆分冷启动前端打包体积、优化 120fps rAF 3D 卡片渲染、稳定轮询节奏并修复启动守卫竞态。

## [v7.2.0] - 2026-12-16

### 缺陷修复
- **ci**: harden release workflow tag/asset verification, changelog handling, and perf budget checks (`8f46070`)
- **aegis**: harden macOS and Windows isolation, HTTPS-First, OAuth, SPA sync, and RefCell safety (`7258e61`)
- **core**: harden gate supervisor TOCTOU, Windows NamedPipe IPC, purify recovery, patrol, and WFP checks (`cca8cf5`)

### 性能优化
- **win-ui**: decouple cold-start bundle, 120fps rAF 3D cards, stabilize polling, and fix LaunchGuard races (`fc43881`)
- **macos**: eliminate SwiftUI redraw storms, async-decode gallery artwork, and fix dialog and watcher bugs (`f6352dd`)

### 文档与规范
- **repo**: enforce single-authority docs, remove completed todos, and refresh README (#3) (`e492cf3`)

## [v7.1.2] - 2026-12-14

> **防护记录可读性与对比口径优化版（macOS / Windows）**：将「防护记录」KPI 卡片右上角容易产生歧义的裸百分比（如 `-94%`）升级为直白的中文稳定度状态胶囊与悬停详单，并修正「本周」与「近 30 天」在非完整周期下的环比折算与日均统计口径。

### 界面与体验优化

- **防护记录 KPI 状态胶囊升级（macOS / Windows）**：
  - 将「累计防护」「自动断流」「拦截泄露」三张卡片右上角的裸百分比（如 `-94%` / `-98%`）改为语义清晰的稳定度状态标签：**`零异常`**、**`更稳了`**、**`趋于平稳`**（绿色）、**`基本持平`**（中性灰）与 **`波动偏多`**（琥珀色），消除「防护能力下降」的误读。
  - 为卡片与状态胶囊补全悬停详单 Tooltip，鼠标移上去即可查看本期与上期同进度/同节奏的具体次数、变化幅度与「异常越少说明网络越稳」说明。
- **公平的同进度对比与真实日均口径（本周 / 近 30 天）**：
  - **本周对比**：不再拿周初已过时段直接对比上周整整 7 天，改为按已过时长等比折算上周同进度基线；新启用尚无上周期基线或样本差异极小时不再误报波动。
  - **近 30 天对比**：当已守护天数介于 16–29 天时，按前半段实际已守护天数折算同节奏基线，避免拿近 15 天硬比前几天导致失真；已守护不足 16 天时不强行展示无基线对比。
  - **真实日均计算**：「累计防护」卡片下的「日均约 X 次」改按本周实际已过天数（1–7 天）与近 30 天实际已守护天数计算，不再固定除以 7 或 30。

## [v7.1.1] - 2026-12-14

> **双端稳定性补丁版**：解决部分代理客户端（如 Clearpath / mihomo 等）同时占用本地 `17897` 端口导致 0ms 闸门启动失败及 Aegis 无法打开的问题，并修复空间净尘复检将桌面端英文环境配置误报为残留项的问题。

### 缺陷修复

- **0ms 本地安全闸门端口冲突规避与自动自愈（macOS / Windows）**：
  - **初始化避让**：首次配置与重新部署（`setup`）不再硬编码写入 `17897`，会自动探测回环与通配监听（含 `0.0.0.0` / `[::]`）以及 Windows 保留端口段，若当前端口已被其他进程占用则自动顺延至空闲端口（`17897–17927` 或系统分配空闲端口），并保留用户已配置的可用端口。
  - **运行时无感自愈**：当已有配置中的 `gate_port` 被其他本地软件占用且本机未运行其他闸门实例时，`ensure_gate_daemon_started` 与 `gate-daemon` 会自动避让并切换至空闲端口、原子落盘新的 `gate_port`、同步刷新各身份空间的 CLI `settings.json`（及 Windows `wsl2-proxy.sh` / WFP 规则），并在 `gate.log` 输出带时间戳的切换记录，避免 Aegis 启动转圈与 `launchd` 循环报错；重复启动第二个闸门实例时仍保持 fail-closed 互斥退出。
- **空间净尘英文环境配置误报修复（macOS / Windows）**：
  - **精准识别自有配置**：macOS 扫描与清理阶段通过 `/usr/bin/plutil` 校验 `~/Library/Preferences/com.anthropic.claudefordesktop.plist`（严格限定普通文件且拒绝符号链接），当其仅包含 Claude Shield 写入的 `AppleLanguages = ["en-US"]` 与 `AppleLocale = "en_US"`（92 字节）时不再判为残留项；一旦包含其他桌面端键值、非美式英文键值或 `ByHost` 配置仍会正常检出并彻底清除。
  - **消除 `cfprefsd` 缓存回弹与 60s 缓存跳过**：macOS 净尘第 3 步清理脏 plist 后主动执行 `defaults delete` 刷新 `cfprefsd` 内存缓存，并改用非缓存版 `ensure_desktop_locale_pin_fresh` 重钉英文环境，确保第 6 步二次复检 0 残留通过。
  - **Windows 对等修复**：同步识别 Windows 桌面数据目录中仅包含 `Preferences`（`{"locale":"en-US"}`）的洁净状态，避免 Windows 净尘复检将刚重钉的英文配置误判为缓存残留。

### 平滑升级说明

- **零手工干预**：此前受 `17897` 端口冲突或净尘 1 项误报影响的用户，覆盖安装 `v7.1.1` 后自动生效，已手动改为 `17898` 等端口的配置将被完整保留。

## [v7.1.0] - 2026-12-14

> **全仓静态工程债清零定稿版**：将 `v7.0.x` 冻结的 219 项 `audit-slop.py` 基线债彻底棘轮归零（`.garden-baseline.json` 为空，0 findings），完成 Rust 核心与 macOS SwiftUI 源码按领域模块化分层，显著提升热循环内存效率与工程可维护性。

### 核心优化亮点

- **全仓 219 项静态基线债彻底归零**：`audit-slop.py` 检查结果由 219 项降至 **0 项**（`boundaries` 能力分升至 15/20，综合评分由 20/100 升至 35/100），`.garden-baseline.json` 刷新为空基线，后续变更实行零新增与零存量双硬门禁。
- **Rust 核心与双端热循环内存优化（清零 68 处 `loop-clone`）**：梳理 `core`、`windows/aegis` 与 `windows/app/src-tauri` 共 29 个模块中的循环与闭包，移除高频路径中不必要的字符串与集合克隆，提炼单一职责纯函数辅助器，降低热路径堆分配压力。
- **按领域重组源码目录（清零平坦目录债）**：
  - `core/src/` 按领域划分为 `gate/`、`purity/`、`spaces/`、`runtime/`、`sys/` 五个子目录（单目录 ≤ 14 文件），在 `lib.rs` 中保持既有公共模块路径 100% 兼容。
  - `app/Sources/` 按领域划分为 `Design/`、`Console/`、`Gallery/`、`Modals/`、`State/`、`Shell/` 六个子目录（单目录 ≤ 15 文件），同步更新 `toolchain.sh`、`install.sh` 与 `sync-version.py`。
- **工程守卫精简化与可读性提升（清零 36 处 Python 复杂度/嵌套债）**：在 `scripts/garden_guard/common.py` 抽离通用文件定位与断言原语，重构全部 12 个守卫模块至每个函数 ≤ 10 分支、嵌套深度 ≤ 4，净删 **666 行**冗余守卫代码，保留全部 46 项门禁校验不降级。
- **测试断言与前端 Hygiene 清零**：将 `core` 测试套件中 108 处裸 `.unwrap()` 全部替换为带失败上下文的 `.expect(...)` 与辅助方法；优化 Windows 节点筛选为单次遍历 `filterSelectableNodes`；精简 4 个文件的冗余注释噪声。

### 平滑升级说明

- **零配置变更**：完全兼容 `v7.0.x` 与 `v6.x` 本机配置目录 `~/.config/claude-guard/`、身份空间与九景藏馆状态，覆盖安装即可自动沿用。

## [v7.0.1] - 2026-12-13

> **v7.0 正式商业化双端发布版**（包含 v7.0.0 全部架构升级、性能优化与安全修复，以及 Windows CI 门禁补丁；原 `v7.0.0` 草稿因 Windows 条件编译告警被门禁拦截未转正，按不改写已推 tag 规范顺延至 `v7.0.1` 正式发布）。

### 面向用户的核心升级亮点

- **九景藏馆界面精简与统一**：移除无响应的右下角信息图标、卡下按键提示条、卡面分值与获得时间字段，双平台正反卡面保持洁净典藏质感，切卡、3D 翻面与九组本地合成声景体验一致。
- **显著降低内存与空闲功耗**：消除 macOS 状态栏与控制台 60Hz 空转重绘（空闲 CPU 降至 **0.0%**，菜单栏常驻内存由 295 MiB 降至 **90.6 MiB**，控制台开启稳态降至 **159–162 MiB**）；优化九景原画与无损压缩图标节省 **1.71 MB**；Windows 首屏入口 JS 压缩后体积下降 **82.7%**（102.8 KB → 17.8 KB），macOS 安装包体积下降 **9.6%**。
- **macOS 与 Windows 深度稳定性与安全加固**：修复 Windows 命名管道取消安全、重叠 I/O 写入、移除 `cmd.exe` OAuth 批处理垫片并内置 v6 自动迁移、物理网卡局域网优先、隐藏子进程黑框、私有 ACL 存储与前端 ErrorBoundary / 可信链接守卫；修复 macOS Aegis 启动会话竞态、异步 URL 路由检查与自动更新器边界问题。
- **双平台统一设计体系与工程门禁**：建立 `design/tokens.json` 单一设计令牌源、`perf/budget.json` 性能预算门禁与双平台草稿→实机冒烟→转正自动发布流水线。

### 平滑升级与迁移说明（从 v6.x 升级）

- **用户数据零丢失**：本机 `~/.config/claude-guard/`（身份空间、出口策略、防护记录与九景藏馆编号）完全向后兼容，直接覆盖安装即可无缝继承。
- **Windows 自动迁移**：首次启动自动将旧版 v6 的 `.cmd` OAuth 中转标记迁移为原生直连路由并清理遗留批处理文件。

### v7.0.1 相对 v7.0.0 的 Windows 编译补丁
- **win-core**: 跨平台导入 `std::net::{Ipv4Addr, SocketAddr}`，对仅 Unix 使用的 `OAUTH_INTERCEPTOR_SCRIPT` / `write_executable` 补充 `#[cfg(unix)]`，清理 `autopilot.rs` `needless_return` (`1715ded`, `9a8a082`)
- **win-aegis**: 补全测试期 `OpenOptions` 导入与 `TabDeck::tabs` 存在性校验 (`46e5598`)

## [v7.0.0] - 2026-12-13

> **正式商业化架构定稿版**：围绕「双平台视觉与能力统一、空闲零负载、端到端安全加固与全自动质量门禁」完成全面重构升级。

### 面向用户的核心升级亮点

- **九景藏馆界面精简与统一**：移除无响应的右下角信息图标、卡下按键提示条、卡面分值与获得时间字段，双平台正反卡面保持洁净典藏质感，切卡、3D 翻面与九组本地合成声景体验一致。
- **显著降低内存与空闲功耗**：消除 macOS 状态栏与控制台 60Hz 空转重绘，九景原画改用有界可回收缓存（关闭控制台自动释放内存），稳态遥测去重跳过无效刷新；同时优化原画与图标资源，Windows 首屏入口 JS 压缩后体积下降 **82.7%**，macOS 安装包体积下降 **9.6%**。
- **macOS 与 Windows 深度稳定性与安全修复**：
  - **Windows IPC 与 OAuth 回调加固**：修复命名管道 `select!` 取消时的管道丢失与异步句柄写入竞态；彻底移除 `cmd.exe` 批处理中转，改由原生进程直接接管 HTTPS OAuth 回调，彻底杜绝批处理元字符注入风险。
  - **Windows 网络、隔离与数据保护**：TUN 模式下手机自检优先选择物理局域网网卡（自动跳过 Wintun 与 `198.18.0.0/15`）；隐藏计划任务与剪贴板子进程窗口；Aegis 状态存储默认写入仅当前用户可读写的私有权限 ACL；修复启动门禁强行启动与隐藏窗口逻辑。
  - **macOS 隔离浏览器与自动更新加固**：消除 Aegis 启动阶段会话恢复竞态，URL 路由检测全异步化不阻塞主线程，修复更新器端口校验、空版本提示及卸载清理完整度。
- **双平台统一设计体系与工程门禁**：建立 `design/tokens.json` 单一设计令牌源与 `perf/budget.json` 性能预算门禁，提供 `scripts/shield.sh` 统一入口与双平台自动构建发布流水线。

### 平滑升级与迁移说明（从 v6.x 升级）

- **用户数据零丢失**：本机 `~/.config/claude-guard/`（身份空间配置、出口策略、防护记录与九景藏馆编号）完全向后兼容，直接覆盖安装即可无缝继承。
- **Windows 自动迁移**：升级首次启动时，自动巡检会将旧版 v6 的 `.cmd` OAuth 中转标记自动迁移为原生直连路由，并清理遗留批处理文件，无需手工干预。

### 详细变更记录

#### 新特性
- **design**: 建立 `design/tokens.json` 单一设计令牌源、双平台机检对齐规则与功能对等矩阵 `docs/PARITY.md` (`6d2e693`)
- **release**: 建立根目录 `VERSION` 单一版本源、一键同步/变更日志/发版脚本及 macOS+Windows 草稿→冒烟→转正 CI 矩阵 (`1c2a7e8`)

#### 缺陷修复
- **win-ipc (P0)**: 修复命名管道 `ControlListener::accept` 取消安全性与 `WatchPipe` 重叠 I/O 写入 (`21b330b`)
- **win-oauth (P0)**: 移除 `cmd.exe` OAuth 批处理垫片，改为原生 URL 参数直派发并内置 v6 自动迁移 (`f0ac6f3`)
- **win-ui (P1)**: 修复 `LaunchGuardView` 强启参数/隐藏窗口与上下文同步；新增全局 `ErrorBoundary`、受信任外部 URL 守卫；清零前端未处理 Promise 与空 `catch` (`4f74f11`)
- **win-tauri / win-aegis (P1)**: 探针前捕获租约时间戳避免并发过期写入；校验更新链接域名白名单；修复 WebView2 `RefCell` 借用与标签创建竞态；私有化存储文件 DACL (`eb29fc2`)
- **win-core (P1)**: TUN 下优先识别物理局域网 IPv4；子进程附加 `CREATE_NO_WINDOW` 并缓存计划任务查询；统一完整卸载环境变量清单与安全二进制同步 (`6e0e52b`)
- **macos (P1–P2)**: 修复 Aegis 会话恢复竞态、异步化系统 URL 路由检查、修复更新器边界条件与代理清理 (`158fa5b`)

#### 性能优化
- **macos (P0)**: 移除常驻 `repeatForever` 动画，改用 `NSCache` 有界原画缓存并在隐藏控制台时回收，新增 `differsVisually` 跳过无变化重绘，降低静默轮询频率 (`30a1da1`)
- **bundle / assets (P1)**: 重写 Vite 函数式分包并将开发模拟适配器移出生产包（首屏入口 JS 300.7 KB → 46.2 KB），优化九景原画与无损压缩图标共节省 1.71 MB，落地 `perf/budget.json` CI 门禁 (`9416600`)

#### 界面、架构与工程门禁
- **gallery**: 清理九景藏馆无响应信息图标、卡下提示条、获得时间与卡面分值 (`1b5748f`)
- **win-ui**: 清除死代码 `cx.ts`、收紧导出并消除 2 处循环依赖 (`12c6835`)
- **garden**: 新增统一入口 `scripts/shield.sh`、`Makefile`、`.githooks`、分层与防循环导入守卫，精简 `AGENTS.md` 至 28 行 (`3f2b818`)
- **build**: 锁定 Rust `1.100.1`、Node `22` 与 pnpm `12.4.1`，补全 `.gitignore`，通过 `git clean -xdf` 从零可复现构建验证 (`3daa2d2`, `e3fecd3`)
