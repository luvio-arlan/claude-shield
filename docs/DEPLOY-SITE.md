# claudeshield.cn 官网部署（生产服务器）

> 给 AI Agent 与人类共用。**不要把任何密码、私钥写进本文件或仓库。**

## 事实表

| 项 | 值 |
| --- | --- |
| 服务器 | 阿里云 ECS `120.26.147.100`，Ubuntu 22.04，与其他项目**共用** |
| 登录 | 仅 SSH 密钥（密码登录已关闭）。使用本机 `~/.ssh/config` 中的 `talent-ecs` 别名（专用部署私钥） |
| 站点根目录 | `/var/www/claudeshield/`（纯静态，对应仓库 `site/`） |
| nginx 配置 | `/etc/nginx/sites-enabled/claudeshield.cn`（80 → 301 到 `https://claudeshield.cn`；`www` → 301 主域名；443 ssl http2 + HSTS + gzip；`/assets/` 缓存 30 天；`/api/guardian/{count,claim,health}` 反代至 `127.0.0.1:18910` 且 `access_log off`） |
| 编号注册服务 | `claudeshield-guardian-registry.service`（`/opt/claudeshield-registry/registry.py`，零依赖 SQLite WAL `/var/lib/claudeshield-registry/guardians.sqlite3`，仅存不可逆设备哈希与顺号，部署脚本 `server/guardian-registry/deploy-registry.sh`） |
| 证书 | Let's Encrypt ECC，acme.sh（`/root/.acme.sh/claudeshield.cn_ecc/`），已安装到 `/etc/nginx/ssl/claudeshield.cn.{crt,key}`，自动续期并 reload nginx；HTTP-01 验证目录 `/var/www/html` |
| DNS | `claudeshield.cn` 与 `www` 的 A 记录 → `120.26.147.100` |
| 首次部署 | 2026-11-30 |
| 备案 | **未备案（ICP）**。阿里云可能对国内网络拦截未备案域名；备案通过后无需改配置 |

## 日常更新

```bash
./scripts/deploy-site.sh --dry-run   # 先预览
./scripts/deploy-site.sh             # 同步并检查 HTTP 状态
```

服务器是唯一的发布通道：已移除 GitHub Pages 工作流与 `site/CNAME`，不要再加回来（会重复发布并因未启用 Pages 而失败）。

## CI 自动部署

`.github/workflows/deploy-site.yml`：push 到 `main` 且改动了 `site/**` 时自动 rsync；也可在 Actions 里手动触发（workflow_dispatch）。

- GitHub Secrets：`DEPLOY_SSH_KEY`（专用部署私钥）、`DEPLOY_KNOWN_HOSTS`（固定服务器主机指纹）、`DEPLOY_HOST`。
- 该公钥在服务器 `/root/.ssh/authorized_keys` 里带 `restrict,command="rrsync /var/www/claudeshield"`，只能 rsync 到站点目录，不能开 shell。注释标记为 `github-actions-claudeshield-site`。
- 轮换密钥：本地生成新 ed25519 → 替换 authorized_keys 里那一行 → `gh secret set DEPLOY_SSH_KEY < key` → 删除本地私钥。
- 私钥绝不进仓库（仓库是公开的）。

## 规则（Agent 必读）

1. 服务器与其他项目共用 nginx：**只增改 `claudeshield.cn` 相关文件**，不得改动其他 `sites-enabled/*`、`conf.d/*`。改 nginx 前先 `nginx -t`，再 `nginx -s reload`。
2. 不要重复申请证书（Let's Encrypt 有频率限制）；续期交给 acme.sh。
3. 不要用密码登录、不要翻找其他项目的密钥；只用 `talent-ecs` 别名。别名失效就请用户处理。
4. 验证以「国内直连」为准：本机代理下 200 不代表国内用户能打开（备案拦截）。
5. 发版时保持 `site/` 里的下载链接、版本、SHA-256 与 release 一致（见 AGENTS.md）。
