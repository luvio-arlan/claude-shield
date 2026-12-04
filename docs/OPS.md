# 后端与运维

> 人类与 AI Agent 共用。**禁止把密码、私钥或签名凭据写进本文件或仓库。**

## 1. 本地引擎排障

| 现象 | 入口 | 判断依据 |
|---|---|---|
| 启动后闸门不放行 | `proxy_gate.rs` → `gate_policy.rs` | 首次启动、状态损坏、无法确认本次开机均保持关闭；只有带本次开机标识的 `open` 直接恢复，其余等雷达三点核验。 |
| 配置 / 闸门状态未落盘 | `fs_atomic.rs` → `gate_ipc.rs` | 独占临时文件 → `0600` → `sync_all` → 原子重命名；失败经 IPC 明确报错。先查 `~/.config/claude-guard` 权限与磁盘空间。 |
| 诊断请求排队 | `worker.rs` → `probe_pool.rs` | 32 条有界队列 + HTTP/2 连接池；未绑定出口前不探测 Anthropic。 |
| 后台 CPU / 内存高 | `KernelWatchers.swift` → `mihomo_ctl.rs` | 只拉代理组当前选择；控制台被遮挡时退回 15s 节奏。 |

## 2. 已下线的线上服务（2026-12-04）

项目改为**仅自用**（见 `AGENTS.md` §0），以下线上服务因中国大陆法律风险（未 ICP 备案、产品配合代理使用）已全部撤除，**禁止恢复**：

| 服务 | 处置 |
|---|---|
| claudeshield.cn 官网 | nginx 站点、证书与续期、`/var/www/claudeshield/` 均已删除；Cloudflare DNS 记录已删；`deploy-site.yml` 已停用，部署密钥与 `DEPLOY_*` 仓库密钥已删除。 |
| Guardian Pass 编号服务（`server/guardian-registry/`） | systemd 服务、程序与数据库已从服务器删除。 |
| 手机体检中转（`server/phone-check-relay/`，`check.claudeshield.cn`） | Cloudflare Worker 已删除。 |
| GitHub 仓库 | 已改为私有，不再发布 Release。 |

`site/`、`server/`、`SKILL.md`、发布与部署脚本以及 macOS 自动更新都已从仓库删除，只留在 git 历史里。App 现在不再联网：守护者编号只存本机（主人的设备为 `NO.0001`），扫码给手机体检只走局域网，Mac 新版本用 `./scripts/dev-reload.sh` 安装。门禁规则 `SELF_USE_NO_RETIRED_ENDPOINTS` 会拦住任何再次调用这些地址的代码。服务器 `talent-ecs`（阿里云 ECS `120.26.147.100`）仍承载其他项目，与本项目无关，不要再部署任何本项目内容。
