# Claude Shield — Repository Guide for AI Agents

## 1. Map (one product, four shells, one Rust truth)

| Path | What lives there |
|---|---|
| `core/src/` | Rust engine (`claude_shield_core` staticlib + `claude-shield-core` CLI). Network truth (`probe*`, `purity*`, `dns_leak`, `latency`), fail-closed path (`proxy_gate`, `gate_policy`, `pf_*`, `exit_lease`), spaces & purify (`profiles`, `space_*`), the ONE risk scale (`risk_level`), mihomo transport (`mihomo_ctl`), C ABI (`ffi.rs` ↔ `app/Sources/ClaudeShieldCore.h`). `core/src/mobile/` reuses desktop scoring/gate primitives; `core/src/platform/windows/` holds Windows adapters. |
| `app/Sources/` | macOS 13+ SwiftUI/AppKit menu-bar radar, onboarding wizard, Studio console. `ShieldPalette`/`ShieldPrimitives`/`ShieldButtons`/`AegisEmblem` are shared verbatim with Aegis; their rules (title badges, liquid glass buttons, copy) live in `docs/DESIGN_SYSTEM.md`. |
| `browser/Sources/` | Aegis — macOS 14+ WebKit browser, the sole browser engine. |
| `windows/` | `firewall-svc/` (WFP service), `aegis/` (Win32 + WebView2), `app/` (Tauri v2 + React), `installer/` (NSIS). |
| `mobile/` | `core-ffi/` (C/JNI crate), `android/` (Compose), `ios/` (SwiftUI, XcodeGen). Design: `docs/MOBILE_ARCHITECTURE.md`. |
| `site/`, `server/` | claudeshield.cn static site, Guardian Pass registry, phone-check relay. Ops: `docs/OPS.md`. |
| `scripts/` | `toolchain.sh` (single source of swiftc flags/plists), `check.sh`/`check.ps1` (the gate), `garden-guard.py` + `garden_guard/` (all mechanical invariants). |

## 2. Gate (mandatory before finishing)

```bash
./scripts/check.sh
```

Never bypass or weaken `check.sh` / `garden-guard.py`. A recurring bug becomes a deterministic rule in `scripts/garden_guard/`, not prose here. Tests stay hermetic: configs outside the real `$HOME` never touch `/Applications`, `/etc/pf.*`, `launchctl`, Dock or real defaults (`aegis_install::is_real_home`).

Aegis end-to-end proof (network + WindowServer): `./scripts/dev-reload.sh`, then `/Applications/Aegis.app/Contents/MacOS/Aegis --smoke-test https://claude.ai/cdn-cgi/trace`.

## 3. Product principles (the guard cannot judge these)

1. **One engine, progressive spaces.** Aegis is the only browser; users start with one identity and add spaces on demand.
2. **Automatic, wake-resilient, zero-fake.** Never show green on permission errors, incomplete probes or unavailable engines; never confuse a half-awake unmeasured channel with confirmed IP drift.
3. **Plain commercial Chinese copy.** No jargon, abbreviations or bang prefixes in user-facing text.
4. **Fail closed.** Unverified exit ⇒ no traffic; confirmed drift trips the 0ms gate with TCP RST.
5. **Network layer only, said honestly.** Never promise an account won't be banned.

Local install & live reload: `./scripts/dev-reload.sh`.
