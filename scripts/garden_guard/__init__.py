"""Claude Shield garden guardrails (L2/L3 deterministic checks), split by domain.

Entry point stays scripts/garden-guard.py (single gate, run by scripts/check.sh)."""

from __future__ import annotations

from .swift_rules import check_swift_guardrails, check_aegis_invariants, check_product_simplicity, check_user_local_clock, check_identity_spaces, check_space_transition, check_process_and_gate_reopen, check_aegis_download_quarantine_and_lost_switch_reply
from .rust_rules import check_rust_guardrails, check_kernel_pf_and_commercial_ux, check_desktop_locale_pin, check_gate_control_atomicity, check_shield_events_privacy, check_phone_check_contract, check_node_switch_contract, check_sleep_is_not_an_incident, check_switch_pause_recovery_and_live_kill, check_patrol_offline_is_not_a_finding, check_usage_guard_wired
from .honesty_rules import check_review_honesty_and_robustness, check_space_purify_contract
from .contracts import check_rust_swift_dto_parity, check_version_parity, check_toolchain_single_source, check_ffi_header_parity, check_shell_and_single_rule_entry, check_line_ratchet_and_markers, check_readme_boundary, check_release_signing, check_risk_scale_parity, check_core_deployment_target
from .windows_rules import check_rust_ts_dto_and_scale_parity, check_windows_wfp_and_aegis_invariants, check_windows_frontend_and_installer_guardrails, check_aegis_timezone_alias_parity
from .mobile_rules import check_mobile_guardrails
from .mobile_onetap_rules import check_mobile_onetap_and_honest_ui
from .security_rules import check_root_runs_bundled_core_only, check_self_use_no_retired_endpoints, check_repo_hygiene_and_docs_truth
from .ux_release_rules import check_default_browser_copy, check_design_system_spec, check_auto_update_honesty
from .hardening_rules import check_hardening_and_hygiene

from .visual_rules import check_desktop_visuals
from .arch_rules import check_architecture_and_hygiene

CHECKS = [
    check_desktop_visuals,
    check_swift_guardrails,
    check_rust_guardrails,
    check_rust_swift_dto_parity,
    check_version_parity,
    check_toolchain_single_source,
    check_aegis_invariants,
    check_kernel_pf_and_commercial_ux,
    check_desktop_locale_pin,
    check_product_simplicity,
    check_ffi_header_parity,
    check_shell_and_single_rule_entry,
    check_line_ratchet_and_markers,
    check_gate_control_atomicity,
    check_readme_boundary,
    check_release_signing,
    check_shield_events_privacy,
    check_user_local_clock,
    check_phone_check_contract,
    check_risk_scale_parity,
    check_core_deployment_target,
    check_node_switch_contract,
    check_sleep_is_not_an_incident,
    check_switch_pause_recovery_and_live_kill,
    check_patrol_offline_is_not_a_finding,
    check_usage_guard_wired,
    check_identity_spaces,
    check_space_transition,
    check_process_and_gate_reopen,
    check_aegis_download_quarantine_and_lost_switch_reply,
    check_review_honesty_and_robustness,
    check_space_purify_contract,
    check_rust_ts_dto_and_scale_parity,
    check_windows_wfp_and_aegis_invariants,
    check_windows_frontend_and_installer_guardrails,
    check_aegis_timezone_alias_parity,
    check_mobile_guardrails,
    check_mobile_onetap_and_honest_ui,
    check_root_runs_bundled_core_only,
    check_self_use_no_retired_endpoints,
    check_repo_hygiene_and_docs_truth,
    check_default_browser_copy,
    check_design_system_spec,
    check_auto_update_honesty,
    check_hardening_and_hygiene,
    check_architecture_and_hygiene,
]


def run_all(errors: list[str]) -> None:
    for check in CHECKS:
        check(errors)
