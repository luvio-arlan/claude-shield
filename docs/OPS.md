# 后端与运维指南

> 给人类与 AI Agent 共用。**禁止将密码、私钥或签名凭据写入本文件或仓库。**

Claude Shield 有两个独立运行的后端：

- **本地 Rust 核心**（`core/`）：运行在用户 Mac 上，负责 0ms 代理闸门、三点出口核验、内核级 `pf` 防泄露、进程审计、多身份空间与空间净尘。所有出口、配置、事件记录均只留在本地。
- **云端编号服务**（`server/guardian-registry/`）：零依赖 Python + SQLite WAL，只接收本地加盐 SHA-256 摘要与 16-bit 工作量证明，签发全球唯一 Guardian Pass 顺号，零 PII、无访问日志。

---

## 1. 本地引擎故障定位

| 现象 | 排查入口 | 规则与判断依据 |
| --- | --- | --- |
| 启动或重启后闸门未自动放行 | `core/src/proxy_gate.rs` → `gate_policy.rs` | fail-closed：首次启动、状态损坏、无法确认本次开机 UUID 或旧版裸 `open` 均保持关闭；只有带本次开机标识的 `open` 会直接恢复放行，其余等待雷达三点核验通过后自动放行。 |
| 配置文件或闸门状态未落盘 | `core/src/fs_atomic.rs` → `gate_ipc.rs` | 独占创建临时文件 → 写内容 → 设 `0600` 权限 → `sync_all()` → 原子重命名。落盘失败不会静默成功，IPC 会明确回传错误；优先检查 `~/.config/claude-guard` 权限与磁盘剩余空间。 |
| 本地诊断请求延迟或排队 | `core/src/worker.rs` → `probe_pool.rs` | Worker 通过 32 条有界队列顺序处理 NDJSON 请求并复用 HTTP/2 连接池；未绑定出口 IP 前不会探测 Anthropic API。 |
| 后台 CPU / 内存偏高 | `app/Sources/KernelWatchers.swift` → `core/src/mihomo_ctl.rs` → `app/Sources/DashboardState.swift` | 代理监听走 `claude_shield_mihomo_selections_json` 只拉取各组当前选择（不复制整张节点表）；控制台被完全遮挡时通过 `windowDidChangeOcclusionState` 自动退回后台 15s 节奏；安装包校验走 256 KiB 分块流式哈希。 |

完整模块清单与跨语言 FFI 契约见 [AGENTS.md](../AGENTS.md)。本地全量校验运行 `./scripts/check.sh`；单独测试编号服务运行 `python3 -B -m unittest discover -s server/guardian-registry`。

---

## 2. Guardian Pass 编号服务

- **运行路径**：`/opt/claudeshield-registry/registry.py`（systemd 单元 `claudeshield-guardian-registry.service`）
- **数据文件**：`/var/lib/claudeshield-registry/guardians.sqlite3`（WAL 模式，`0700`）
- **监听地址**：`127.0.0.1:18910`（单实例部署，进程内内存限流，经 nginx 反代并覆写 `X-Real-IP`）
- **部署脚本**：`server/guardian-registry/deploy-registry.sh`（只触碰编号服务目录、systemd 单元与 `claudeshield.cn` nginx 路由）

| 接口 | 说明 |
| --- | --- |
| `GET /api/guardian/health` | 返回 `{"ok":true}`，仅检查 HTTP 服务存活，不访问数据库。 |
| `GET /api/guardian/count` | 单次查询返回 `total`、`legacy_baseline`、`live_devices`、`next_serial`（可缓存 5s）。`next_serial` 仅预览，不预留。 |
| `POST /api/guardian/claim` | JSON `{"h","n"}`：`h` 为 64 位小写十六进制摘要，`n` 为满足 `SHA256("h:n")` 前 2 字节为 `0` 的非负整数。返回 `serial`、`total`、`created`。重复提交幂等返回原顺号且不消耗新设备限额。切勿用 `claim` 做健康检查。 |

状态码：`400` 格式错误、`413` 超 512B、`403` PoW 无效、`429` 新设备限流、`503` SQLite 读写/提交失败（检查磁盘空间、目录权限与写锁）。

**升级与备份恢复**：`guardians` 为只追加账本（`NO.0001` 永久保留，生产历史基数 `96`）。升级后首次启动会在单一写事务内回填 `registry_count` 并创建插入触发器，后续领取在同一事务内原子提交编号与计数，重启无需全表扫描。在线备份务必使用 SQLite 备份接口（`sqlite3 "$DB" ".backup '$BACKUP'"`），切勿直接复制 WAL 主文件；校验执行 `PRAGMA integrity_check` 并核对 `registry_count.live == COUNT(serial != 1)`。严禁删除库文件、重置序列或用旧快照覆盖线上库。

---

## 3. claudeshield.cn 官网部署

| 项 | 值 |
| --- | --- |
| 服务器 | 阿里云 ECS `120.26.147.100`（Ubuntu 22.04，与其他项目共用）；仅 SSH 密钥登录，本机别名 `talent-ecs` |
| 站点与反代 | `/var/www/claudeshield/`（对应 `site/`）；nginx `/etc/nginx/sites-enabled/claudeshield.cn`（80/www → 301 HTTPS，HSTS + gzip，`/assets/` 缓存 30 天，`/api/guardian/{count,claim,health}` 反代至 `127.0.0.1:18910` 且 `access_log off`） |
| TLS 证书 | Let's Encrypt ECC（acme.sh `/root/.acme.sh/claudeshield.cn_ecc/` → `/etc/nginx/ssl/claudeshield.cn.{crt,key}`，自动续期） |
| 备案状态 | 未备案（ICP），国内直连可能受阿里云拦截；验证以国内直连为准 |

**发布流程**：
- 自动发布：推送 `main` 且改动 `site/**` 时，`.github/workflows/deploy-site.yml` 通过专用受限密钥（`rrsync /var/www/claudeshield`）自动同步。
- 手动发布：`./scripts/deploy-site.sh --dry-run` 预览后执行 `./scripts/deploy-site.sh`。
- 禁止重新加回 GitHub Pages 工作流或 `site/CNAME`；禁止改动服务器上其他站点的 nginx 配置；改 nginx 前必须 `nginx -t` 再 `nginx -s reload`；禁止重复申请证书。

---

## 4. 手机体检一次性中转（Cloudflare Workers）

- **源码目录**：`server/phone-check-relay/`（零外部依赖 ES Module + Durable Object `PhoneCheckRoom`）
- **绑定域名**：`https://check.claudeshield.cn`（Cloudflare Custom Domain，绕开阿里云国内 ECS 未备案拦截，公司 Wi‑Fi AP 隔离与 4G/5G 蜂窝网络均可扫码；不可达时桌面端自动回退局域网直连）
- **隐私与安全约束**：100% 易失内存（绝不调用 `storage.put` / SQLite / KV）、零日志、128-bit CSPRNG 令牌 + 独立桌面密钥、最长 300s 自动销毁、单次提交即清空内存。所有 IP 纯净度打分与 Mac 出口比对仍在桌面本地完成。
- **本地验证与部署**：`node --test server/phone-check-relay/test_relay.mjs`；将 `claudeshield.cn` DNS 托管至 Cloudflare 后运行 `./server/phone-check-relay/deploy.sh`。可通过环境变量 `CLAUDE_SHIELD_PHONE_CHECK_RELAY` 覆盖地址或设为 `local` 强制走局域网。
