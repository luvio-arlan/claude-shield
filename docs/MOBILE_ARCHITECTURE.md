# Claude Shield Mobile Architecture (Android & iOS)

> **Status**: Active implementation blueprint (Monorepo, sharing `core/` Rust engine)  
> **Scope**: Android (API 28+, direct GitHub Releases APK) · iOS (iOS 17.0+, direct GitHub Releases unsigned IPA for sideloading)

## 1. Core Positioning & OS Honesty Boundary

Mobile operating systems enforce two hard sandbox laws that no non-root/non-jailbreak app can bypass:

1. **Single Active VPN Slot**: Both Android (`VpnService`) and iOS (`NEPacketTunnelProvider`) permit only one active VPN tunnel at a time. Claiming the VPN slot conflicts with users' existing Shadowrocket, Clash (Mihomo), Surge, Loon, or Sing-box clients.
2. **Strict App Sandbox**: Third-party apps cannot hide, terminate, modify environment variables (`TZ` / locale), or purge private sandboxes of the official Claude mobile app.

Therefore, Claude Shield Mobile adopts **Route B — Dual-Track Companion + Isolated Aegis Browser** without hijacking the VPN slot:

- **Track 1 (Official Claude App Co-op & Radar)**: 4-source IP purity audit, EDNS/IPv6 leak checks, API latency radar, local shield events, zero-PII Guardian Pass, one-click anti-leak rule generation for 5 major proxy clients (Shadowrocket / Clash-Mihomo / Surge / Loon / Sing-box), Android low-power foreground network-change radar, and iOS `App Intents` (Shortcuts pre-launch gate before opening the official Claude app) + `WidgetKit` status widgets.
- **Track 2 (Built-in Aegis Multi-Space Browser with 0ms Local Gate)**: Native `WKWebView` (iOS 17+) / AndroidX `WebView` with physical per-space storage isolation, Space Purify, and an **in-process Rust `127.0.0.1` 0ms Fail-Closed Proxy Gate**.

### Non-Negotiable Red Lines

- **Zero JS Anti-Detect Shims**: Never inject JS hooks (`Object.defineProperty(Date`, `Intl.DateTimeFormat.prototype`, `delete window.RTCPeerConnection`) that anti-bot challenges (Cloudflare Turnstile) detect as tampering. Align `Accept-Language: en-US`, strip QUIC/UDP by routing Aegis traffic through the local TCP proxy gate, block Anthropic telemetry hosts in Rust, and **honestly report** mobile system timezone mismatches in audits.
- **Zero Fake Multi-Container Claims**: On iOS 17+, every space binds a dedicated `WKWebsiteDataStore(forIdentifier: UUID)`. On Android, multi-space container isolation requires AndroidX WebKit `ProfileStore` (System WebView Chromium ≥ 119); if the device's system WebView lacks `ProfileStore`, the UI must explicitly mark multi-container isolation unavailable instead of pretending containers are isolated.
- **Network Layer Only**: Shares `core/src/risk_level.rs` S/A/B/C/F thresholds verbatim. Never promises an account will not be banned; never uploads PII or browsing URLs.

---

## 2. In-Process 0ms Fail-Closed Proxy Gate Dataflow

```text
[Aegis WebView (per-space physical container)]
        │  iOS 17+: WKWebsiteDataStore.proxyConfigurations
        │  Android: androidx.webkit.ProxyController (atomic rebind + RST on space switch)
        ▼
[In-Process Rust MobileProxyGate (127.0.0.1:ephemeral)]
        ├─ Gate != Open / VPN dropped / Exit IP drifted ──▶ 0ms TCP RST (SO_LINGER 1,0)
        ├─ Blocked telemetry host / self-loop / QUIC    ──▶ Dropped before dial
        └─ Verified Open ──▶ Mode A: SystemTunDirect (TCP enters active OS VPN TUN)
                         └─▶ Mode B: Per-space authenticated Remote HTTP CONNECT / SOCKS5
```

- **Fail-Closed Default**: Starts in `GateMode::FrozenSleep("mobile_unverified")`. Traffic only flows after the Rust probe confirms a compliant, non-drifted exit matching the active space's anchor.
- **Atomic Space Switching**: Switching spaces freezes the gate, sends TCP `RST` to all live tunnels, rebinds the upstream slot, clears stale verification if the expected exit differs, and re-verifies before opening.
- **Hardware-Backed Credentials**: Optional per-space upstream SOCKS5/HTTP credentials are stored exclusively in **Android Keystore (`EncryptedSharedPreferences`)** and **iOS Keychain (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`)** — never persisted in plaintext config files or logged.

---

## 3. Monorepo Layout & Shared Code Strategy

```text
core/src/mobile/                 # Pure Rust mobile engine (shared across unit tests, Android & iOS)
  mod.rs                         # Exports, mobile config init, unified MobileRuntime
  upstream.rs                    # MobileUpstream (SystemTunDirect / RemoteHttpConnect / RemoteSocks5) + redacted Debug
  gate.rs                        # In-process 0ms MobileProxyGate (reuses gate_policy CAS + TCP RST + http_single)
  rules.rs                       # 5-client anti-leak rule generator (Shadowrocket/Clash/Surge/Loon/Sing-box)
  coop.rs                        # LAN QR desktop co-op payload codec (space benchmark import + phone-check URL parser)
  probe_mobile.rs                # Direct-over-VPN 4-source purity, EDNS/IPv6 leak, latency & exit verification

mobile/
  core-ffi/                      # Separate Rust crate (`staticlib` + `cdylib`) wrapping `claude-shield-core::mobile`
    Cargo.toml                   # Keeps `core/Cargo.toml` macOS staticlib untouched; adds `jni` only on Android
    src/lib.rs                   # Panic-safe `extern "C"` (`claude_shield_mobile_*`) + Android JNI exports
  shared/
    ClaudeShieldMobileCore.h     # Single C ABI header mirrored 1:1 with `mobile/core-ffi/src/lib.rs`
  android/                       # Native Kotlin + Jetpack Compose + AndroidX WebKit (Gradle, API 28+)
  ios/                           # Native SwiftUI (reusing macOS BoardUI tokens) + WKWebView + App Intents + WidgetKit (iOS 17+, XcodeGen `project.yml`)
```

---

## 4. Phased Delivery & Verification Gates

| Phase | Deliverable | Blocking Verification |
| :--- | :--- | :--- |
| **Phase 0** | `core/src/mobile/*`, `mobile/core-ffi/`, `mobile/shared/ClaudeShieldMobileCore.h`, `scripts/garden_guard/mobile_rules.py` | `./scripts/check.sh` (Rust clippy `-D warnings`, T0/T1/T2 tests, mobile FFI/risk/rule/zero-JS guardrails) + `cargo check` for `aarch64-linux-android` & `aarch64-apple-ios` |
| **Phase 1** | `mobile/android/` (Compose BoardUI console, 5-client rules export, foreground `NetworkRadarService`, Aegis `ProfileStore` + `ProxyController` + Space Purify, LAN QR co-op) | Kotlin unit tests + GitHub Actions `ubuntu-latest` builds Rust `.so` (`arm64-v8a`, `x86_64`) + Gradle lint/test + Release `.apk` |
| **Phase 2** | `mobile/ios/` (SwiftUI BoardUI console, iOS 17+ Aegis `WKWebsiteDataStore` + `ProxyConfiguration`, Space Purify, `App Intents` auto-gate shortcut, `WidgetKit` widget, LAN QR co-op) | GitHub Actions `macos-15` compiles `aarch64-apple-ios` staticlib + XcodeGen + builds unsigned `.ipa` |
