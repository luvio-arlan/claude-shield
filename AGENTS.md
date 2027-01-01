# Claude Shield — Agent Entry Map

> **macOS Apple Silicon only.** Maintain and publish the Mac app and Aegis. Fix root causes; never bypass CI or Git hooks.

## Commands

```bash
./scripts/shield.sh dev             # Live rebuild & reload desktop app
./scripts/shield.sh lint            # Guardrails, clippy and swiftc
./scripts/shield.sh audit           # Check both lockfiles against RustSec
./scripts/shield.sh test            # Full blocking gate (scripts/check.sh)
./scripts/shield.sh build [X.Y.Z]   # Test, package and verify the DMG and ZIP
./scripts/shield.sh release <X.Y.Z> # Gate, push, verify cloud build, sign and publish
./scripts/shield.sh publish <X.Y.Z> # Resume an existing draft on the publisher Mac
./scripts/shield.sh clean           # Purge local target/, dist/ & tool caches
./scripts/shield.sh hooks           # Enable .githooks
```

## Workspace Map & Boundaries

- **Active**: `core/` (Rust), `app/` (SwiftUI), `browser/` (Aegis WebKit).
- **Windows frozen at v10.0.1**: retain `windows/`, `core/src/platform/windows/` and historical downloads. No feature ports, version sync, Windows builds or releases.
- **SSOT**: `VERSION` (versions) · `design/tokens.json` (UI tokens) · `perf/budget.json` (updater file limits) · `scripts/toolchain.sh` (macOS build/sign flags).
- **Layering**: strictly unidirectional `UI → State → Bridge → core/ → Platform`; native OS conventions stay in shell/platform adapters.
- **Frozen**: `mobile/` (keep CI green; do not extend). Public copy stays neutral systems-engineering framing (network/runtime layer only).
- **On-Demand Refs**: [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) · [docs/RELEASE.md](docs/RELEASE.md)
