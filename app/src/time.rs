//! Dates and times, the way the player's own clock shows them.

use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use std::time::SystemTime;

/// How the game's log writes a time.
const LOG: &str = "%Y/%m/%d %H:%M:%S";
const DAY: &str = "%B %-d, %Y";

/// A time as the game's log would write it.
pub fn stamp(t: SystemTime) -> String {
    ZonedDateTime::try_from(t).unwrap_or_else(|_| ZonedDateTime::now()).strftime(LOG).to_string()
}
/// How long ago the log wrote this. It writes the time on the clock, without the time zone.
pub fn minutes_since(at: &str) -> Option<i64> {
    let at = DateTime::strptime(LOG, at).ok()?;
    Some(ZonedDateTime::now().datetime().duration_since(at).as_mins())
}

/// Seconds since 1970.
pub fn now() -> i64 {
    Timestamp::now().as_second()
}
fn local(t: Timestamp, format: &str) -> String {
    t.to_zoned_datetime(TimeZone::system()).strftime(format).to_string()
}
/// Such as "Dec 23, 7:39 AM", from seconds since 1970.
pub fn moment(at: i64) -> Option<String> {
    Some(local(Timestamp::from_second(at).ok()?, "%b %-d, %-I:%M %p"))
}
/// Such as "December 23, 2026", from seconds since 1970.
pub fn day(at: i64) -> Option<String> {
    Some(local(Timestamp::from_second(at).ok()?, DAY))
}
/// Such as "2026-12-23", for the name of a file.
pub fn today() -> String {
    local(Timestamp::now(), "%Y-%m-%d")
}
/// The same from a time such as "2026-12-23T07:39:45Z".
pub fn day_of(at: &str) -> Option<String> {
    Some(local(at.parse().ok()?, DAY))
}
/// The same from a date such as "2026-12-23", which is the same day everywhere.
pub fn date(at: &str) -> Option<String> {
    Some(at.parse::<Date>().ok()?.strftime(DAY).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn dates_and_times_are_written_as_before() {
        assert_eq!(date("2026-12-03").as_deref(), Some("December 3, 2026"));
        // Whatever the time zone, noon is on that day or the next.
        assert!(["December 3, 2026", "December 4, 2026"].contains(&day_of("2026-12-03T12:00:00Z").unwrap().as_str()));
        assert_eq!(day_of("2026-12-03T12:00:00Z"), day(1_796_299_200));
        let m = moment(1_796_299_200).unwrap();
        assert!(m.starts_with("Dec ") && (m.ends_with(" AM") || m.ends_with(" PM")) && !m.contains(" 0"), "{m}");
        assert!(date("soon").is_none() && day_of("soon").is_none() && moment(i64::MAX).is_none());
    }

    #[test]
    fn a_stamp_says_how_long_ago_it_was() {
        let ago = |s| minutes_since(&stamp(SystemTime::now() - Duration::from_secs(s)));
        assert_eq!((ago(10), ago(5 * 60 + 10)), (Some(0), Some(5)));
        assert_eq!(minutes_since("yesterday"), None);
    }
}
