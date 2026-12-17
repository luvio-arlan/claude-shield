# Claude Shield — Agent Entry Map

> **All code, security, architecture, token, doc, and copy rules are enforced by CI** (`scripts/garden-guard.py`, `clippy -D warnings`, `swiftc`, `tsc`, `eslint --max-warnings 0`, `vitest`, `.githooks/`). Fix root causes; never bypass gates.

## Commands

```bash
./scripts/shield.sh dev             # Live rebuild & reload desktop app
./scripts/shield.sh lint            # Guardrails, clippy, swiftc, tsc & eslint
./scripts/shield.sh test            # Full blocking gate (scripts/check.sh / check.ps1)
./scripts/shield.sh build [X.Y.Z]   # Gate + perf budgets + release packages
./scripts/shield.sh release <X.Y.Z> # Version sync, changelog, gate, tag & push
./scripts/shield.sh clean           # Purge local target/, dist/, gen/ & tool caches
./scripts/shield.sh hooks           # Enable .githooks
```

## Workspace Map & Boundaries

- **Active**: `core/` (shared Rust core: `gate/`, `purity/`, `spaces/`, `runtime/`, `sys/`, `platform/windows/`), `app/` (macOS SwiftUI), `browser/` (macOS Aegis WebKit), `windows/` (`app/` Tauri/React, `aegis/` WebView2, `firewall-svc/` WFP, `installer/`).
- **SSOT**: `VERSION` (versions) · `design/tokens.json` (UI tokens) · `perf/budget.json` (size/perf budgets) · `scripts/toolchain.sh` (macOS build/sign flags).
- **Layering**: strictly unidirectional `UI → State → Bridge → core/ → Platform`; native OS conventions stay in shell/platform adapters.
- **Frozen**: `mobile/` (keep CI green; do not extend). Public copy stays neutral systems-engineering framing (network/runtime layer only).
- **On-Demand Refs**: [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) · [docs/RELEASE.md](docs/RELEASE.md)
