"""Cross-language contracts: DTO/FFI/version parity, toolchain, release, docs."""

from __future__ import annotations

import re
import subprocess

from .common import *  # noqa: F401,F403



_RUST_SWIFT_DTO_PAIRS = (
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
)

_AEGIS_DTO_SPECS = (
    ("AegisIdentity", "AegisIdentityModel", True),
    ("AegisRuntime", "AegisRuntimeModel", True),
    ("GateJson", "AegisExitCheckModel", False),
    ("ProxyGateStatus", "AegisGateStateModel", False),
    ("IdentityProfile", "AegisProfileSummaryModel", False),
    ("ProfileStoreSnapshot", "AegisProfileStoreModel", False),
)


def _check_dto_pair_list(all_rust: str, swift_models: str, errors: list[str]) -> None:
    for rust_name, swift_name in _RUST_SWIFT_DTO_PAIRS:
        r_fields = set(parse_rust_struct_fields(all_rust, rust_name))
        s_fields = set(parse_swift_struct_fields(swift_models, swift_name))
        if not r_fields or not s_fields:
            errors.append(fail("RUST_SWIFT_DTO_PARITY", f"Could not locate DTO pair Rust `{rust_name}` ({len(r_fields)} fields) / Swift `{swift_name}` ({len(s_fields)} fields).", "Keep Rust Serialize structs and Swift Codable structs cleanly declared for contract verification."))
            continue
        missing_in_swift = sorted(r_fields - s_fields)
        extra_in_swift = sorted(s_fields - r_fields)
        if missing_in_swift or extra_in_swift:
            errors.append(fail("RUST_SWIFT_DTO_PARITY", f"DTO drift between Rust `{rust_name}` and Swift `{swift_name}`: missing_in_swift={missing_in_swift}, extra_in_swift={extra_in_swift}.", "Update both Rust struct fields and app/Sources/State/Models.swift together to maintain 1:1 JSON contract parity."))


def _check_aegis_subset_dtos(all_rust: str, errors: list[str]) -> None:
    aegis_text = read_text(BROWSER_SOURCES_DIR / "AegisCore.swift")
    for rust_name, swift_name, exact in _AEGIS_DTO_SPECS:
        r_fields = set(parse_rust_struct_fields(all_rust, rust_name))
        s_fields = set(parse_swift_struct_fields(aegis_text, swift_name))
        if not r_fields or not s_fields:
            errors.append(fail("AEGIS_DTO_PARITY", f"Could not locate Rust `{rust_name}` / Aegis `{swift_name}`.", "Keep Aegis DTOs declared in browser/Sources/AegisCore.swift."))
            continue
        unknown = sorted(s_fields - r_fields)
        missing = sorted(r_fields - s_fields) if exact else []
        if unknown or missing:
            errors.append(fail("AEGIS_DTO_PARITY", f"Aegis `{swift_name}` drifted from Rust `{rust_name}`: unknown_in_swift={unknown}, missing_in_swift={missing}.", "Aegis DTO fields must exist on the Rust struct (exact match for identity/runtime contracts)."))


def check_rust_swift_dto_parity(errors: list[str]) -> None:
    if not MODELS_SWIFT.exists():
        errors.append(fail("SWIFT_MODELS_MISSING", "Missing app/Sources/State/Models.swift.", "Define all Swift DTO models in app/Sources/State/Models.swift."))
        return
    swift_models = "\n".join(read_text(p) for p in (MODELS_SWIFT, app_file("SpacePurifyModels.swift")))
    all_rust = "\n".join(p.read_text(encoding="utf-8") for p in rust_files())
    _check_dto_pair_list(all_rust, swift_models, errors)
    _check_aegis_subset_dtos(all_rust, errors)

    rust_regions_match = re.search(r"BLOCKED_CLAUDE_REGIONS\s*:\s*&\[&str\]\s*=\s*&\[([^\]]+)\]", all_rust, re.S)
    swift_regions_match = re.search(r"blockedRegions\s*:\s*Set<String>\s*=\s*\[([^\]]+)\]", swift_models, re.S)
    if rust_regions_match and swift_regions_match:
        r_regs = set(re.findall(r'"([A-Z]{2})"', rust_regions_match.group(1)))
        s_regs = set(re.findall(r'"([A-Z]{2})"', swift_regions_match.group(1)))
        if r_regs != s_regs:
            errors.append(fail("BLOCKED_REGIONS_PARITY", f"Blocked Claude regions drift: Rust={sorted(r_regs)} vs Swift={sorted(s_regs)}.", "Keep BLOCKED_CLAUDE_REGIONS in core/src/purity/purity_score.rs and TelemetrySnapshot.blockedRegions in app/Sources/State/Models.swift identical."))

    purity_score_rs = read_text(core_file("purity_score.rs"))
    if "proxy_ok && tun_ok" not in purity_score_rs or "dns_proxy.geo != nil && dns_tun.geo != nil" not in swift_models:
        errors.append(fail("DNS_VERIFIED_BOTH_CHANNELS", "Rust or Swift DNS verification accepts a single channel instead of requiring BOTH Proxy and TUN geo.", "Require both `dns_proxy.geo` and `dns_tun.geo` in core/src/purity/purity_score.rs::is_dns_verified and app/Sources/State/Models.swift::PurityReport.dnsVerified."))


