"""Cross-language contracts: DTO/FFI/version parity, toolchain, release, docs."""

from __future__ import annotations

import hashlib
import re
import subprocess

from .common import *  # noqa: F401,F403

LATEST_DOWNLOAD_BASE = "https://github.com/luvio-arlan/claude-shield/releases/latest/download/"
STABLE_ANDROID_ASSET = "Claude-Shield-Android.apk"
STABLE_IOS_ASSET = "Claude-Shield-iOS-unsigned.ipa"


def check_rust_swift_dto_parity(errors: list[str]) -> None:
    if not MODELS_SWIFT.exists():
        errors.append(fail("SWIFT_MODELS_MISSING", "Missing app/Sources/Models.swift.", "Define all Swift DTO models in app/Sources/Models.swift."))
        return
    swift_models = "\n".join(
        p.read_text(encoding="utf-8")
        for p in (MODELS_SWIFT, APP_SOURCES_DIR / "SpacePurifyModels.swift")
        if p.exists()
    )
    all_rust = "\n".join(p.read_text(encoding="utf-8") for p in rust_files())

    dto_pairs = [
        ("ChannelProbe", "ChannelProbeModel"),
        ("ApiLatencyMetrics", "ApiLatencyModel"),
        ("LocalDefenseAudit", "LocalDefenseModel"),
        ("LaunchDesktopOutcome", "LaunchDesktopOutcomeModel"),
        ("KillOutcome", "KillOutcomeModel"),
        ("TelemetryJson", "TelemetrySnapshot"),
        ("RiskFactor", "RiskFactorModel"),
        ("DnsProbeInfo", "DnsProbeModel"),
        ("PurityReport", "PurityReport"),
        ("PatrolReport", "PatrolReportModel"),
        ("DetectResult", "DetectResultModel"),
        ("SetupReport", "SetupReportModel"),
        ("UninstallReport", "UninstallReportModel"),
        ("GateJson", "GateResultModel"),
        ("GateAuditEntry", "GateAuditEntryModel"),
        ("ProxyGateStatus", "ProxyGateStatusModel"),
        ("PfGuardStatus", "PfGuardStatusModel"),
        ("AegisIdentity", "AegisIdentityModel"),
        ("AegisStatus", "AegisStatusModel"),
        ("AegisLaunchOutcome", "AegisLaunchOutcomeModel"),
        ("ProtectionReport", "ProtectionReportModel"),
        ("IdentityProfile", "IdentityProfileModel"),
        ("ProfileStoreSnapshot", "ProfileStoreModel"),
        ("ProfileActionOutcome", "ProfileActionOutcomeModel"),
        ("SpaceSwitchOutcome", "SpaceSwitchOutcomeModel"),
        ("SpaceSwitchInflight", "SpaceSwitchInflightModel"),
        ("SpaceExitMeasurement", "SpaceExitMeasurementModel"),
        ("ShieldEvent", "ShieldEventModel"),
        ("ShieldEventsWeeklySummary", "ShieldEventsWeeklySummaryModel"),
        ("PhoneCheckSession", "PhoneCheckSessionModel"),
        ("PhoneCheckResult", "PhoneCheckResultModel"),
        ("PhoneCheckItem", "PhoneCheckItemModel"),
        ("RiskLevel", "RiskLevelModel"),
        ("NodeSwitchPlan", "NodeSwitchPlanModel"),
        ("NodeSwitchOutcome", "NodeSwitchOutcomeModel"),
        ("NodeSwitchInflight", "NodeSwitchInflightModel"),
        ("MihomoResponse", "MihomoResponseModel"),
        ("PurifyItem", "PurifyItemModel"),
        ("PurifyCategoryReport", "PurifyCategoryModel"),
        ("EnvSecretWarning", "EnvSecretWarningModel"),
        ("PurifyScanReport", "PurifyScanReportModel"),
        ("PurifyStepResult", "PurifyStepResultModel"),
        ("PurifyResidual", "PurifyResidualModel"),
        ("PurifyExecutionReport", "PurifyExecutionReportModel"),
    ]
    for rust_name, swift_name in dto_pairs:
        r_fields = set(parse_rust_struct_fields(all_rust, rust_name))
        s_fields = set(parse_swift_struct_fields(swift_models, swift_name))
        if not r_fields or not s_fields:
            errors.append(
                fail(
                    "RUST_SWIFT_DTO_PARITY",
                    f"Could not locate DTO pair Rust `{rust_name}` ({len(r_fields)} fields) / Swift `{swift_name}` ({len(s_fields)} fields).",
                    "Keep Rust Serialize structs and Swift Codable structs cleanly declared for contract verification.",
                )
            )
            continue
        missing_in_swift = sorted(r_fields - s_fields)
        extra_in_swift = sorted(s_fields - r_fields)
        if missing_in_swift or extra_in_swift:
            errors.append(
                fail(
                    "RUST_SWIFT_DTO_PARITY",
                    f"DTO drift between Rust `{rust_name}` and Swift `{swift_name}`: missing_in_swift={missing_in_swift}, extra_in_swift={extra_in_swift}.",
                    "Update both Rust struct fields and app/Sources/Models.swift together to maintain 1:1 JSON contract parity.",
                )
            )

    # Aegis (browser/Sources/AegisCore.swift) decodes strict SUBSETS of Rust structs.
    aegis_core = BROWSER_SOURCES_DIR / "AegisCore.swift"
    aegis_text = aegis_core.read_text(encoding="utf-8") if aegis_core.exists() else ""
    for rust_name, swift_name, exact in (
        ("AegisIdentity", "AegisIdentityModel", True),
        ("AegisRuntime", "AegisRuntimeModel", True),
        ("GateJson", "AegisExitCheckModel", False),
        ("ProxyGateStatus", "AegisGateStateModel", False),
        ("IdentityProfile", "AegisProfileSummaryModel", False),
        ("ProfileStoreSnapshot", "AegisProfileStoreModel", False),
    ):
        r_fields = set(parse_rust_struct_fields(all_rust, rust_name))
        s_fields = set(parse_swift_struct_fields(aegis_text, swift_name))
        if not r_fields or not s_fields:
            errors.append(fail("AEGIS_DTO_PARITY", f"Could not locate Rust `{rust_name}` / Aegis `{swift_name}`.", "Keep Aegis DTOs declared in browser/Sources/AegisCore.swift."))
            continue
        unknown = sorted(s_fields - r_fields)
        missing = sorted(r_fields - s_fields) if exact else []
        if unknown or missing:
            errors.append(
                fail(
                    "AEGIS_DTO_PARITY",
                    f"Aegis `{swift_name}` drifted from Rust `{rust_name}`: unknown_in_swift={unknown}, missing_in_swift={missing}.",
                    "Aegis DTO fields must exist on the Rust struct (exact match for identity/runtime contracts).",
                )
            )

    rust_regions_match = re.search(r"BLOCKED_CLAUDE_REGIONS\s*:\s*&\[&str\]\s*=\s*&\[([^\]]+)\]", all_rust, re.S)
    swift_regions_match = re.search(r"blockedRegions\s*:\s*Set<String>\s*=\s*\[([^\]]+)\]", swift_models, re.S)
    if rust_regions_match and swift_regions_match:
        r_regs = set(re.findall(r'"([A-Z]{2})"', rust_regions_match.group(1)))
        s_regs = set(re.findall(r'"([A-Z]{2})"', swift_regions_match.group(1)))
        if r_regs != s_regs:
            errors.append(
                fail(
                    "BLOCKED_REGIONS_PARITY",
                    f"Blocked Claude regions drift: Rust={sorted(r_regs)} vs Swift={sorted(s_regs)}.",
                    "Keep BLOCKED_CLAUDE_REGIONS in core/src/purity_score.rs and TelemetrySnapshot.blockedRegions in app/Sources/Models.swift identical.",
                )
            )

    purity_score_rs = (ROOT / "core" / "src" / "purity_score.rs").read_text(encoding="utf-8")
    if "proxy_ok && tun_ok" not in purity_score_rs or "dns_proxy.geo != nil && dns_tun.geo != nil" not in swift_models:
        errors.append(
            fail(
                "DNS_VERIFIED_BOTH_CHANNELS",
                "Rust or Swift DNS verification accepts a single channel instead of requiring BOTH Proxy and TUN geo.",
                "Require both `dns_proxy.geo` and `dns_tun.geo` in core/src/purity_score.rs::is_dns_verified and app/Sources/Models.swift::PurityReport.dnsVerified.",
            )
        )


