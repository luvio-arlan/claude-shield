# Claude Shield — Repository Guide for AI Agents

## 0. Positioning & Roadmap

**Open-source MIT geek tech-sharing & local network/runtime environment-configuration tool.**

- **Active (macOS only):** `core/`, `app/`, `browser/`. Sole active development & GitHub Releases auto-update platform (`Updater.swift` + `AppUpdateView.swift`, SHA-256 verified).
- **Future migration (Windows):** `windows/` & `core/src/platform/windows/`. No Windows releases yet, but keep passing `./scripts/check.sh` and keep new `core/` primitives cross-platform friendly for future migration.
- **Frozen / Stopped (Mobile):** `mobile/` (`android/`, `ios/`, `core-ffi/`). No longer developed; keep `mobile/core-ffi/` passing the gate, do not extend.
- **Retired forever:** `claudeshield.cn` site, Guardian registry, phone-check relay, `SKILL.md`. Guard rules `SELF_USE_NO_RETIRED_ENDPOINTS`, `RETIRED_FILES_ABSENT`, `DOCS_TRUTH_NO_STALE_REFS` block any return. Guardian serial is local only (`NO.0001`); phone check is LAN-only.
- **Public copy compliance (`DOCS_LEGAL_HYGIENE`):** All repo docs, comments, UI copy and commits stay strictly neutral systems-engineering / environment-config framing (geek tech sharing; zero proxy/VPN promotion or circumvention wording).
- **Dev & CI:** `./scripts/dev-reload.sh` builds/reloads macOS locally; `./scripts/check.sh` is the gate; `ci.yml` is manual-dispatch.

## 1. Map (one Rust core, macOS active)

| Path | Role |
|---|---|
| `core/src/` | Rust engine (`claude_shield_core` staticlib + CLI): network truth (`probe*`, `purity*`, `dns_leak`, `latency`), fail-closed path (`proxy_gate`, `gate_policy`, `pf_*`, `exit_lease`), workspaces (`profiles`, `space_exit`, `space_switch`), usage audit (`usage_guard`, `proc_ancestry`, `ffi_usage`), ONE risk scale (`risk_level`), `fs_atomic`, `worker`, `mihomo_ctl`, C ABI (`ffi.rs`). Keep `platform/windows/` portable. |
| `app/Sources/` | macOS 13+ SwiftUI/AppKit menu-bar radar, onboarding, Studio console, GitHub auto-updater (`Updater.swift`, `AppUpdateView.swift`). Design tokens/rules in `docs/DESIGN_SYSTEM.md`. |
| `browser/Sources/` | Aegis — macOS 14+ WebKit isolated browser (sole browser engine). |
| `windows/` | Frozen for future migration (`firewall-svc/`, `aegis/`, `app/`, `installer/`). |
| `mobile/` | Frozen / stopped (`core-ffi/`, `android/`, `ios/`). |
| `scripts/` | `toolchain.sh`, `check.sh`/`check.ps1`, `garden-guard.py` + `garden_guard/`. |

## 2. Gate (mandatory before finishing)

```bash
./scripts/check.sh
```

Never bypass or weaken `check.sh` / `garden-guard.py`. Recurring bugs become rules in `scripts/garden_guard/`, not prose. Tests stay hermetic: configs outside real `$HOME` never touch `/Applications`, `/etc/pf.*`, `launchctl`, Dock or real defaults (`aegis_install::is_real_home`).
Aegis smoke proof: `./scripts/dev-reload.sh && /Applications/Aegis.app/Contents/MacOS/Aegis --smoke-test https://claude.ai/cdn-cgi/trace`.

## 3. Product principles (beyond mechanical guards)

1. **One engine, progressive workspaces.** Aegis is the only browser; start with one workspace and add spaces on demand.
2. **Automatic, wake-resilient, zero-fake.** Never show green on permission errors, incomplete probes or unavailable engines; never mistake an unmeasured channel for confirmed IP drift.
3. **Plain commercial Chinese copy.** No jargon, abbreviations or bang prefixes in user-facing text.
4. **Fail closed.** Unverified exit ⇒ no traffic; confirmed drift trips the 0ms gate with TCP RST.
5. **Network & runtime layer only, stated honestly.** Never claim guarantees beyond local network hygiene or frame the tool as circumventing any platform policy.
