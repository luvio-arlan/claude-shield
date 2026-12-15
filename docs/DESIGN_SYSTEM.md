# Claude Shield 桌面设计规范（BoardUI）

> 适用于 macOS 菜单栏雷达、配置向导、控制台与 Aegis，并与 Windows BoardUI（`windows/app/src/styles/tokens.css`）共享单一设计令牌源 [`design/tokens.json`](../design/tokens.json)。macOS 唯一实现位于 `app/Sources/Design/`（`ShieldPalette.swift`、`AegisEmblem.swift`、`ShieldPrimitives.swift`、`ShieldButtons.swift`，原样编译进 Aegis，`scripts/toolchain.sh`）。两端对齐由 `scripts/garden_guard/visual_rules.py`（`DESIGN_TOKEN_PARITY`）、`ux_release_rules.py` 与 `windows_rules.py` 机械守护。

## 1. 基础令牌

| 类别 | 令牌 | 取值 / 用途 |
|---|---|---|
| 圆角 | `ShieldRadius` | sheet 22 · card 18 · subcard 14 · control 10 · small 8 |
| 字号 | `ShieldType` | 标题 24/20/17 圆体 · 正文 14 · 次级 13 · 说明 12；控制台最小 12pt，菜单栏最小 11pt |
| 语义色 | `ShieldTone` | good 安全绿 · warn 琥珀 · danger 红 · info 钛灰蓝 · neutral 次级文字 |
| 动效 | `ShieldMotion` / `ShieldGlassAppearance` | 悬停 0.15s · 开关 0.20s · 弹层 0.28s；玻璃按压 `interactiveSpring(0.26, 0.72)` |

动画尊重「减弱动态效果」（`accessibilityReduceMotion`），玻璃尊重「降低透明度」（`accessibilityReduceTransparency`）；不做常驻动画，空闲零 CPU。

## 2. 状态徽标

- 标题旁用 `ShieldTitleBadge`，不用 `ShieldChip`；`HStack(alignment: .firstTextBaseline, spacing: 8)` 与标题基线对齐。
- 高 20pt 胶囊，12pt semibold，5pt 状态圆点；底色语义色 9%（深色 16%），描边 18%（深色 26%）。
- 实时状态保留圆点；静态说明用 `dot: false`。文案 2–4 个字的结果词，不写术语和缩写。

## 3. 液态玻璃按钮

- `ShieldPrimaryButton`：有色玻璃（墨色本体 + 顶部高光 + 指针光斑 + 渐变边缘），每区最多一个主操作。
- `ShieldSecondaryButton`：透明玻璃（macOS 26+ 原生 `glassEffect(.regular.interactive())`，更早分层还原），`tone:` 叠加语义色。
统一经 `.shieldLiquidGlass(tint:hovered:enabled:palette:)` 绘制，按压用 `ShieldLiquidPressStyle`（0.972 回弹 + 提亮）。有色玻璃必须分层还原，禁用系统 `Glass.regular.tint(...)`（非活动窗口会洗灰墨色）。指针光斑仅悬停出现；不可用态降到 45% 不透明度。简体中文商用口吻，不写术语、缩写或感叹号前缀；提到日常浏览器统一写「你的默认浏览器」。`ShieldGhostButton` 不用玻璃，用于低强调或破坏性操作。

## 4. 全局液态玻璃与通透度

- 统一由 `ShieldGlassAppearance.shared`（持久化 `0%–100%`，默认 `65%`「标准玻璃」，提供「经典瓷白 / 柔雾磨砂 / 标准玻璃 / 极致通透」四档预设）驱动 `ShieldPalette(isDark:glassTransparency:)`。
- 菜单栏雷达弹窗、右键菜单（macOS 26+ 原生 `NSPopover` 液态玻璃）、悬浮预览卡、调节建议与拦截对话框（`NSGlassEffectView`）、空间切换 HUD 与控制台窗口均同步响应通透度调节；系统「降低透明度」开启时自动回退至纯色高对比度。
- 文字可读性底线：所有承载文字的浮层、对话框、HUD、悬浮卡与侧边栏始终使用 `.regular` 光学磨砂液态玻璃（禁用无模糊的 `.clear` 风格），并为浮层底色（`dialogGlassWash` / `hoverGlassWash` / `popoverGlassWash`）、浮层内卡片（`dialogCardSurface`）及次级文字墨色保留最低对比度底线，即使在 88%–100% 极致通透下也绝不透字。

## 5. 控制台、防护看板与九景藏馆
- 侧栏宽 224，导航行高 42，两端统一七项一级入口（防护概览、身份空间、隔离浏览器 | 网络体检、防护记录、九景藏馆、系统设置）。品牌和页标题居中对齐，首个导航项与正文同起点。选中项用陶红标记，检测中用灰蓝，绿色只表达已核实的正常状态。切页回到顶部。当前空间和出口地址在左下角只显示一次。操作用动词，删除、重置和权限风险保留明确说明。
- 「防护记录」专注商业化数字看板：顶部指挥条显示实时闸门、累计守护天数、时段切换与迷你「九景藏馆」入口；主体按 4 联 Sparkline KPI 卡 → 全宽多序列平滑面积曲线（带十字准星） → 断流成因环形图与 30 天/24h 节律热力矩阵 → 自动复原效能与出口纯净度走势 → 可联动过滤的事件明细依次排布。所有维度严格源自本机真实记录，缺少恢复或巡检样本时诚实留白或显示「—」，睡眠暂停绝不计入防护与复原均值。
- 「九景藏馆」独占完整画布，顶部为恒定黑曜石聚光展台（动态双色环境光晕 + 底部柔光倒影 + 典藏鉴赏铭牌），下方为「人间 / 山水 / 云霄」三卷展架与守护里程碑墙。等级积分使用独立的近 30 天窗口。
- 九景共享原画位于 `assets/guardian/scene-1.jpg` 至 `scene-9.jpg`，每幅 1024 × 640。左侧留暗部，画中不嵌字。宋体四字题名，朱印用大写序号，题句两行各五字。缩略图的佩戴与锁定标记放在左上暗部，给右侧主体留出空间。
- 3D 身份卡支持单击 180° Y 轴立体翻面、悬停三层视差倾斜、拖拽自由旋转检视与立体倒角流光；卡背为双面流光典藏铭牌，仅保留模糊底色、编号、光声名、印章、诗句与持有者署名（正反卡面不展示积分与获得时间）。翻面与切卡分别操作，切卡后回到正面，按左右键浏览，离页时停止试听。九个声景在本机合成，静音和减少动态效果优先，空闲零 CPU。
- 更新素材或看板后运行 `./scripts/check.sh`，核对浅色、深色、窄窗、长空间名、未解锁和无数据状态。两端名称、积分、诗句、声音和图片由 `visual_rules.py` 与前端测试校验。
