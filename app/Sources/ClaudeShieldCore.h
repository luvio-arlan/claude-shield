#ifndef CLAUDE_SHIELD_CORE_H
#define CLAUDE_SHIELD_CORE_H

#include <stdbool.h>
#include <stdint.h>

char *claude_shield_telemetry_json(bool light, bool reset_pool, bool skip_api);
char *claude_shield_defenses_json(void);
char *claude_shield_gate_json(bool reset_pool);
char *claude_shield_purity_json(void);
char *claude_shield_patrol_json(bool notify, bool auto_kill);
char *claude_shield_detect_json(int32_t preferred_port);
char *claude_shield_hide_original_json(void);
char *claude_shield_launch_desktop_json(bool skip_gate, const char *verified_ip);
char *claude_shield_kill_claude_json(bool include_cli);
char *claude_shield_kill_pids_json(const char *csv_pids);
bool claude_shield_reset_pool(void);
char *claude_shield_gate_daemon_status_json(void);
char *claude_shield_gate_daemon_control_json(const char *action, const char *reason);
char *claude_shield_pf_status_json(void);
char *claude_shield_browser_status_json(void);
char *claude_shield_browser_launch_json(const char *url, const char *engine_override);
char *claude_shield_browser_set_engine_json(const char *engine_id);
char *claude_shield_browser_set_oauth_mode_json(const char *mode);
char *claude_shield_browser_regen_fp_json(void);
void claude_shield_shutdown(void);
void claude_shield_free_string(char *ptr);

#endif
