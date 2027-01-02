<p align="center"><img src="./assets/icon.png" width="88" height="88" alt="" /></p>
<h1 align="center">Claude Shield</h1>
<p align="center"><strong>在 Mac 上核对 Claude 的网络出口，线路异常时暂停受保护的连接。</strong></p>
<p align="center">
  <a href="https://github.com/luvio-arlan/claude-shield/releases/latest">下载 Mac 版</a> ·
  <a href="#首次使用">首次使用</a> ·
  <a href="#状态与排障">状态与排障</a> ·
  <a href="#数据与隐私">数据与隐私</a> ·
  <a href="./CHANGELOG.md">更新日志</a>
</p>

切换 Wi-Fi、唤醒 Mac 或更换节点后，网页和 API 可能走不同线路。Claude Shield 对照当前空间绑定的 IP，分别检查网页、系统通道和 API。检测到线路变化后，本地闸门会中断受管连接，通过核验后再放行。

<p align="center">
  <img src="./docs/images/menu.jpg" width="42%" alt="菜单栏显示 Claude Code 防护中，桌面版与 Aegis 防护就绪" />
  &nbsp;&nbsp;
  <img src="./docs/images/alert.jpg" width="42%" alt="Claude Code 被标为未保护，提示先处理异常进程" />
</p>

**先看应用，再看线路。** 菜单栏把桌面版、Claude Code 和 Aegis 分开显示。「防护就绪」表示可从受保护的入口启动，「防护中」表示正在受保护地运行。看到「未保护」时，先保存工作，退出标红的进程，再从对应入口启动。

## 首次使用

支持 **Apple Silicon Mac，macOS 13 及以上**。随附的 Aegis 浏览器需要 macOS 14 及以上。使用桌面版需另装 Claude Desktop。项目不提供代理、VPN 或节点。

