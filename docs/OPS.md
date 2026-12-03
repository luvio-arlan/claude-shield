# 后端与运维

> 人类与 AI Agent 共用。**禁止把密码、私钥或签名凭据写进本文件或仓库。**

## 1. 本地引擎排障

| 现象 | 入口 | 判断依据 |
|---|---|---|
| 启动后闸门不放行 | `proxy_gate.rs` → `gate_policy.rs` | 首次启动、状态损坏、无法确认本次开机均保持关闭；只有带本次开机标识的 `open` 直接恢复，其余等雷达三点核验。 |
| 配置 / 闸门状态未落盘 | `fs_atomic.rs` → `gate_ipc.rs` | 独占临时文件 → `0600` → `sync_all` → 原子重命名；失败经 IPC 明确报错。先查 `~/.config/claude-guard` 权限与磁盘空间。 |
| 诊断请求排队 | `worker.rs` → `probe_pool.rs` | 32 条有界队列 + HTTP/2 连接池；未绑定出口前不探测 Anthropic。 |
| 后台 CPU / 内存高 | `KernelWatchers.swift` → `mihomo_ctl.rs` | 只拉代理组当前选择；控制台被遮挡时退回 15s 节奏。 |

## 2. Guardian Pass 编号服务（`server/guardian-registry/`）

- 运行：`/opt/claudeshield-registry/registry.py`，systemd `claudeshield-guardian-registry.service`，监听 `127.0.0.1:18910`，nginx 反代并覆写 `X-Real-IP`。
- 数据：`/var/lib/claudeshield-registry/guardians.sqlite3`（WAL，`0700`），只追加；`NO.0001` 永久保留，历史基数 `96`。
- 部署：`server/guardian-registry/deploy-registry.sh`（只动本服务目录、单元与本站 nginx 路由）。

| 接口 | 说明 |
|---|---|
| `GET /api/guardian/health` | 存活检查，不碰数据库。 |
| `GET /api/guardian/count` | `total` / `legacy_baseline` / `live_devices` / `next_serial`（仅预览）。 |
| `POST /api/guardian/claim` | `{"h","n"}`：64 位十六进制摘要 + 使 `SHA256("h:n")` 前 2 字节为 0 的工作量证明；幂等。**不要拿它做健康检查。** |

状态码：`400` 格式、`413` 超 512B、`403` 证明无效、`429` 限流、`503` SQLite 失败（查磁盘、权限、写锁）。

限流（只限新号，老设备重领永不受限）：按真实用户归桶——IPv4 单地址、IPv6 同一 `/64` 网段；每桶 10 分钟 8 个、全局每分钟 120 个，盐值只在内存。经手机中转来的请求在 nginx 看来都是 Cloudflare 出口，因此中转用共享密钥 `REGISTRY_RELAY_KEY` 担保真实客户端：

1. 生成：`openssl rand -hex 32`（≥32 字符，只存两处，不进仓库）。
2. 源站：写入 `/etc/claudeshield-registry/relay.env`（`REGISTRY_RELAY_KEY=…`，`root:root 0600`），`systemctl restart claudeshield-guardian-registry`。
3. 中转：`cd server/phone-check-relay && npx wrangler secret put REGISTRY_RELAY_KEY`。

现状：两端均已配置（2026-12-03）。密钥只经管道传递，不打印、不落本机文件。任一端未配置或密钥不一致时，源站忽略 `X-Relay-Client`，退回按 `X-Real-IP` 限流——不会更松，只会回到旧行为。轮换密钥时先改源站再改中转。

备份只用 SQLite 在线备份（服务器未装 `sqlite3` 命令行，用 `python3` 的 `sqlite3.connect(源, 只读).backup(目标)`，目标 `0600` 放在 `/var/lib/claudeshield-registry/backup-*.sqlite3`；部署 `registry.py` 前先备份），校验 `PRAGMA integrity_check` 且 `registry_count.live == COUNT(serial != 1)`。严禁删库、重置序列或用旧快照覆盖。

