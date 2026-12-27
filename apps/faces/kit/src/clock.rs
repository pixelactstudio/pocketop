//! Local time. All times are Unix milliseconds.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

pub const SECOND: i64 = 1000;
pub const MINUTE: i64 = 60 * SECOND;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

pub fn now() -> i64 {
    Timestamp::now().as_millisecond()
}

/// A moment on the clock and in the calendar of this machine.
pub fn local(time: i64) -> ZonedDateTime {
    zone_of(time, TimeZone::system())
}

fn zone_of(time: i64, zone: TimeZone) -> ZonedDateTime {
    Timestamp::from_millisecond(time)
        .unwrap_or(Timestamp::UNIX_EPOCH)
        .to_zoned_datetime(zone)
}

/// How far local time is ahead of UTC at a moment. For marks at full hours and days.
pub fn ahead(time: i64) -> i64 {
    i64::from(local(time).offset().seconds()) * SECOND
}

/// When a date starts here. Days can be 23 or 25 hours long, so do not add up days in milliseconds.
pub fn start_of(date: Date) -> i64 {
    TimeZone::system()
        .to_zoned_datetime(date.at(0, 0, 0, 0))
        .map_or(0, |start| start.timestamp().as_millisecond())
}

pub fn date(time: i64) -> Date {
    local(time).date()
}

/// Such as `text(time, "%H:%M")`. The letters are those of `strftime`.
pub fn text(time: i64, format: &str) -> String {
    local(time).strftime(format).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_start_at_local_midnight() {
        let time = 1_767_225_600_123;
        let start = start_of(date(time));
        assert!(start <= time && time - start < DAY + HOUR);
        assert_eq!(text(start, "%H:%M"), "00:00");
        assert_eq!((start + ahead(start)).rem_euclid(DAY), 0);
        assert_eq!(
            zone_of(time, TimeZone::UTC).date().to_string(),
            "2026-01-01"
        );
        local(i64::MAX);
    }
}
