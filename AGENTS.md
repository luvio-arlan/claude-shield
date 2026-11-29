# Claude Shield — Repository Guide for AI Agents

## 1. Architecture Map

- `core/src/` — Native Rust engine (`claude_shield_core` staticlib + `claude-shield-core` CLI), every module `<= 800` lines:
  - Runtime: `lib.rs`, `main.rs` (CLI), `ffi.rs` (C ABI, mirrored 1:1 in `app/Sources/ClaudeShieldCore.h`), `config.rs`, `worker.rs`.
  - Network truth: `probe.rs`, `probe_pool.rs`, `latency.rs`, `purity.rs`, `purity_intel.rs`, `purity_score.rs`, `detect.rs`.
  - Fail-closed path: `proxy_gate.rs` (0ms local gate daemon), `gate_ipc.rs`, `gate_policy.rs`, `pf_guard.rs` (opt-in kernel anchor).
  - Defense audit: `guard.rs`, `proc_audit.rs`, `app_vault.rs`, `patrol.rs`, `setup.rs`, `uninstall.rs`.
  - **Aegis contract**: `aegis.rs` (identity, fail-closed network, OAuth handoff, URL inbox), `aegis_install.rs` (bundle sync, verified pid, full removal), `autopilot.rs` (everything protective that happens without a switch).
- `app/Sources/` — Claude Shield: macOS 13+ SwiftUI + AppKit menu bar radar & Studio Console, single process (static `libclaude_shield_core.a`):
  - `ClaudeShieldCore.h`, `Models.swift`, `CoreWorkerClient.swift`, `RustCoreBridge.swift`, `KernelWatchers.swift`, `Updater.swift`, `ShieldViewModel.swift`, `ShieldViewModelActions.swift`, `ThemeAndComponents.swift`, `DesignSystem.swift`, `ShieldPalette.swift`, `AegisEmblem.swift`, `PopoverView.swift`, `PopoverSections.swift`, `LaunchGuardView.swift`, `DashboardState.swift`, `DashboardView.swift`, `Dashboard*Section.swift`, `AppDelegate.swift`, `main.swift`.
  - `ShieldPalette.swift` + `AegisEmblem.swift` are **shared verbatim with Aegis** — keep them SwiftUI-only.
- `browser/Sources/` — **Aegis**: macOS 14+ native WebKit browser (`Aegis.app`, bundle id `com.local.claude.shield.aegis`), shipped inside `Claude Shield.app/Contents/Helpers/` and synced to `/Applications` by the autopilot:
  - `main.swift`, `AegisAppDelegate.swift`, `AegisMenu.swift`, `AegisCore.swift` (FFI + DTO subsets), `AegisEngine.swift` (identity pins), `AegisGuard.swift` (verify-before-load state machine), `AegisTab.swift`, `AegisTabDelegates.swift`, `AegisWindowModel.swift`, `AegisWindowController.swift`, `AegisBrowserView.swift`, `AegisToolbarView.swift`, `AegisStartPage.swift`, `AegisSmokeTest.swift`.
- `scripts/toolchain.sh` — **single source** of swiftc flags, frameworks, min OS and Info.plist templates for both apps (sourced by `build-release.sh`, `install.sh`, `check.sh`, `dev-reload.sh`; never hardcode `-framework`/`swiftc` elsewhere).
- `scripts/check.sh` — **single** quality gate (local + `.github/workflows/ci.yml`). `scripts/garden-guard.py` — deterministic L2/L3 guardrails. `scripts/aegis-icon.swift` — renders `assets/aegis-icon.png` from code.

## 2. Verification Gate (Mandatory Before Finishing)

```bash
./scripts/check.sh
```

Never bypass or weaken `scripts/check.sh` or `scripts/garden-guard.py`. When fixing a recurring bug, encode a deterministic check in `scripts/garden-guard.py` instead of adding prose here. The Rust suite binds `127.0.0.1:0` (gate tests): sandboxed agents need local port binding allowed. Tests must stay hermetic — configs rooted outside the real `$HOME` never touch `/Applications` or real defaults (`aegis_install::is_real_home`).

End-to-end proof for anything that touches Aegis (needs network + WindowServer, so it is not in CI):

```bash
./scripts/dev-reload.sh
"/Applications/Aegis.app/Contents/MacOS/Aegis" --smoke-test https://claude.ai/cdn-cgi/trace
"/Applications/Aegis.app/Contents/MacOS/Aegis" --smoke-test https://claude.ai/login --smoke-settle 25
```

The JSON line must show the whitelisted `ip=`, the target timezone in BOTH `tz` and `worker.tz`, `locale`/`lang` = `en-US`, `webrtc:false` and a stock Safari UA.

## 3. Product Principles (Non-Negotiable)

