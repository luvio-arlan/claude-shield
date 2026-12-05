# Claude Shield — Repository Guide for AI Agents

## 0. Scope (personal use only)

**Personal use only.** The owner runs it on their own Mac and Android phone. The repo stays private; nothing is published to anyone else.

- **Active:** macOS (`core/`, `app/`, `browser/`) and Android (`mobile/android/`, `mobile/core-ffi/`). Add features and fixes here.
- **Frozen:** `windows/` and `mobile/ios/`. Keep them passing the gate, but do not extend them.
- **Retired (2026-12-04):** the claudeshield.cn site, Guardian registry, phone-check relay, public Releases, macOS auto-updater and `SKILL.md`. Never bring them back. Guard rules `SELF_USE_NO_RETIRED_ENDPOINTS`, `RETIRED_FILES_ABSENT` and `DOCS_TRUTH_NO_STALE_REFS` block any retry. The Guardian serial is local only (`NO.0001`); phone check is LAN-only.
- **Install on own devices:**
  - macOS: `./scripts/dev-reload.sh`.
  - Android: push the branch, `gh workflow run build-mobile.yml --ref <branch>`, then `gh run download -n claude-shield-android-apk` and sideload. Kotlin only compiles in CI.
- **CI:** `ci.yml` (macOS, 10x) is manual-dispatch only; local `./scripts/check.sh` is the gate. `build-mobile.yml` builds Android only (Ubuntu, 1x). No Windows/iOS jobs.

## 1. Map (one product, four shells, one Rust truth)

| Path | What lives there |
|---|---|
| `core/src/` | Rust engine (`claude_shield_core` staticlib + `claude-shield-core` CLI). Network truth (`probe*`, `purity*`, `dns_leak`, `latency`), fail-closed path (`proxy_gate`, `gate_policy`, `pf_*`, `exit_lease`), spaces & purify (`profiles`, `space_exit`, `space_switch`; serial isolation, shared clean exit allowed), usage (`usage_guard`, `proc_ancestry`, `ffi_usage`), ONE risk scale (`risk_level`), `fs_atomic`, `worker`, `mihomo_ctl`, C ABI (`ffi.rs`). `core/src/mobile/` reuses desktop primitives; `core/src/platform/windows/` holds Windows adapters. |
| `app/Sources/` | macOS 13+ SwiftUI/AppKit menu-bar radar, onboarding wizard, Studio console. `ShieldPalette`/`ShieldPrimitives`/`ShieldButtons`/`AegisEmblem` are shared verbatim with Aegis; rules in `docs/DESIGN_SYSTEM.md`. |
| `browser/Sources/` | Aegis — macOS 14+ WebKit browser, the sole browser engine. |
| `windows/` (frozen) | `firewall-svc/` (WFP), `aegis/` (Win32 + WebView2), `app/` (Tauri v2 + React), `installer/` (NSIS). |
| `mobile/` | `core-ffi/` (JNI), `android/` (Compose), `ios/` (SwiftUI; frozen). Design: `docs/MOBILE_ARCHITECTURE.md`. |
| `scripts/` | `toolchain.sh` (single source of swiftc flags/plists), `check.sh`/`check.ps1` (gate), `garden-guard.py` + `garden_guard/` (mechanical invariants). |

## 2. Gate (mandatory before finishing)

```bash
./scripts/check.sh
```

Never bypass or weaken `check.sh` / `garden-guard.py`. A recurring bug becomes a rule in `scripts/garden_guard/`, not prose. Tests stay hermetic: configs outside the real `$HOME` never touch `/Applications`, `/etc/pf.*`, `launchctl`, Dock or real defaults (`aegis_install::is_real_home`).

Aegis end-to-end proof: `./scripts/dev-reload.sh`, then `/Applications/Aegis.app/Contents/MacOS/Aegis --smoke-test https://claude.ai/cdn-cgi/trace`.

## 3. Product principles (the guard cannot judge these)

1. **One engine, progressive spaces.** Aegis is the only browser; users start with one identity and add spaces on demand.
2. **Automatic, wake-resilient, zero-fake.** Never show green on permission errors, incomplete probes or unavailable engines; never mistake an unmeasured channel for confirmed IP drift.
3. **Plain commercial Chinese copy.** No jargon, abbreviations or bang prefixes in user-facing text.
4. **Fail closed.** Unverified exit ⇒ no traffic; confirmed drift trips the 0ms gate with TCP RST.
5. **Network layer only, said honestly.** Never promise an account won't be banned.
