# Claude Shield — Agent Entry Map

> **All engineering, security, architecture, and copy rules are enforced by CI** (`scripts/garden-guard.py`, `clippy -D warnings`, `swiftc`, `tsc`, `eslint --max-warnings 0`, `vitest`, `.githooks/`). Never bypass or weaken gates; fix root causes and add tests.

## Entry Commands

```bash
./scripts/shield.sh dev             # Live rebuild & reload local desktop app
./scripts/shield.sh lint            # All guardrails, clippy, swiftc, tsc & eslint
./scripts/shield.sh test            # Full blocking gate (scripts/check.sh / check.ps1)
./scripts/shield.sh build [X.Y.Z]   # Gate + performance budgets + release packages
./scripts/shield.sh release <X.Y.Z> # Single-source version sync, changelog, tag & push
./scripts/shield.sh hooks           # Enable .githooks (Conventional Commits + pre-commit)
```

## Architecture & Reference Docs

- Architecture & Layering: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- Design System & Tokens: [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) · `design/tokens.json`
- Dual-OS Feature Parity: [docs/PARITY.md](docs/PARITY.md)
- Performance Baselines: [docs/baseline.md](docs/baseline.md)
- Release & Rollback Runbook: [docs/RELEASE.md](docs/RELEASE.md)
- Audit & ADRs: [docs/AUDIT.md](docs/AUDIT.md) · `docs/adr/`

## Scope Boundary

- Active: macOS (`app/`, `browser/`, `core/`) and Windows x64 (`windows/`, `core/src/platform/windows/`).
- Frozen: `mobile/` (keep CI green; do not extend). Public copy stays neutral systems-engineering framing (network/runtime layer only).
