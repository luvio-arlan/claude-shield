#ifndef CLAUDE_SHIELD_MOBILE_CORE_H
#define CLAUDE_SHIELD_MOBILE_CORE_H

#include <stdbool.h>
#include <stdint.h>

bool claude_shield_mobile_init(const char *data_dir);
char *claude_shield_mobile_version(void);
char *claude_shield_mobile_gate_start(const char *space_id, const char *upstream_json);
char *claude_shield_mobile_gate_status_json(void);
char *claude_shield_mobile_gate_set_mode_json(const char *mode, const char *reason);
char *claude_shield_mobile_gate_open_verified_json(const char *space_id, uint64_t expected_generation, const char *reason);
char *claude_shield_mobile_gate_rebind_json(const char *space_id, const char *upstream_json);
bool claude_shield_mobile_gate_stop(void);
char *claude_shield_mobile_audit_json(const char *expected_ip, const char *device_tz, const char *upstream_json);
char *claude_shield_mobile_quick_gate_check_json(const char *expected_ip, const char *upstream_json);
char *claude_shield_mobile_rules_generate_json(const char *client_id, const char *proxy_group, bool block_telemetry, bool block_ipv6, bool block_quic);
char *claude_shield_mobile_clash_profile_json(const char *subscription_url, bool block_telemetry, bool block_ipv6, bool block_quic);
char *claude_shield_mobile_rules_list_json(void);
char *claude_shield_mobile_spaces_json(void);
char *claude_shield_mobile_space_upsert_json(const char *payload_json);
char *claude_shield_mobile_space_switch_json(const char *space_id);
char *claude_shield_mobile_space_purify_rotate_json(const char *space_id);
char *claude_shield_mobile_space_delete_json(const char *space_id);
char *claude_shield_mobile_events_json(int64_t since_ts);
char *claude_shield_mobile_events_summary_json(void);
char *claude_shield_mobile_coop_parse_qr_json(const char *qr_text);
char *claude_shield_mobile_coop_export_space_qr_json(const char *space_id);
char *claude_shield_mobile_coop_submit_phone_check_json(const char *qr_url, const char *report_json, const char *languages_csv, bool allow_untrusted);
void claude_shield_mobile_free_string(char *ptr);

#endif
