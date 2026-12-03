# Claude Shield 桌面设计规范（BoardUI）

> 适用于 macOS 菜单栏雷达、配置向导、控制台与 Aegis。唯一实现：`app/Sources/ShieldPalette.swift`（色彩 / 字号 / 圆角 / 动效）、`ShieldPrimitives.swift`（卡片、徽标、开关）、`ShieldButtons.swift`（按钮与液态玻璃）。三者原样编译进 Aegis（`scripts/toolchain.sh` 的 `AEGIS_SHARED_SOURCES`）。机械约束由 `scripts/garden_guard/ux_release_rules.py` 守护。

## 1. 基础令牌

| 类别 | 令牌 | 取值 / 用途 |
|---|---|---|
| 圆角 | `ShieldRadius` | sheet 22 · card 18 · subcard 14 · control 10 · small 8 |
| 字号 | `ShieldType` | 标题 title1–3（24/20/17 圆体）· 正文 bodyMedium 14 · 次级 body2 13 · 说明 caption 12；控制台最小 12pt，菜单栏弹窗最小 11pt |
| 语义色 | `ShieldTone` → `palette.color(for:)` | good 安全绿 · warn 琥珀 · danger 红 · info 钛灰蓝 · neutral 次级文字 |
| 动效 | `ShieldMotion` / `ShieldGlass` | 悬停 0.15s · 开关 0.20s · 弹层 0.28s `modalEase`；玻璃按压 `interactiveSpring(0.26, 0.72)` |

所有动画必须尊重「减弱动态效果」（`accessibilityReduceMotion`），玻璃材质必须尊重「降低透明度」（`accessibilityReduceTransparency`）。不做常驻循环动画，空闲时零 CPU。

## 2. 状态徽标（标题旁的小标签）

用 `ShieldTitleBadge`，不要用 `ShieldChip`：

- 尺寸：高 20pt 胶囊，左 7 / 右 8 内边距，12pt semibold，5pt 状态圆点；底色为语义色 9%（深色 16%），描边 18%（深色 26%）。
- 位置：紧跟标题，`HStack(alignment: .firstTextBaseline, spacing: 8)`，与标题文字基线对齐，不与标题抢视觉重量。
- 圆点：表示实时状态（已生效 / 待授权 / 已暂停）时保留；静态说明（推荐开启 / 按需可选 / 主身份空间）用 `dot: false`。
- 文案：2–4 个字的结果词，不写术语和缩写。
- `ShieldChip`（25pt）只用于独立的标签行、计数和倒计时，不放在标题旁边。

## 3. 液态玻璃按钮

| 按钮 | 玻璃 | 何时用 |
|---|---|---|
| `ShieldPrimaryButton` | 有色玻璃（`palette.primaryCTATint` 墨色本体 + 顶部高光 + 跟随指针的光斑 + 渐变边缘） | 每个区域最多一个主操作 |
| `ShieldSecondaryButton` | 透明玻璃：macOS 26+ 为系统原生 `glassEffect(.regular.interactive())`，更早系统用分层还原 | 次要操作；`tone: .good/.warn/.danger` 会叠加语义色 |
| `ShieldGhostButton` | 不用玻璃 | 低强调或破坏性操作 |

规则：

1. 统一通过 `.shieldLiquidGlass(tint:hovered:enabled:palette:)` 绘制，按压用 `ShieldLiquidPressStyle`（0.972 弹性回弹 + 轻微提亮，不做透明度渐隐）。
2. 有色玻璃一律用分层还原，不用系统 `Glass.regular.tint(...)`：系统有色玻璃在非活动窗口里会把深色墨色洗成灰色，白色文字看不清。
3. 指针光斑只在悬停时出现，用 `onContinuousHover` 驱动，离开后柔和淡出；不加常驻动画。
4. 不可用状态整体降到 45% 不透明度，不再响应悬停阴影。

## 4. 文案

- 简体中文商用口吻，不写术语、缩写或感叹号前缀。
- 提到用户日常使用的浏览器时，统一写「你的默认浏览器」，不写解析出来的应用名（如 Google Chrome）。Claude Shield 接管系统链接后，解析出的名字会过时甚至出错。
- 更新流程向用户说「核对安装包完整性」，不把 SHA-256 摘要叫作「签名」；代码签名失败单独说明。

## 5. 自查清单

- 新标题旁的状态是否用了 `ShieldTitleBadge` 并按基线对齐？
- 主操作是否只有一个、是否用了液态玻璃？
- 浅色 / 深色、活动 / 非活动窗口下按钮文字是否都清晰？
- 打开「减弱动态效果」「降低透明度」后是否仍然可用？
