# Claude Shield 发版与回滚指南

## 1. 单一版本源

仓库根目录 [`VERSION`](../VERSION) 是唯一版本号来源。所有平台清单（macOS `AppVersion.swift`、Rust `core`/`aegis`/`firewall-svc`/`tauri`/`mobile-ffi` 的 `Cargo.toml` 与 `Cargo.lock`、Windows `package.json`/`constants.ts`/`tauri.conf.json` 与移动冻结目录清单）统一由脚本同步并由 `VERSION_PARITY` 门禁强校验：

```bash
python3 scripts/sync-version.py 7.0.0   # 同步全仓版本号
python3 scripts/sync-version.py --check # 校验全仓版本号一致
```

## 2. 一条命令发版

在已合入且工作区干净的 `main` 分支上执行：

```bash
./scripts/shield.sh release 7.0.0
# 或先干跑验证（不提交、不打 tag、不推送）：
./scripts/release.sh 7.0.0 --dry-run --allow-branch
```

脚本按顺序自动执行：
1. 校验 semver、干净工作区、`main` 分支，且本地与远端不存在同名 tag（绝不改写历史 tag）。
2. 调用 `scripts/sync-version.py` 同步版本号。
3. 调用 `scripts/gen-changelog.py` 基于 Conventional Commits 更新 `CHANGELOG.md`。
4. 执行全量门禁 `./scripts/check.sh`（守卫规则、Clippy `-D warnings`、Rust 单测、Swift 双端类型检查、Aegis 隔离与净化测试、Windows BoardUI 类型/Lint/单测/构建与性能预算门禁）。
5. 提交 `chore(release): vX.Y.Z`，创建附注 tag `vX.Y.Z`，并推送 `main` 与 tag 至 `origin`。

## 3. 双平台 CI 发布流水线（`.github/workflows/release.yml`）

推送 `v*` tag 后自动触发四阶段流水线：
1. **`create-draft-release`**：从 `CHANGELOG.md` 提取对应版本说明，创建草稿（Draft）Release。
2. **`build-macos`（`macos-latest`）**：安装锁定工具链（Rust `1.100.1`、Node `22`、pnpm `12.4.1`），执行 `./scripts/build-release.sh`（含 `perf/budget.json` 体积校验），解压 ZIP 冒烟核验 `Claude Shield.app`、`Aegis.app`、`codesign --verify`、`claude-shield-core --version` 及 `SHA256SUMS.txt`，上传 DMG/ZIP/校验和至草稿。
3. **`build-windows`（`windows-latest`）**：执行 `./scripts/check.ps1`、构建 NSIS 安装包与便携 ZIP（执行 `perf/budget.json` 体积校验）、运行实机 `e2e-smoke.ps1`（安装、WFP、闸门、`Aegis.exe --self-test` 6/6、覆盖升级、卸载），上传 Setup.exe/ZIP/`SHA256SUMS-Windows.txt` 至草稿。
4. **`publish-release`**：确认双平台全部 6 个资产齐全后，将草稿切换为正式 Latest Release（自动更新器读取 `SHA256SUMS.txt` 与 `SHA256SUMS-Windows.txt` 校验安装）。

## 4. 可选代码签名与公证（Secrets 配置）

未配置证书 Secrets 时，macOS 默认 ad-hoc 签名、Windows 不签名，双平台均强制 SHA-256 校验（见 [ADR 0002](adr/0002-opt-in-signing-notarization.md)）。配置以下 GitHub Actions Secrets 后自动启用 fail-closed 签名与公证：

| 平台 | Secrets | 作用 |
|---|---|---|
| macOS | `APPLE_DEV_CERT_B64`、`APPLE_DEV_CERT_PASS`、`APPLE_SIGN_IDENTITY` | Developer ID Inside-Out Hardened Runtime 签名 |
| macOS | `APPLE_NOTARY_KEY_B64`、`APPLE_NOTARY_KEY_ID`、`APPLE_NOTARY_ISSUER_ID` | Apple App Store Connect API 公证与装订（失败即中断） |
| Windows | `WINDOWS_AZURE_SIGN_METADATA` 或 `WINDOWS_SIGN_THUMBPRINT` | Authenticode 签名与时间戳校验 |

## 5. 发版后验证与回滚

### 校验已发布产物
```bash
TMP="$(mktemp -d)" && gh release download v7.0.0 -D "$TMP"
(cd "$TMP" && shasum -a 256 -c SHA256SUMS.txt && shasum -a 256 -c SHA256SUMS-Windows.txt)
rm -rf "$TMP"
```

### 失败或故障回滚（严禁 force push / 覆盖已推 tag）
1. **构建或冒烟在草稿阶段失败**：草稿不会自动转正，不影响任何自动更新通道；直接删除草稿 Release（`gh release delete vX.Y.Z`）后在 `main` 修复提交并发布下一个补丁号 `vX.Y.(Z+1)`。
2. **正式发布后发现严重回归**：
   - 将上一稳定版本重新设为 Latest（`gh release edit v<prev> --latest`），并将问题版本标记为预发布或在正文顶部标明撤销说明，避免自动更新器继续推送。
   - 在 `main` 上执行 `git revert <bad-commit>`（禁止 `git reset --hard` + `force push`），补齐回归测试后通过 `./scripts/shield.sh release X.Y.(Z+1)` 发布修复版。
