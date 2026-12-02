"""Mobile (Android & iOS) L2/L3 deterministic guardrails."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403

MOBILE_FFI_DIR = ROOT / "mobile" / "core-ffi"
MOBILE_FFI_CARGO = MOBILE_FFI_DIR / "Cargo.toml"
MOBILE_FFI_LIB = MOBILE_FFI_DIR / "src" / "lib.rs"
MOBILE_FFI_HEADER = ROOT / "mobile" / "shared" / "ClaudeShieldMobileCore.h"
MOBILE_CORE_DIR = ROOT / "core" / "src" / "mobile"

_C_TYPE_MAP = {
    "const char *": "const_c_char",
    "char *": "mut_c_char",
    "bool": "bool",
    "int64_t": "i64",
    "uint64_t": "u64",
    "void": "void",
}
_RUST_FFI_TYPE_MAP = {
    "*const c_char": "const_c_char",
    "*mut c_char": "mut_c_char",
    "bool": "bool",
    "i64": "i64",
    "u64": "u64",
    "()": "void",
    "": "void",
}
_RUST_JNI_TYPE_MAP = {
    "JString": "string",
    "jstring": "string",
    "jboolean": "bool",
    "jlong": "long",
}
_KT_JNI_TYPE_MAP = {
    "String": "string",
    "String?": "string",
    "Boolean": "bool",
    "Long": "long",
}


def _norm_ws(s: str) -> str:
    return re.sub(r"\s+", " ", s.strip())


def _parse_c_header_sigs(header_text: str) -> dict[str, tuple[str, tuple[str, ...]]]:
    sigs: dict[str, tuple[str, tuple[str, ...]]] = {}
    pat = re.compile(r"^\s*([a-z0-9_]+\s*\*?)\s*(claude_shield_mobile_[a-z0-9_]+)\s*\(([^)]*)\)\s*;", re.M)
    for m in pat.finditer(header_text):
        ret_raw = re.sub(r"\s*\*", " *", _norm_ws(m.group(1)))
        name = m.group(2)
        params_raw = _norm_ws(m.group(3))
        ret = _C_TYPE_MAP.get(ret_raw, f"unknown:{ret_raw}")
        params: list[str] = []
        if params_raw and params_raw != "void":
            for p in params_raw.split(","):
                p = _norm_ws(p)
                # Strip trailing parameter identifier while keeping pointer stars
                pm = re.match(r"^(.*?)(?:\s+|\s*(\*)\s*)[a-zA-Z_][a-zA-Z0-9_]*$", p)
                ty = _norm_ws((pm.group(1) + (" *" if pm.group(2) else "")) if pm else p)
                ty = re.sub(r"\s*\*", " *", ty)
                params.append(_C_TYPE_MAP.get(ty, f"unknown:{ty}"))
        sigs[name] = (ret, tuple(params))
    return sigs


def _parse_rust_ffi_sigs(lib_text: str) -> dict[str, tuple[str, tuple[str, ...]]]:
    sigs: dict[str, tuple[str, tuple[str, ...]]] = {}
    pat = re.compile(
        r'#\[no_mangle\](?:\s*#\[[^\]]+\])*\s*pub\s+(?:unsafe\s+)?extern\s+"C"\s+fn\s+'
        r"(claude_shield_mobile_[a-z0-9_]+)\s*\(([^)]*)\)\s*(?:->\s*([^{]+?))?\s*\{",
        re.S,
    )
    for m in pat.finditer(lib_text):
        name = m.group(1)
        params_raw = m.group(2).strip()
        ret_raw = _norm_ws(m.group(3) or "")
        ret = _RUST_FFI_TYPE_MAP.get(ret_raw, f"unknown:{ret_raw}")
        params: list[str] = []
        if params_raw:
            for p in params_raw.split(","):
                p = p.strip()
                if not p or ":" not in p:
                    continue
                ty = _norm_ws(p.split(":", 1)[1])
                params.append(_RUST_FFI_TYPE_MAP.get(ty, f"unknown:{ty}"))
        sigs[name] = (ret, tuple(params))
    return sigs


def _parse_rust_jni_sigs(jni_text: str) -> dict[str, tuple[str, tuple[str, ...]]]:
    sigs: dict[str, tuple[str, tuple[str, ...]]] = {}
    pat = re.compile(
        r"Java_com_claudeshield_mobile_core_NativeCoreBridge_([a-zA-Z0-9_]+)\s*\(([^)]*)\)\s*->\s*([a-zA-Z0-9_]+)",
        re.S,
    )
    for m in pat.finditer(jni_text):
        name = m.group(1)
        params_raw = m.group(2).strip()
        ret = _RUST_JNI_TYPE_MAP.get(_norm_ws(m.group(3)), f"unknown:{m.group(3)}")
        raw_params = [p.strip() for p in params_raw.split(",") if p.strip() and ":" in p]
        # Skip leading `env: JNIEnv` and `_class: JClass`
        user_params: list[str] = []
        for p in raw_params[2:]:
            ty = _norm_ws(p.split(":", 1)[1])
            user_params.append(_RUST_JNI_TYPE_MAP.get(ty, f"unknown:{ty}"))
        sigs[name] = (ret, tuple(user_params))
    return sigs


def _parse_kt_jni_sigs(kt_text: str) -> dict[str, tuple[str, tuple[str, ...]]]:
    sigs: dict[str, tuple[str, tuple[str, ...]]] = {}
    pat = re.compile(r"\bexternal\s+fun\s+([a-zA-Z0-9_]+)\s*\(([^)]*)\)\s*:\s*([a-zA-Z0-9_?]+)", re.S)
    for m in pat.finditer(kt_text):
        name = m.group(1)
        params_raw = m.group(2).strip()
        ret = _KT_JNI_TYPE_MAP.get(_norm_ws(m.group(3)), f"unknown:{m.group(3)}")
        user_params: list[str] = []
        if params_raw:
            for p in params_raw.split(","):
                p = p.strip()
                if not p or ":" not in p:
                    continue
                ty = _norm_ws(p.split(":", 1)[1])
                user_params.append(_KT_JNI_TYPE_MAP.get(ty, f"unknown:{ty}"))
        sigs[name] = (ret, tuple(user_params))
    return sigs


def check_mobile_guardrails(errors: list[str]) -> None:
    """Enforce Phase 0+ mobile FFI/JNI signature parity, panic-safety, fail-closed generation
    & private-destination gate guards, 5-client rules, honest risk scale, zero JS shims, and version parity."""
    # 1. MOBILE_FFI_HEADER_PARITY (names + parameter count & normalized C/Rust ABI types)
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
        hdr_sigs = _parse_c_header_sigs(header_text)
        rust_sigs = _parse_rust_ffi_sigs(lib_text)
        declared = set(hdr_sigs.keys())
        exported = set(rust_sigs.keys())
        if not exported or declared != exported:
            errors.append(
                fail(
                    "MOBILE_FFI_HEADER_PARITY",
                    f"ClaudeShieldMobileCore.h vs mobile/core-ffi/src/lib.rs drift: header_only={sorted(declared - exported)}, rust_only={sorted(exported - declared)}.",
                    "Keep every `claude_shield_mobile_*` C export declared 1:1 in mobile/shared/ClaudeShieldMobileCore.h.",
                )
            )
        else:
            sig_mismatches = [
                f"{fn}: header={hdr_sigs[fn]} vs rust={rust_sigs[fn]}"
                for fn in sorted(exported)
                if hdr_sigs[fn] != rust_sigs[fn]
            ]
            if sig_mismatches:
                errors.append(
                    fail(
                        "MOBILE_FFI_HEADER_PARITY",
                        f"ClaudeShieldMobileCore.h vs mobile/core-ffi/src/lib.rs ABI signature mismatch: {sig_mismatches}.",
                        "Match parameter counts, C/Rust types, and return types 1:1 between ClaudeShieldMobileCore.h and mobile/core-ffi/src/lib.rs.",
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

        # 2b. MOBILE_GATE_GENERATION_GUARD (FFI side)
        if "expected_generation" not in lib_text or "open_if_generation" not in lib_text:
            errors.append(
                fail(
                    "MOBILE_GATE_GENERATION_GUARD",
                    "mobile/core-ffi/src/lib.rs does not bind gate opening to `expected_generation` via `open_if_generation`.",
                    "Require `expected_generation` in `claude_shield_mobile_gate_open_verified_json` and reject unguarded `open` in `set_mode`.",
                )
            )

    # 3. MOBILE_GATE_FAIL_CLOSED + MOBILE_GATE_GENERATION_GUARD + MOBILE_GATE_NO_PRIVATE_DEST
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
        gate_prod = re.split(r"(?m)^#\[cfg\(test\)\]\s*\n\s*(?:mod\s+tests|#\[path\s*=)", gate_text, maxsplit=1)[0]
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
        if "pub fn open_if_generation" not in gate_prod or "expected_generation" not in gate_prod:
            errors.append(
                fail(
                    "MOBILE_GATE_GENERATION_GUARD",
                    "core/src/mobile/gate.rs is missing `open_if_generation` / `expected_generation` TOCTOU guard.",
                    "Track `generation: AtomicU64` in MobileProxyGate and require `open_if_generation(space_id, expected_generation, ...)` to open.",
                )
            )
        if "is_private_or_local_destination" not in gate_prod:
            errors.append(
                fail(
                    "MOBILE_GATE_NO_PRIVATE_DEST",
                    "core/src/mobile/gate.rs no longer blocks loopback/private/link-local browser destinations.",
                    "Check `is_private_or_local_destination` in MobileProxyGate before dialing any HTTP/CONNECT/SOCKS5 target.",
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

    # 7. MOBILE_VERSION_PARITY (Rust mobile-ffi + Android Gradle + iOS XcodeGen)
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
    elif core_match:
        ver = core_match.group(1)
        android_gradle = ROOT / "mobile" / "android" / "app" / "build.gradle.kts"
        if android_gradle.exists() and f'versionName = "{ver}"' not in android_gradle.read_text(encoding="utf-8"):
            errors.append(
                fail(
                    "MOBILE_VERSION_PARITY",
                    f"mobile/android/app/build.gradle.kts versionName does not match core/Cargo.toml (`{ver}`).",
                    f'Set `versionName = "{ver}"` in mobile/android/app/build.gradle.kts.',
                )
            )
        ios_proj = ROOT / "mobile" / "ios" / "project.yml"
        if ios_proj.exists() and f'MARKETING_VERSION: "{ver}"' not in ios_proj.read_text(encoding="utf-8"):
            errors.append(
                fail(
                    "MOBILE_VERSION_PARITY",
                    f"mobile/ios/project.yml MARKETING_VERSION does not match core/Cargo.toml (`{ver}`).",
                    f'Set `MARKETING_VERSION: "{ver}"` in mobile/ios/project.yml.',
                )
            )

    # 8. MOBILE_ANDROID_JNI_PARITY (names + parameter count & JNI/Kotlin ABI types)
    jni_rs = MOBILE_FFI_DIR / "src" / "jni_bridge.rs"
    kt_bridge = ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "core" / "NativeCoreBridge.kt"
    if jni_rs.exists() and kt_bridge.exists():
        rust_jni_sigs = _parse_rust_jni_sigs(jni_rs.read_text(encoding="utf-8"))
        kt_jni_sigs = _parse_kt_jni_sigs(kt_bridge.read_text(encoding="utf-8"))
        rust_jni = set(rust_jni_sigs.keys())
        kt_jni = set(kt_jni_sigs.keys())
        if not rust_jni or rust_jni != kt_jni:
            errors.append(
                fail(
                    "MOBILE_ANDROID_JNI_PARITY",
                    f"Android JNI drift: rust_only={sorted(rust_jni - kt_jni)}, kotlin_only={sorted(kt_jni - rust_jni)}.",
                    "Keep every Java_com_claudeshield_mobile_core_NativeCoreBridge_* export matched 1:1 with external fun in NativeCoreBridge.kt.",
                )
            )
        else:
            jni_mismatches = [
                f"{fn}: rust={rust_jni_sigs[fn]} vs kotlin={kt_jni_sigs[fn]}"
                for fn in sorted(rust_jni)
                if rust_jni_sigs[fn] != kt_jni_sigs[fn]
            ]
            if jni_mismatches:
                errors.append(
                    fail(
                        "MOBILE_ANDROID_JNI_PARITY",
                        f"Android JNI ABI signature mismatch: {jni_mismatches}.",
                        "Match parameter counts, JNI/Kotlin types, and return types 1:1 between jni_bridge.rs and NativeCoreBridge.kt.",
                    )
                )

    # 9. MOBILE_IOS_C_ABI_AND_AEGIS_INVARIANTS
    ios_bridge = ROOT / "mobile" / "ios" / "ClaudeShieldMobile" / "Core" / "MobileCoreBridge.swift"
    if MOBILE_FFI_HEADER.exists() and ios_bridge.exists():
        hdr_syms = set(re.findall(r"\b(claude_shield_mobile_[a-z0-9_]+)\s*\(", MOBILE_FFI_HEADER.read_text(encoding="utf-8")))
        sw_bridge_text = ios_bridge.read_text(encoding="utf-8")
        missing_sw = sorted(s for s in hdr_syms if s not in sw_bridge_text)
        if missing_sw:
            errors.append(
                fail(
                    "MOBILE_IOS_C_ABI_USAGE",
                    f"MobileCoreBridge.swift is missing C ABI calls: {missing_sw}.",
                    "Bridge every claude_shield_mobile_* function from ClaudeShieldMobileCore.h in MobileCoreBridge.swift.",
                )
            )
    ios_session = ROOT / "mobile" / "ios" / "ClaudeShieldMobile" / "Aegis" / "AegisSpaceSession.swift"
    if ios_session.exists():
        sess_text = ios_session.read_text(encoding="utf-8")
        if "WKWebsiteDataStore(forIdentifier:" not in sess_text or "allowFailover = false" not in sess_text:
            errors.append(
                fail(
                    "MOBILE_IOS_AEGIS_FAIL_CLOSED",
                    "iOS AegisSpaceSession.swift lost physical WKWebsiteDataStore(forIdentifier:) or fail-closed allowFailover = false.",
                    "Keep per-space WKWebsiteDataStore(forIdentifier:) and ProxyConfiguration.allowFailover = false.",
                )
            )

    # 10. MOBILE_ANDROID_HONEST_MULTIPROFILE
    android_proxy = ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "aegis" / "AegisProxyController.kt"
    if android_proxy.exists():
        ap_text = android_proxy.read_text(encoding="utf-8")
        if "WebViewFeature.MULTI_PROFILE" not in ap_text or "ProxyController" not in ap_text:
            errors.append(
                fail(
                    "MOBILE_ANDROID_HONEST_MULTIPROFILE",
                    "AegisProxyController.kt lost honest WebViewFeature.MULTI_PROFILE detection or ProxyController routing.",
                    "Always check WebViewFeature.MULTI_PROFILE honestly and route WebView through local Rust gate via ProxyController.",
                )
            )

    # 11. MOBILE_RISK_SCALE_CROSS_OS_PARITY & honest copy across Android/iOS UI
    rl_rs = (ROOT / "core" / "src" / "risk_level.rs").read_text(encoding="utf-8")
    kt_scale = ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "core" / "RiskScale.kt"
    sw_scale = ROOT / "mobile" / "ios" / "ClaudeShieldMobile" / "Core" / "MobileRiskScale.swift"
    for g in ("S", "A", "B", "C"):
        r_m = re.search(rf"GRADE_{g}_MIN:\s*u8\s*=\s*(\d+)", rl_rs)
        if not r_m:
            continue
        expected_val = r_m.group(1)
        if kt_scale.exists():
            k_m = re.search(rf"GRADE_{g}_MIN\s*=\s*(\d+)", kt_scale.read_text(encoding="utf-8"))
            if not k_m or k_m.group(1) != expected_val:
                errors.append(fail("MOBILE_RISK_SCALE_PARITY", f"Android RiskScale.kt GRADE_{g}_MIN differs from Rust ({expected_val}).", "Keep Android RiskScale thresholds identical to core/src/risk_level.rs."))
        if sw_scale.exists():
            s_m = re.search(rf"grade{g}Min(?:\s*:\s*Int)?\s*=\s*(\d+)", sw_scale.read_text(encoding="utf-8"))
            if not s_m or s_m.group(1) != expected_val:
                errors.append(fail("MOBILE_RISK_SCALE_PARITY", f"iOS MobileRiskScale.swift grade{g}Min differs from Rust ({expected_val}).", "Keep iOS MobileRiskScale thresholds identical to core/src/risk_level.rs."))
    for path in mobile_source_files():
        if "test" in path.as_posix().lower():
            continue
        rel = path.relative_to(ROOT).as_posix()
        for line in path.read_text(encoding="utf-8").splitlines():
            for banned in ("不会封号", "绝不封号", "99% 安全", "100% 安全", "永不封"):
                if banned in line:
                    errors.append(fail("MOBILE_RISK_SCALE_HONEST", f"Mobile source {rel} contains banned ban-immunity promise `{banned}`.", "Judge only the network layer; never promise an account will not be banned."))

    # 12. MOBILE_HANDOFF_LOOPBACK_ONLY (Android & iOS local proxy rule handoff must bind strictly to 127.0.0.1)
    android_handoff = ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "core" / "LocalRuleHandoffServer.kt"
    ios_handoff = ROOT / "mobile" / "ios" / "ClaudeShieldMobile" / "Core" / "LocalRuleHandoffServer.swift"
    if not android_handoff.exists() or not ios_handoff.exists():
        errors.append(fail("MOBILE_HANDOFF_LOOPBACK_ONLY", "Missing Android or iOS LocalRuleHandoffServer.", "Keep loopback-only LocalRuleHandoffServer on both Android and iOS for 1-tap local proxy rule import."))
    else:
        ah_text = android_handoff.read_text(encoding="utf-8")
        ih_text = ios_handoff.read_text(encoding="utf-8")
        if '"127.0.0.1"' not in ah_text or '"0.0.0.0"' in ah_text or "sanitizeFilename" not in ah_text:
            errors.append(fail("MOBILE_HANDOFF_LOOPBACK_ONLY", "Android LocalRuleHandoffServer violated loopback-only 127.0.0.1 or filename sanitization invariant.", "Bind Android LocalRuleHandoffServer exclusively to 127.0.0.1 and sanitize filenames."))
        if "INADDR_LOOPBACK" not in ih_text or "INADDR_ANY" in ih_text or "sanitizeFilename" not in ih_text:
            errors.append(fail("MOBILE_HANDOFF_LOOPBACK_ONLY", "iOS LocalRuleHandoffServer violated INADDR_LOOPBACK or filename sanitization invariant.", "Bind iOS LocalRuleHandoffServer exclusively to INADDR_LOOPBACK and sanitize filenames."))

    # 13. MOBILE_LOCAL_PROXY_QUERIES (Manifest / Info.plist query declarations for installed proxy detection)
    android_manifest = ROOT / "mobile" / "android" / "app" / "src" / "main" / "AndroidManifest.xml"
    if android_manifest.exists():
        am_text = android_manifest.read_text(encoding="utf-8")
        if "<queries>" not in am_text or "com.follow.clash" not in am_text or "io.nekohasekai.sfa" not in am_text:
            errors.append(fail("MOBILE_LOCAL_PROXY_QUERIES", "AndroidManifest.xml lost <queries> declarations for local proxy client detection.", "Declare proxy package/scheme queries in AndroidManifest.xml so Android 11+ can detect installed proxy clients."))
    ios_proj = ROOT / "mobile" / "ios" / "project.yml"
    if ios_proj.exists():
        ip_text = ios_proj.read_text(encoding="utf-8")
        for scheme in ("shadowrocket", "surge", "loon", "stash", "sing-box"):
            if scheme not in ip_text:
                errors.append(fail("MOBILE_LOCAL_PROXY_QUERIES", f"mobile/ios/project.yml lost LSApplicationQueriesSchemes entry `{scheme}`.", "Keep all supported iOS proxy client schemes in LSApplicationQueriesSchemes."))

    # 14. MOBILE_GUARDIAN_PASS_AND_NO_CLIP_UI (Guard against regression of Guardian Pass art, M3 stop-dot, and clipped rule box)
    android_events = ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "ui" / "screens" / "EventsScreen.kt"
    android_rules = ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "ui" / "screens" / "RulesScreen.kt"
    android_card = ROOT / "mobile" / "android" / "app" / "src" / "main" / "java" / "com" / "claudeshield" / "mobile" / "ui" / "components" / "ClawdGuardianCard.kt"
    ios_card = ROOT / "mobile" / "ios" / "ClaudeShieldMobile" / "UI" / "MobileGuardianCard.swift"
    if not android_card.exists() or not ios_card.exists():
        errors.append(fail("MOBILE_GUARDIAN_PASS_PARITY", "Missing Android ClawdGuardianCard.kt or iOS MobileGuardianCard.swift.", "Keep the 3D Song Dynasty Guardian Pass card on both Android and iOS."))
    if android_events.exists() and "LinearProgressIndicator(" in android_events.read_text(encoding="utf-8"):
        errors.append(fail("MOBILE_UI_NO_CLIP_REGRESSION", "Android EventsScreen.kt regressed to Material 3 LinearProgressIndicator (causes right-end stop-dot visual bug).", "Use custom capsule ShieldProgressBar instead of Material 3 LinearProgressIndicator."))
    if android_rules.exists():
        ar_text = android_rules.read_text(encoding="utf-8")
        if "claudeusercontent.com" not in ar_text or "claude.com" not in ar_text:
            errors.append(fail("MOBILE_UI_NO_CLIP_REGRESSION", "Android RulesScreen.kt syntax highlighter missed claudeusercontent.com or claude.com.", "Highlight all Claude/Anthropic rule domains consistently in RulesScreen.kt."))
