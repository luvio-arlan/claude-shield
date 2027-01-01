# 构建、发布与回滚

[使用指南](../README.md) · [版本记录](../CHANGELOG.md) · [安装包核验](../README.md#下载核验)

只发布 Apple Silicon Mac 版。版本来自 [VERSION](../VERSION)。移动端保持兼容，Windows 源码与历史下载保留在原版本。

## 本地验证

在 Apple Silicon Mac 上安装 Xcode 命令行工具和[指定的 Rust 工具链](../rust-toolchain.toml)。首次检出后运行 `./scripts/shield.sh hooks` 启用 Git 钩子。

| 要做什么 | 命令 |
| --- | --- |
| 检查版本、下载命令和各端清单是否一致 | `python3 scripts/sync-version.py --check` |
| 检查文档链接、架构约定和编译错误 | `./scripts/shield.sh lint` |
| 联网核对两份锁文件与 RustSec 公告 | `./scripts/shield.sh audit` |
| 运行完整测试，含 Aegis、手机体检和更新回滚 | `./scripts/shield.sh test` |
| 运行测试并生成、核验安装包 | `./scripts/shield.sh build` |
| 删除 `dist/` 中的安装包和编译缓存 | `./scripts/shield.sh clean` |

缺少指定版本的 cargo-audit 时，审计脚本会临时安装，结束后清理。测试需要本机回环端口和系统启动标识。

**本机重载会替换应用。** `./scripts/shield.sh dev` 还会同步命令行并重启闸门。请先保存工作，重载后核对版本与线路。

## 安装包检查

构建完成后，`dist/` 中应有同版 DMG、ZIP 和 `SHA256SUMS.txt`。编译会替换本机构建路径，签名前和解包后检查主程序、核心与 Aegis。

- [包内容检查](../scripts/release_checks.py)核对 ZIP 清单、执行权限与原始素材，拒绝缺件、重复项、链接和额外文件。解包后再次核对目录与权限。DMG 只允许额外包含指向 `/Applications` 的安装快捷方式。两种安装包中的应用须逐文件一致。
- 构建日志列出实测大小。DMG 和图片不设固定配额。ZIP 与校验清单须符合[更新器读取范围](../perf/budget.json)，[客户端测试](../app/Tests/UpdaterTests.swift)会验证边界值和超出一个字节的情况。

## 正式发布

1. 在 `main` 写好并提交本版更新说明。确认工作区干净、本地已包含远端最新提交、目标标签尚未使用。应用内会摘取前四条更新，优先写用户能感受到的变化。可用 `- **短标题** 具体变化`，标题和正文之间留一个空格。
2. 在已登录 GitHub CLI 的发布 Mac 上运行 `./scripts/shield.sh release X.Y.Z`。脚本先自检密钥，再同步版本，执行质量检查，创建提交和带注释的标签并原子推送。加 `--dry-run` 可在其他 Mac 预演，版本改动会保留。
3. 保持终端打开，等待同一提交的 [CI](../.github/workflows/ci.yml) 和 [Release](../.github/workflows/release.yml) 通过。云端审计依赖、打包、验证并生成来源证明，只上传三份文件到草稿。
4. [发布脚本](../scripts/publish_release.py)在本机核对提交、标签、更新说明、文件和构建记录，验证三个文件来自同一次 GitHub 托管构建。再用发布密钥签署清单，运行[应用内更新测试](../app/Tests/SignedUpdateSmoke.swift)，上传第四份文件 `SHA256SUMS.txt.sig`。再次核对四份文件和最新版本后才会公开。

**中断后继续**。若构建机排队超时，先等[现有重试流程](../.github/workflows/requeue-on-runner-timeout.yml)结束。确认仍为草稿，在同一提交运行 `./scripts/shield.sh publish X.Y.Z`。已有签名会重新验证，不能覆盖。基础设施故障可重跑，修改源码须使用新标签。正式发布后请勿编辑说明或替换文件，内容变动会使签名失效。

## 独立更新签名

发布 Mac 使用 [Secure Enclave P-256](https://developer.apple.com/documentation/cryptokit/secureenclave/p256/signing/privatekey)。私钥留在设备上，密封引用位于 `~/Library/Application Support/Claude Shield Release/update-v1.sealed`，目录权限 700，文件权限 600。保留这台 Mac 和密封引用，勿将引用放进仓库、构建产物或 GitHub Secrets。运行 `./scripts/update-signature.sh check` 可检查密钥是否与内置公钥匹配。

[签名格式](../app/Sources/State/UpdateStatement.swift)绑定产品、仓库、平台、标签、ZIP 字节数、更新说明摘要及两行 SHA-256 清单。签名为 64 字节。应用只信任内置公钥，拒绝降级和缺少签名的新版。已用 Developer ID 安装的客户端还会核对原团队身份。

更换发布设备前，请用旧密钥签署包含新公钥的过渡版本，并验证升级路径。若原设备或密封引用丢失，旧客户端无法信任新密钥，用户需要重新核验并手动安装。密钥疑似泄露时立即暂停发布并通知用户。

## 下载后核验

在发布标签对应的源码目录执行，下载到新建的空目录，核对 GitHub 来源证明和本机包内容。

```bash
(
  set -eu
  TAG="v$(cat VERSION)"
  REV="$(git rev-parse "refs/tags/$TAG^{}")"
  OUT="$(mktemp -d)"
  echo "下载目录 $OUT"
  gh release view --json tagName,isDraft,isPrerelease
  gh release download "$TAG" --dir "$OUT"
  for file in "$OUT/Claude-Shield-$TAG-macOS-arm64."{dmg,zip} "$OUT/SHA256SUMS.txt"; do
    gh attestation verify "$file" --repo luvio-arlan/claude-shield \
      --source-ref "refs/tags/$TAG" --source-digest "$REV" \
      --signer-workflow luvio-arlan/claude-shield/.github/workflows/release.yml \
      --deny-self-hosted-runners
  done
  ./scripts/update-signature.sh verify "$OUT"
  ./scripts/verify-release.sh "$OUT" --static
  gh api "repos/luvio-arlan/claude-shield/releases/tags/$TAG" > "$OUT/release.json"
  ./scripts/test-signed-update.sh "$OUT" "$OUT/release.json"
)
```

先确认 Latest 标签符合预期。公开验证只需要对应版本的可信源码和公钥。脚本检查 SHA-256、只读挂载 DMG，核对签名、架构、版本、最低系统和核心摘要。更新测试使用临时应用目录，模拟启动成功和失败，不运行下载的程序。

## 回滚

若出现回归，先将上一稳定版恢复为 Latest，把问题版标记为预发布并说明原因。保留原标签，补充回归测试再发补丁。用户回退前请保存工作、备份配置并退出应用，核验旧包后重新安装，再确认闸门、Aegis 和防火墙状态。

## 签名与公证

未配置 Apple 凭据时使用临时代码签名。配置不完整、签名或公证失败时停止发布。独立更新签名和 GitHub 来源证明都不能替代 Apple 公证。要减少首次安装时的系统警告，需完成 Developer ID 签名、公证和票据装订。

| 用途 | GitHub Secrets | 本机 |
| --- | --- | --- |
| Developer ID | `APPLE_DEV_CERT_B64`、`APPLE_DEV_CERT_PASS`、`APPLE_SIGN_IDENTITY` | `SHIELD_SIGN_IDENTITY` |
| 公证 | `APPLE_NOTARY_KEY_B64`、`APPLE_NOTARY_KEY_ID`、`APPLE_NOTARY_ISSUER_ID` | `SHIELD_NOTARY_PROFILE` |