1. 在[正式版页面](https://github.com/luvio-arlan/claude-shield/releases/latest)下载 DMG 或 ZIP 和同版校验清单。按[下载核验](#下载核验)确认后，将 `Claude Shield.app` 拖入「应用程序」。
2. 打开应用，点击「开始配置」。日常使用可以保留本地数据。重置环境会结束会话并删除登录数据，操作前请先保存工作、备份配置。
3. 使用本地代理时填 HTTP 或混合端口，请勿填写管理端口。使用系统 VPN 时，先连接一条 IPv4 隧道。点「检测出口」，核对地址和时区。
4. 分别选择登录启动、每日巡检等选项，再点「保存并核验」。**系统级防泄露影响整台 Mac**，授权前请评估其他应用能否接受 IPv6、UDP 和 DNS 限制。
5. 在「防护概览」确认出口已放行，再启动 Claude 或 Aegis。登录接管需要单独授权更改默认浏览器，普通网页会转交原浏览器。

**重新配置**时，从「系统设置」打开「重新运行向导」。向导会带入当前空间的名称和线路。保存前返回控制台会放弃表单修改，已确认的本机清理无法撤销。日常开关巡检或自动隐藏，只需在「系统设置」单独调整。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./docs/images/overview-dark.jpg">
  <img src="./docs/images/overview.jpg" alt="防护概览并列显示代理网页、系统网页与 API 的示例地址 192.0.2.2，以及延迟曲线和防护项目">
</picture>

<sub>截图使用演示数据。地名和背景只作提示，判断线路请看各通道的核验结果。</sub>

## 更新应用

线路就绪后，在「防护概览」点「检查更新」。发现新版时，保存工作，再点「立即更新」。应用会下载、核验、安装并重启。点「完整日志」可在浏览器里查看发布说明。

如果只看到「前往下载」，请按[下载核验](#下载核验)确认来源，保存工作，退出旧版，将新版本拖入「应用程序」并替换旧版。无需重置配置。

| 遇到的提示 | 怎么做 |
| --- | --- |
| 安装说明 | 退出磁盘映像中的应用，把它复制到可写的「应用程序」文件夹，重新打开后再检查。 |
| 防护线路尚未就绪 | 先在「防护概览」核验线路。更新检查和下载都经本地闸门，线路变化时会停止安装。 |
| 无法验证更新签名 | 保留当前版本，稍后重新检查。如果持续出现，请核对[正式版页面](https://github.com/luvio-arlan/claude-shield/releases/latest)。不要安装验证失败的文件。 |

## 状态与排障

| 看到的情况 | 建议操作 |
| --- | --- |
| 正在核验、待核验 | 等待本次结果。超时表示证据不足，先核对端口、隧道和线路。 |
| 代理后端中断 | 检查本地代理是否正在运行，确认 HTTP 或混合端口没有改变。即使端口恢复，仍须通过出口核验。 |
| 出口不符、已拦截 | 到「防护记录」核对时间和原因。恢复预期线路后，点「重新核验出口」。若有意更换出口，请在「身份空间」检测并保存新绑定。 |
| 冷却中 | 线路连续波动，自动恢复暂时停止。等待倒计时结束，再检查出口。 |
| 已暂停 | 手动暂停可点「核验并恢复」。若正在切换空间、检测节点或重置环境，请等待操作结束。 |
| API 未核验 | 先检查网页和系统通道。即使通用 IP 相同，`claude.ai` 与 `api.anthropic.com` 也可能采用不同分流规则。 |
| 防火墙待重新激活 | 升级后若助手版本或校验状态不一致，在「系统设置 → 系统级防泄露」重新激活，核对管理员授权提示。 |

「防护项目」列出九项检查。先看未就绪项目的原因，再选择处理方式。「一键补强」只处理可自动修复的项目，系统授权仍由你决定。排查连通性无需清理会话或重置空间。

## 卸载与还原

在「系统设置」选择「卸载并还原」。这会移除本机空间、报告和 Aegis 登录数据，请先备份。程序先检查命令行备份和线路状态，再请求必要的系统授权。关闭或移除防火墙规则会影响整台 Mac。

如果提示备份缺失或冲突，请保留 `~/.config/claude-guard/backup/` 和 `~/.local/bin/` 中的原文件，先核对备份再重试。不要把备份发到公开工单，里面可能含有原始终端配置。

## 数据与隐私

- **出口检测**会向服务端点和 Cloudflare 请求 HTTPS 回显。系统对照请求会暴露该路径的公网地址。系统 VPN 需能识别唯一的 IPv4 隧道。代理模式下，启动核验和完整体检可通过所选隧道向 Cloudflare DoH 发送不带查询参数的 HEAD 请求，提前建立连接。后续加密 DNS 查询会向该解析服务提供所查域名。
- **时区与体检**会访问第三方服务。设置或检测空间时，网页与系统出口核验一致后，程序经所选线路向 IPinfo、ipwho.is、IPAPI.is、IPQuery 查询公网 IP。完整体检还会使用 ProxyCheck、IPPure 和 IP-API 的 EDNS 探测。缺失结果标为待核验。Mac 的 IPv6 检查依据本机路由和防火墙规则。
- **手机体检**只在可信局域网内使用。二维码最多有效五分钟，只接受一次提交。点「开始体检」后手机会访问 ipify、IP-API 和 Google、Cloudflare 的 STUN 服务，可能暴露代理外的地址。结果通过局域网 **HTTP 明文** 回传，时区可选。Mac 可能经已核验的线路查询手机 IP 信誉。
- **更新检查**默认开启。线路就绪时，应用约每六小时通过本地闸门向 GitHub 检查一次，可在「系统设置」关闭。手动打开发布页时由浏览器决定线路。
- **本地记录**包括空间配置、体检报告和防护事件。`~/.config/claude-guard/` 下的配置和日志可能含出口 IP、空间名称、访问目标或进程信息。Aegis 按空间隔离浏览数据，每个空间最多保留 300 条浏览历史。自动保存会过滤常见登录路径、含查询参数或片段的页面。手动添加的书签、下载和剪贴板内容仍可能包含隐私信息。
- **反馈问题**可用菜单栏「… → 复制诊断信息」。摘要隐去 IP、域名、端口和空间名。请另外注明发生时间、系统版本与复现步骤，分享截图或原始日志前先打码。

## 下载核验

应用内更新会自动核验独立发布签名和安装包。以下步骤用于首次安装或从旧版手动升级。当前安装包使用临时代码签名，尚无 Apple Developer ID 签名和公证，macOS 首次打开时可能提示无法验证。

1. 从[正式版页面](https://github.com/luvio-arlan/claude-shield/releases/latest)下载 DMG 或 ZIP，同时下载同版 `SHA256SUMS.txt`，放在同一空目录。
2. 在该目录打开终端，确认下方版本号与下载页一致。命令需要 GitHub CLI。下载 ZIP 时将 `dmg` 改为 `zip`。

```bash
TAG=v13.2.3
(
  set -eu
  FILE="Claude-Shield-$TAG-macOS-arm64.dmg"
  for item in "$FILE" SHA256SUMS.txt; do
    gh attestation verify "$item" --repo luvio-arlan/claude-shield \
      --source-ref "refs/tags/$TAG" \
      --signer-workflow luvio-arlan/claude-shield/.github/workflows/release.yml \
      --deny-self-hosted-runners
  done
  shasum -a 256 "$FILE" | grep -Fxf - SHA256SUMS.txt
)
```

两份文件都应通过 GitHub 来源验证，最后一行应显示安装包的 SHA-256 和完整文件名。**任何一步失败或没有匹配行，请停止安装。**

**如果提示「Apple 无法验证」**，先点「完成」。仅在核验通过并信任来源后，打开「系统设置 → 隐私与安全性」，找到 Claude Shield，点「仍要打开」并确认。按钮通常在尝试打开后的一小时内可见。如果系统提示应用已损坏或会损害电脑，请停止安装。详见 [Apple 的安全提示说明](https://support.apple.com/zh-cn/102445)。

想同时核验两个安装包和独立签名，可按[发布核验步骤](./docs/RELEASE.md#下载后核验)操作。

## 能力边界

Claude Shield 只做一件事，保护本机网络与运行环境。默认闸门位于 `127.0.0.1:17897`，仅控制经它转发的连接。按进程分流、自定义 API、其他应用的直连和系统 DNS 可能超出覆盖范围。网络变化的检测与拦截需要时间。

付款卡、手机号、账号资料、服务可用性及平台处理结果均超出工具范围。请遵守所在地法律、服务条款和使用政策。

## 项目资料

[构建、发布与回滚](./docs/RELEASE.md) · [界面规范与九景藏馆](./docs/DESIGN_SYSTEM.md) · [MIT 许可证](./LICENSE)

仅维护 Apple Silicon Mac 版。Windows 已停止维护，历史下载保留在 [v10.0.1](https://github.com/luvio-arlan/claude-shield/releases/tag/v10.0.1)。

## 免责声明

Claude Shield 是独立、非官方的开源项目，与 Anthropic PBC 无隶属、授权或背书关系。Claude 名称仅用于说明兼容场景。请仅在有权管理的设备和网络中使用。
