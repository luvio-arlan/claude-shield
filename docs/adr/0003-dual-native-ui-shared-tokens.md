# ADR 0003：macOS 原生 SwiftUI 与 Windows BoardUI 共用单一设计令牌源

- **状态**：已采纳（2026-12-13）
- **决策**：保留 macOS 原生 SwiftUI + WebKit（Aegis）与 Windows Tauri/React/BoardUI + WebView2（Aegis）双原生架构，提取共享设计令牌真源 `design/tokens.json` 并由机检守卫强制校验两端颜色、圆角、字号、间距与动效参数一致。
- **理由**：macOS 版依赖原生菜单栏液态玻璃、`NSPopover`、`WKWebsiteDataStore(forIdentifier:)` 与零 WebView 内存占用，重写为 Electron/WebView 会显著劣化体验与性能；单源令牌 + 机器对等守卫可同时保证视觉统一与平台原生质量。
- **后果**：两端组件均消费同一套语义令牌，平台差异收敛于适配层（macOS `AppKit`/`SwiftUI` 窗口封装，Windows `src/bridge/` 与 `src-tauri/`）。
