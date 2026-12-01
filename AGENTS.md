# Claude Shield — Repository Guide for AI Agents

## 1. Architecture Map

- `core/src/` — Native Rust engine (`claude_shield_core` staticlib + `claude-shield-core` CLI), every module `<= 800` lines:
  - Runtime: `lib.rs`, `main.rs` (CLI), `ffi.rs` (`catch_unwind` panic-safe C ABI, mirrored 1:1 in `app/Sources/ClaudeShieldCore.h`), `config.rs`, `fs_atomic.rs` (0600 atomic writes + public-IP validator), `worker.rs`, `profiles.rs` (CSPRNG multi-identity spaces), `space_exit.rs`, `space_switch.rs`, `space_purify.rs` + `space_purify_scan.rs` + `space_purify_exec.rs` (空间净尘: weighted trace scoring, `SafePurifyTarget` symlink-safe jail, lossless CLI asset vault, WebKit UUID rotate-then-reclaim, post-wipe zero-fake audit).
  - Network truth & algorithms: `probe.rs`, `probe_pool.rs`, `latency.rs` (Hampel-MAD + CUSUM + RFC 3550 jitter + P95 + 24-pt sparkline), `purity.rs`, `purity_intel.rs` (streaming parallel pipeline + 15m SWR cache + 429 breaker + Symmetric Huber IRLS fusion), `purity_score.rs`, `dns_leak.rs` (hedged EDNS/ECS DNS-leak probe), `detect.rs`.
  - Fail-closed path: `proxy_gate.rs` (0ms local gate + TCP RST cut), `http_single.rs` (plain-HTTP one-request-per-connection bounding), `gate_policy.rs` (`GateMode` CAS control word + crash-atomic fail-closed persistence + host/telemetry policy), `gate_ipc.rs` (`Interactive` QoS LaunchAgent), `exit_lease.rs` (boot-bound 45s verified-exit lease → 0-spinner Aegis start; invalidated on drift/sleep/trip/profile switch), `pf_rules.rs` + `pf_guard.rs` (root-owned `/Library/PrivilegedHelperTools/com.local.claude.shield.pf`, IPv6/QUIC/WebRTC drop before `utun`, `pfctl -E/-X` refcount, boot LaunchDaemon preserving anchor, 1-click reset).
  - Protection timeline & honest scoring: `shield_events.rs` (local-only 防护记录, ring buffer + 5s batched flush, categories/counts only), `risk_level.rs` (the ONE exposure-risk scale S/A/B/C/F shared by Mac purity and phone check), `phone_check.rs` + `phone_check_verdict.rs` (one-time LAN QR page, CSPRNG token, ≤300s TTL, explainable score), `node_switch.rs` + `node_switch_exec.rs` + `node_reputation.rs` (same-country node failover, fail closed, rate limited), `mihomo_ctl.rs` (the ONLY mihomo transport: per-user Unix socket or loopback TCP, GET/PUT whitelist; used by the radar monitor and the node switcher), `pf_sign_verify.rs` (staged Developer ID check of the root pf helper).
  - Defense audit: `guard.rs`, `proc_audit.rs`, `app_vault.rs`, `patrol.rs`, `setup.rs` + `setup_scripts.rs` (native `claude` symlink preservation, wrapper & plist templates), `uninstall.rs`, `desktop_locale.rs`.
  - **Aegis contract**: `aegis.rs`, `aegis_install.rs` (cached streaming FNV-1a bundle verify), `autopilot.rs`.