def check_version_parity(errors: list[str]) -> None:
    cargo_match = re.search(r'^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"', CARGO_TOML.read_text(encoding="utf-8"), re.M)
    if not cargo_match:
        errors.append(fail("VERSION_PARITY", "Could not parse version from core/Cargo.toml.", "Set `version = \"x.y.z\"` in core/Cargo.toml."))
        return
    ver = cargo_match.group(1)
    major_minor = ".".join(ver.split(".")[:2])

    if UPDATER_SWIFT.exists():
        u_text = UPDATER_SWIFT.read_text(encoding="utf-8")
        if f'return "{ver}"' not in u_text:
            errors.append(
                fail(
                    "VERSION_PARITY",
                    f"Fallback version in app/Sources/Updater.swift does not match core/Cargo.toml (`{ver}`).",
                    f'Update `AppReleaseConfig.currentVersion` fallback in app/Sources/Updater.swift to `return "{ver}"`.',
                )
            )

    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    for fname in (f"Claude-Shield-v{ver}-macOS-arm64.dmg", f"Claude-Shield-v{ver}-Windows-x64-Setup.exe"):
        if fname not in readme:
            errors.append(
                fail(
                    "VERSION_PARITY",
                    f"README.md download filename does not reference `{fname}`.",
                    f"Update README.md release references to v{ver} / v{major_minor}.",
                )
            )

    skill = (ROOT / "SKILL.md").read_text(encoding="utf-8")
    if (
        f"v{major_minor}" not in skill
        or f"Claude-Shield-v{ver}-macOS-arm64.dmg" not in skill
        or f"Claude-Shield-v{ver}-Windows-x64-Setup.exe" not in skill
    ):
        errors.append(
            fail(
                "VERSION_PARITY",
                f"SKILL.md does not reference `v{major_minor}`, `Claude-Shield-v{ver}-macOS-arm64.dmg`, and `Claude-Shield-v{ver}-Windows-x64-Setup.exe`.",
                f"Update SKILL.md version header and dual-OS download filenames to v{ver} / v{major_minor}.",
            )
        )

    site_html = ROOT / "site" / "index.html"
    if site_html.exists():
        html_text = site_html.read_text(encoding="utf-8")
        for expected_url in (
            f"releases/download/v{ver}/Claude-Shield-v{ver}-macOS-arm64.dmg",
            f"releases/download/v{ver}/Claude-Shield-v{ver}-macOS-arm64.zip",
            f"releases/download/v{ver}/Claude-Shield-v{ver}-Windows-x64-Setup.exe",
            f"releases/download/v{ver}/Claude-Shield-v{ver}-Windows-x64.zip",
            f"releases/download/v{ver}/Claude-Shield-v{ver}-Android.apk",
            f"releases/download/v{ver}/Claude-Shield-v{ver}-iOS-unsigned.ipa",
        ):
            if expected_url not in html_text:
                errors.append(
                    fail(
                        "VERSION_PARITY",
                        f"site/index.html download link is missing `{expected_url}`.",
                        f"Update site/index.html macOS, Windows, Android & iOS links (and SHA-256 hashes + QR SVGs) to v{ver}.",
                    )
                )
        # Mobile QR codes encode version-less `releases/latest/download/` URLs, so a page cached
        # from an older release can never scan to a 404 (v5.0.2 shipped Mac assets only).
        # Every release must therefore also upload these stable asset names (publish-release.sh).
        for qr_name, stable_asset in (("qr-android.svg", STABLE_ANDROID_ASSET), ("qr-ios.svg", STABLE_IOS_ASSET)):
            qr_path = ROOT / "site" / "assets" / qr_name
            stable_url = f"{LATEST_DOWNLOAD_BASE}{stable_asset}"
            if not qr_path.exists():
                errors.append(
                    fail(
                        "SITE_MOBILE_QR_MISSING",
                        f"Missing offline mobile download QR SVG `site/assets/{qr_name}`.",
                        f"Keep a crisp SVG QR code at site/assets/{qr_name} encoding `{stable_url}`.",
                    )
                )
                continue
            qr_bytes = qr_path.read_bytes()
            qr_text = qr_bytes.decode("utf-8")
            if f'data-url="{stable_url}"' not in qr_text or "releases/download/v" in qr_text:
                errors.append(
                    fail(
                        "SITE_MOBILE_QR_STABLE_URL",
                        f"`site/assets/{qr_name}` must encode the version-less `{stable_url}` (declared in `data-url`).",
                        "Regenerate the QR from the stable latest/download URL and decode it before committing; never encode a versioned URL.",
                    )
                )
            # LF-normalised: Windows CI checks out CRLF, but the site is served with LF (as committed).
            digest = hashlib.sha256(qr_bytes.replace(b"\r\n", b"\n")).hexdigest()[:8]
            if f"assets/{qr_name}?v={digest}" not in html_text:
                errors.append(
                    fail(
                        "SITE_MOBILE_QR_CACHE_BUST",
                        f"site/index.html must load `assets/{qr_name}?v={digest}` (first 8 hex of the SVG's SHA-256) because nginx caches `/assets/` for 30 days.",
                        f"Update the img src to `assets/{qr_name}?v={digest}` so returning visitors never scan a stale QR code.",
                    )
                )

    site_llms = ROOT / "site" / "llms.txt"
    if site_llms.exists():
        llms_text = site_llms.read_text(encoding="utf-8")
        if (
            f"v{ver}" not in llms_text
            or f"Claude-Shield-v{ver}-macOS-arm64.dmg" not in llms_text
            or f"Claude-Shield-v{ver}-Windows-x64-Setup.exe" not in llms_text
        ):
            errors.append(
                fail(
                    "VERSION_PARITY",
                    f"site/llms.txt is out of sync with v{ver}.",
                    f"Update site/llms.txt version and dual-OS download filenames to v{ver}.",
                )
            )

    for win_ver_file, needle in (
        (ROOT / "windows" / "app" / "src-tauri" / "Cargo.toml", f'version = "{ver}"'),
        (ROOT / "windows" / "app" / "src-tauri" / "tauri.conf.json", f'"version": "{ver}"'),
        (ROOT / "windows" / "aegis" / "Cargo.toml", f'version = "{ver}"'),
    ):
        if win_ver_file.exists() and needle not in win_ver_file.read_text(encoding="utf-8"):
            errors.append(
                fail(
                    "VERSION_PARITY",
                    f"{win_ver_file.relative_to(ROOT)} version does not match core/Cargo.toml (`{ver}`).",
                    f"Update {win_ver_file.relative_to(ROOT)} to `{ver}`.",
                )
            )


