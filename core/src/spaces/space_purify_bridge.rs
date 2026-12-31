//! Bind destructive GUI actions to the exact space that was scanned and reviewed.
use super::*;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Review {
    profile_id: String,
    profile_name: String,
    store_uuid: String,
    expected_ip: String,
}

impl Review {
    pub(super) fn matches(&self, profile: &crate::profiles::IdentityProfile) -> bool {
        self.profile_id == profile.id && self.profile_name == profile.name
            && self.store_uuid == profile.store_uuid && self.expected_ip == profile.expected_ip
    }
}

/// Unified FFI action dispatcher mirrored by `claude_shield_purify_json`.
pub fn dispatch_ffi(cfg: &ShieldConfig, action: &str, args: [Option<&str>; 3]) -> Option<String> {
    match action {
        "scan" => serde_json::to_string(&scan_space_traces(cfg, args[0])).ok(),
        "exec_reviewed" => {
            let review: Review = serde_json::from_str(args[0]?).ok()?;
            if review.profile_id.trim().is_empty() || review.store_uuid.is_empty() { return None; }
            let flag = |v| match v { Some("1") => Some(true), Some("0") => Some(false), _ => None };
            let opts = PurifyOptions {
                profile_id: review.profile_id.clone(),
                preserve_cli_assets: flag(args[1])?,
                preserve_aegis_bookmarks: flag(args[2])?,
            };
            serde_json::to_string(&execute_checked(cfg, &opts, Some(&review))).ok()
        }
        #[cfg(windows)]
        "exec" => {
            let parse_flag = |s: Option<&str>| !matches!(s, Some("0") | Some("false"));
            let opts = PurifyOptions {
                profile_id: args[0].unwrap_or("").to_string(),
                preserve_cli_assets: parse_flag(args[1]),
                preserve_aegis_bookmarks: parse_flag(args[2]),
            };
            serde_json::to_string(&execute_space_purify(cfg, &opts)).ok()
        }
        "webkit_queue" => {
            if let Some(done) = args[0] {
                remove_pending_webkit_purge(cfg, done).ok()?;
            }
            serde_json::to_string(&crate::space_purify::read_webkit_queue(cfg).ok()?).ok()
        }
        _ => None,
    }
}
