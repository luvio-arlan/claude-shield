<p align="center"><img src="./assets/icon.png" width="112" height="112" alt="Claude Shield Icon" /></p>

<h1 align="center">Claude Shield</h1>
<p align="center"><strong>Mac 本地网络诊断、进程环境隔离与出口防护工具 · MIT</strong></p>
<p align="center">
  <a href="https://github.com/luvio-arlan/claude-shield/releases/latest">下载最新版本</a> ·
  <a href="./CHANGELOG.md">更新日志</a> ·
  <a href="./docs/RELEASE.md">构建与发版</a>
</p>

Claude Shield 为经本机闸门联网的 Claude 桌面版、命令行和 Aegis 浏览器核验出口。发现异常时关闭通道。菜单栏显示实时状态，控制台保存本地记录。

## 安装与首次使用

仅维护 Apple Silicon Mac 版本，提供 DMG 和 ZIP。主程序需要 macOS 13 或更高版本，Aegis 需要 macOS 14 或更高版本。

Windows 已停止维护，最后版本为 [v10.0.1](https://github.com/luvio-arlan/claude-shield/releases/tag/v10.0.1)。

1. [下载最新版](https://github.com/luvio-arlan/claude-shield/releases/latest)并[核对 SHA-256](./docs/RELEASE.md#核验与回滚)。使用桌面版前，先安装 Claude Desktop。
2. 打开 Claude Shield，填写本地代理的 HTTP 或混合端口，或选择「系统 VPN」并连接一个 IPv4 隧道。
3. 点击「检测出口」，确认地址后保存空间。等防护正常后，从菜单栏或控制台启动 Claude。

本项目不提供代理、VPN 或节点。核验会访问外部检测端点。系统 VPN 仅支持单个活动的 IPv4 utun 接口；无法确认时拒绝连接，不会自动改用直连。

## Claude 无法启动时

- **点击后立即退出**：请先完全退出残留的 Claude Desktop 进程并确认 `/Applications/Claude.app` 或隔离仓内的应用完整未损坏，再重新点击「安全启动」。
- **出口未通过**：确认代理正在监听配置的端口，或系统 VPN 已连接。更换网络客户端后，在「编辑身份空间」中重新选择出口方式，再点「重新检测并启动」。
- **已暂停或提示空间冲突**：先恢复保护，或保存工作并退出原空间的桌面版，再重试。不要删除空间数据。

「忽略风险启动」只适用于一般评分、未完成纯净度复测和历史 IP 提示，不能跳过高危项、出口核验或手动暂停，且不会用过期记录掩盖新风险。

## 切换期间会发生什么

| 看到的状态 | 当前行为 | 建议 |
|---|---|---|
| 正在核验 | 路由变化后重新探测，旧核验结果作废 | 等待当前探测，避免连续点击 |
| 已秒断 | 停止转发，关闭旧连接并取消排队的核验 | 先检查断流原因、工作区 IP 和端口，再点「立即核验」 |
| 冷却中 | 120 秒内发生 3 次计入保护的异常断流，自动恢复暂停 30 秒 | 先稳定线路，手动核验仍需通过出口检查 |
| 已暂停 | 保留用户操作或空间切换产生的暂停 | 等操作完成，自动核验不会解除暂停 |
| 防护服务未连接 | 界面无法确认实时状态 | 在控制台检查守护进程 |
| 防护正常 | 闸门已开启，网络及进程检查通过 | 可在防护记录查看近期变化 |

「已秒断」指闸门已执行断流。发现异常、关闭连接和界面收到推送各自需要时间。断流后的「观测」地址可能来自系统通道，无法单凭它判断业务流量经过哪个出口。

## 怎样判断一次断流

按同一时区核对防护记录、代理状态和系统网络事件。

| 看到的现象 | 优先核对 |
|---|---|
| 多条连接同时中断 | 检查网卡重连、DNS 响应和上游日志。仅凭 TCP 重置包无法确定故障来源。 |
| 出口地址不同 | 分别核对代理、系统隧道和业务域名的探测结果。超时表示尚未核验。 |
| 代理组出现直连或后端重启 | 先恢复预期策略，再等待闸门重新核验。不要为了消除告警直接采用陌生出口。 |

## 能力边界

项目只做一件事，保护本机网络与运行环境。Rust 闸门默认监听 `127.0.0.1:17897`。Aegis 按工作区隔离浏览数据。

- 本机闸门只控制经它转发的连接。禁用桌面版 DNS 预取不等于拦截所有系统 DNS 请求。系统级防护使用 macOS 的 pf，需单独启用；请先确认 DNS、IPv6 和 UDP 限制对其他应用的影响。
- macOS 非管理员界面显示本次开机最近一次可信的规则校验记录。防护进度共 9 项，系统防火墙验证通过后才计入。若显示「出口正常，防火墙待验证」，请在控制台设置中打开「系统级防泄露」开关并授权，确认状态变为「已验证」。
- 付款卡、手机号、账号资料、服务可用性及平台处理结果均超出本工具范围。使用者须遵守所在地法律、服务条款和使用政策。

## 防护记录与九景藏馆

控制台可查看异常成因和事件明细。两类记录分别保存在本机，各保留最近 2,000 行。

| 文件 | 记录内容 |
|---|---|
| `shield-events.jsonl` | 时间、工作区、事件类别、原因和计数，用于时间线与周报 |
| `gate-audit.jsonl` | 诊断明细，可能包含出口 IP、目标主机和端口、进程名与 PID |

反馈断流问题时，请提供系统和客户端版本、事件时间与时区、持续时长、界面状态及出口核验结果。分享日志前请隐去地址、工作区、进程信息、订阅链接和访问凭据。

九景藏馆使用近 30 天的本地记录解锁卡面，声音可在设置中关闭。

<picture><source media="(prefers-color-scheme: dark)" srcset="./docs/images/gallery-dark.jpg"><img src="./docs/images/gallery.jpg" alt="九景守护卡册，含题句、试听、翻面及佩戴操作"></picture>

[查看九张卡面](./docs/images/nine-scenes.jpg) · 界面展示使用演示数据，原画由 AI 辅助创作。

## 本机诊断

构建环境、发布流程和回滚见[发布手册](./docs/RELEASE.md)，状态与视觉规范见[设计规范](./docs/DESIGN_SYSTEM.md)。

```bash
# macOS 完成命令行安装后可运行以下诊断命令
claude-shield detect              # 检查本机上游端口与出口
claude-shield purity              # 检查出口质量、DNS 和 IPv6
claude-shield align-tz            # 将当前空间时区对齐到出口实测时区
claude-shield pf-guard status     # 检查系统级防护状态
claude-shield profile             # 查看工作区
claude-shield usage-guard         # 查看本机进程与调用频次
```

## 免责声明

Claude Shield 是独立、非官方的 MIT 开源项目，与 Anthropic PBC 无隶属、授权或背书关系。Claude 名称仅用于说明兼容场景。请仅在有权管理的设备和网络中使用。