def check_toolchain_single_source(errors: list[str]) -> None:
    if not TOOLCHAIN_SH.exists():
        errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", "Missing scripts/toolchain.sh.", "Keep all swiftc flags, frameworks and Info.plist templates in scripts/toolchain.sh."))
        return
    toolchain = TOOLCHAIN_SH.read_text(encoding="utf-8")
    for sh_path in (BUILD_SH, CHECK_SH, INSTALL_SH, DEV_RELOAD_SH):
        if not sh_path.exists():
            errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", f"Missing {sh_path.relative_to(ROOT)}.", "Restore the script; it must source scripts/toolchain.sh."))
            continue
        text = sh_path.read_text(encoding="utf-8")
        rel = sh_path.relative_to(ROOT)
        if 'source "${SCRIPT_DIR}/toolchain.sh"' not in text:
            errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", f"{rel} does not source scripts/toolchain.sh.", 'Add `source "${SCRIPT_DIR}/toolchain.sh"` and use shield_swiftc / aegis_swiftc.'))
        if re.search(r"-framework\s+\w+", text) or re.search(r"^\s*swiftc\s", text, re.M):
            errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", f"{rel} hardcodes swiftc/-framework flags.", "Compile only through shield_swiftc / aegis_swiftc from scripts/toolchain.sh."))
    if "-framework WebKit" not in toolchain.split("AEGIS_FRAMEWORKS=", 1)[-1].split("\n", 1)[0]:
        errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", "AEGIS_FRAMEWORKS does not include WebKit.", "Aegis is a WebKit app: keep `-framework WebKit` in AEGIS_FRAMEWORKS."))
    for ci_needle in ("aegis_swiftc -typecheck", "shield_swiftc -typecheck"):
        if ci_needle not in CHECK_SH.read_text(encoding="utf-8"):
            errors.append(fail("TOOLCHAIN_SINGLE_SOURCE", f"scripts/check.sh is missing `{ci_needle}`.", "Typecheck BOTH apps in the single quality gate."))


