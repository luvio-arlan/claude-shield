//! Strict IANA timezone synonyms for Aegis self-test comparisons.
//!
//! Chromium/WebView2 reports ICU's legacy canonical names (`Asia/Saigon`, `Asia/Calcutta`, …)
//! while IP geolocation stores the modern IANA names (`Asia/Ho_Chi_Minh`, `Asia/Kolkata`, …).
//! Only true synonyms (identical rules) belong here — never "nearby" zones: Aegis pins exactly.
//! Kept in lockstep with `AegisTimezone.aliases` (browser/Sources/AegisEngine.swift) and covered by
//! core `normalize_timezone`; garden-guard `AEGIS_TZ_ALIAS_PARITY` enforces both.

pub const TZ_ALIASES: &[(&str, &str)] = &[
    ("Asia/Saigon", "Asia/Ho_Chi_Minh"),
    ("Asia/Calcutta", "Asia/Kolkata"),
    ("Asia/Katmandu", "Asia/Kathmandu"),
    ("Asia/Rangoon", "Asia/Yangon"),
    ("Asia/Ulan_Bator", "Asia/Ulaanbaatar"),
    ("Asia/Dacca", "Asia/Dhaka"),
    ("Asia/Thimbu", "Asia/Thimphu"),
    ("Europe/Kiev", "Europe/Kyiv"),
    ("Atlantic/Faeroe", "Atlantic/Faroe"),
    ("America/Godthab", "America/Nuuk"),
    ("America/Buenos_Aires", "America/Argentina/Buenos_Aires"),
    ("Etc/UTC", "UTC"),
    ("Etc/GMT", "UTC"),
    ("Etc/UCT", "UTC"),
    ("Etc/Universal", "UTC"),
    ("Etc/Zulu", "UTC"),
    ("GMT", "UTC"),
    ("UCT", "UTC"),
];

pub fn canonical_tz(tz: &str) -> &str {
    let tz = tz.trim();
    TZ_ALIASES
        .iter()
        .find(|(alias, _)| *alias == tz)
        .map(|(_, canonical)| *canonical)
        .unwrap_or(tz)
}

/// True when both names are non-empty and denote the same IANA zone.
pub fn same_tz(a: &str, b: &str) -> bool {
    !a.trim().is_empty() && !b.trim().is_empty() && canonical_tz(a) == canonical_tz(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_icu_names_match_modern_iana() {
        assert!(same_tz("Asia/Saigon", "Asia/Ho_Chi_Minh"));
        assert!(same_tz("Asia/Ho_Chi_Minh", "Asia/Saigon"));
        assert!(same_tz("Asia/Calcutta", "Asia/Kolkata"));
        assert!(same_tz("Etc/UTC", "UTC"));
        assert!(same_tz("Asia/Tokyo", "Asia/Tokyo"));
    }

    #[test]
    fn different_zones_and_empty_never_match() {
        assert!(!same_tz("Asia/Bangkok", "Asia/Ho_Chi_Minh"));
        assert!(!same_tz("America/Vancouver", "America/Los_Angeles"));
        assert!(!same_tz("", ""));
        assert!(!same_tz("", "UTC"));
    }
}
