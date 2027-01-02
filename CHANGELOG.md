# Changelog

历史版本的说明和安装包见 [GitHub Releases](https://github.com/luvio-arlan/claude-shield/releases)。

## [v13.2.3] - 2027-01-02

- **缩短启动核验等待** 在 Clearpath 等启用系统隧道的代理环境中，启动检查会提前建立加密 DNS 连接。网页与 API 仍按顺序独立核验，每次重新查询地址、确认出口。
- **减少桌面版重复检测** 完成核验记录的写入或撤销后再通知桌面端。若缺少有效记录，启动时仍会重新核验。
- **核对隧道变化** 同一次核验仅在隧道、接口编号和源地址一致时复用加密 DNS 连接。发现变化后停止使用本次结果，保留拦截。

### 如何升级

在「防护概览」中检查更新，保存工作后点「立即更新」。如果只看到「前往下载」，请按[下载核验说明](https://github.com/luvio-arlan/claude-shield/blob/v13.2.3/README.md#下载核验)手动安装。无需重置配置。

支持 Apple Silicon Mac。主程序要求 macOS 13 及以上，Aegis 要求 macOS 14 及以上。本版使用独立更新签名，尚无 Apple Developer ID 签名和公证。