- `app/Sources/` — Claude Shield: macOS 13+ SwiftUI + AppKit menu bar radar, 5-step Onboarding Wizard (with pre-setup Space Purify) & Studio Console, single process (static `libclaude_shield_core.a`):
  - Core & watchers: `ClaudeShieldCore.h`, `Models.swift`, `SpacePurifyModels.swift`, `CoreWorkerClient.swift`, `RustCoreBridge.swift`, `KernelWatchers.swift` (`VnodeWatcher`, `MihomoEventMonitor`, `SystemRouteWatcher`), `SystemURLRouter.swift`, `Updater.swift`, `ShieldViewModel.swift`, `ShieldViewModelActions.swift`, `ShieldNetworkState.swift`.
  - Design System (BoardUI-aligned native SwiftUI):
    - **Shared verbatim with Aegis (SwiftUI-only, macOS 13+)**: `ShieldPalette.swift` (`ShieldLocal`, `ShieldRadius`, `ShieldType`, `ShieldMotion`, `ShieldTonalPressStyle`, `ShieldBlurCondense`), `ShieldPrimitives.swift` (`ShieldTone`, `ShieldCard`, `ShieldChip`, `ShieldSwitch`, `ShieldSwitchRow`, `ShieldPrimaryButton`, `ShieldSecondaryButton`, `ShieldGhostButton`, `ShieldCloseButton`, `ShieldTextField`, `ShieldSegmentedControl`, `ShieldToastBanner`, `ShieldMeterBar`, `ShieldSkeleton`, `ShieldEmptyState`), `AegisEmblem.swift`.
    - **App-specific composites**: `DesignSystem.swift` (`ShieldLatencyAreaCard`, `ShieldBarListCard`, `ShieldPuritySkeleton`, `ShieldTimezonePicker`, `ShieldStepIndicator`, `ShieldAnnouncementBanner`, `ShieldFeatureTile`, `ShieldTaskProgressCard`), `ShieldSelectors.swift`, `ShieldSpaceSwitcher.swift`, `DeploymentCompletionView.swift`, `ThemeAndComponents.swift`.
  - v4.3 / v4.4 features: `ShieldEventsStore.swift` + `ShieldEventsAnalytics.swift` + `DashboardEventsSection.swift` + `DashboardEventsHero.swift` + `DashboardEventsWidgets.swift` + `ClawdGuardianCard.swift` + `ClawdGuardianArtwork.swift` + `ClawdGuardianArtworkScenes.swift` + `GuardianRankCatalog.swift` (三境九品) + `GuardianCardSheen.swift` (per-card light) + `GuardianPromotionSheet.swift` + `GuardianSerialStore.swift` (serial + 佩戴卡面) (防护记录看板 & 守护者通行证), `SpaceEditorSheet.swift` + `SpacePurifyState.swift` + `SpacePurifyVisuals.swift` + `SpacePurifySheet.swift` + `SpaceTransition.swift` + `SpaceLaunchers.swift` (身份空间工作台与空间净尘), `PhoneCheckSheet.swift` (扫码给手机体检), `RiskScaleViews.swift` (shared score ring + risk badge), `MihomoNodeSwitcher.swift` + `NodeSwitchViews.swift` (loopback-only mihomo executor).
  - Views: `PopoverView.swift`, `PopoverSections.swift`, `LaunchGuardView.swift` (wide 640pt mineral amber interception modal), `OnboardingWizardView.swift`, `PfRulesInspectorView.swift`, `PfRulesFormatter.swift`, `DashboardState.swift`, `DashboardView.swift`, `DashboardRadarSection.swift`, `DashboardBrowserSection.swift`, `DashboardProfilesSection.swift`, `DashboardPuritySection.swift`, `DashboardSettingsSection.swift`, `AppDelegate.swift`, `main.swift`.
- `browser/Sources/` — **Aegis**: macOS 14+ native WebKit browser (`Aegis.app`, bundle id `com.local.claude.shield.aegis`), shipped inside `Claude Shield.app/Contents/Helpers/` and synced to `/Applications`:
  - `main.swift`, `AegisAppDelegate.swift`, `AegisMenu.swift`, `AegisCore.swift`, `AegisEngine.swift` (identity pins + v7 O(1) `if-domain` C++ content blocker + standby pre-warm + SafeBrowsing disabled), `AegisGuard.swift` (fail-closed + 5s fast-path verified handshake), `AegisStore.swift` (100% local search engines, favorites, bookmarks, history), `AegisTab.swift` (lazy tab activation, idle hibernation, HTTPS-First), `AegisTabDelegates.swift` (downloads + Gatekeeper quarantine), `AegisDownloadsPopover.swift`, `AegisWindowModel.swift` (isolated address/find state), `AegisWindowController.swift` (per-profile session persistence), `AegisBrowserView.swift` (zero-flash mounted tab container), `AegisToolbarView.swift`, `AegisStartPage.swift`, `AegisPurge.swift` (headless `--purge-store` & startup WebKit reclamation), `AegisSmokeTest.swift`.