def check_ffi_header_parity(errors: list[str]) -> None:
    header = FFI_HEADER.read_text(encoding="utf-8") if FFI_HEADER.exists() else ""
    declared = set(re.findall(r"\b(claude_shield_[a-z0-9_]+)\s*\(", header))
    # The C ABI lives in core/src/ffi.rs plus cohesive split-outs (core/src/ffi_*.rs).
    ffi_files = [ROOT / "core" / "src" / "ffi.rs"] + sorted((ROOT / "core" / "src").glob("ffi_*.rs"))
    ffi_rs = "\n".join(p.read_text(encoding="utf-8") for p in ffi_files if p.exists())
    exported = set(re.findall(r'#\[no_mangle\]\s*pub\s+(?:unsafe\s+)?extern\s+"C"\s+fn\s+(claude_shield_[a-z0-9_]+)', ffi_rs))
    if declared != exported:
        errors.append(
            fail(
                "FFI_HEADER_PARITY",
                f"ClaudeShieldCore.h vs core/src/ffi*.rs drift: header_only={sorted(declared - exported)}, rust_only={sorted(exported - declared)}.",
                "Declare every #[no_mangle] export in app/Sources/ClaudeShieldCore.h (and remove stale declarations) so both apps link cleanly.",
            )
        )


def check_shell_and_single_rule_entry(errors: list[str]) -> None:
    import os
    import shutil

    bash_bin = "bash"
    if os.name == "nt":
        git_bash = pathlib.Path(r"C:\Program Files\Git\bin\bash.exe")
        if git_bash.exists():
            bash_bin = str(git_bash)
        else:
            found = shutil.which("bash")
            if found:
                bash_bin = found
    for sh in sorted((ROOT / "scripts").glob("*.sh")):
        proc = subprocess.run([bash_bin, "-n", str(sh)], capture_output=True, text=True)
        if proc.returncode != 0:
            errors.append(fail("SHELL_SYNTAX", f"Syntax error in {sh.relative_to(ROOT)}: {proc.stderr.strip()}", "Fix bash syntax errors before committing."))
        if re.search(r"\b(pkill|pgrep)\b", sh.read_text(encoding="utf-8")):
            errors.append(fail("NO_PKILL_PGREP", f"{sh.relative_to(ROOT)} uses pkill/pgrep.", "Use `quit_process` from scripts/toolchain.sh or `killall`."))

    if not (ROOT / "AGENTS.md").exists():
        errors.append(fail("SINGLE_AI_RULE_ENTRY", "Missing AGENTS.md at repo root.", "Maintain AGENTS.md as the single AI rule entry."))
    for forbidden in (ROOT / "CLAUDE.md", ROOT / ".cursorrules", ROOT / ".cursor" / "rules"):
        if forbidden.exists():
            errors.append(fail("SINGLE_AI_RULE_ENTRY", f"Found duplicate rule file/dir `{forbidden.relative_to(ROOT)}`.", "Keep AGENTS.md as the sole AI rule entry."))


