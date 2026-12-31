# 构建、发布与回滚

[使用指南](../README.md) · [版本记录](../CHANGELOG.md) · [安装包核验](../README.md#下载核验)

只发布 Apple Silicon Mac 版。版本来自 [VERSION](../VERSION)。移动端保持兼容，Windows 源码与历史下载保留在原版本。

## 本地验证

在 Apple Silicon Mac 上安装 Xcode 命令行工具和[项目指定的 Rust 工具链](../rust-toolchain.toml)。首次检出后启用 Git 钩子。

```bash
./scripts/shield.sh hooks
python3 scripts/sync-version.py --check
./scripts/shield.sh lint
./scripts/shield.sh audit
./scripts/shield.sh test
./scripts/shield.sh build
```

- `audit` 联网读取 RustSec 公告，检查两份锁文件。缺少指定版本的 cargo-audit 时临时安装，结束后清理。
- `test` 检查 Rust、Swift、Aegis、手机体检页和更新回滚。测试需要回环端口和系统启动标识。切换回归使用模拟端口。
- `build` 运行完整测试和[体积预算](../perf/budget.json)检查。编译时替换构建目录，签名前和双包核验时检查三个可执行文件有无路径残留。产物在 `dist/`。`clean` 删除安装包和本地编译缓存。
- `dev` 会替换本机应用、同步命令行并重启闸门。请先保存工作，重载后核对版本与线路。

## 正式发布

1. 在 `main` 写好并提交本版更新说明。确认工作区干净、远端分支同步且目标标签尚未使用。
2. 运行 `./scripts/shield.sh release X.Y.Z`。脚本同步版本，执行质量检查，创建提交和带注释的标签，原子推送。加 `--dry-run` 可预演，版本改动会保留。
3. 确认同一提交的 [CI](../.github/workflows/ci.yml) 和 [Release](../.github/workflows/release.yml) 均通过。云端在签名前审计依赖，打包后核对草稿的文件名、数量、大小和摘要，版本高于现有正式版才发布。
4. 若构建机排队超时，先等[现有重试流程](../.github/workflows/requeue-on-runner-timeout.yml)结束。基础设施故障可重跑，修改源码须使用新标签。

## 核验与回滚

在发布标签对应的源码目录执行，下载到新建的空目录，核对 GitHub 来源证明和本机包内容。

```bash
TAG="v$(cat VERSION)"
OUT="$(mktemp -d)"
gh release view --json tagName,isDraft,isPrerelease
gh release download "$TAG" --dir "$OUT"
for file in "$OUT"/*; do
  gh attestation verify "$file" --repo luvio-arlan/claude-shield \
    --source-ref "refs/tags/$TAG" \
    --signer-workflow luvio-arlan/claude-shield/.github/workflows/release.yml || exit 1
done
./scripts/verify-release.sh "$OUT"
```

核对 Latest 标签。脚本检查 SHA-256、只读挂载 DMG，并比对 ZIP 与 DMG 内的签名、架构、版本、最低系统和核心摘要。只有受信来源的安装包才可执行此步骤，其中包含一次核心版本查询。

若出现回归，先将上一稳定版恢复为 Latest，把问题版标记为预发布并说明原因。保留原标签，补充回归测试再发补丁。用户回退前请保存工作、备份配置并退出应用，核验旧包后重新安装，再确认闸门、Aegis 和防火墙状态。

## 签名与公证

未配置凭据时使用临时签名。配置不完整、签名或公证失败时停止发布。GitHub 来源证明不能替代 Apple 公证。

| 用途 | GitHub Secrets | 本机 |
| --- | --- | --- |
| Developer ID | `APPLE_DEV_CERT_B64`、`APPLE_DEV_CERT_PASS`、`APPLE_SIGN_IDENTITY` | `SHIELD_SIGN_IDENTITY` |
| 公证 | `APPLE_NOTARY_KEY_B64`、`APPLE_NOTARY_KEY_ID`、`APPLE_NOTARY_ISSUER_ID` | `SHIELD_NOTARY_PROFILE` |
