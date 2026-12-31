//! Local civil time for status labels and calendar summaries. Gate freshness,
//! lease revocation and network deadlines never depend on a formatted string.
use jiff::{civil::DateTime, tz::{AmbiguousOffset, TimeZone}, Span, Timestamp};

fn clock(dt: DateTime) -> String {
    format!("{:02}:{:02}:{:02}", dt.hour(), dt.minute(), dt.second())
}

fn stamp(zone: &TimeZone, at: Timestamp) -> String {
    let dt = zone.to_datetime(at);
    format!("{} {}", dt.date(), clock(dt))
}

pub fn local_timestamp() -> String {
    stamp(&TimeZone::system(), Timestamp::now())
}

pub(crate) fn timestamp_pair() -> (String, i64) {
    let at = Timestamp::now();
    (stamp(&TimeZone::system(), at), at.as_second())
}

pub(crate) fn local_clock() -> String {
    clock(TimeZone::system().to_datetime(Timestamp::now()))
}

pub(crate) fn clock_at(seconds: i64) -> Option<String> {
    Some(clock(TimeZone::system().to_datetime(Timestamp::from_second(seconds).ok()?)))
}

/// The legacy log uses local time without an offset. Use the first occurrence
/// of a repeated hour, and reject clock readings skipped by a DST transition.
fn wall_seconds(zone: &TimeZone, dt: DateTime) -> Option<i64> {
    let at = zone.to_ambiguous_timestamp(dt);
    if matches!(at.offset(), AmbiguousOffset::Gap { .. }) { return None; }
    at.earlier().ok().map(|t| t.as_second())
}

pub(crate) fn parse_legacy_timestamp(zone: &TimeZone, wall: &str) -> Option<i64> {
    if wall.len() != 19 || wall.as_bytes()[10] != b' ' { return None; }
    let dt = wall.parse::<DateTime>().ok()?;
    let ts = wall_seconds(zone, dt)?;
    (stamp(zone, Timestamp::from_second(ts).ok()?) == wall).then_some(ts)
}

pub(crate) fn monday_start(zone: &TimeZone, seconds: i64) -> Option<i64> {
    let day = zone.to_datetime(Timestamp::from_second(seconds).ok()?).date();
    let monday = day.checked_sub(Span::new().days(day.weekday().to_monday_zero_offset())).ok()?;
    wall_seconds(zone, monday.at(0, 0, 0, 0))
}

pub(crate) fn inclusive_days(zone: &TimeZone, since: i64, now: i64) -> Option<u64> {
    let date = |s| Timestamp::from_second(s).ok().map(|ts| zone.to_datetime(ts).date());
    let delta = date(now)?.duration_since(date(since)?).as_secs().max(0);
    Some(delta as u64 / 86_400 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(s: &str) -> i64 {
        s.parse::<Timestamp>().unwrap().as_second()
    }

    #[test]
    fn wall_format_is_stable_and_rejects_nonexistent_times() {
        let zone = TimeZone::get("America/New_York").unwrap();
        let first = utc("2025-11-02T05:30:00Z");
        assert_eq!(parse_legacy_timestamp(&zone, "2025-11-02 01:30:00"), Some(first));
        assert_eq!(stamp(&zone, Timestamp::from_second(first).unwrap()), "2025-11-02 01:30:00");
        for bad in ["2025-03-09 02:30:00", "2025-02-29 01:00:00", "2025-01-01T01:00:00", "", "not a time"] {
            assert_eq!(parse_legacy_timestamp(&zone, bad), None);
        }
        assert_eq!(clock_at(i64::MAX), None);
        assert_eq!(local_clock().len(), 8);
        assert_eq!(local_timestamp().len(), 19);
    }

    #[test]
    fn calendar_totals_follow_local_midnight_and_monday_across_dst() {
        let zone = TimeZone::get("America/New_York").unwrap();
        let sunday = utc("2025-03-09T05:00:00Z");
        let monday = utc("2025-03-10T04:00:00Z");
        assert_eq!(monday_start(&zone, monday - 1), Some(utc("2025-03-03T05:00:00Z")));
        assert_eq!(monday_start(&zone, monday), Some(monday));
        assert_eq!(inclusive_days(&zone, sunday, monday), Some(2));
        assert_eq!(inclusive_days(&zone, monday, sunday), Some(1));
        assert_eq!(inclusive_days(&zone, utc("2025-11-02T04:00:00Z"), utc("2025-11-03T04:00:00Z")), Some(1));
        assert!(monday_start(&zone, i64::MIN).is_none());
    }
}
