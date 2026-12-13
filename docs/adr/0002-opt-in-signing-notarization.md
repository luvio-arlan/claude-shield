# ADR 0002：macOS 公证与 Windows 代码签名保持 Opt-In Fail-Closed

- **状态**：已采纳（2026-12-13）
- **决策**：在统一的双端发版 CI 矩阵与 `scripts/build-release.sh` 中完整接入 Apple Developer ID 签名/公证（`notarytool submit --wait` → `stapler` → `spctl`）与 Windows Authenticode 钩子；当对应 Secrets 未配置时回退至 ad-hoc / 未签名构建 + SHA-256 校验，配置后即自动 fail-closed 强制公证。
- **理由**：实测本机钥匙串与 GitHub Secrets 均无 Apple Developer ID 或 Authenticode 证书（本项目为 MIT 开源软件，历代 v1–v6 均为 ad-hoc + SHA-256 发布）。
- **后果**：v7.0.0 可完成双端自动化构建、冒烟测试、校验和核验与正式发布，接入证书后无需改代码即可开启全自动公证；最终报告将如实披露签名状态。
