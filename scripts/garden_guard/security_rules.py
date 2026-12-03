"""Security invariants: what runs as root, who the Guardian registry believes, gate parity."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403

REGISTRY_PY = ROOT / "server" / "guardian-registry" / "registry.py"
RELAY_MJS = ROOT / "server" / "phone-check-relay" / "src" / "relay.mjs"
CHECK_PS1 = ROOT / "scripts" / "check.ps1"


def _swift_funcs(text: str) -> list[str]:
    starts = [m.start() for m in re.finditer(r"\bfunc\s+\w+", text)]
    return [text[a:b] for a, b in zip(starts, starts[1:] + [len(text)])]


def check_root_runs_bundled_core_only(errors: list[str]) -> None:
    """A privileged AppleScript must never execute a binary from a user-writable location."""
    for path in swift_files():
        text = path.read_text(encoding="utf-8")
        if "with administrator privileges" not in text:
            continue
        for body in _swift_funcs(text):
            if "with administrator privileges" not in body:
                continue
            script = body[body.find("on run argv"):body.find("end run")]
            if "coreBinaryPath" in body or ".local/bin" in script:
                errors.append(fail(
                    "ROOT_RUNS_BUNDLED_CORE_ONLY",
                    f"{path.name}: a `with administrator privileges` path can run a user-writable binary.",
                    "Resolve the binary from `Bundle.main.executableURL` only; never fall back to `coreBinaryPath` / ~/.local/bin.",
                ))


def check_guardian_rate_limit_identity(errors: list[str]) -> None:
    """Registry limits NEW serials per real subscriber; the relay vouches for clients only with a key."""
    if REGISTRY_PY.exists():
        reg = REGISTRY_PY.read_text(encoding="utf-8")
        allow = reg[reg.find("def allow_new"):reg.find("class GuardianStore")]
        handler = reg[reg.find("def make_handler"):]
        if "rate_bucket_key(raw_key)" not in allow or "IPv6Network((addr, 64)" not in reg:
            errors.append(fail("GUARDIAN_IPV6_BUCKET", "Registry rate limit no longer collapses IPv6 to /64.",
                               "Bucket via `rate_bucket_key()` so one subscriber cannot rotate addresses to mint serials."))
        if 'get("X-Real-IP")' in handler or "trusted_client_ip(" not in handler or "hmac.compare_digest" not in reg:
            errors.append(fail("GUARDIAN_RELAY_TRUST", "Registry handler picks the client IP without the relay-key check.",
                               "Resolve the rate key with `trusted_client_ip(headers, peer, relay_key)` (constant-time key compare)."))
    if RELAY_MJS.exists():
        relay = RELAY_MJS.read_text(encoding="utf-8")
        proxy = relay[relay.find("async function proxyGuardianRegistry"):relay.find("class PhoneCheckRoom")]
        if "X-Relay-Auth" in relay and "MIN_RELAY_KEY_LEN" not in proxy:
            errors.append(fail("GUARDIAN_RELAY_TRUST", "Relay forwards client attribution without the key-length guard.",
                               "Only send `X-Relay-Auth`/`X-Relay-Client` when `env.REGISTRY_RELAY_KEY.length >= MIN_RELAY_KEY_LEN`."))


def check_windows_gate_runs_relay_tests(errors: list[str]) -> None:
    """Both platform gates run the same server test suites."""
    if "test_relay.mjs" in CHECK_SH.read_text(encoding="utf-8") and "test_relay.mjs" not in CHECK_PS1.read_text(encoding="utf-8"):
        errors.append(fail("GATE_PARITY_SERVER_TESTS", "scripts/check.ps1 skips the phone-check relay tests that check.sh runs.",
                           "Run `node --test server/phone-check-relay/test_relay.mjs` in check.ps1."))
