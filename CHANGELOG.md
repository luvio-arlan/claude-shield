# Changelog

历史版本的说明和安装包见 [GitHub Releases](https://github.com/luvio-arlan/claude-shield/releases)。

## [v13.2.2] - 2027-01-02

- **减轻 Clearpath 联动负担** 检查当前节点时跳过无关数据，减少重复扫描系统端口。多个连接同时到达时可共用随后发起的线路核验。
- **延迟显示更准确** 菜单栏和自动切换不再使用过期或未经核验的 API 延迟。诊断摘要会区分通道不可达、待核验和出口不符。
- **更快筛选防护记录** 切换时间范围或事件类型时复用按天分组的记录。统计用量时跳过无关内容，减少读取长记录的开销。
- **Aegis 恢复多标签页更流畅** 批量恢复后台标签，选中时再加载网页。自动保存时在后台筛选可恢复的网址，继续排除隐私窗口。

### 如何升级

在「防护概览」中检查更新，保存工作后点「立即更新」。如果只看到「前往下载」，请按[下载核验说明](https://github.com/luvio-arlan/claude-shield/blob/v13.2.2/README.md#下载核验)手动安装。无需重置配置。

支持 Apple Silicon Mac。主程序要求 macOS 13 及以上，Aegis 要求 macOS 14 及以上。本版使用独立更新签名，尚无 Apple Developer ID 签名和公证。
