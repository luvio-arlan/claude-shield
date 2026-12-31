<p align="center"><img src="./assets/icon.png" width="96" height="96" alt="" /></p>
<h1 align="center">Claude Shield</h1>
<p align="center"><strong>在 Mac 上核验 Claude 的网络出口，线路异常时断开连接。</strong></p>
<p align="center">
  <a href="https://github.com/luvio-arlan/claude-shield/releases/latest">下载 Mac 版</a> ·
  <a href="#状态与排障">状态与排障</a> ·
  <a href="./CHANGELOG.md">更新日志</a> ·
  <a href="./docs/RELEASE.md">构建与发布</a>
</p>

Claude Shield 在本机运行一个网络闸门。你为工作区指定预期出口 IP，闸门在建立新的 Claude 服务连接前核验实际出口。地址不符或无法确认时，闸门会停止放行。菜单栏显示当前状态，控制台记录每次断流和恢复的原因。

支持经闸门连接的 Claude Desktop、命令行和随附的 Aegis 浏览器。Aegis 按工作区隔离浏览数据。

## 首次使用

需要 **Apple Silicon Mac 和 macOS 13 或更高版本**。Aegis 需要 macOS 14 或更高版本。使用桌面版前，请先安装 Claude Desktop。

1. 从[最新正式版](https://github.com/luvio-arlan/claude-shield/releases/latest)下载 DMG 或 ZIP，按[校验说明](./docs/RELEASE.md#核验与回滚)核对文件。打开磁盘映像或解压，将 `Claude Shield.app` 拖入「应用程序」。
2. 打开 Claude Shield，创建工作区。使用本地代理时填写 **HTTP 或混合端口**，不要填管理端口。使用「系统 VPN」时，先连接 VPN，确保只有一条活动的 IPv4 隧道。
3. 点击「检测出口」，将结果与预期 IP 对照。确认一致后保存工作区。菜单栏显示「防护正常」后，从控制台或菜单栏启动 Claude。

项目不提供代理、VPN 或节点。核验会访问外部检测端点。系统 VPN 模式无法确认唯一的 IPv4 `utun` 接口时会拒绝连接，不会自动改用直连。

## 状态与排障

| 菜单栏状态 | 下一步 |
| --- | --- |
| 防护正常 | 可以启动。新连接等待本次出口核验，可能多花几秒。 |
| 正在核验 | 等待探测完成。切回原线路也要重新核验。 |
| 已秒断 | 旧连接已关闭。打开「防护记录」查看原因，确认工作区 IP 和端口后点「立即核验」。 |
| 冷却中 | 120 秒内累计 3 次计入保护的异常断流，自动恢复暂停 30 秒。稳定线路后可手动核验。 |
| 已暂停 | 手动暂停需要主动恢复。切换工作区时请等操作完成。 |
| 防护服务未连接 | 界面无法确认实时状态。先在控制台检查守护进程。 |

### 为什么通用 IP 一致，仍然不能连接？

代理可能按域名分流。先看 **Claude 网页和 Claude API**，再看系统通道。通用 IP 只能帮助判断分流，不能证明这两个服务的出口。

- **网页与 API** 分别通过 `claude.ai` 和 `api.anthropic.com` 的 HTTPS 回显核验。网页与系统检查通过后才会探测 API。若 API 显示已跳过，请先排查前一项。
- **系统通道** 在代理模式下发现活动 IPv4 隧道时，也会按服务域名核验出口。多条隧道并存时按目标地址确认路由，无法确定所用隧道时暂停放行。
- **断流后的观测地址** 可能来自系统通道。请对照同一时间的防护记录、代理日志和网络事件。超时表示尚未确认出口，不能据此断定 IP 已变化。

### 切换线路后多久恢复？

闸门通过网络事件和定期探测发现变化。检测到线路切换后，旧连接会关闭，待新出口核验通过后自动恢复。「已秒断」表示断流已执行，事件检测和界面更新都需要时间。

使用 Clearpath 时，若应用位于 `/Applications`、本机 AI 桥接已开启且混合端口与工作区匹配，闸门还会只读查询选中线路。桥接端口只用于查询。测速变化或查询超时不会单独触发断流，桥接不可用时常规监控继续运行。

### 点击启动后立即退出怎么办？

保存工作并完全退出原工作区的 Claude Desktop，确认 `/Applications/Claude.app` 或隔离仓中的应用完整，再点「安全启动」。换过代理客户端时，在「编辑身份空间」中更新端口并重新检测。无需删除工作区数据。

「忽略风险启动」仅适用于一般评分、未完成的纯净度复测和历史 IP 提示。高危项、出口核验和手动暂停仍然生效。

## 本机诊断与隐私

控制台的「防护记录」按时间展示事件。本机的 `shield-events.jsonl` 保存工作区、事件类别、原因和计数，`gate-audit.jsonl` 记录诊断明细。两份日志分别轮转。若写入新记录会使单个文件超过 2,500 行或 4 MiB，系统会清理最早的记录，保留最近的最多 2,000 行。受文件大小限制，实际保留的行数可能更少。

反馈问题时请附系统与客户端版本、时间和时区、持续时长、界面状态及核验结果。分享日志前请隐去 IP、目标主机与端口、工作区、进程信息、订阅链接和访问凭据。

<details>
<summary>已安装命令行工具？查看诊断命令</summary>

```bash
claude-shield profile              # 查看工作区
claude-shield detect               # 检查上游端口与出口
claude-shield purity               # 检查出口质量、DNS 和 IPv6
claude-shield pf-guard status      # 查看系统级防护
claude-shield usage-guard          # 查看本机进程与调用频次
```

</details>

## 能力边界

Claude Shield 只做一件事，保护本机网络与运行环境。

- 默认闸门地址为 `127.0.0.1:17897`，只控制经它转发的连接。核验结果不能覆盖按进程分流、自定义 API 地址或所有系统 DNS 请求。
- 系统级防护使用 macOS 的 pf，需单独授权。若提示「出口正常，防火墙待验证」，先评估 DNS、IPv6 和 UDP 限制对其他应用的影响，再到控制台设置开启「系统级防泄露」。非管理员界面显示本次开机最近一次可信校验结果，显示「已验证」后才计入防护进度。
- 付款卡、手机号、账号资料、服务可用性及平台处理结果均超出工具范围。使用者须遵守所在地法律、服务条款和使用政策。

## 项目资料

[构建、发布与回滚](./docs/RELEASE.md) · [界面规范与九景藏馆预览](./docs/DESIGN_SYSTEM.md) · [MIT 许可证](./LICENSE)

仅维护 Apple Silicon Mac 版。Windows 已停止维护，历史版本见 [v10.0.1](https://github.com/luvio-arlan/claude-shield/releases/tag/v10.0.1)。

## 免责声明

Claude Shield 是独立、非官方的开源项目，与 Anthropic PBC 无隶属、授权或背书关系。Claude 名称仅用于说明兼容场景。请仅在有权管理的设备和网络中使用。
