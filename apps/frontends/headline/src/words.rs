//! Numbers and times in words. All times are Unix milliseconds, and are shown in local time.

use kit::Date;
use kit::clock::{self, DAY, HOUR, MINUTE, SECOND};

/// Such as `862M`. Short, because it stands in columns.
pub fn bytes(n: f64) -> String {
    let (number, unit) = split_bytes(n);
    format!("{number}{unit}")
}

pub fn split_bytes(n: f64) -> (String, &'static str) {
    let (mut n, mut unit) = (n.max(0.0), 0);
    while n >= 999.5 && unit < 4 {
        n /= 1024.0;
        unit += 1;
    }
    let digits = usize::from(unit > 0 && n < 9.95);
    (format!("{n:.digits$}"), ["B", "K", "M", "G", "T"][unit])
}

/// Such as `23M/s`.
pub fn rate(n: f64) -> String {
    format!("{}/s", bytes(n))
}

pub fn percent(n: f64) -> String {
    if n < 9.95 {
        format!("{n:.1}%")
    } else {
        format!("{n:.0}%")
    }
}

pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// How often a service was started again.
pub fn times(n: u64) -> String {
    match n {
        1 => "once".into(),
        n => format!("{n} times"),
    }
}

pub fn ago(seconds: i64) -> String {
    match seconds.max(0) {
        s @ 0..60 => format!("{s}s"),
        s @ 60..3600 => format!("{}min", s / 60),
        s @ 3600..86400 => match s / 60 % 60 {
            0 => format!("{}h", s / 3600),
            minutes => format!("{}h {minutes:02}m", s / 3600),
        },
        s => match s / 3600 % 24 {
            0 => format!("{}d", s / 86400),
            hours => format!("{}d {hours}h", s / 86400),
        },
    }
}

/// How long a range is, in words.
pub fn long(ms: i64) -> String {
    let (n, unit) = match ms {
        ms if ms >= 2 * DAY => ((ms + DAY / 2) / DAY, "days"),
        ms if ms >= 2 * HOUR => ((ms + HOUR / 2) / HOUR, "hours"),
        ms => ((ms + MINUTE / 2) / MINUTE, "minutes"),
    };
    format!("{n} {unit}")
}

/// Time of a processor in four letters.
pub fn worked(ms: f64) -> String {
    match ms / 1000.0 {
        s if s < 1.0 => "0s".into(),
        s if s < 99.5 => format!("{s:.0}s"),
        s if s < 5970.0 => format!("{:.0}m", s / 60.0),
        s if s < 35_820.0 => format!("{:.1}h", s / 3600.0),
        s if s < 3_596_400.0 => format!("{:.0}h", s / 3600.0),
        s => format!("{:.0}d", s / 86_400.0),
    }
}

pub fn hm(time: i64) -> String {
    clock::text(time, "%H:%M")
}

pub fn hms(time: i64) -> String {
    clock::text(time, "%H:%M:%S")
}

/// Such as `24 Dec`.
pub fn day(time: i64) -> String {
    clock::text(time, "%-d %b")
}

/// Such as `Thu 24 Dec 2026 13:05`.
pub fn date_and_time(time: i64) -> String {
    clock::text(time, "%a %-d %b %Y %H:%M")
}

/// Round moments between two times, about `room` milliseconds or more apart, with their words.
pub fn ticks(from: i64, to: i64, room: i64) -> Vec<(i64, String)> {
    const STEPS: [i64; 13] = [
        10 * SECOND,
        30 * SECOND,
        MINUTE,
        2 * MINUTE,
        5 * MINUTE,
        10 * MINUTE,
        15 * MINUTE,
        30 * MINUTE,
        HOUR,
        2 * HOUR,
        3 * HOUR,
        6 * HOUR,
        12 * HOUR,
    ];
    let Some(step) = STEPS.into_iter().find(|step| *step >= room) else {
        return match [1, 2, 4, 7, 14].into_iter().find(|n| n * DAY >= room) {
            Some(every) => days(from, to, every),
            None => months(from, to, room),
        };
    };
    let ahead = clock::ahead(from);
    let first = (from + ahead).div_euclid(step) * step - ahead;
    let word = |time: i64| match (time + ahead).rem_euclid(DAY) {
        0 if step >= HOUR => day(time),
        _ if step < MINUTE => hms(time),
        _ => hm(time),
    };
    (first..=to)
        .step_by(step as usize)
        .filter(|time| *time >= from)
        .map(|time| (time, word(time)))
        .collect()
}

fn days(from: i64, to: i64, every: i64) -> Vec<(i64, String)> {
    let next = |date: &Date| date.tomorrow().ok();
    std::iter::successors(Some(clock::date(from)), next)
        .map(clock::start_of)
        .take_while(|start| *start <= to)
        // Counted from 1970, so that the same days are marked when the window moves.
        .filter(|start| ((start + clock::ahead(*start)) / DAY).rem_euclid(every) == 0)
        .filter(|start| *start >= from)
        .map(|start| (start, day(start)))
        .collect()
}

/// The first days of months, or of every second, third or sixth.
fn months(from: i64, to: i64, room: i64) -> Vec<(i64, String)> {
    let every = [1, 2, 3, 6]
        .into_iter()
        .find(|n| n * 30 * DAY >= room)
        .unwrap_or(12);
    let first = clock::date(from);
    let first = i64::from(first.year()) * 12 + i64::from(first.month()) - 1;
    (first..)
        .filter(|month| month % every == 0)
        .map_while(|month| Date::new((month / 12) as i16, (month % 12) as i8 + 1, 1).ok())
        .map(|date| (clock::start_of(date), date))
        .take_while(|(start, _)| *start <= to)
        .filter(|(start, _)| *start >= from)
        // January says which year begins.
        .map(|(start, date)| (start, if date.month() == 1 { "%Y" } else { "%b" }))
        .map(|(start, format)| (start, clock::text(start, format)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        assert_eq!(bytes(1023.0 * 1024.0), "1.0M");
        assert_eq!(bytes(0.0), "0B");
        assert_eq!(percent(9.96), "10%");
        assert!(
            [1e3, 1e5, 9.9e6, 1e9, 1e12]
                .iter()
                .all(|n| bytes(*n).len() <= 4)
        );
        assert_eq!(worked(751.0 * DAY as f64), "751d");
    }

    #[test]
    fn marks_stand_at_round_times() {
        let start = clock::start_of(Date::constant(2026, 12, 24));
        let hours: Vec<String> = ticks(start - HOUR, start + DAY - 1, 5 * HOUR)
            .into_iter()
            .map(|tick| tick.1)
            .collect();
        assert_eq!(hours, ["24 Dec", "06:00", "12:00", "18:00"]);
        assert_eq!(ticks(start, start + 9 * DAY, 2 * DAY).len(), 5);
    }

    #[test]
    fn long_windows_name_their_months() {
        let from = clock::start_of(Date::constant(2025, 11, 22));
        let names: Vec<String> = ticks(from, from + 395 * DAY, 60 * DAY)
            .into_iter()
            .map(|tick| tick.1)
            .collect();
        assert_eq!(names, ["2026", "Mar", "May", "Jul", "Sep", "Nov"]);
    }
}
