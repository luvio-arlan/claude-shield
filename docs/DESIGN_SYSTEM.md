# 界面与交互规范

[design/tokens.json](../design/tokens.json) 统一定义设计令牌。CI 校验 macOS 的 `app/Sources/Design/` 和 Windows 的 `windows/app/src/styles/tokens.css`。

## 实时状态

- 绿色仅用于闸门在线且已放行、网络稳定、出口和进程均通过检查的状态。警告用琥珀色，危险用红色，核验和信息用钛色。选中导航使用 `claudeSpark`，次要文字用中性色。
- 菜单栏、托盘、弹窗与控制台采用同一状态判断。实时断流优先显示，后台检测可以合并。按守护进程及状态序号丢弃旧回复，重启后接受新进程的序号。
- 手动核验进行时展示进度并防止重复提交。缺失数据保留空白或「—」。休眠暂停不计为异常。静置时停止无用动画。

## 组件与可访问性

- 两端侧栏保留七个主入口。活动工作区与出口只在左下角展示一次。破坏性操作写明后果，文案使用简明中文。日常浏览器称为「你的默认浏览器」。
- 标题旁使用 `ShieldTitleBadge`，以 `HStack(alignment: .firstTextBaseline, spacing: 8)` 对齐首行基线。`ShieldChip` 用于独立标签和计数。动态状态显示圆点，静态标签设置 `dot: false`。
- macOS 按钮使用 `.shieldLiquidGlass(...)` 与 `ShieldLiquidPressStyle`。文字浮层、对话框和弹窗使用 `.regular`，以 `dialogCardSurface` 和 `hoverGlassWash` 保证高透明度下的对比度。
- 尊重减少动态效果和降低透明度偏好。必要时使用不透明、高对比度背景。

## 九景藏馆

`assets/guardian/scene-1.jpg` 至 `scene-9.jpg` 为 1024 × 640，左侧保留深色留白，画面内不嵌字。卡背只显示徽记、编号、题句与持有人。
