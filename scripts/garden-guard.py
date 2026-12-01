#!/usr/bin/env python3
"""AI-Native Garden Guardrails for Claude Shield (L2/L3 Deterministic Checks).

Single entry point (run by scripts/check.sh, locally and in CI). Every recurring
macOS/SwiftUI/Rust regression and cross-language contract is encoded as an error-driven
check in the `scripts/garden_guard/` package (split by domain to stay readable).
"""

from __future__ import annotations

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
sys.dont_write_bytecode = True

from garden_guard import CHECKS, run_all  # noqa: E402


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    errors: list[str] = []
    run_all(errors)

    if errors:
        print("❌ Garden Guardrails failed:\n", file=sys.stderr)
        for err in errors:
            print(err, file=sys.stderr)
        return 1

    print("✅ Garden Guardrails passed (Swift/Rust invariants, Aegis engine pins, product simplicity, DTO + FFI parity, version parity, gate CAS atomicity, README capability boundary, opt-in fail-closed notarization, private off-hot-path events, one-time phone check, single toolchain, shell syntax, <=800L, clean markers).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
