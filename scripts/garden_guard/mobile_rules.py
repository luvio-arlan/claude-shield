"""Mobile (Android & iOS) L2/L3 deterministic guardrails."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403

MOBILE_FFI_DIR = ROOT / "mobile" / "core-ffi"
MOBILE_FFI_CARGO = MOBILE_FFI_DIR / "Cargo.toml"
MOBILE_FFI_LIB = MOBILE_FFI_DIR / "src" / "lib.rs"
MOBILE_FFI_HEADER = ROOT / "mobile" / "shared" / "ClaudeShieldMobileCore.h"
MOBILE_CORE_DIR = ROOT / "core" / "src" / "mobile"


def check_mobile_guardrails(errors: list[str]) -> None:
    """Enforce Phase 0+ mobile FFI parity, panic-safety, fail-closed gate, 5-client rules,
    honest risk scale, zero JS anti-detect shims, and version parity."""
    # 1. MOBILE_FFI_HEADER_PARITY
    if not MOBILE_FFI_LIB.exists() or not MOBILE_FFI_HEADER.exists():
        errors.append(
            fail(
                "MOBILE_FFI_HEADER_PARITY",
                "Missing mobile/core-ffi/src/lib.rs or mobile/shared/ClaudeShieldMobileCore.h.",
                "Keep mobile C ABI exports in mobile/core-ffi/src/lib.rs mirrored 1:1 in mobile/shared/ClaudeShieldMobileCore.h.",
            )
        )
    else:
        header_text = MOBILE_FFI_HEADER.read_text(encoding="utf-8")
        lib_text = MOBILE_FFI_LIB.read_text(encoding="utf-8")
        declared = set(re.findall(r"\b(claude_shield_mobile_[a-z0-9_]+)\s*\(", header_text))
        exported = set(
            re.findall(
                r'#\[no_mangle\](?:\s*#\[[^\]]+\])*\s*pub\s+(?:unsafe\s+)?extern\s+"C"\s+fn\s+(claude_shield_mobile_[a-z0-9_]+)',
                lib_text,
            )
        )
        if not exported or declared != exported:
            errors.append(
                fail(
                    "MOBILE_FFI_HEADER_PARITY",
                    f"ClaudeShieldMobileCore.h vs mobile/core-ffi/src/lib.rs drift: header_only={sorted(declared - exported)}, rust_only={sorted(exported - declared)}.",
                    "Keep every `claude_shield_mobile_*` C export declared 1:1 in mobile/shared/ClaudeShieldMobileCore.h.",
                )
            )

        # 2. MOBILE_FFI_PANIC_SAFE
        cargo_text = MOBILE_FFI_CARGO.read_text(encoding="utf-8") if MOBILE_FFI_CARGO.exists() else ""
        if 'panic = "unwind"' not in cargo_text or "std::panic::catch_unwind" not in lib_text:
            errors.append(
                fail(
                    "MOBILE_FFI_PANIC_SAFE",
                    "mobile/core-ffi lost `panic = \"unwind\"` or `std::panic::catch_unwind` FFI guards.",
                    'Keep `panic = "unwind"` in mobile/core-ffi/Cargo.toml and wrap every C ABI / JNI entrypoint in `catch_unwind`.',
                )
            )

    # 3. MOBILE_GATE_FAIL_CLOSED
    gate_rs = MOBILE_CORE_DIR / "gate.rs"
    upstream_rs = MOBILE_CORE_DIR / "upstream.rs"
    if not gate_rs.exists() or not upstream_rs.exists():
        errors.append(
            fail(
                "MOBILE_GATE_FAIL_CLOSED",
                "Missing core/src/mobile/gate.rs or core/src/mobile/upstream.rs.",
                "Maintain the fail-closed MobileProxyGate and credential-redacting MobileUpstream modules.",
            )
        )
    else:
        gate_text = gate_rs.read_text(encoding="utf-8")
        up_text = upstream_rs.read_text(encoding="utf-8")
        gate_prod = gate_text.split("#[cfg(test)]", 1)[0]
        if (
            "GateMode::FrozenSleep as u8" not in gate_prod
            or "abort_tcp_stream" not in gate_prod
            or "pub fn rebind_upstream" not in gate_prod
        ):
            errors.append(
                fail(
                    "MOBILE_GATE_FAIL_CLOSED",
                    "MobileProxyGate does not start in FrozenSleep or no longer fires TCP RST (`abort_tcp_stream`) on cut/rebind.",
                    "Start MobileProxyGate in GateMode::FrozenSleep and call abort_tcp_stream on cut and rebind_upstream.",
                )
            )
        if "impl fmt::Debug for MobileUpstream" not in up_text or '"***"' not in up_text:
            errors.append(
                fail(
                    "MOBILE_GATE_FAIL_CLOSED",
                    "MobileUpstream does not implement a credential-redacting fmt::Debug.",
                    'Implement custom fmt::Debug for MobileUpstream that always redacts username/password as "***".',
                )
            )

    # 4. MOBILE_RULES_FIVE_CLIENTS
    rules_rs = MOBILE_CORE_DIR / "rules.rs"
    if not rules_rs.exists():
        errors.append(
            fail(
                "MOBILE_RULES_FIVE_CLIENTS",
                "Missing core/src/mobile/rules.rs.",
                "Implement deterministic 5-client anti-leak rule generation in core/src/mobile/rules.rs.",
            )
        )
    else:
        rules_text = rules_rs.read_text(encoding="utf-8")
        missing_clients = [c for c in ("shadowrocket", "clash", "surge", "loon", "singbox") if f'"{c}"' not in rules_text]
        if (
            missing_clients
            or "443" not in rules_text
            or "::/0" not in rules_text
            or "statsig.anthropic.com" not in rules_text
        ):
            errors.append(
                fail(
                    "MOBILE_RULES_FIVE_CLIENTS",
                    f"core/src/mobile/rules.rs is incomplete (missing_clients={missing_clients}).",
                    "Support all 5 clients (shadowrocket, clash, surge, loon, singbox) with QUIC/UDP 443, IPv6 ::/0, and telemetry blocking.",
                )
            )

    # 5. MOBILE_RISK_SCALE_HONEST
    probe_rs = MOBILE_CORE_DIR / "probe_mobile.rs"
    probe_score_rs = MOBILE_CORE_DIR / "probe_mobile_score.rs"
    if not probe_rs.exists() or not probe_score_rs.exists():
        errors.append(
            fail(
                "MOBILE_RISK_SCALE_HONEST",
                "Missing core/src/mobile/probe_mobile.rs or probe_mobile_score.rs.",
                "Implement honest mobile audit scoring using crate::risk_level::level_for and unknown_level().",
            )
        )
    else:
        probe_prod = probe_rs.read_text(encoding="utf-8").split("#[cfg(test)]", 1)[0]
        score_prod = probe_score_rs.read_text(encoding="utf-8").split("#[cfg(test)]", 1)[0]
        combined = probe_prod + "\n" + score_prod
        if "risk_level::level_for" not in combined or "risk_level::unknown_level" not in combined:
            errors.append(
                fail(
                    "MOBILE_RISK_SCALE_HONEST",
                    "core/src/mobile/probe_mobile*.rs does not use crate::risk_level::level_for and unknown_level().",
                    "Share the single exposure-risk scale (risk_level::level_for / unknown_level) across desktop and mobile.",
                )
            )
        for banned in ("不会封号", "绝不封号", "99% 安全", "100% 安全", "永不封"):
            if banned in combined:
                errors.append(
                    fail(
                        "MOBILE_RISK_SCALE_HONEST",
                        f"core/src/mobile/probe_mobile*.rs contains banned ban-immunity promise `{banned}`.",
                        "Judge only the network layer; never promise an account will not be banned.",
                    )
                )

    # 6. MOBILE_NO_JS_SHIMS & no plaintext proxy password persistence in Android/iOS sources
    js_shim_needles = (
        "Object.defineProperty(Date",
        "Intl.DateTimeFormat.prototype",
        "delete window.RTCPeerConnection",
    )
    plaintext_pw_re = re.compile(
        r'(?:UserDefaults\.standard\.set|putString)\s*\([^)]*(?:proxy_?pass|upstream_?pass)',
        re.I,
    )
    for path in mobile_source_files():
        rel = path.relative_to(ROOT).as_posix()
        text = path.read_text(encoding="utf-8")
        for shim in js_shim_needles:
            if shim in text:
                errors.append(
                    fail(
                        "MOBILE_NO_JS_SHIMS",
                        f"Found forbidden JS anti-detect shim `{shim}` in {rel}.",
                        "Never inject JS prototype shims into WebView; rely on native network/proxy isolation and honest timezone reporting.",
                    )
                )
        if plaintext_pw_re.search(text):
            errors.append(
                fail(
                    "MOBILE_NO_JS_SHIMS",
                    f"Found plaintext proxy password persistence in {rel}.",
                    "Store proxy credentials exclusively in Android Keystore (EncryptedSharedPreferences) or iOS Keychain.",
                )
            )

    # 7. MOBILE_VERSION_PARITY
    core_match = re.search(r'^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"', CARGO_TOML.read_text(encoding="utf-8"), re.M)
    mob_match = (
        re.search(r'^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"', MOBILE_FFI_CARGO.read_text(encoding="utf-8"), re.M)
        if MOBILE_FFI_CARGO.exists()
        else None
    )
    if not core_match or not mob_match or core_match.group(1) != mob_match.group(1):
        errors.append(
            fail(
                "MOBILE_VERSION_PARITY",
                f"mobile/core-ffi/Cargo.toml version ({mob_match.group(1) if mob_match else 'missing'}) does not match core/Cargo.toml ({core_match.group(1) if core_match else 'missing'}).",
                "Keep mobile/core-ffi/Cargo.toml version aligned with core/Cargo.toml.",
            )
        )