def check_line_ratchet_and_markers(errors: list[str]) -> None:
    markers = "|".join(m.upper() for m in ("todo", "fixme", "hack", "xxx"))
    todo_re = re.compile(rf"\b({markers})\b")
    for path in [*swift_files(), *browser_swift_files(), *rust_files(), *mobile_source_files()]:
        rel = path.relative_to(ROOT).as_posix()
        lines = path.read_text(encoding="utf-8").splitlines()
        limit = LINE_RATCHET.get(rel, DEFAULT_MAX_LINES)
        if len(lines) > limit:
            errors.append(fail("FILE_LINE_RATCHET", f"{rel} has {len(lines)} lines (ceiling: {limit}).", "Split cohesive modules instead of growing monolithic files."))
        for idx, line in enumerate(lines, start=1):
            if todo_re.search(line):
                errors.append(fail("NO_STALE_MARKER", f"Found stale marker at {rel}:{idx}: {line.strip()}", "Resolve the item instead of leaving stale markers in source."))


def check_readme_boundary(errors: list[str]) -> None:
    """Marketing copy must not promise effects beyond the network/runtime layer: README and SKILL.md
    have to keep the honest capability-boundary section (payment, phone, behaviour are the user's)."""
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    skill = (ROOT / "SKILL.md").read_text(encoding="utf-8")
    if "## 能力边界" not in readme or "只做一件事" not in readme:
        errors.append(fail("README_BOUNDARY", "README.md lost the `## 能力边界` section / `只做一件事` statement.", "Restore the capability-boundary section in README.md; never promise effects outside the network layer."))
    for must in ("付款卡", "手机号", "使用政策"):
        if must not in readme or must not in skill:
            errors.append(fail("README_BOUNDARY", f"README.md / SKILL.md capability boundary no longer mentions `{must}`.", "Keep the user-owned risk factors (payment card, phone number, usage policy) listed in both files."))


