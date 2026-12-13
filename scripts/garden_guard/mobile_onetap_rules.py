"""Mobile one-tap setup, honest serial and plain-copy guardrails."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403

_ANDROID = ROOT / "mobile" / "android" / "app" / "src" / "main"
_ANDROID_PKG = _ANDROID / "java" / "com" / "claudeshield" / "mobile"
_IOS = ROOT / "mobile" / "ios" / "ClaudeShieldMobile"
_JARGON = ("四源", "EDNS", "原子", "物理容器", "零隐私", "回环", "物理分身")


def _string_literals(src: str) -> list[str]:
    """User-visible string literals only (comments stripped first)."""
    no_comments = re.sub(r"//[^\n]*", "", src)
    no_comments = re.sub(r"/\*.*?\*/", "", no_comments, flags=re.S)
    return re.findall(r'"((?:[^"\\\n]|\\.)*)"', no_comments)


def _check_onetap_profile_and_handoff(errors: list[str]) -> None:
    core_rules = read_text(ROOT / "core" / "src" / "mobile" / "rules.rs")
    kt_detector = read_text(_ANDROID_PKG / "core" / "LocalProxyAppDetector.kt")
    kt_vm = read_text(_ANDROID_PKG / "ui" / "viewmodel" / "ShieldViewModel.kt")
    kt_handoff = read_text(_ANDROID_PKG / "core" / "LocalRuleHandoffServer.kt")
    sw_handoff = read_text(_IOS / "Core" / "LocalRuleHandoffServer.swift")
    sw_onetap = read_text(_IOS / "UI" / "ShieldMobileViewModelOneTap.swift")

    if not has_all(core_rules, "pub fn generate_clash_managed_profile", "proxy-providers:", "MATCH,"):
        errors.append(fail("MOBILE_ONETAP_MANAGED_PROFILE", "core/src/mobile/rules.rs lost generate_clash_managed_profile (proxy-providers + MATCH).", "One-tap must build a complete mihomo profile that wraps the user's subscription; fragments reference groups the client lacks."))
    if "fun launchDirectImport" in kt_detector or "fun launchManagedImport" not in kt_detector:
        errors.append(fail("MOBILE_ONETAP_MANAGED_PROFILE", "Android LocalProxyAppDetector.kt deep-link-installs rule fragments (launchDirectImport) or lost launchManagedImport.", "Install only generateClashProfile() output via launchManagedImport; fragments are copy-and-open only."))
    if not (has_all(kt_vm, "generateClashProfile(") and has_all(sw_onetap, "generateClashProfile(", "launchManagedImport(")):
        errors.append(fail("MOBILE_ONETAP_MANAGED_PROFILE", "Android/iOS one-tap setup no longer generates the managed profile before launching the client.", "startOneTapSetup must call generateClashProfile(...) then launchManagedImport(...) on both platforms."))

    for name, handoff, flow in (("Android", kt_handoff, kt_vm), ("iOS", sw_handoff, sw_onetap)):
        if "isDelivered" not in handoff or "isDelivered(" not in flow:
            errors.append(fail("MOBILE_HANDOFF_DELIVERY_PROOF", f"{name} one-tap reports success without polling LocalRuleHandoffServer.isDelivered.", "Mark a handoff path delivered only after the GET body is flushed, and gate the RECEIVED stage on isDelivered()."))


def _check_serial_and_brand_mark(errors: list[str]) -> None:
    kt_events = read_text(_ANDROID_PKG / "ui" / "screens" / "EventsScreen.kt")
    sw_events = read_text(_IOS / "UI" / "EventsTabView.swift")
    for name, body in (("Android EventsScreen.kt", kt_events), ("iOS EventsTabView.swift", sw_events)):
        if "guardianSerialLabel(" not in body:
            errors.append(fail("MOBILE_SERIAL_NO_FAKE_NUMBER", f"{name} renders the raw serial without guardianSerialLabel().", "Map the `NO.····` placeholder to 编号领取中 / 编号待领取 via guardianSerialLabel()."))
    _check_mobile_serial_and_emblem_scan(errors)
    kt_components = read_text(_ANDROID_PKG / "ui" / "components" / "ShieldComponents.kt")
    sw_primitives = read_text(_IOS / "UI" / "ShieldMobilePrimitives.swift")
    if "R.drawable.brand_mark" not in kt_components or not (_ANDROID / "res" / "drawable-nodpi" / "brand_mark.png").exists():
        errors.append(fail("MOBILE_BRAND_MARK", "Android ShieldBrandMark no longer draws res/drawable-nodpi/brand_mark.png.", "Render the real app icon via painterResource(R.drawable.brand_mark)."))
    if 'Image("BrandMark")' not in sw_primitives or not (_IOS / "Assets.xcassets" / "BrandMark.imageset" / "BrandMark.png").exists():
        errors.append(fail("MOBILE_BRAND_MARK", "iOS ShieldBrandMark no longer draws the BrandMark asset.", "Render Image(\"BrandMark\") from Assets.xcassets/BrandMark.imageset."))


def _check_mobile_serial_and_emblem_scan(errors: list[str]) -> None:
    for path in mobile_source_files():
        text = read_text(path)
        for m in re.finditer(r"serialText\s*[:=]\s*([^,\n)]+)", text):
            arg = m.group(1).strip()
            if "guardianSerial" in arg and not arg.startswith("guardianSerialLabel("):
                errors.append(fail("MOBILE_SERIAL_NO_FAKE_NUMBER", f"{path.relative_to(ROOT)} passes raw `{arg}` as serialText.", "Wrap it: guardianSerialLabel(serial, syncing) so the placeholder never looks like a number."))
        if path.suffix in (".kt", ".swift") and re.search(r"\bAegisEmblem(Badge|Canvas|Shape)\b", text):
            errors.append(fail("MOBILE_BRAND_MARK", f"{path.relative_to(ROOT)} reintroduced the checkmark AegisEmblem placeholder.", "Use ShieldBrandMark (the real app icon) instead."))


def _check_mobile_plain_copy(errors: list[str]) -> None:
    ui_roots = (_ANDROID_PKG / "ui", _ANDROID_PKG / "aegis", _IOS / "UI", _IOS / "Aegis")
    for path in mobile_source_files():
        if path.suffix not in (".kt", ".swift") or not any(str(path).startswith(str(r)) for r in ui_roots):
            continue
        for literal in _string_literals(read_text(path)):
            hit = next((j for j in _JARGON if j in literal), None)
            if hit:
                errors.append(fail("MOBILE_PLAIN_COPY", f"{path.relative_to(ROOT)} shows jargon `{hit}` to users: \"{literal[:60]}\".", "Rewrite in plain commercial Chinese (AGENTS.md principle 3); keep technical terms in code comments only."))
                break


def check_mobile_onetap_and_honest_ui(errors: list[str]) -> None:
    _check_onetap_profile_and_handoff(errors)
    _check_serial_and_brand_mark(errors)
    _check_mobile_plain_copy(errors)
