# 构建、发布与回滚

[返回使用指南](../README.md) · [查看发布记录](../CHANGELOG.md)

仅发布 Apple Silicon Mac 版本。[VERSION](../VERSION) 是版本号来源。移动端只同步版本，Windows 保留历史源码和下载，不参与同步。

## 核验与回滚

从[正式版页面](https://github.com/luvio-arlan/claude-shield/releases/latest)下载一个安装包和同版的 `SHA256SUMS.txt`，放入同一空目录。在该目录打开终端，运行以下命令。

```bash
shasum -a 256 Claude-Shield-v*-macOS-arm64.*
cat SHA256SUMS.txt
```

按**完整文件名**找到清单中对应的一行，核对全部 64 位十六进制字符。若不一致，请停止安装。校验值只能确认文件与清单相符，不能代替开发者签名或公证。

需要回退时，从[全部版本](https://github.com/luvio-arlan/claude-shield/releases)选择上一个稳定版，按同样的步骤校验。保存工作并退出应用，重新安装后检查主程序、Aegis 和闸门版本及放行状态。

## 本地验证

在 Apple Silicon Mac 上安装[固定 Rust 工具链](../rust-toolchain.toml) 和 Xcode Command Line Tools。

```bash
./scripts/shield.sh hooks           # 首次检出时启用 Git 钩子
python3 scripts/sync-version.py --check
./scripts/shield.sh lint            # 静态检查
./scripts/shield.sh test            # 完整检查
./scripts/shield.sh build           # 含完整检查、性能预算和打包
```

核心测试需要绑定回环端口并读取 `kern.bootsessionuuid`。遇到权限错误时先检查这两项，再重跑完整检查。

`./scripts/shield.sh clean` 会删除本地构建产物（包括 `dist/` 安装包）和工具缓存。需要留存的安装包请先移出构建目录。

切换回归使用本机模拟端口。200 次推送采样从闸门变更计时到本机套接字读回并解码。网络探测、磁盘持久化和屏幕绘制另计。安装包体积上限见 [perf/budget.json](../perf/budget.json)。

在 macOS 上运行 `./scripts/shield.sh dev` 会替换本机应用、同步命令行并重启闸门。重载前保存工作，重载后核对主程序、Aegis 和核心版本，确认保护状态。不要在生产线路上做切换压测。

## 正式发布

1. 在 macOS 上切到 `main`，确认工作区干净，核对远程提交和标签，按 [CHANGELOG](../CHANGELOG.md) 现有格式写好本版说明并提交。
2. 运行 `./scripts/shield.sh release X.Y.Z`。脚本同步版本、补齐更新日志、并行运行 Rust 与 Swift 检查、提交版本并原子推送分支和带注释的标签。预演可加 `--dry-run`，会在工作区留下版本改动。
3. [跟踪发布任务](https://github.com/luvio-arlan/claude-shield/actions/workflows/release.yml)。macOS 15（Xcode 26.3）打包和冒烟测试通过后才创建草稿。DMG、ZIP 和 `SHA256SUMS.txt` 均上传成功且版本高于当前正式版时才发布。

若构建机排队超时，确认原任务已结束、标签尚未正式发布，再执行 `gh workflow run release.yml --ref main -f release_tag=vX.Y.Z -f macos_image=macos-latest`。若仍因容量不足超时，可将 `macos_image` 改为 `xcode-27`。所有镜像均核对 arm64 架构，沿用原标签和全部检查。

分别确认 [CI](https://github.com/luvio-arlan/claude-shield/actions/workflows/ci.yml) 和发布任务成功。用 `gh release view` 核对最新正式版。下载两个包和同版清单，运行 `shasum -a 256 -c SHA256SUMS.txt`。解压后按[工作流](../.github/workflows/release.yml)复核应用签名、Aegis 和核心版本。

临时故障可重跑失败任务。需要改代码时保留原标签，发布新补丁版。正式版出现回归时，将上一稳定版恢复为 Latest，标记问题版本为预发布，补充回归测试并还原问题提交。

## 签名与公证

未配置签名时使用临时签名。配置后若签名或公证失败应停止发布。

| 用途 | GitHub 配置 | 本机入口 |
|---|---|---|
| macOS Developer ID | `APPLE_DEV_CERT_B64`、`APPLE_DEV_CERT_PASS`、`APPLE_SIGN_IDENTITY` | `SHIELD_SIGN_IDENTITY` |
| macOS 公证 | `APPLE_NOTARY_KEY_B64`、`APPLE_NOTARY_KEY_ID`、`APPLE_NOTARY_ISSUER_ID` | `SHIELD_NOTARY_PROFILE` |