def check_version_parity(errors: list[str]) -> None:
    version_file = ROOT / "VERSION"
    cargo_match = re.search(r'^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"', CARGO_TOML.read_text(encoding="utf-8"), re.M)
    if not cargo_match:
        errors.append(fail("VERSION_PARITY", "Could not parse version from core/Cargo.toml.", "Set `version = \"x.y.z\"` in core/Cargo.toml."))
        return
    ver = cargo_match.group(1)
    if not version_file.exists() or version_file.read_text(encoding="utf-8").strip() != ver:
        errors.append(fail("VERSION_PARITY", f"Root VERSION does not match core/Cargo.toml (`{ver}`).", f"Run `python3 scripts/sync-version.py {ver}`."))

    version_swift = app_file("AppVersion.swift")
    if not version_swift.exists() or f'return "{ver}"' not in version_swift.read_text(encoding="utf-8"):
        errors.append(
            fail(
                "VERSION_PARITY",
                f"Fallback version in app/Sources/State/AppVersion.swift does not match core/Cargo.toml (`{ver}`).",
                f'Update `AppReleaseConfig.currentVersion` fallback in app/Sources/State/AppVersion.swift to `return "{ver}"`.',
            )
        )

    for win_ver_file, needle in (
        (ROOT / "windows" / "app" / "package.json", f'"version": "{ver}"'),
        (ROOT / "windows" / "app" / "src" / "types" / "constants.ts", f'APP_VERSION = "{ver}"'),
        (ROOT / "windows" / "app" / "src-tauri" / "Cargo.toml", f'version = "{ver}"'),
        (ROOT / "windows" / "app" / "src-tauri" / "tauri.conf.json", f'"version": "{ver}"'),
        (ROOT / "windows" / "aegis" / "Cargo.toml", f'version = "{ver}"'),
        (ROOT / "windows" / "firewall-svc" / "Cargo.toml", f'version = "{ver}"'),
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
    # The C ABI lives in core/src/**/ffi*.rs.
    ffi_files = [core_file("ffi.rs")] + sorted((ROOT / "core" / "src").rglob("ffi_*.rs"))
    ffi_rs = "\n".join(p.read_text(encoding="utf-8") for p in ffi_files if p.exists())
    exported = set(re.findall(r'#\[no_mangle\]\s*pub\s+(?:unsafe\s+)?extern\s+"C"\s+fn\s+(claude_shield_[a-z0-9_]+)', ffi_rs))
    if declared != exported:
        errors.append(
            fail(
                "FFI_HEADER_PARITY",
                f"ClaudeShieldCore.h vs core/src/ffi*.rs drift: header_only={sorted(declared - exported)}, rust_only={sorted(exported - declared)}.",
                "Declare every #[no_mangle] export in app/Sources/Shell/ClaudeShieldCore.h (and remove stale declarations) so both apps link cleanly.",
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
    for forbidden in (ROOT / "CLAUDE.md", ROOT / "GEMINI.md", ROOT / ".cursorrules", ROOT / ".cursor" / "rules", ROOT / ".windsurfrules"):
        if forbidden.exists():
            errors.append(fail("SINGLE_AI_RULE_ENTRY", f"Found duplicate rule file/dir `{forbidden.relative_to(ROOT)}`.", "Keep AGENTS.md as the sole AI rule entry."))


def _check_lines_and_markers(
    paths: list[pathlib.Path],
    todo_re: re.Pattern[str],
    errors: list[str],
    fixed_limit: int | None = None,
    skip_marker_defs: bool = False,
) -> None:
    for path in paths:
        rel = path.relative_to(ROOT).as_posix()
        lines = path.read_text(encoding="utf-8").splitlines()
        limit = fixed_limit if fixed_limit is not None else LINE_RATCHET.get(rel, DEFAULT_MAX_LINES)
        if len(lines) > limit:
            errors.append(fail("FILE_LINE_RATCHET", f"{rel} has {len(lines)} lines (ceiling: {limit}).", "Split cohesive modules instead of growing monolithic files."))
        for idx, line in enumerate(lines, start=1):
            if skip_marker_defs and has_any(line, "TODO|FIXME", "todo|fixme"):
                continue
            if todo_re.search(line):
                errors.append(fail("NO_STALE_MARKER", f"Found stale marker at {rel}:{idx}: {line.strip()}", "Resolve the item instead of leaving stale markers in source."))


def check_line_ratchet_and_markers(errors: list[str]) -> None:
    markers = "|".join(m.upper() for m in ("todo", "fixme", "hack", "xxx"))
    todo_re = re.compile(rf"\b({markers})\b")
    _check_lines_and_markers(
        [*swift_files(), *browser_swift_files(), *rust_files(), *mobile_source_files()],
        todo_re,
        errors,
    )
    _check_lines_and_markers(
        sorted((ROOT / "scripts" / "garden_guard").glob("*.py")),
        todo_re,
        errors,
        fixed_limit=600,
        skip_marker_defs=True,
    )


def check_readme_boundary(errors: list[str]) -> None:
    """Copy must not promise effects beyond the network/runtime layer: README.md has to keep the honest capability-boundary section (payment, phone, behaviour are the user's)."""
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    if "## 能力边界" not in readme or "只做一件事" not in readme:
        errors.append(fail("README_BOUNDARY", "README.md lost the `## 能力边界` section / `只做一件事` statement.", "Restore the capability-boundary section in README.md; never promise effects outside the network layer."))
    for must in ("付款卡", "手机号", "使用政策"):
        if must not in readme:
            errors.append(fail("README_BOUNDARY", f"README.md capability boundary no longer mentions `{must}`.", "Keep the user-owned risk factors (payment card, phone number, usage policy) listed in README.md."))


def _check_release_build_and_notary(errors: list[str]) -> None:
    build = BUILD_SH.read_text(encoding="utf-8")
    ci = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
    gate = CHECK_SH.read_text(encoding="utf-8")
    for job in ("verify-macos", "verify-windows"):
        section = ci.partition(f"  {job}:")[2].split("\n  verify-", 1)[0]
        if "github.event_name == 'pull_request'" not in section:
            errors.append(fail("NATIVE_PR_GATES", f"{job} missing on pull requests.", "Run both native gates on pull requests."))
    submit = build.find("notarytool submit")
    checks = (
        ("RELEASE_NATIVE_GATE", all((0 <= build.find('"${SCRIPT_DIR}/check.sh"') < build.find("assemble_shield_bundle"), has_all(gate, "test-aegis-store.sh", "test-aegis-purge.sh"))), "Run check.sh with both Aegis suites before packaging."),
        ("RELEASE_NOTARIZE_FAIL_CLOSED", "set -euo pipefail" in build, "Keep strict mode so any notarization step failure aborts the release."),
        ("RELEASE_NOTARIZE_FAIL_CLOSED", submit != -1 and build.find("stapler validate", submit) != -1, "Use `notarize_and_staple` (submit --wait → staple → validate)."),
        ("RELEASE_NOTARIZE_FAIL_CLOSED", build.find("shasum") >= build.rfind("stapler"), "Compute SHA256SUMS last, after every artifact is stapled."),
        ("NO_BARE_APP_IN_DIST", all(('APP_DIR="${DIST_DIR}' not in build, has_all(build, "mktemp -d", "trap 'rm -rf"), not (ROOT / "dist" / "Claude Shield.app").exists())), "Assemble `Claude Shield.app` inside a `mktemp -d` dir cleaned via `trap`, and keep `dist/Claude Shield.app` absent."),
    )
    check_invariants(errors, checks, "Release build invariant")


def _check_signing_and_tracked_secrets(errors: list[str]) -> None:
    updater = read_text(app_file("Updater.swift"))
    if not has_all(updater, "handedOffToHelper", "try? fm.removeItem(at: stagingDir)"):
        errors.append(fail("UPDATER_STAGING_CLEANUP", "app/Sources/State/Updater.swift does not clean up `stagingDir` on failed updates.", "Use a `defer` guarded by `handedOffToHelper` so failed downloads/verification never leave extracted `.app` bundles behind."))
    tool = TOOLCHAIN_SH.read_text(encoding="utf-8")
    sign_body = tool[tool.find("sign_shield_bundle() {"):tool.find("signing_team_id() {")]
    dev_branch = sign_body[sign_body.find("return 0"):]
    if not has_all(sign_body, "SHIELD_SIGN_IDENTITY", "--deep --sign -"):
        errors.append(fail("RELEASE_SIGN_OPT_IN", "toolchain.sh signing must default to ad-hoc and only use Developer ID when SHIELD_SIGN_IDENTITY is set.", "Keep `sign_shield_bundle` with the ad-hoc fallback."))
    if not has_all(dev_branch, "--options runtime", "--timestamp") or any("--deep" in ln and "--verify" not in ln for ln in dev_branch.splitlines()):
        errors.append(fail("RELEASE_SIGN_INSIDE_OUT", "Developer ID signing must be inside-out with hardened runtime + timestamp and no `--deep`.", "Sign Aegis.app → claude-shield-core → main app individually with `--options runtime --timestamp`."))
    if "pf_sign_verify::enforce_installed_helper" not in read_text(core_file("pf_guard.rs")):
        errors.append(fail("PF_HELPER_SIGNATURE", "pf_guard.rs no longer verifies the installed root helper signature.", "Call `crate::pf_sign_verify::enforce_installed_helper(PF_HELPER_PATH)` after the permission check."))
    _scan_tracked_signing_secrets(errors)


def _scan_tracked_signing_secrets(errors: list[str]) -> None:
    secret_re = re.compile(r"(--password\b|\.p12\b|AC_PASSWORD|-p 密码)")
    exempt = {"scripts/garden-guard.py", "scripts/garden_guard/contracts.py"}
    tracked = subprocess.run(["git", "ls-files"], cwd=ROOT, capture_output=True, text=True, check=False).stdout.split()
    for rel in tracked:
        path = ROOT / rel
        if rel in exempt or not path.is_file() or path.suffix in {".png", ".icns", ".jpg", ".mp4", ".lock"}:
            continue
        m = secret_re.search(read_text(path))
        if m:
            errors.append(fail("NO_SIGNING_SECRETS", f"{rel} contains signing-secret pattern `{m.group(0)}`.", "Use `notarytool store-credentials` keychain profiles via SHIELD_NOTARY_PROFILE; never commit passwords or .p12 files."))


def check_release_signing(errors: list[str]) -> None:
    """Developer ID + notarization stay opt-in and fail closed; signing secrets never enter the repo."""
    _check_release_build_and_notary(errors)
    _check_signing_and_tracked_secrets(errors)


def _check_risk_scale_thresholds(rust: str, models: str, errors: list[str]) -> None:
    for g in ("S", "A", "B", "C"):
        r = re.search(rf"GRADE_{g}_MIN:\s*u8\s*=\s*(\d+)", rust)
        s = re.search(rf"static let grade{g}Min\s*=\s*(\d+)", models)
        if not r or not s or r.group(1) != s.group(1):
            errors.append(fail("RISK_SCALE_PARITY", f"Grade {g} threshold differs between risk_level.rs and Models.swift.", "Keep RiskLevelModel.grade*Min identical to Rust GRADE_*_MIN."))
    a_min = re.search(r"GRADE_A_MIN:\s*u8\s*=\s*(\d+)", rust)
    b_min = re.search(r"GRADE_B_MIN:\s*u8\s*=\s*(\d+)", rust)
    safe = re.search(r"safePurityThreshold\s*=\s*(\d+)", models)
    theme = read_text(app_file("ThemeAndComponents.swift"))
    a_ok = bool(a_min and safe and a_min.group(1) == safe.group(1))
    b_ok = bool(b_min and f"score >= {b_min.group(1)}" in theme)
    if not a_ok or not b_ok:
        errors.append(fail("RISK_SCALE_PARITY", "Purity colors no longer follow the shared A/B thresholds.", "Green from GRADE_A_MIN (safePurityThreshold), amber from GRADE_B_MIN, red below."))


def check_risk_scale_parity(errors: list[str]) -> None:
    """ONE exposure-risk scale for Mac + phone: same grade thresholds, same colors, honest copy."""
    rl = core_file("risk_level.rs")
    if not rl.exists():
        errors.append(fail("RISK_SCALE_PARITY", "core/src/purity/risk_level.rs is missing.", "Keep the shared risk scale in core/src/purity/risk_level.rs."))
        return
    rust = read_text(rl)
    _check_risk_scale_thresholds(rust, read_text(MODELS_SWIFT), errors)
    if "risk_level::level_for" not in read_text(core_file("purity_score.rs")) or "level_for" not in read_text(core_file("phone_check_verdict.rs")):
        errors.append(fail("RISK_SCALE_PARITY", "Mac purity or phone check computes its own grade.", "Both must call crate::risk_level::level_for."))
    copy = rust + read_text(ROOT / "core" / "assets" / "phone-check.html")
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