## 3. claudeshield.cn 官网

| 项 | 值 |
|---|---|
| 服务器 | 阿里云 ECS `120.26.147.100`（Ubuntu 22.04，多项目共用），仅 SSH 密钥，别名 `talent-ecs` |
| 站点 | `/var/www/claudeshield/` ← `site/`；nginx `/etc/nginx/sites-enabled/claudeshield.cn`（HTTPS 跳转、HSTS、gzip、`/assets/` 缓存 30 天、`/api/guardian/*` 反代且不记访问日志） |
| 证书 | acme.sh Let's Encrypt ECC → `/etc/nginx/ssl/claudeshield.cn.{crt,key}`，自动续期 |
| 备案 | 未备案：阿里云对 `claudeshield.cn:443` 的境外与 Cloudflare 回源 TLS 一律重置（2026-12 实测，服务器本机 `curl` 正常、证书有效）。根治只有两条：完成 ICP 备案，或把编号服务迁到境外节点（迁移须保留同一 SQLite 序列）。 |

发布：推送 `main` 且改动 `site/**` 时 `deploy-site.yml` 经受限密钥（`rrsync`）自动同步；手动用 `./scripts/deploy-site.sh [--dry-run]`。禁止恢复 GitHub Pages 或 `site/CNAME`、禁止改其他站点 nginx、改 nginx 前必须 `nginx -t`、禁止重复申请证书。

校验清单：v4.5.8 及更早的 macOS 客户端会拿 Release 里**第一个**名字含 `SHA256` 的文件做校验，平台专属清单（如只含安卓一行的 `SHA256SUMS-Android.txt`）会让它们的自动更新全部失败。因此 `publish-release.sh` 只上传两份内容相同的完整清单 `SHA256SUMS.txt` 与 `SHA256SUMS-Windows.txt`（后者供 Windows 更新器按名查找），上传后逐个下载核对 macOS 与 Windows 安装包行；门禁 `RELEASE_CHECKSUM_LISTS_COMPLETE` 守护。macOS 更新失败的原因写在用户本机 `~/.config/claude-guard/update.log`。

手机下载二维码只编码不带版本号的 `releases/latest/download/Claude-Shield-Android.apk` 与 `…/Claude-Shield-iOS-unsigned.ipa`：旧页面扫出来也永远指向最新版，发版后无需再生成。前提是每次发版都附带这两个同名副本——只用 `scripts/publish-release.sh` 发版；`deploy-site.yml` 部署前会先验证二维码目标可下载，否则拒绝部署。门禁 `SITE_MOBILE_QR_STABLE_URL` / `SITE_MOBILE_QR_CACHE_BUST` 守护。

## 4. 手机体检中转（Cloudflare Workers，`server/phone-check-relay/`）

`https://check.claudeshield.cn`，Durable Object `PhoneCheckRoom`，绕开未备案拦截，蜂窝网络与隔离 Wi‑Fi 均可扫码；不可达时桌面自动回退局域网。纯内存（禁止 `storage.put` / KV / SQLite）、零日志、128-bit 令牌、最长 300s、提交即销毁；打分仍在桌面本地完成。测试 `node --test server/phone-check-relay/test_relay.mjs`，部署 `./server/phone-check-relay/deploy.sh`；环境变量 `CLAUDE_SHIELD_PHONE_CHECK_RELAY` 可改地址或设为 `local`。

另把 `POST /api/guardian/claim`、`GET /api/guardian/health` 原样转发到 `GUARDIAN_REGISTRY_ORIGIN`（默认官网），请求体上限 512B，源站不通返回 `502 registry_unreachable`；中转**从不自己发号**，编号仍只有源站一个序列。配置 `REGISTRY_RELAY_KEY` 后，领号请求会附带签名的真实客户端地址（见第 2 节）。手机端先连官网、失败再走中转（`garden_guard/mobile_onetap_rules.py` 守护）。源站被拦截期间中转同样拿不到号，界面如实显示「编号待领取」。