- `site/` — **claudeshield.cn** official website (static, self-contained, auto-deployed by `.github/workflows/deploy-site.yml` (rsync to the ECS)): `index.html` / `styles.css` / `app.js`, web-optimized `assets/`, `llms.txt`, and `film/` — the 70 s code-rendered WebGL2 launch film (`engine.js` renderer, `shots.js` storyboard, `score.js` WebAudio score, `guardian.js` = Guardian Pass painter shared with the site; MP4 export: `node scripts/render-film.mjs`). Keep download links, version and SHA-256 in sync with each release. **Production deploy** (Aliyun ECS, nginx + Let's Encrypt, ICP not yet filed): `./scripts/deploy-site.sh [--dry-run]`; server facts and rules (shared nginx — only touch `claudeshield.cn` files, SSH via `talent-ecs` key alias, never store passwords) are in `docs/DEPLOY-SITE.md`.
- `server/guardian-registry/` — Zero-dependency Python + SQLite WAL unique Guardian Pass serial registry (`registry.py`, `test_registry.py`, `guardian-registry.service`, `deploy-registry.sh`; strictly zero-PII: stores only local salted SHA-256 device digest + sequential `NO.0002+`, reserving `NO.0001` for founder).
- `scripts/toolchain.sh` — **single source** of swiftc flags, frameworks, min OS, shared sources (`AEGIS_SHARED_SOURCES`), and Info.plist templates for both apps. `scripts/stats.sh` — parallel live usage & download stats dashboard.
- `scripts/check.sh` — **single** quality gate (local + CI). `scripts/garden-guard.py` — deterministic L2/L3 guardrails (single entry; rules live in the `scripts/garden_guard/` package).

## 2. Verification Gate (Mandatory Before Finishing)

```bash
./scripts/check.sh
```

Never bypass or weaken `scripts/check.sh` or `scripts/garden-guard.py`. When fixing a recurring bug, encode a deterministic check in `scripts/garden-guard.py` instead of adding prose here. Tests must stay hermetic — configs rooted outside the real `$HOME` never touch `/Applications`, `/etc/pf.*`, `launchctl`, Dock, or real defaults (`aegis_install::is_real_home`).

End-to-end proof for Aegis changes (needs network + WindowServer):

```bash
./scripts/dev-reload.sh
"/Applications/Aegis.app/Contents/MacOS/Aegis" --smoke-test https://claude.ai/cdn-cgi/trace
"/Applications/Aegis.app/Contents/MacOS/Aegis" --smoke-test https://claude.ai/login --smoke-settle 25
```

## 3. Non-Negotiable Product & Architecture Contracts

Most mechanical invariants (file `<= 800` lines, DTO/FFI/version parity, root-owned `pf` helper, `Interactive` gate QoS, no direct port bypass, per-profile Aegis session, zero `!g`/`!d`/`!p`/`!b` UI, `>= 11pt` Popover / `>= 10pt` Console fonts, no `@State` macro, no shared `JSONDecoder`, no `.onTapGesture` in `Dashboard*`, no `unwrap()`/`expect()` in prod Rust, live `NSWorkspace` Aegis observers) are enforced automatically by `scripts/garden-guard.py`.

Human-level principles to always preserve:
1. **One browser engine, progressive multi-identity spaces.** Aegis is the sole engine (system WebKit). Out of the box, users run 1 primary identity (preserving legacy UUID `6a3e615c-ae61-4c1d-9e3a-5a1d0000a361`); additional spaces are added on demand.
2. **Protection is automatic and zero-fake.** Never fake green on permission errors, incomplete DNS probes, or unavailable fraud engines.
3. **Plain, commercial Chinese UI copy.** Avoid cryptic abbreviations, bang prefixes, or internal jargon in user-facing text. Every setting and action should make sense to a non-engineer on sight.
4. **Fail closed.** Unknown or unverified exit ⇒ no traffic; verified drift trips the 0ms gate with instant TCP RST for every client.
5. **Lifecycle discipline.** `--radar-only` starts `.accessory`; opening Console switches to `.regular`; closing returns to `.accessory`. Popover tears down `hostingController = nil` on close for 0% idle CPU.
6. **Only the network layer, and say so honestly.** Shield judges exits, leaks, time zone/language and isolation — never payment, phone numbers or behaviour. Scores and copy may reassure but never promise an account will not be banned (README「能力边界」, `RISK_SCALE_PARITY`).
7. **Auto-repair must not create a new risk signal.** Node failover stays in the SAME country, is rate limited (1 / 30 min, 3 / day per identity), keeps the gate closed until the new exit passes the three-point check, and is opt-in (default notify-only).

## 4. Local Install & Live Reload

```bash
./scripts/dev-reload.sh
```

Builds the Rust core, Claude Shield and embedded Aegis via `scripts/toolchain.sh`, ad-hoc signs, syncs `~/.local/bin/claude-shield-core`, kickstarts the running gate LaunchAgent, installs `/Applications/Aegis.app`, and relaunches the radar (`--radar-only`).
