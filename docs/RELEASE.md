# Claude Shield 发版、打包与回滚指南

> 版本同步、双端打包、签名策略与回滚的唯一权威文档。

## 1. 单一版本源

仓库根目录 [`VERSION`](../VERSION) 是唯一版本号真源，覆盖 macOS `AppVersion.swift`、全部 Rust `Cargo.toml`/`Cargo.lock`、Windows `package.json`/`constants.ts`/`tauri.conf.json` 与冻结 `mobile/` 清单，并由 `VERSION_PARITY` 门禁强校验：

```bash
python3 scripts/sync-version.py <X.Y.Z>  # 同步全仓版本号
python3 scripts/sync-version.py --check  # 校验全仓版本号一致
```

## 2. 一条命令发版

在工作区干净的 `main` 分支执行：

```bash
./scripts/shield.sh release <X.Y.Z>
# 干跑验证（不提交、不打 tag、不推送）：
./scripts/release.sh <X.Y.Z> --dry-run --allow-branch
```

流程自动执行：
1. 校验 semver、干净工作区、`main` 分支，且本地与远端不存在同名 tag（严禁改写历史 tag）。
2. 调用 `scripts/sync-version.py` 同步全仓版本号。
3. 调用 `scripts/gen-changelog.py` 基于 Conventional Commits 更新 `CHANGELOG.md`。
4. 执行全量门禁 `./scripts/check.sh`（守卫规则、Clippy `-D warnings`、Rust 单测、Swift 双端类型检查、Aegis 隔离与净化测试、Windows BoardUI 校验与 `perf/budget.json` 预算门禁）。
5. 提交 `chore(release): vX.Y.Z`，创建附注 tag `vX.Y.Z`，并推送 `main` 与 tag 触发双平台 CI 发布。

## 3. 本地构建与双平台 CI 流水线

- **macOS 本地打包**：需 Rust（`rust-toolchain.toml`）与 Xcode Command Line Tools，执行 `./scripts/shield.sh build`，在 `dist/` 生成 DMG、ZIP 与 `SHA256SUMS.txt`。
- **Windows x64 本地打包**：需 Rust（`x86_64-pc-windows-msvc`）、VS C++ Build Tools、Windows SDK、Node 22 + pnpm 与 NSIS 3（`makensis.exe` 在 `PATH`），执行 `.\windows\installer\build-release.ps1 [-Version X.Y.Z]`，在 `dist/` 生成 `Claude-Shield-v<VERSION>-Windows-x64-Setup.exe`、便携 `.zip` 与 `SHA256SUMS-Windows.txt`。
  - **Windows 安装包运行前提**：Setup 安装需管理员权限与 WebView2 运行时（静默参数 `/S` 缺少 WebView2 时以退出码 `2` 中止）；便携 ZIP 同样需 WebView2，且不注册 WFP 防火墙系统服务。
- **GitHub Actions 自动发布矩阵（`.github/workflows/release.yml`）**：推送 `v*` tag 后依次执行：
  1. `create-draft-release`：从 `CHANGELOG.md` 提取对应版本说明并创建草稿 Release。
  2. `build-macos`（`macos-latest`）：执行 `./scripts/build-release.sh`（含 `perf/budget.json` 校验）→ 解压 ZIP 冒烟核验 `Claude Shield.app`、`Aegis.app`、`codesign --verify`、`claude-shield-core --version` 与 `SHA256SUMS.txt` → 上传至草稿。
  3. `build-windows`（`windows-latest`）：执行 `./scripts/check.ps1` → 打包 Setup.exe 与便携 ZIP（含体积预算校验）→ 运行实机 `e2e-smoke.ps1`（安装、WFP、闸门、`Aegis.exe --self-test` 6/6、覆盖升级、卸载）→ 上传至草稿。
  4. `publish-release`：核对双端全部 6 个资产齐全后，将草稿切换为正式 Latest Release（自动更新器严格按 `SHA256SUMS.txt` / `SHA256SUMS-Windows.txt` 校验安装）。

## 4. 可选代码签名与公证（Opt-In Fail-Closed）

本项目为 MIT 开源软件，未配置证书 Secrets 时 macOS 默认 ad-hoc 签名、Windows 不签名，双端均强制 SHA-256 完整性校验；一旦配置以下 Secrets/环境变量即自动启用 **fail-closed** 签名与公证（任一校验失败立即中止发布）：

| 平台 | Secrets / 环境变量 | 作用 |
|---|---|---|
| macOS | `APPLE_DEV_CERT_B64`、`APPLE_DEV_CERT_PASS`、`APPLE_SIGN_IDENTITY`（本机 `SHIELD_SIGN_IDENTITY`） | Developer ID Inside-Out Hardened Runtime 签名 |
| macOS | `APPLE_NOTARY_KEY_B64`、`APPLE_NOTARY_KEY_ID`、`APPLE_NOTARY_ISSUER_ID`（本机 `SHIELD_NOTARY_PROFILE`） | `notarytool submit --wait` → `stapler` → `spctl` 公证装订 |
| Windows | 二选一：`WINDOWS_SIGN_THUMBPRINT`（可选 `WINDOWS_SIGN_TIMESTAMP_URL`）或 `WINDOWS_AZURE_SIGN_METADATA`（+ `WINDOWS_AZURE_SIGN_DLIB`） | Authenticode / Azure Trusted Signing 签名与校验 |

## 5. 发版后校验与回滚

```bash
# 校验已发布双端产物
TMP="$(mktemp -d)" && gh release download v<X.Y.Z> -D "$TMP"
(cd "$TMP" && shasum -a 256 -c SHA256SUMS.txt && shasum -a 256 -c SHA256SUMS-Windows.txt)
rm -rf "$TMP"
```

**回滚原则（严禁 force push 或覆盖已推 tag）**：
1. **草稿阶段失败**：草稿不会转正且不影响自动更新；删除草稿（`gh release delete vX.Y.Z`），在 `main` 修复后发布下一个补丁号 `vX.Y.(Z+1)`。
2. **正式发布后回归**：将上一稳定版设为 Latest（`gh release edit v<prev> --latest`）并标记问题版本为预发布；在 `main` 上 `git revert <bad-commit>`、补齐回归测试后通过 `./scripts/shield.sh release X.Y.(Z+1)` 发版。
