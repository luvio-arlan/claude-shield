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

备份只用 `sqlite3 "$DB" ".backup '$BACKUP'"`，校验 `PRAGMA integrity_check` 且 `registry_count.live == COUNT(serial != 1)`。严禁删库、重置序列或用旧快照覆盖。

## 3. claudeshield.cn 官网

| 项 | 值 |
|---|---|
| 服务器 | 阿里云 ECS `120.26.147.100`（Ubuntu 22.04，多项目共用），仅 SSH 密钥，别名 `talent-ecs` |
| 站点 | `/var/www/claudeshield/` ← `site/`；nginx `/etc/nginx/sites-enabled/claudeshield.cn`（HTTPS 跳转、HSTS、gzip、`/assets/` 缓存 30 天、`/api/guardian/*` 反代且不记访问日志） |
| 证书 | acme.sh Let's Encrypt ECC → `/etc/nginx/ssl/claudeshield.cn.{crt,key}`，自动续期 |
| 备案 | 未备案：阿里云对 `claudeshield.cn:443` 的境外与 Cloudflare 回源 TLS 一律重置（2026-12 实测，服务器本机 `curl` 正常、证书有效）。根治只有两条：完成 ICP 备案，或把编号服务迁到境外节点（迁移须保留同一 SQLite 序列）。 |

发布：推送 `main` 且改动 `site/**` 时 `deploy-site.yml` 经受限密钥（`rrsync`）自动同步；手动用 `./scripts/deploy-site.sh [--dry-run]`。禁止恢复 GitHub Pages 或 `site/CNAME`、禁止改其他站点 nginx、改 nginx 前必须 `nginx -t`、禁止重复申请证书。

## 4. 手机体检中转（Cloudflare Workers，`server/phone-check-relay/`）

`https://check.claudeshield.cn`，Durable Object `PhoneCheckRoom`，绕开未备案拦截，蜂窝网络与隔离 Wi‑Fi 均可扫码；不可达时桌面自动回退局域网。纯内存（禁止 `storage.put` / KV / SQLite）、零日志、128-bit 令牌、最长 300s、提交即销毁；打分仍在桌面本地完成。测试 `node --test server/phone-check-relay/test_relay.mjs`，部署 `./server/phone-check-relay/deploy.sh`；环境变量 `CLAUDE_SHIELD_PHONE_CHECK_RELAY` 可改地址或设为 `local`。

另把 `POST /api/guardian/claim`、`GET /api/guardian/health` 原样转发到 `GUARDIAN_REGISTRY_ORIGIN`（默认官网），请求体上限 512B，源站不通返回 `502 registry_unreachable`；中转**从不自己发号**，编号仍只有源站一个序列。手机端先连官网、失败再走中转（`garden_guard/mobile_onetap_rules.py` 守护）。源站被拦截期间中转同样拿不到号，界面如实显示「编号待领取」。
