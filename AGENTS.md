# Claude Shield — Repository Guide for AI Agents

## 1. Architecture Map

- `core/src/` — Native Rust engine (`claude_shield_core` staticlib + `claude-shield-core` CLI), every module `<= 800` lines:
  - Runtime: `lib.rs`, `main.rs` (CLI), `ffi.rs` (C ABI, mirrored 1:1 in `app/Sources/ClaudeShieldCore.h`), `config.rs`, `worker.rs`, `profiles.rs` (CSPRNG multi-identity spaces).
  - Network truth & algorithms: `probe.rs`, `probe_pool.rs`, `latency.rs` (Hampel-MAD + CUSUM + RFC 3550 jitter + P95 + 24-pt sparkline), `purity.rs`, `purity_intel.rs` (streaming parallel pipeline + 15m SWR cache + 429 breaker + Symmetric Huber IRLS fusion), `purity_score.rs`, `dns_leak.rs` (hedged EDNS/ECS DNS-leak probe), `detect.rs`.
  - Fail-closed path: `proxy_gate.rs` (0ms local gate + TCP RST cut), `gate_policy.rs` (`GateMode` CAS control word + crash-atomic fail-closed persistence + host/telemetry policy), `gate_ipc.rs` (`Interactive` QoS LaunchAgent), `exit_lease.rs` (boot-bound 45s verified-exit lease → 0-spinner Aegis start; invalidated on drift/sleep/trip/profile switch), `pf_guard.rs` (root-owned `/Library/PrivilegedHelperTools/com.local.claude.shield.pf` + `pfctl -E/-X` refcount + boot LaunchDaemon + 1-click reset).
  - Defense audit: `guard.rs`, `proc_audit.rs`, `app_vault.rs`, `patrol.rs`, `setup.rs`, `uninstall.rs`, `desktop_locale.rs`.
  - **Aegis contract**: `aegis.rs`, `aegis_install.rs` (cached streaming FNV-1a bundle verify), `autopilot.rs`.
- `app/Sources/` — Claude Shield: macOS 13+ SwiftUI + AppKit menu bar radar, 4-step Onboarding Wizard & Studio Console, single process (static `libclaude_shield_core.a`):
  - Core & watchers: `ClaudeShieldCore.h`, `Models.swift`, `CoreWorkerClient.swift`, `RustCoreBridge.swift`, `KernelWatchers.swift` (`VnodeWatcher`, `MihomoRouteMonitor`, `SystemRouteWatcher`), `SystemURLRouter.swift`, `Updater.swift`, `ShieldViewModel.swift`, `ShieldViewModelActions.swift`.
  - Design System (BoardUI-aligned native SwiftUI):
    - **Shared verbatim with Aegis (SwiftUI-only, macOS 13+)**: `ShieldPalette.swift` (`ShieldLocal`, `ShieldRadius`, `ShieldType`, `ShieldMotion`, `ShieldTonalPressStyle`, `ShieldBlurCondense`), `ShieldPrimitives.swift` (`ShieldTone`, `ShieldCard`, `ShieldChip`, `ShieldSwitch`, `ShieldSwitchRow`, `ShieldPrimaryButton`, `ShieldSecondaryButton`, `ShieldGhostButton`, `ShieldCloseButton`, `ShieldTextField`, `ShieldSegmentedControl`, `ShieldToastBanner`, `ShieldMeterBar`, `ShieldSkeleton`, `ShieldEmptyState`), `AegisEmblem.swift`.
    - **App-specific composites**: `DesignSystem.swift` (`ShieldLatencyAreaCard`, `ShieldBarListCard`, `ShieldPuritySkeleton`, `ShieldTimezonePicker`, `ShieldStepIndicator`, `ShieldAnnouncementBanner`, `ShieldFeatureTile`, `ShieldTaskProgressCard`), `DeploymentCompletionView.swift`, `ThemeAndComponents.swift`.
  - Views: `PopoverView.swift`, `PopoverSections.swift`, `LaunchGuardView.swift` (wide 640pt mineral amber interception modal), `OnboardingWizardView.swift`, `PfRulesInspectorView.swift`, `PfRulesFormatter.swift`, `DashboardState.swift`, `DashboardView.swift`, `DashboardRadarSection.swift`, `DashboardBrowserSection.swift`, `DashboardProfilesSection.swift`, `DashboardPuritySection.swift`, `DashboardSettingsSection.swift`, `AppDelegate.swift`, `main.swift`.
- `browser/Sources/` — **Aegis**: macOS 14+ native WebKit browser (`Aegis.app`, bundle id `com.local.claude.shield.aegis`), shipped inside `Claude Shield.app/Contents/Helpers/` and synced to `/Applications`:
  - `main.swift`, `AegisAppDelegate.swift`, `AegisMenu.swift`, `AegisCore.swift`, `AegisEngine.swift` (identity pins + v4 0ms C++ content blocker + standby pre-warm), `AegisGuard.swift` (fail-closed + 5s fast-path verified handshake), `AegisStore.swift` (100% local search engines, favorites, bookmarks, history), `AegisTab.swift`, `AegisTabDelegates.swift`, `AegisWindowModel.swift`, `AegisWindowController.swift` (per-profile session persistence), `AegisBrowserView.swift`, `AegisToolbarView.swift`, `AegisStartPage.swift`, `AegisSmokeTest.swift`.
- `scripts/toolchain.sh` — **single source** of swiftc flags, frameworks, min OS, shared sources (`AEGIS_SHARED_SOURCES`), and Info.plist templates for both apps.
- `scripts/check.sh` — **single** quality gate (local + CI). `scripts/garden-guard.py` — deterministic L2/L3 guardrails.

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

## 4. Active Roadmap

`docs/ROADMAP-v4.3.md` is the current execution plan (README boundary note, notarization, protection timeline, phone QR check, same-region node failover). Execute phases in order; append lessons to its "执行记录" and encode repeatable rules in `scripts/garden-guard.py`.

## 5. Local Install & Live Reload

```bash
./scripts/dev-reload.sh
```

Builds the Rust core, Claude Shield and embedded Aegis via `scripts/toolchain.sh`, ad-hoc signs, syncs `~/.local/bin/claude-shield-core`, kickstarts the running gate LaunchAgent, installs `/Applications/Aegis.app`, and relaunches the radar (`--radar-only`).
