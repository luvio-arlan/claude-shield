# Claude Shield — Agent Entry Map

> **All engineering, security, architecture, doc-hygiene, and copy rules are enforced by CI** (`scripts/garden-guard.py`, `clippy -D warnings`, `swiftc`, `tsc`, `eslint --max-warnings 0`, `vitest`, `.githooks/`). Never bypass or weaken gates; fix root causes and add tests.

## Entry Commands

```bash
./scripts/shield.sh dev             # Live rebuild & reload local desktop app
./scripts/shield.sh lint            # All guardrails, clippy, swiftc, tsc & eslint
./scripts/shield.sh test            # Full blocking gate (scripts/check.sh / check.ps1)
./scripts/shield.sh build [X.Y.Z]   # Gate + performance budgets + release packages
./scripts/shield.sh release <X.Y.Z> # Single-source version sync, changelog, tag & push
./scripts/shield.sh hooks           # Enable .githooks (Conventional Commits + pre-commit)
```

## Authoritative Docs (One Topic = One Doc)

- Architecture & Dual-OS Parity: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- Design System & Tokens: [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) · `design/tokens.json`
- Performance & Budgets: [docs/PERFORMANCE.md](docs/PERFORMANCE.md) · `perf/budget.json`
- Release & Rollback: [docs/RELEASE.md](docs/RELEASE.md)

## Policy & Scope Boundary

- **Docs**: One topic, one authoritative doc (`README.md`, `AGENTS.md`, `CHANGELOG.md`, `docs/*.md`); remove completed TODOs immediately (CI-enforced).
- **Active**: macOS (`app/`, `browser/`, `core/`) and Windows x64 (`windows/`, `core/src/platform/windows/`).
- **Frozen**: `mobile/` (keep CI green; do not extend). Public copy stays neutral systems-engineering framing (network/runtime layer only).
