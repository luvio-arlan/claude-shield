# 界面与交互规范

[design/tokens.json](../design/tokens.json) 是设计令牌来源，CI 校验 `app/Sources/Design/`。

## 实时状态

- 清爽版用绿色区分「防护就绪」与运行时的「防护中」，仅标红未保护的应用。检测、核验、重连和复测时盾牌显示蓝点。选中导航使用 `claudeSpark`，次要文字用中性色。
- 菜单栏、弹窗与控制台采用同一状态判断。实时断流优先显示，后台检测可合并。按守护进程及状态序号丢弃旧回复，重启后接受新序号。
- 断流立即更新标题与徽标，恢复正常时可用短过渡。观测地址标为「观测」。手动核验时显示进度并防止重复提交，缺失数据用「—」。休眠暂停不计为异常。
- 弹窗默认清爽版，从「…」切到标准版，底部切回。按出口显示城市，缺图保留地名。控制台背景按空间时区显示。

## 组件与可访问性

- 侧栏保留七个主入口，左下角展示当前身份空间。「防护概览」展示期望出口和观测结果。破坏性操作写明后果，日常浏览器称为「你的默认浏览器」。
- 「防护项目」由 `ProtectionReadiness` 统一计算九项状态，与「N/9 项已启用」和启动校验同源；未就绪项写明影响与操作，可自动完成的汇总为「一键补强」。
- 标题与 `ShieldTitleBadge` 对齐首行基线（SwiftUI 用 `.firstTextBaseline`）。`ShieldChip` 用于独立标签和计数。动态状态显示圆点，静态标签设置 `dot: false`。
- macOS 按钮使用 `.shieldLiquidGlass(...)` 与 `ShieldLiquidPressStyle`。文字浮层、对话框和弹窗使用 `.regular`，以 `dialogCardSurface` 和 `hoverGlassWash` 保证高透明度下的对比度。
- 尊重减少动态效果和降低透明度偏好。必要时使用不透明、高对比度背景。

## 九景藏馆

`assets/guardian/scene-1.jpg` 至 `scene-9.jpg` 为 1024 × 640，左侧保留深色留白，画面内不嵌字。卡背只显示徽记、编号、题句与持有人。

藏馆根据最近 30 天的本地记录解锁卡面。声音可在设置中关闭。截图为演示数据，原画由 AI 辅助创作。

<picture><source media="(prefers-color-scheme: dark)" srcset="./images/gallery-dark.jpg"><img src="./images/gallery.jpg" alt="九景藏馆，展示雪夜明灯、三卷九景与守护里程碑"></picture>

[查看九张卡面原图](../assets/guardian/) · [返回使用指南](../README.md)
