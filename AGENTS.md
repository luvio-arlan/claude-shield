# Claude Shield — Repository Guide for AI Agents

## 0. Positioning & Roadmap

**Open-source MIT macOS & Windows x64 local network-hygiene, process-isolation & runtime-config tool.**

- **Active (macOS + Windows x64):** `core/` (incl. `core/src/platform/windows/`), `app/`, `browser/`, `windows/` (`app/`, `aegis/`, `firewall-svc/`, `installer/`). Dual-OS GitHub Releases auto-update (`Updater.swift` & `windows/app/src-tauri/src/updater.rs`, SHA-256 verified, unified `SHA256SUMS.txt` + `SHA256SUMS-Windows.txt`).
- **Frozen:** `mobile/` (`android/`, `ios/`, `core-ffi/`) frozen/stopped. Keep `./scripts/check.sh` green; do not extend frozen trees.
- **Retired forever:** `claudeshield.cn`, Guardian registry, phone-check relay, `SKILL.md` (`SELF_USE_NO_RETIRED_ENDPOINTS`, `RETIRED_FILES_ABSENT`, `DOCS_TRUTH_NO_STALE_REFS`). Guardian serial is local (`NO.0001`); phone check is LAN-only.
- **Public copy (`DOCS_LEGAL_HYGIENE`):** Strict neutral systems-engineering / environment-config framing; zero proxy/VPN promotion or circumvention wording.

## 1. Map & Single Sources of Truth

| Path | Role |
|---|---|
| `core/src/` | Rust engine (`claude_shield_core` staticlib + CLI): probes/purity (`probe*`, `purity*`, `dns_leak`, `latency`), 0ms gate (`proxy_gate`, `gate_policy`, `http_single`, `pf_*`, `exit_lease`), spaces (`profiles`, `space_exit`, `space_switch`), usage audit (`usage_guard`, `proc_ancestry`), risk scale (`risk_level`), `macos_spawn`, `mihomo_ctl`, C ABI (`ffi*.rs`). |
| `app/Sources/` | macOS 13+ SwiftUI/AppKit radar, onboarding, Studio console, updater. Status single source: `ShieldStatusPresentation` (`ThemeAndComponents.swift`); tokens in `docs/DESIGN_SYSTEM.md`. |
| `browser/Sources/` | Aegis — macOS 14+ WebKit isolated browser (sole browser engine). |
| `windows/` | Windows x64 Tauri/BoardUI app (`app/`), WebView2 Aegis (`aegis/`), WFP service (`firewall-svc/`), NSIS + ZIP packager (`installer/`). |
| `scripts/` | `toolchain.sh`, `check.sh`/`check.ps1`, `garden-guard.py` + `garden_guard/`. |

## 2. Gate & Critical Invariants

```bash
./scripts/check.sh
```

