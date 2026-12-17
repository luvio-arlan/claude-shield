# Design Spec (BoardUI)

> Tokens SSOT: [`design/tokens.json`](../design/tokens.json) (1:1 CI-checked across `app/Sources/Design/` and `windows/app/src/styles/tokens.css`).

## Visual & Interaction Judgment
- **Semantics**: green = verified healthy only; amber = warning; red = danger; clay (`claudeSpark`) = active nav; titanium = checking/info; neutral = secondary text. Never run idle animations (0% idle CPU).
- **Accessibility**: honor `accessibilityReduceMotion` and `accessibilityReduceTransparency` (opaque high-contrast fallback).
- **Status Badges**: use `ShieldTitleBadge` beside titles via `HStack(alignment: .firstTextBaseline, spacing: 8)`; reserve `ShieldChip` for standalone tag rows/counts. Live states show dot; static labels set `dot: false`.
- **Liquid Glass**: buttons use `.shieldLiquidGlass(...)` + `ShieldLiquidPressStyle` (never `Glass.regular.tint(...)`, which washes dark ink in inactive windows). Text-bearing overlays/dialogs/HUDs/popovers must stay frosted `.regular` (never `.clear`) with `dialogCardSurface` / `hoverGlassWash` contrast floors at 88%–100% transparency.
- **Navigation & Surfaces**: 7 primary sidebar items across both platforms; active space & exit shown once in bottom-left; destructive actions state consequences clearly.
- **Copy**: plain commercial Simplified Chinese; no jargon, acronyms, or exclamation prefixes; refer to the daily browser as 「你的默认浏览器」. Missing metrics stay blank or 「—」; sleep pauses never count as incidents.
- **Gallery Artwork**: `assets/guardian/scene-1.jpg`..`scene-9.jpg` (1024×640), dark left margin with no embedded text; card backs show crest/serial/poem/owner only (no score or timestamp).
