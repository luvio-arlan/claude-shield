"""Mobile one-tap setup, honest serial and plain-copy guardrails (v5.0.3 field-test regressions).

Each rule pins a bug a real user hit on Android and that iOS must never re-grow:
- A rule *fragment* deep-link-installed as a whole profile → FlClash "proxy [Claude] not found".
- `NO.····` rendered as if it were a serial number when the registry was unreachable.
- A generic checkmark shield instead of the real app icon on the home screen.
- Engineering jargon (四源 / EDNS / 物理容器 …) in user-facing copy.
"""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403

_ANDROID = ROOT / "mobile" / "android" / "app" / "src" / "main"
_ANDROID_PKG = _ANDROID / "java" / "com" / "claudeshield" / "mobile"
_IOS = ROOT / "mobile" / "ios" / "ClaudeShieldMobile"
_RELAY_CLAIM = "https://check.claudeshield.cn/api/guardian/claim"
_ORIGIN_CLAIM = "https://claudeshield.cn/api/guardian/claim"
_JARGON = ("四源", "EDNS", "原子", "物理容器", "零隐私", "回环", "物理分身")


def _read(path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except OSError:
        return ""


def _string_literals(src: str) -> list[str]:
    """User-visible string literals only (comments stripped first)."""
    no_comments = re.sub(r"//[^\n]*", "", src)
    no_comments = re.sub(r"/\*.*?\*/", "", no_comments, flags=re.S)
    return re.findall(r'"((?:[^"\\\n]|\\.)*)"', no_comments)


def check_mobile_onetap_and_honest_ui(errors: list[str]) -> None:
    core_rules = _read(ROOT / "core" / "src" / "mobile" / "rules.rs")
    kt_detector = _read(_ANDROID_PKG / "core" / "LocalProxyAppDetector.kt")
    kt_vm = _read(_ANDROID_PKG / "ui" / "viewmodel" / "ShieldViewModel.kt")
    kt_handoff = _read(_ANDROID_PKG / "core" / "LocalRuleHandoffServer.kt")
    sw_handoff = _read(_IOS / "Core" / "LocalRuleHandoffServer.swift")
    sw_onetap = _read(_IOS / "UI" / "ShieldMobileViewModelOneTap.swift")

    # 1. MOBILE_ONETAP_MANAGED_PROFILE — one-tap installs a COMPLETE profile, never a fragment.
    if "pub fn generate_clash_managed_profile" not in core_rules or "proxy-providers:" not in core_rules or "MATCH," not in core_rules:
        errors.append(fail("MOBILE_ONETAP_MANAGED_PROFILE", "core/src/mobile/rules.rs lost generate_clash_managed_profile (proxy-providers + MATCH).", "One-tap must build a complete mihomo profile that wraps the user's subscription; fragments reference groups the client lacks."))
    if "fun launchDirectImport" in kt_detector or "fun launchManagedImport" not in kt_detector:
        errors.append(fail("MOBILE_ONETAP_MANAGED_PROFILE", "Android LocalProxyAppDetector.kt deep-link-installs rule fragments (launchDirectImport) or lost launchManagedImport.", "Install only generateClashProfile() output via launchManagedImport; fragments are copy-and-open only."))
    if "generateClashProfile(" not in kt_vm or "generateClashProfile(" not in sw_onetap or "launchManagedImport(" not in sw_onetap:
        errors.append(fail("MOBILE_ONETAP_MANAGED_PROFILE", "Android/iOS one-tap setup no longer generates the managed profile before launching the client.", "startOneTapSetup must call generateClashProfile(...) then launchManagedImport(...) on both platforms."))

    # 2. MOBILE_HANDOFF_DELIVERY_PROOF — success means the client actually downloaded the profile.
    for name, handoff, flow in (("Android", kt_handoff, kt_vm), ("iOS", sw_handoff, sw_onetap)):
        if "isDelivered" not in handoff or "isDelivered(" not in flow:
            errors.append(fail("MOBILE_HANDOFF_DELIVERY_PROOF", f"{name} one-tap reports success without polling LocalRuleHandoffServer.isDelivered.", "Mark a handoff path delivered only after the GET body is flushed, and gate the RECEIVED stage on isDelivered()."))

    # 3. MOBILE_SERIAL_NO_FAKE_NUMBER — placeholder never shown as a number; claim falls back to the relay.
    kt_events = _read(_ANDROID_PKG / "ui" / "screens" / "EventsScreen.kt")
    sw_events = _read(_IOS / "UI" / "EventsTabView.swift")
    for name, body in (("Android EventsScreen.kt", kt_events), ("iOS EventsTabView.swift", sw_events)):
        if "guardianSerialLabel(" not in body:
            errors.append(fail("MOBILE_SERIAL_NO_FAKE_NUMBER", f"{name} renders the raw serial without guardianSerialLabel().", "Map the `NO.····` placeholder to 编号领取中 / 编号待领取 via guardianSerialLabel()."))
    # Any card argument fed straight from view-model state must go through the label mapper.
    for path in mobile_source_files():
        for m in re.finditer(r"serialText\s*[:=]\s*([^,\n)]+)", _read(path)):
            arg = m.group(1).strip()
            if "guardianSerial" in arg and not arg.startswith("guardianSerialLabel("):
                errors.append(fail("MOBILE_SERIAL_NO_FAKE_NUMBER", f"{path.relative_to(ROOT)} passes raw `{arg}` as serialText.", "Wrap it: guardianSerialLabel(serial, syncing) so the placeholder never looks like a number."))
    for name, body in (
        ("Android GuardianSerialStore.kt", _read(_ANDROID_PKG / "core" / "GuardianSerialStore.kt")),
        ("iOS MobileGuardianSerialStore.swift", _read(_IOS / "Core" / "MobileGuardianSerialStore.swift")),
    ):
        if _ORIGIN_CLAIM not in body or _RELAY_CLAIM not in body:
            errors.append(fail("MOBILE_SERIAL_NO_FAKE_NUMBER", f"{name} must try {_ORIGIN_CLAIM} then {_RELAY_CLAIM}.", "Keep the Cloudflare relay as the registry fallback; it proxies to the same single serial sequence."))
    relay = _read(ROOT / "server" / "phone-check-relay" / "src" / "relay.mjs")
    if "/api/guardian/claim" not in relay or "GUARDIAN_REGISTRY_ORIGIN" not in relay:
        errors.append(fail("MOBILE_SERIAL_NO_FAKE_NUMBER", "phone-check relay no longer proxies /api/guardian/claim to the registry origin.", "Keep proxyGuardianRegistry pass-through in server/phone-check-relay/src/relay.mjs (it never mints serials)."))

    # 4. MOBILE_BRAND_MARK — the real app icon, never a redrawn checkmark shield.
    kt_components = _read(_ANDROID_PKG / "ui" / "components" / "ShieldComponents.kt")
    sw_primitives = _read(_IOS / "UI" / "ShieldMobilePrimitives.swift")
    if "R.drawable.brand_mark" not in kt_components or not (_ANDROID / "res" / "drawable-nodpi" / "brand_mark.png").exists():
        errors.append(fail("MOBILE_BRAND_MARK", "Android ShieldBrandMark no longer draws res/drawable-nodpi/brand_mark.png.", "Render the real app icon via painterResource(R.drawable.brand_mark)."))
    if 'Image("BrandMark")' not in sw_primitives or not (_IOS / "Assets.xcassets" / "BrandMark.imageset" / "BrandMark.png").exists():
        errors.append(fail("MOBILE_BRAND_MARK", "iOS ShieldBrandMark no longer draws the BrandMark asset.", "Render Image(\"BrandMark\") from Assets.xcassets/BrandMark.imageset."))
    for path in mobile_source_files():
        if path.suffix in (".kt", ".swift") and re.search(r"\bAegisEmblem(Badge|Canvas|Shape)\b", _read(path)):
            errors.append(fail("MOBILE_BRAND_MARK", f"{path.relative_to(ROOT)} reintroduced the checkmark AegisEmblem placeholder.", "Use ShieldBrandMark (the real app icon) instead."))

    # 5. MOBILE_PLAIN_COPY — no engineering jargon inside user-visible strings.
    ui_roots = (_ANDROID_PKG / "ui", _ANDROID_PKG / "aegis", _IOS / "UI", _IOS / "Aegis")
    for path in mobile_source_files():
        if path.suffix not in (".kt", ".swift") or not any(str(path).startswith(str(r)) for r in ui_roots):
            continue
        for literal in _string_literals(_read(path)):
            hit = next((j for j in _JARGON if j in literal), None)
            if hit:
                errors.append(fail("MOBILE_PLAIN_COPY", f"{path.relative_to(ROOT)} shows jargon `{hit}` to users: \"{literal[:60]}\".", "Rewrite in plain commercial Chinese (AGENTS.md principle 3); keep technical terms in code comments only."))
                break
