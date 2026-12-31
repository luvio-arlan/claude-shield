#ifndef CLAUDE_SHIELD_CORE_H
#define CLAUDE_SHIELD_CORE_H

#include <stdbool.h>
#include <stdint.h>

char *claude_shield_telemetry_json(bool light, bool reset_pool, bool skip_api);
char *claude_shield_defenses_json(void);
char *claude_shield_gate_json(bool reset_pool);
void claude_shield_preempt_probes(void);
char *claude_shield_purity_json(void);
char *claude_shield_patrol_json(bool notify, bool auto_kill);
char *claude_shield_detect_json(int32_t preferred_port);
char *claude_shield_hide_original_json(void);
char *claude_shield_launch_desktop_json(const char *verified_ip, const char *profile_id, uint16_t proxy_port);
bool claude_shield_desktop_ready(int32_t pid, const char *ip, const char *id, uint16_t port);
char *claude_shield_kill_claude_json(bool include_cli);
char *claude_shield_kill_pids_json(const char *csv_pids);
char *claude_shield_usage_guard_json(const char *action, const char *arg);
char *claude_shield_gate_daemon_status_json(void);
char *claude_shield_protection_status_json(void);
char *claude_shield_gate_watch_next_json(void);
char *claude_shield_gate_daemon_control_json(const char *action, const char *reason);
char *claude_shield_pf_status_json(void);
char *claude_shield_aegis_status_json(void);
char *claude_shield_aegis_open_json(const char *url);
char *claude_shield_aegis_handle_oauth_json(const char *url);
char *claude_shield_aegis_set_oauth_json(bool enabled);
char *claude_shield_aegis_runtime_json(void);
char *claude_shield_aegis_drain_inbox_json(void);
bool claude_shield_aegis_mark_running(bool running);
char *claude_shield_ensure_protection_json(const char *app_bundle);
char *claude_shield_profiles_json(void);
char *claude_shield_profile_upsert_json(const char *id, const char *name, const char *color, const char *expected_ip, uint16_t proxy_port, const char *target_tz, const char *mihomo_group, const char *mihomo_node);
char *claude_shield_profile_delete_json(const char *id);
char *claude_shield_space_json(const char *action, const char *a, const char *b, const char *c, const char *d);
char *claude_shield_events_json(int64_t since_ts);
char *claude_shield_events_weekly_summary_json(void);
char *claude_shield_phone_check_start_json(void);
char *claude_shield_phone_check_status_json(void);
void claude_shield_phone_check_stop(void);
bool claude_shield_mihomo_available(void);
char *claude_shield_mihomo_selections_json(void);
char *claude_shield_mihomo_request_json(const char *method, const char *path, const char *body);
char *claude_shield_node_switch_plan_json(const char *input_json);
char *claude_shield_node_switch_begin_json(const char *group, const char *from, const char *to, const char *country);
char *claude_shield_node_switch_complete_json(void);
char *claude_shield_node_switch_restore_json(void);
char *claude_shield_node_switch_inflight_json(void);
bool claude_shield_node_reputation_record(const char *node, const char *exit_ip, const char *country, uint8_t score);
char *claude_shield_purify_json(const char *action, const char *a, const char *b, const char *c);
void claude_shield_shutdown(void);
void claude_shield_free_string(char *ptr);

#endif
