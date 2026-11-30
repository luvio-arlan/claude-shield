"""Honesty & robustness rules from the v4.4 line-by-line review (zero-fake UI, no crash/hang paths)."""

from __future__ import annotations

import re

from .common import *  # noqa: F401,F403


def _read(path) -> str:
    return path.read_text(encoding="utf-8") if path.exists() else ""


def check_review_honesty_and_robustness(errors: list[str]) -> None:
    src = ROOT / "core" / "src"

    # 1. The fraud-breakdown card must show the weights the core really uses.
    intel = _read(src / "purity_intel.rs")
    weights = {
        "scamalytics": re.search(r"Some\(s\) = scamalytics \{\s*entries\.push\(\(s\.min\(100\) as f64, ([0-9.]+)", intel),
        "proxycheck": re.search(r"Some\(s\) = proxycheck \{\s*entries\.push\(\(s\.min\(100\) as f64, ([0-9.]+)", intel),
        "ipquery": re.search(r"Some\(s\) = ipquery \{\s*entries\.push\(\(s\.min\(100\) as f64, ([0-9.]+)", intel),
        "ippure": re.search(r"Some\(s\) = ippure \{\s*entries\.push\(\(s\.min\(100\) as f64, ([0-9.]+)", intel),
    }
    card = _read(APP_SOURCES_DIR / "DashboardPuritySection.swift")
    for key, m in weights.items():
        if not m:
            errors.append(fail("FRAUD_WEIGHT_LABELS", f"Cannot find the {key} weight in purity_intel::fuse_fraud_scores.", "Keep `entries.push((s.min(100) as f64, <weight>, …))` per source."))
            continue
        pct = round(float(m.group(1)) * 100)
        if not re.search(rf'id: "{key}"[^\n]*weightLabel: "权重 {pct}%"', card):
            errors.append(fail("FRAUD_WEIGHT_LABELS", f"DashboardPuritySection shows a {key} weight other than the core's {pct}%.", "Label each source with the exact weight used by `fuse_fraud_scores`."))

    # 2. `/usr/bin/python3` is a CLT install-prompt shim on many Macs.
    vault = _read(src / "app_vault.rs")
    if "/usr/bin/python3" in vault and "developer_python_available()" not in vault:
        errors.append(fail("NO_PYTHON_SHIM_PROMPT", "app_vault.rs runs /usr/bin/python3 without checking the Command Line Tools exist.", "Gate it with `developer_python_available()` (xcode-select -p)."))

    # 3. Text-field ports must never trap in an integer conversion.
    for f in swift_files():
        if re.search(r"Int32\(\s*port\b", f.read_text(encoding="utf-8")):
            errors.append(fail("NO_TRAPPING_PORT_CAST", f"{f.name} converts a user port with Int32(port…), which traps on huge input.", "Range-check 1...65535 before converting."))

    # 4. The CLI fallback may never block its caller forever, nor return a killed child's output.
    bridge = _read(APP_SOURCES_DIR / "RustCoreBridge.swift")
    if "timeout: TimeInterval" not in bridge or "terminationReason == .exit" not in bridge:
        errors.append(fail("CORE_CLI_TIMEOUT", "RustCoreBridge.runCore has no watchdog timeout.", "Terminate the child after `timeout` and return nil unless it exited normally."))

    # 5. Unknown exit time zone is never a green tick.
    for f in swift_files():
        if "timezone_aligned ?? true" in f.read_text(encoding="utf-8"):
            errors.append(fail("TZ_UNKNOWN_NOT_GREEN", f"{f.name} treats a missing purity report as an aligned time zone.", "Use `ip_timezone != nil && timezone_aligned`, and show 待确认 otherwise."))

    # 6. A clean ECS subnet alone never proves where the resolver is.
    if "(None, _) => None" not in _read(src / "dns_leak.rs"):
        errors.append(fail("ECS_ONLY_NOT_VERIFIED", "dns_leak.rs reports resolver geography from an ECS-only answer.", "Leave `geo` empty unless the resolver itself was seen (a leaking ECS subnet is still a leak)."))

    # 7. Aegis privacy count: WebRTC counts only after the in-engine self test.
    engine = _read(BROWSER_SOURCES_DIR / "AegisEngine.swift")
    count = engine[engine.find("var activeShieldCount"):engine.find("func isCoherent")]
    if "webrtcVerifiedOff" not in count or re.search(r"^\s*webrtcDisabled,", count, re.M):
        errors.append(fail("AEGIS_WEBRTC_VERIFIED", "Aegis counts WebRTC as off because a selector exists.", "Count `webrtcVerifiedOff` (self test saw no RTCPeerConnection)."))

    # 8. Aegis must not save a profile's store before its file was read (would wipe history).
    store = _read(BROWSER_SOURCES_DIR / "AegisStore.swift")
    save = store[store.find("private func scheduleSave"):]
    if "loadedProfileID == profileID" not in save[:400]:
        errors.append(fail("AEGIS_STORE_LOAD_BEFORE_SAVE", "AegisStore can save before the profile's store.json finished loading.", "Hold saves until `finishLoad` merged the file (`loadedProfileID == profileID`)."))
