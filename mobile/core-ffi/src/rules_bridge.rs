//! Rule / one-tap profile generators behind the C ABI and JNI (thin JSON envelopes only).

use crate::{json_err, json_ok};
use claude_shield_core::mobile::rules::{
    generate_clash_managed_profile, generate_mobile_rules, list_rule_clients,
};

pub(crate) fn core_rules_generate(
    client_id: &str,
    proxy_group: Option<&str>,
    block_telemetry: bool,
    block_ipv6: bool,
    block_quic: bool,
) -> String {
    match generate_mobile_rules(
        client_id,
        proxy_group.unwrap_or("Claude"),
        block_telemetry,
        block_ipv6,
        block_quic,
    ) {
        Ok(bundle) => json_ok(&bundle),
        Err(e) => json_err(e),
    }
}

pub(crate) fn core_clash_profile(
    subscription_url: &str,
    block_telemetry: bool,
    block_ipv6: bool,
    block_quic: bool,
) -> String {
    match generate_clash_managed_profile(subscription_url, block_telemetry, block_ipv6, block_quic)
    {
        Ok(bundle) => json_ok(&bundle),
        Err(e) => json_err(e),
    }
}

pub(crate) fn core_rules_list() -> String {
    json_ok(&list_rule_clients())
}