1. **One browser, one identity, one switch.** Aegis is the only browser engine (system WebKit). No engine tiers, no fingerprint seeds, no "refresh fingerprint": a stable identity is the safe identity. The only user switch is "Claude 登录自动在 Aegis 中打开" (default on; off = copy link only).
2. **Protection is automatic.** The 0ms gate is on by default (`gate_enabled` missing ⇒ true), started/kept alive by `autopilot::ensure_protection` on launch, wake and before every launch. Never add start/pause/open buttons for the gate; cuts (sleep/drift) and verified reopen are decided by code.
3. **Plain language in the UI.** Describe outcomes ("独立身份 / 固定身份 / 断线保护 / 防泄露"), not mechanisms. Jargon (`Tier`, `内核护盾`, `指纹种子`, `CDP`, …) is banned from `Dashboard*`/`Popover*` by garden-guard. Advanced, admin-password features (pf anchor) live only under Settings → 高级.
4. **Fail closed.** Unknown/unverified ⇒ no traffic. Aegis loads nothing until `AegisGuard` verified proxy + TUN + Claude-edge exit IPs; a verified mismatch trips the gate for every client.

## 4. Aegis Engine Invariants (evidence-based; enforced by garden-guard)

- **Timezone**: `_WKProcessPoolConfiguration.timeZoneOverride` via guarded `-[WKProcessPool _initWithConfiguration:]` → applies to pages, iframes and Web Workers. Proven: `__XPC_TZ`/`TZ` env and `CFFIXED_USER_HOME` do NOT reach WebKit's web process; JS `Date`/`Intl` shims are forbidden (detectable, leak through workers).
- **Language**: `AegisIdentityPin.pinLanguage()` (`AppleLanguages=[en-US]`) runs in `main.swift` before `NSApplication` → `navigator.language`, `Intl` default locale and `Date()` strings are `en-US`; `Accept-Language: en-US,en;q=0.9`.
- **Network**: `WKWebsiteDataStore(forIdentifier:)` + `proxyConfigurations = [HTTP CONNECT 127.0.0.1:<gate>]`, `allowFailover = false` (gate down ⇒ page fails, never direct).
- **WebRTC**: `peerConnectionEnabled = false` at the engine (user-script fallback only if the SPI disappears).
- **Identity isolation**: own bundle id + persistent store; Info.plist declares **no URL types** (never a default-browser candidate, so links from other apps can't enter the Claude identity). Why not a second Chrome instance: it shares Chrome's app identity (Dock/LaunchServices route links into it) and needs argv hacks for locale.
- **URL handoff**: Rust writes 0600 files into `~/.config/claude-guard/aegis/inbox/` then `open -a Aegis.app`; Aegis drains on launch/activation/kqueue. No Apple Events, no URL schemes.
- **Claude Desktop locale**: Electron/Chromium reads Cocoa `AppleLanguages`/`AppleLocale`, not `--lang` (proven with a probe on Electron 45 / zh-Hans Mac: `--lang=en-US` still leaked `navigator.languages=["en-US","zh-Hans-CN"]`, `window.desktopPreferredLanguages`, `getSystemLocale()=zh-CN`). `core/src/desktop_locale.rs` pins `en-US`/`en_US` in `com.anthropic.claudefordesktop` only (setup, autopilot, before every launch); pristine values live in `backup/meta.json` and uninstall restores them. Never `-AppleLanguages (en-US)` on argv (Chromium treats it as a URL) and never touch the global domain.
- **SwiftUI**: never use the `@State` macro (plain `swiftc` can't load the SwiftUI macro plugin) — use `LocalState` (app) / `AegisLocal` (browser).

## 5. UI Design Tokens & Lifecycle Contract

- **Aesthetic**: Ivory Porcelain & Brushed Titanium (`#F5F6F2` / `#ECEEE9` light, `#141619` / `#191C20` dark; Machined Space Titanium / Luminous Ivory Titanium CTAs; `#119665` / `#38D59A` Apple Jade Emerald = "protected"; tokens in `app/Sources/ShieldPalette.swift`). Colour carries meaning only (jade protected · amber attention · red danger).
- **Components**: cards, switches, status lines and buttons come from `app/Sources/DesignSystem.swift` (`ShieldCard`, `ShieldSwitch`, `ShieldStatusLine`, `ShieldPrimaryButton`, `ShieldSecondaryButton`, `ShieldFeatureTile`); one primary action per card.
- **Console Grid**: Window `980 × 752` (min `820 × 580`), sidebar `232pt`, H1 (`y: 34..78`, height `44pt`), H2 (`y: 94`), unified `14pt` gutter / `18pt` rhythm, concentric radii (`18 / 16 / 13 / 12 / 10 / 9`).
- **Aegis chrome**: tabs live in a 40pt titlebar strip (empty `.unifiedCompact` toolbar centres the traffic lights at y 13–27), 46pt toolbar, jade shield pill = identity panel.
- **Lifecycle**: `--radar-only` starts `.accessory` (`<5ms` cached render); opening Console switches to `.regular` (Dock minimize/reopen); closing returns to `.accessory`. Aegis is a regular app that stays alive with no windows and launches the radar if it is not running.

## 6. Local Install & Live Reload

```bash
./scripts/dev-reload.sh
```

Builds the Rust core, Claude Shield and the embedded Aegis with `scripts/toolchain.sh`, ad-hoc signs, syncs `~/.local/bin/claude-shield-core` and `/Applications/Aegis.app`, then relaunches the radar (`--radar-only`).