- Never bypass `check.sh` / `garden-guard.py`; compile recurring defects into `scripts/garden_guard/`.
- Keep tests hermetic: never touch `/Applications`, `/etc/pf.*`, `launchctl`, Dock, or real defaults outside real `$HOME` (`aegis_install::is_real_home`).
- **Voice & real-time WS (`VOICE_FLAGS_NOT_BLOCKED`, `GATE_STREAMING_TUNING`):** Keep feature-flag delivery (`growthbook.io`, `featureassets.org`) unblocked so dictation `forward_interims="typed"` stays intact; keep 16 KiB TLS-aligned gate buffers, `TCP_KEEPINTVL`/`TCP_KEEPCNT`, and `POSIX_SPAWN_SETPGROUP`.
- **Fail-closed hardening (`GATE_AUTO_REOPEN_GUARDED`, `GATE_CORE_DAEMON_SYNC`, `PURIFY_EXPLICIT_TARGET_STRICT`, `AEGIS_PENDING_URL_AND_PRIVATE_DOWNLOADS`, `MIHOMO_AND_HTTP_BOUNDED_IO`, `NO_PREEMPT_CLI_FALLBACK_STORM`, `PROBE_BUDGET_AND_TRANSIENT_UI_RESILIENCE`, `SPLIT_EGRESS_SAFE_LIVE_TRACE`, `BACKEND_CONNECT_ERROR_LOCAL_ONLY`):** Auto-reopen uses `open_auto` (refuses `Paused`), persists `Open` before publishing, and never defaults missing gate state to `true`; `ProxyGateStatus` stamps `core_version`, `autopilot` syncs `~/.local/bin/claude-shield-core` + restarts stale daemons (never reopening `Paused` on legacy `open_auto` fallback), and `Updater.swift` shuts down fallback daemons before `kickstart`; Space Purify rejects unknown explicit targets and gates WebKit purge on UUID rotation; Aegis rejects private/loopback `pendingURL`, eagerly tracks private downloads, and restricts HTTPS-First upgrades to bodyless `GET`; bound HTTP/IPC/worker reads, distinguish superseded probes without CLI fallback storms, enforce `HTTP2_KEEPALIVE_TIMEOUT < LIVE_TRACE_ATTEMPT_BUDGET` & `2×attempt <= total` with warm-pool self-healing, restrict trace fallbacks strictly to Claude-aligned endpoints (never `www.cloudflare.com`/`api.ipify.org`/`ifconfig.me` which return transit IPs on split-egress nodes), keep `is_local_backend_connect_error` strictly to loopback connect failures (wake supervisor on remote `CONNECT` EOF instead of tripping all tunnels), and run `handleUnsafeTelemetry` before `onStatusChange` so single unreachable blips show calm `复测中` instead of false red `出口异常`.
- **Release hygiene & honest updates (`NO_BARE_APP_IN_DIST`, `UPDATER_STAGING_CLEANUP`, `UPDATER_SAFE_REPLACEMENT`, `HONEST_AUTO_UPDATE_CADENCE`, `STRUCTURED_UPDATE_NOTES`):** Assemble/notarize `.app` only in a `mktemp -d` + `trap` temp dir; validate updater version/asset paths, drain tool stderr with timeout, check `mv`/relaunch before deleting backup, clean staging via `defer`; check updates every 6h + wake/reconnect/Settings catch-up with transient `.upToDate` reset and structured highlights.
- **Code & doc leanness (`ACTIVE_COMMENT_HYGIENE`, `AGENTS_MD_CONCISE`):** Active macOS sources keep `<= 800` lines and `<= 20%` comment lines (only non-obvious invariants / `# Safety`); keep docs concise (`AGENTS.md <= 55L`, all docs `<= 165L`).
- **Windows fail-closed & WebView2 (`WIN_GATE_AND_AEGIS_AUTO_RECOVERY`, `WIN_AEGIS_SELF_TEST_HTTPS_ORIGIN`, `WIN_V52_AEGIS_WFP_PARITY`):** Lift all running `tripped_drift`/`frozen_sleep` auto-cuts (incl. `space_purify_done`, `switch_interrupted`, `state_corrupt`) via `open_auto` in radar, desktop launch & Aegis — never narrow-allowlist trip reasons or reopen `paused`; serve Windows Aegis self-test solely on isolated synthetic `https://aegis.invalid/` (never on content tabs), guard iframes/popups/permissions/completed-MoTW/private-downloads, retain `ICoreWebView2DevToolsProtocolEventReceiver` COM handles, allow only canonical `<uuid>.local` W3C mDNS tokens, match immutable WFP `BootIdentifier` (`SystemBootEnvironmentInformation = 90`), authorize WFP pipe mutations with live TUN reconciliation, serialize macOS gate controls (`GateControlQueue`), tighten primary purify roots (`PURIFY_PRIMARY_ROOTS_TIGHT`) & HTTP parser (`HTTP_HEADER_SMUGGLING_BLOCKED`), and gate releases on live `Aegis.exe --self-test` (`6/6`) in `e2e-smoke.ps1` + `ci.yml`.
- Aegis smoke proof: `./scripts/dev-reload.sh && /Applications/Aegis.app/Contents/MacOS/Aegis --smoke-test https://claude.ai/cdn-cgi/trace` (macOS) · `Aegis.exe --self-test --tz America/New_York` (Windows).

## 3. Product Principles

1. **One engine, progressive workspaces.** Aegis is the sole browser; add spaces on demand.
2. **Automatic, wake-resilient, zero-fake.** Never show green on permission errors, incomplete probes, or unmeasured channels.
3. **Plain commercial Chinese copy.** No jargon, abbreviations, or bang prefixes in UI copy.
4. **Fail closed.** Unverified exit ⇒ no traffic; confirmed drift trips the 0ms gate with TCP RST.
5. **Network & runtime layer only, stated honestly.** Never claim guarantees beyond local network hygiene.
6. **Desktop visuals.** Follow `docs/DESIGN_SYSTEM.md` §5 and `scripts/garden_guard/visual_rules.py`. Preserve unknown dates and reduced motion. Use synthetic data for screenshots.
