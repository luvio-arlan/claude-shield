<p align="center"><img src="./assets/icon.png" width="88" height="88" alt="" /></p>
<h1 align="center">Claude Shield</h1>
<p align="center"><strong>在 Mac 菜单栏查看 Claude 走哪条线路，出口异常时自动断开连接。</strong></p>
<p align="center">
  <a href="https://github.com/luvio-arlan/claude-shield/releases/latest">下载 Apple Silicon 版</a> ·
  <a href="#首次使用">首次使用</a> ·
  <a href="#状态与排障">状态与排障</a> ·
  <a href="./CHANGELOG.md">更新日志</a>
</p>

切换 Wi-Fi、唤醒 Mac 或更换代理节点后，Claude 网页和 API 可能走不同的出口。Claude Shield 在本机分别核验这两条路径。你为每个身份空间指定预期 IP，实际出口不符或无法确认时，本地闸门会拦住新连接。检测到线路切换时，闸门会关闭旧连接，核验通过后再放行。

<p align="center">
  <img src="./docs/images/menu.jpg" width="42%" alt="清爽版中，Claude Code 正在运行并受保护，Claude 和 Aegis 已就绪" />
  &nbsp;&nbsp;
  <img src="./docs/images/alert.jpg" width="42%" alt="发现未保护进程时，Claude Code 单独标红，另两项等待核验" />
</p>

**先看应用，再看线路。** 菜单栏清爽版分别显示 Claude Desktop、Claude Code 和 Aegis 的状态。「防护就绪」表示可以从受保护的入口启动，「防护中」表示应用正在受保护地运行。发现「未保护」时，先保存工作并退出标红的进程，再从对应入口启动。

打开「控制台 → 防护概览」，可以并排对照网页和 API 的出口 IP，再看 API 首次连接耗时、日常延迟和抖动。下方的「防护项目」逐项列出九项防护的状态：已就绪的可以直接进入对应页面，未就绪的写明影响和处理入口，能自动完成的（隐藏原版应用、开启系统级防泄露、重新体检）可点「一键补强」按顺序处理。需要区分不同工作环境时，在「身份空间」保存各自的出口和时区。随附的 Aegis 浏览器按空间隔离浏览数据。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./docs/images/overview-dark.jpg">
  <img src="./docs/images/overview.jpg" alt="防护概览中，代理网页与 Claude API 均使用示例地址 192.0.2.2，下方显示延迟曲线和各项防护状态">
</picture>

<sub>截图使用演示数据。清爽版地名来自出口检测，控制台背景按空间时区显示。判断出口请以核验结果为准。</sub>

## 首次使用

需要 **Apple Silicon Mac、macOS 13 或更高版本**。Aegis 需要 macOS 14 或更高版本。使用桌面版前请先安装 Claude Desktop。项目不提供代理、VPN 或节点。

