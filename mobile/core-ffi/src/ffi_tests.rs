//! End-to-end tests for `claude_shield_mobile_*` C ABI exports.

#[cfg(test)]
mod suite {
    use super::super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn take_c(ptr: *mut c_char) -> String {
        assert!(!ptr.is_null());
        let s = unsafe { CStr::from_ptr(ptr) }
            .to_str()
            .expect("utf8")
            .to_string();
        claude_shield_mobile_free_string(ptr);
        s
    }

    #[test]
    fn ffi_end_to_end_init_gate_spaces_rules_and_coop() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("cs-mffi-{}-{}", std::process::id(), nanos));
        let dir_c = CString::new(dir.to_string_lossy().as_ref()).expect("cstr");
        assert!(claude_shield_mobile_init(dir_c.as_ptr()));

        let ver = take_c(claude_shield_mobile_version());
        assert_eq!(ver, env!("CARGO_PKG_VERSION"));

        // Rules
        let rules_list = take_c(claude_shield_mobile_rules_list_json());
        assert!(rules_list.contains("shadowrocket") && rules_list.contains("singbox"));
        let cid = CString::new("singbox").unwrap();
        let grp = CString::new("Claude-US").unwrap();
        let rule_json = take_c(claude_shield_mobile_rules_generate_json(
            cid.as_ptr(),
            grp.as_ptr(),
            true,
            true,
            true,
        ));
        assert!(rule_json.contains("claude.ai"));
        let sub = CString::new("https://sub.example.com/link?token=x").unwrap();
        let profile = take_c(claude_shield_mobile_clash_profile_json(
            sub.as_ptr(),
            true,
            true,
            true,
        ));
        assert!(profile.contains("proxy-providers") && profile.contains("MATCH,"));
        let bad = CString::new("not-a-url").unwrap();
        let rejected = take_c(claude_shield_mobile_clash_profile_json(
            bad.as_ptr(),
            true,
            true,
            true,
        ));
        assert!(rejected.contains("\"error\""), "{rejected}");

        // Gate start (fail-closed) -> unguarded open rejected -> generation-verified open -> stop
        let sp = CString::new("primary").unwrap();
        let started = take_c(claude_shield_mobile_gate_start(sp.as_ptr(), ptr::null()));
        assert!(started.contains("\"mode\":\"frozen_sleep\""));
        let started_v: serde_json::Value = serde_json::from_str(&started).unwrap();
        let g1 = started_v
            .get("generation")
            .and_then(|g| g.as_u64())
            .unwrap();
        assert!(g1 >= 1);

        // Replacing the gate instance MUST allocate a strictly newer generation so stale g1 fails!
        let replaced = take_c(claude_shield_mobile_gate_start(sp.as_ptr(), ptr::null()));
        let replaced_v: serde_json::Value = serde_json::from_str(&replaced).unwrap();
        let g2 = replaced_v
            .get("generation")
            .and_then(|g| g.as_u64())
            .unwrap();
        assert!(g2 > g1);
        let stale_old_gate = take_c(claude_shield_mobile_gate_open_verified_json(
            sp.as_ptr(),
            g1,
            ptr::null(),
        ));
        assert!(stale_old_gate.contains("\"ok\":false"));

        // Unguarded set_mode("open") MUST be rejected!
        let mode_open = CString::new("open").unwrap();
        let rejected = take_c(claude_shield_mobile_gate_set_mode_json(
            mode_open.as_ptr(),
            ptr::null(),
        ));
        assert!(rejected.contains("\"ok\":false"));

        // Stale generation open MUST be rejected!
        let stale = take_c(claude_shield_mobile_gate_open_verified_json(
            sp.as_ptr(),
            g2 + 99,
            ptr::null(),
        ));
        assert!(stale.contains("\"ok\":false"));

        // Bound generation open succeeds
        let opened = take_c(claude_shield_mobile_gate_open_verified_json(
            sp.as_ptr(),
            g2,
            ptr::null(),
        ));
        assert!(opened.contains("\"mode\":\"open\""));
        assert!(claude_shield_mobile_gate_stop());

        // Space upsert + export QR + parse QR
        let upsert_payload = CString::new(
        r#"{"id":"primary","name":"主力美西","color":"jade","expected_ip":"45.77.12.34","target_tz":"America/Los_Angeles","country_code":"US"}"#,
    )
    .unwrap();
        let up_res = take_c(claude_shield_mobile_space_upsert_json(
            upsert_payload.as_ptr(),
        ));
        assert!(up_res.contains("\"ok\":true"));

        let exp = take_c(claude_shield_mobile_coop_export_space_qr_json(sp.as_ptr()));
        let exp_v: serde_json::Value = serde_json::from_str(&exp).unwrap();
        let uri = exp_v.get("uri").and_then(|s| s.as_str()).unwrap();
        let uri_c = CString::new(uri).unwrap();
        let parsed = take_c(claude_shield_mobile_coop_parse_qr_json(uri_c.as_ptr()));
        assert!(parsed.contains("45.77.12.34"));

        // Untrusted HTTPS submit rejected without explicit allow_untrusted=true
        let bad_url =
            CString::new("https://evil.example.com/c/0123456789abcdef0123456789abcdef").unwrap();
        let rep = claude_shield_core::mobile::probe_mobile::offline_unknown_audit_report(
            None,
            None,
            "2026-12-02 10:00:00".into(),
            "",
        );
        let rep_c = CString::new(serde_json::to_string(&rep).unwrap()).unwrap();
        let langs_c = CString::new("en-US").unwrap();
        let sub_rej = take_c(claude_shield_mobile_coop_submit_phone_check_json(
            bad_url.as_ptr(),
            rep_c.as_ptr(),
            langs_c.as_ptr(),
            false,
        ));
        assert!(sub_rej.contains("\"ok\":false"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
