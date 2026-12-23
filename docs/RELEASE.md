# 构建、发布与回滚

版本以 [VERSION](../VERSION) 为准。用 `python3 scripts/sync-version.py --check` 核对各端清单。移动端保持冻结，仅同步版本号。

## 本地验证

- 两端均需 Node.js 22+ 和 [package.json](../windows/app/package.json) 指定的 pnpm。macOS 另需[固定 Rust 工具链](../rust-toolchain.toml) 和 Xcode Command Line Tools。
- Windows x64 使用 Rust MSVC、Visual Studio C++ Build Tools 和 NSIS 3。运行 `./scripts/check.ps1` 和 `./windows/installer/build-release.ps1`。安装及便携版需要 WebView2，静默安装缺失组件时返回 2，便携版不含 WFP 服务。

```bash
pnpm --dir windows/app install --frozen-lockfile
./scripts/shield.sh lint            # 仅静态检查
./scripts/shield.sh test
./scripts/shield.sh build
```

若 macOS 输出 `[Win-UI] SKIPPED`，请补装上面的依赖并重跑。macOS 上的 Windows 组件测试只覆盖宿主机可执行的代码，MSVC 编译、WFP 服务和安装流程仍需在 Windows 验证。
核心测试需要绑定回环端口，并在 macOS 读取 `kern.bootsessionuuid`。遇到 `Operation not permitted` 时，先确认运行环境允许这两项操作，再重跑完整检查。可单独运行以下命令定位日志或前端体积问题。

```bash
cargo test --manifest-path core/Cargo.toml --lib -- shield_events gate_audit
pnpm --dir windows/app run build && python3 scripts/check-perf-budget.py --assets --frontend
```

`./scripts/shield.sh clean` 会删除本地构建产物（包括 `dist/` 安装包）、Tauri 生成文件和前端测试覆盖率报告，保留 `.claude/`、前端依赖和 pnpm 存储目录。需要留存的安装包请先移出构建目录。

切换回归使用本机模拟端口。macOS 的 200 次推送采样从闸门变更计时到本机套接字读回并解码，单独评估该路径。网络探测、磁盘持久化和屏幕绘制另计。前端启动体积统计 HTML 入口与预加载的 JS，不含后续按需加载的页面。体积上限见 [perf/budget.json](../perf/budget.json)。

在 macOS 上运行 `./scripts/shield.sh dev` 会替换本机应用、同步命令行并重启闸门。重载前保存工作，重载后核对主程序、Aegis 和核心版本，确认保护状态。不要在生产线路上做切换压测。

## 正式发布

1. 在 macOS 上切到 `main`，确认工作区干净，核对远程提交和标签，按 [CHANGELOG](../CHANGELOG.md) 现有格式写好本版说明并提交。
2. 运行 `./scripts/shield.sh release X.Y.Z`。脚本同步版本、补齐更新日志、运行检查、提交版本并推送分支和带注释的标签。预演可加 `--dry-run`，会在工作区留下版本改动。
3. [跟踪发布任务](https://github.com/luvio-arlan/claude-shield/actions/workflows/release.yml)。双端打包和冒烟测试通过，且四个安装文件和两份摘要齐备后，草稿才会发布为最新正式版。

若默认 macOS 构建机反复排队超时，在确认原任务已结束且版本仍为草稿后，使用 `gh workflow run release.yml --ref main -f release_tag=vX.Y.Z -f macos_image=macos-15`。备用环境使用 Apple Silicon 和 Xcode 26.3，按原标签重新构建并检查两端产物。

## 签名与公证

未配置签名时，macOS 使用临时签名，Windows 产物未签名。配置后若签名或公证失败应停止发布。SHA-256 只校验文件与摘要的一致性。

| 用途 | GitHub 配置 | 本机入口 |
|---|---|---|
| macOS Developer ID | `APPLE_DEV_CERT_B64`、`APPLE_DEV_CERT_PASS`、`APPLE_SIGN_IDENTITY` | `SHIELD_SIGN_IDENTITY` |
| macOS 公证 | `APPLE_NOTARY_KEY_B64`、`APPLE_NOTARY_KEY_ID`、`APPLE_NOTARY_ISSUER_ID` | `SHIELD_NOTARY_PROFILE` |
| Windows 签名 | `WINDOWS_SIGN_THUMBPRINT`、可选 `WINDOWS_SIGN_TIMESTAMP_URL`，或 `WINDOWS_AZURE_SIGN_METADATA` 与 `WINDOWS_AZURE_SIGN_DLIB` | 同左 |

## 核验与回滚

以下命令从当前检出的版本下载完整发布包。单独下载时选用同版同平台的 SHA-256 清单。

```bash
tag="v$(cat VERSION)"
out="$(mktemp -d)"
gh release download "$tag" -D "$out"
(cd "$out" && shasum -a 256 -c SHA256SUMS.txt && shasum -a 256 -c SHA256SUMS-Windows.txt)
```

草稿构建遇到临时故障可重跑失败任务。若需修改代码，保留原标签并发布新补丁版本。正式版出现回归时，将上一稳定版恢复为 Latest，标记问题版本为预发布，补充回归测试并还原有问题的提交。已安装设备可校验后重装上一稳定版。