def check_release_signing(errors: list[str]) -> None:
    """Developer ID + notarization stay opt-in and fail closed; signing secrets never enter the repo."""
    build = BUILD_SH.read_text(encoding="utf-8")
    if "set -euo pipefail" not in build:
        errors.append(fail("RELEASE_NOTARIZE_FAIL_CLOSED", "scripts/build-release.sh lost `set -euo pipefail`.", "Keep strict mode so any notarization step failure aborts the release."))
    submit = build.find("notarytool submit")
    if submit == -1 or build.find("stapler validate", submit) == -1:
        errors.append(fail("RELEASE_NOTARIZE_FAIL_CLOSED", "scripts/build-release.sh must run `stapler validate` after `notarytool submit`.", "Use `notarize_and_staple` (submit --wait → staple → validate)."))
    if build.find("shasum") < build.rfind("stapler"):
        errors.append(fail("RELEASE_NOTARIZE_FAIL_CLOSED", "SHA256SUMS is computed before notarization/stapling finished.", "Compute SHA256SUMS last, after every artifact is stapled."))
    tool = TOOLCHAIN_SH.read_text(encoding="utf-8")
    sign_body = tool[tool.find("sign_shield_bundle() {"):tool.find("signing_team_id() {")]
    dev_branch = sign_body[sign_body.find("return 0"):]
    if "SHIELD_SIGN_IDENTITY" not in sign_body or "--deep --sign -" not in sign_body:
        errors.append(fail("RELEASE_SIGN_OPT_IN", "toolchain.sh signing must default to ad-hoc and only use Developer ID when SHIELD_SIGN_IDENTITY is set.", "Keep `sign_shield_bundle` with the ad-hoc fallback."))
    if "--options runtime" not in dev_branch or "--timestamp" not in dev_branch or any("--deep" in ln and "--verify" not in ln for ln in dev_branch.splitlines()):
        errors.append(fail("RELEASE_SIGN_INSIDE_OUT", "Developer ID signing must be inside-out with hardened runtime + timestamp and no `--deep`.", "Sign Aegis.app → claude-shield-core → main app individually with `--options runtime --timestamp`."))
    pf = (ROOT / "core" / "src" / "pf_guard.rs").read_text(encoding="utf-8")
    if "pf_sign_verify::enforce_installed_helper" not in pf:
        errors.append(fail("PF_HELPER_SIGNATURE", "pf_guard.rs no longer verifies the installed root helper signature.", "Call `crate::pf_sign_verify::enforce_installed_helper(PF_HELPER_PATH)` after the permission check."))

    secret_re = re.compile(r"(--password\b|\.p12\b|AC_PASSWORD|-p 密码)")
    exempt = {"scripts/garden-guard.py", "scripts/garden_guard/contracts.py"}
    tracked = subprocess.run(["git", "ls-files"], cwd=ROOT, capture_output=True, text=True, check=False).stdout.split()
    for rel in tracked:
        path = ROOT / rel
        if rel in exempt or not path.is_file() or path.suffix in {".png", ".icns", ".jpg", ".mp4", ".lock"}:
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        m = secret_re.search(text)
        if m:
            errors.append(fail("NO_SIGNING_SECRETS", f"{rel} contains signing-secret pattern `{m.group(0)}`.", "Use `notarytool store-credentials` keychain profiles via SHIELD_NOTARY_PROFILE; never commit passwords or .p12 files."))


