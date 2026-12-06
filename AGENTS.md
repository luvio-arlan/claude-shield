# Claude Shield — Repository Guide for AI Agents

## 0. Positioning & Roadmap

**Open-source MIT macOS local network-hygiene, process-isolation & runtime-config tool.**

- **Active (macOS only):** `core/`, `app/`, `browser/`. Sole active development & GitHub Releases auto-update (`Updater.swift` + `AppUpdateView.swift`, SHA-256 verified).
- **Frozen / Future:** `windows/` (`core/src/platform/windows/`) kept for future migration; `mobile/` (`android/`, `ios/`, `core-ffi/`) frozen/stopped. Keep `./scripts/check.sh` green; do not extend frozen trees.
- **Retired forever:** `claudeshield.cn`, Guardian registry, phone-check relay, `SKILL.md` (`SELF_USE_NO_RETIRED_ENDPOINTS`, `RETIRED_FILES_ABSENT`, `DOCS_TRUTH_NO_STALE_REFS`). Guardian serial is local (`NO.0001`); phone check is LAN-only.
- **Public copy (`DOCS_LEGAL_HYGIENE`):** Strict neutral systems-engineering / environment-config framing; zero proxy/VPN promotion or circumvention wording.

## 1. Map & Single Sources of Truth

| Path | Role |
|---|---|
| `core/src/` | Rust engine (`claude_shield_core` staticlib + CLI): probes/purity (`probe*`, `purity*`, `dns_leak`, `latency`), 0ms gate (`proxy_gate`, `gate_policy`, `http_single`, `pf_*`, `exit_lease`), spaces (`profiles`, `space_exit`, `space_switch`), usage audit (`usage_guard`, `proc_ancestry`), risk scale (`risk_level`), `macos_spawn`, `mihomo_ctl`, C ABI (`ffi*.rs`). |
| `app/Sources/` | macOS 13+ SwiftUI/AppKit radar, onboarding, Studio console, updater. Status single source: `ShieldStatusPresentation` (`ThemeAndComponents.swift`); tokens in `docs/DESIGN_SYSTEM.md`. |
| `browser/Sources/` | Aegis — macOS 14+ WebKit isolated browser (sole browser engine). |
| `scripts/` | `toolchain.sh`, `check.sh`/`check.ps1`, `garden-guard.py` + `garden_guard/`. |

## 2. Gate & Critical Invariants

```bash
./scripts/check.sh
```

- Never bypass `check.sh` / `garden-guard.py`; compile recurring defects into `scripts/garden_guard/`.
- Keep tests hermetic: never touch `/Applications`, `/etc/pf.*`, `launchctl`, Dock, or real defaults outside real `$HOME` (`aegis_install::is_real_home`).
- **Voice & real-time WS (`VOICE_FLAGS_NOT_BLOCKED`, `GATE_STREAMING_TUNING`):** Keep feature-flag delivery (`growthbook.io`, `featureassets.org`) unblocked so dictation `forward_interims="typed"` stays intact; keep 16 KiB TLS-aligned gate buffers, `TCP_KEEPINTVL`/`TCP_KEEPCNT`, and `POSIX_SPAWN_SETPGROUP`.
- Aegis smoke proof: `./scripts/dev-reload.sh && /Applications/Aegis.app/Contents/MacOS/Aegis --smoke-test https://claude.ai/cdn-cgi/trace`.

## 3. Product Principles

1. **One engine, progressive workspaces.** Aegis is the sole browser; add spaces on demand.
2. **Automatic, wake-resilient, zero-fake.** Never show green on permission errors, incomplete probes, or unmeasured channels.
3. **Plain commercial Chinese copy.** No jargon, abbreviations, or bang prefixes in UI copy.
4. **Fail closed.** Unverified exit ⇒ no traffic; confirmed drift trips the 0ms gate with TCP RST.
5. **Network & runtime layer only, stated honestly.** Never claim guarantees beyond local network hygiene.