1. 从[最新正式版](https://github.com/luvio-arlan/claude-shield/releases/latest)下载 DMG 或 ZIP，按[校验说明](./docs/RELEASE.md#核验与回滚)核对文件。打开磁盘映像或解压，将 `Claude Shield.app` 拖入「应用程序」。
2. 打开应用，点击「开始配置」。使用本地代理时填写 **HTTP 或混合端口**，管理端口不能转发流量。使用「系统 VPN」时先连接 VPN，确保只有一条活动的 IPv4 隧道。
3. 核对检测到的 IP 和时区，确认与预期一致后点击「一键开启防护」。等菜单栏显示「防护正常」，再点「启动 Claude」或打开 Aegis。

以后换端口或更换固定出口，可在「身份空间」编辑对应配置，点「检测出口」并确认结果后保存。核验会访问外部检测端点。

## 状态与排障

| 看到的状态 | 下一步 |
| --- | --- |
| 正在核验 | 等待本次探测完成。即使切回原线路也要重新核验。 |
| 已秒断 | 旧连接已关闭。到「防护记录」查看断流原因，确认 IP 和端口后，在「防护概览」点「立即核验」。 |
| 冷却中 | 120 秒内累计 3 次计入保护的异常断流，自动恢复暂停 30 秒。线路稳定后可手动核验。 |
| 已暂停 | 手动暂停后需要主动恢复。若正在切换空间，请等切换完成。 |
| 防护服务未连接 | 界面无法确认实时状态。先在控制台检查守护进程。 |

### 通用 IP 一致，为什么仍然不能连接？

代理可能按域名分流。先检查 `claude.ai` 和 `api.anthropic.com` 的 HTTPS 回显。若 API 显示已跳过，请先排查网页和系统通道。超时表示尚未确认出口，单凭超时无法判断 IP 是否改变。

本地代理模式下如果检测到活动的 IPv4 隧道，还会核验系统通道。需要同时检查两条通道时，双方均通过才放行。系统 VPN 模式要求能确认唯一的 IPv4 `utun` 接口，否则拒绝连接。

### 切换线路后多久恢复？

闸门通过网络事件和定期探测发现变化，确认新出口符合预期后自动恢复。「已秒断」表示断流已经执行，事件检测和界面更新仍需时间。若反复断流，请对照同一时间的防护记录和代理日志，注意观测地址也可能来自系统通道。

### 桌面版启动后立即退出怎么办？

保存工作并完全退出原空间的 Claude Desktop。确认 `/Applications/Claude.app` 或隔离仓中的应用完整，再从菜单栏启动。排查端口或出口问题时无需删除空间数据。

## 本机诊断与隐私

「防护记录」按时间展示断流和恢复事件。本机的 `shield-events.jsonl` 保存空间、事件类别、原因和计数，`gate-audit.jsonl` 记录诊断明细。两份日志分别轮转。

需要反馈问题时，可在「系统设置 → 向导与卸载」或菜单栏「… → 复制诊断信息」复制一段诊断摘要。摘要只含版本、各通道是否核验通过、纯净度分项和待处理的防护项目，不包含 IP、域名、端口或空间名称。

反馈问题时请附系统与客户端版本、时间和时区、持续时长、界面状态及核验结果。分享截图或日志前请隐去 IP、主机与端口、空间名称、进程信息、订阅链接和访问凭据。

<details>
<summary>已安装命令行工具？查看诊断命令</summary>

```bash
claude-shield profile              # 查看身份空间
claude-shield detect               # 检查上游端口与出口
claude-shield purity               # 检查出口质量、DNS 和 IPv6 防火墙规则
claude-shield pf-guard status      # 查看系统级防护
claude-shield usage-guard          # 查看本机进程与调用频次
```

</details>

## 能力边界

Claude Shield 只做一件事，保护本机网络与运行环境。

- macOS 核心对 VPN 通道及系统服务核验使用隧道内的 Cloudflare DNS over HTTPS。解析服务可见查询的域名。隧道或解析不可用时不会回退到系统 DNS。使用自定义 DNS、Fake-IP 或分流的网络可能无法通过核验。
- IP 体检会经配置的代理或 VPN 向第三方地理位置和信誉服务查询出口地址。系统 IPv4 对照探测仍会访问 Cloudflare 的 IP 地址，服务可见该路径的公网地址。IPv6 仅核对本地路由和规则，不发送公网 IPv6 测试请求。
- 更新后如提示防火墙助手版本不一致，请在「系统级防泄露」中重新激活并确认 macOS 管理员提示。临时签名版仅引导到发布页下载，请按[下载核验](#下载核验)检查来源。
- 默认闸门地址为 `127.0.0.1:17897`，只控制经它转发的连接。核验结果无法覆盖所有按进程分流的流量、自定义 API 地址或系统 DNS 请求。
- 系统级防护使用 macOS 的 pf，需单独授权。若提示「出口正常，防火墙待验证」，请先评估 DNS、IPv6 和 UDP 限制对其他应用的影响，再决定是否在设置中开启「系统级防泄露」。
- 付款卡、手机号、账号资料、服务可用性及平台处理结果均超出工具范围。使用者须遵守所在地法律、服务条款和使用政策。

## 下载核验

从 v13.0.1 起，发布任务为两个安装包和校验清单生成 GitHub 构建来源证明。安装前可在下载目录使用 GitHub CLI 核验，按实际下载的版本设置 TAG。

```bash
TAG=v13.0.1
for FILE in "Claude-Shield-$TAG-macOS-arm64.dmg" "Claude-Shield-$TAG-macOS-arm64.zip" SHA256SUMS.txt; do
  gh attestation verify "$FILE" --repo luvio-arlan/claude-shield \
    --source-ref "refs/tags/$TAG" \
    --signer-workflow luvio-arlan/claude-shield/.github/workflows/release.yml || exit 1
done
```

来源证明绑定 GitHub 仓库、工作流与产物，不代替 Apple 签名或公证。临时签名版会打开发布页供手动下载。只有能识别当前签名团队时，应用才允许安装相同团队签名的更新。安装后如防火墙助手不同步，需在应用中重新激活并授权。

## 项目资料

[构建、发布与回滚](./docs/RELEASE.md) · [界面规范与九景藏馆](./docs/DESIGN_SYSTEM.md) · [MIT 许可证](./LICENSE)

仅维护 Apple Silicon Mac 版。Windows 已停止维护，历史下载保留在 [v10.0.1](https://github.com/luvio-arlan/claude-shield/releases/tag/v10.0.1)。

## 免责声明

Claude Shield 是独立、非官方的开源项目，与 Anthropic PBC 无隶属、授权或背书关系。Claude 名称仅用于说明兼容场景。请仅在有权管理的设备和网络中使用。