def check_risk_scale_parity(errors: list[str]) -> None:
    """ONE exposure-risk scale for Mac + phone: same grade thresholds, same colors, honest copy."""
    rl = ROOT / "core" / "src" / "risk_level.rs"
    if not rl.exists():
        errors.append(fail("RISK_SCALE_PARITY", "core/src/risk_level.rs is missing.", "Keep the shared risk scale in core/src/risk_level.rs."))
        return
    rust = rl.read_text(encoding="utf-8")
    models = MODELS_SWIFT.read_text(encoding="utf-8")
    for g in ("S", "A", "B", "C"):
        r = re.search(rf"GRADE_{g}_MIN:\s*u8\s*=\s*(\d+)", rust)
        s = re.search(rf"static let grade{g}Min\s*=\s*(\d+)", models)
        if not r or not s or r.group(1) != s.group(1):
            errors.append(fail("RISK_SCALE_PARITY", f"Grade {g} threshold differs between risk_level.rs and Models.swift.", "Keep RiskLevelModel.grade*Min identical to Rust GRADE_*_MIN."))
    a_min = re.search(r"GRADE_A_MIN:\s*u8\s*=\s*(\d+)", rust)
    safe = re.search(r"safePurityThreshold\s*=\s*(\d+)", models)
    theme = (APP_SOURCES_DIR / "ThemeAndComponents.swift").read_text(encoding="utf-8")
    b_min = re.search(r"GRADE_B_MIN:\s*u8\s*=\s*(\d+)", rust)
    if not (a_min and safe and a_min.group(1) == safe.group(1)) or not (b_min and f"score >= {b_min.group(1)}" in theme):
        errors.append(fail("RISK_SCALE_PARITY", "Purity colors no longer follow the shared A/B thresholds.", "Green from GRADE_A_MIN (safePurityThreshold), amber from GRADE_B_MIN, red below."))
    score_rs = (ROOT / "core" / "src" / "purity_score.rs").read_text(encoding="utf-8")
    verdict_rs = (ROOT / "core" / "src" / "phone_check_verdict.rs").read_text(encoding="utf-8")
    if "risk_level::level_for" not in score_rs or "level_for" not in verdict_rs:
        errors.append(fail("RISK_SCALE_PARITY", "Mac purity or phone check computes its own grade.", "Both must call crate::risk_level::level_for."))
    copy = rust + (ROOT / "core" / "assets" / "phone-check.html").read_text(encoding="utf-8")
    copy_only = "\n".join(l for l in copy.splitlines() if "assert" not in l)
    for banned in ("不会封号", "绝不封号", "99% 安全", "100% 安全", "永不封"):
        if banned in copy_only:
            errors.append(fail("RISK_SCALE_PARITY", f"Risk copy promises `{banned}`.", "Judge the network layer only; never promise an account will not be banned (README 能力边界)."))


def check_core_deployment_target(errors: list[str]) -> None:
    """The Rust core must target the same minimum macOS as the app, and a release must refuse a
    staticlib whose objects (Homebrew-built std) require a newer macOS."""
    tc = (ROOT / "scripts" / "toolchain.sh").read_text(encoding="utf-8")
    m = re.search(r'^SHIELD_MIN_MACOS="([0-9.]+)"', tc, re.M)
    cfg = ROOT / "core" / ".cargo" / "config.toml"
    cfg_text = cfg.read_text(encoding="utf-8") if cfg.exists() else ""
    v = re.search(r'MACOSX_DEPLOYMENT_TARGET\s*=\s*\{\s*value\s*=\s*"([0-9.]+)"', cfg_text)
    if not m or not v or v.group(1) != m.group(1):
        errors.append(fail("CORE_DEPLOYMENT_TARGET_PARITY", "core/.cargo/config.toml MACOSX_DEPLOYMENT_TARGET differs from SHIELD_MIN_MACOS.", "Keep both at the same value so a plain `cargo build` never targets the host macOS."))
    if '"${HOME}/.cargo/bin/cargo"' not in tc:
        errors.append(fail("CORE_DEPLOYMENT_TARGET_PARITY", "scripts/toolchain.sh no longer prefers the rustup toolchain over Homebrew's rust.", "Prepend ~/.cargo/bin to PATH when rustup's cargo exists (Homebrew builds std for the host macOS)."))
    rel = (ROOT / "scripts" / "build-release.sh").read_text(encoding="utf-8")
    if "verify_core_min_macos strict" not in rel:
        errors.append(fail("CORE_DEPLOYMENT_TARGET_PARITY", "build-release.sh no longer verifies the staticlib's minimum macOS.", "Call `verify_core_min_macos strict` right after the release cargo build."))
