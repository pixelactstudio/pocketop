//! Times in words, and the marks on an axis of time.

use kit::Date;
use kit::clock::{self, DAY, HOUR, MINUTE, SECOND};

/// Such as `14:05`.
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

/// Such as `Thu 24 Dec`.
pub fn weekday(time: i64) -> String {
    clock::text(time, "%a %-d %b")
}

/// Such as `3h 05m`.
pub fn ago(seconds: i64) -> String {
    match seconds.max(0) {
        s @ 0..60 => format!("{s}s"),
        s @ 60..3600 => format!("{}min", s / 60),
        s @ 3600..86400 => format!("{}h {:02}m", s / 3600, s / 60 % 60),
        s => format!("{}d {}h", s / 86400, s / 3600 % 24),
    }
}

/// Round local times between two moments, at least `room` milliseconds apart, with their words.
pub fn ticks(from: i64, to: i64, room: i64) -> Vec<(i64, String)> {
    const STEPS: [i64; 18] = [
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
        DAY,
        2 * DAY,
        4 * DAY,
        7 * DAY,
        14 * DAY,
    ];
    let Some(step) = STEPS.into_iter().find(|step| *step >= room) else {
        return months(from, to, room);
    };
    let start = from + clock::ahead(from);
    let first = start.div_euclid(step) * step;
    let count = (to - from) / step + 2;
    (0..=count)
        .map(|n| {
            let local = first + n * step;
            // The clock can change inside of the range.
            let time = local - clock::ahead(local - clock::ahead(from));
            let text = if local.rem_euclid(DAY) == 0 && step >= HOUR {
                day(time)
            } else if step < MINUTE {
                hms(time)
            } else {
                hm(time)
            };
            (time, text)
        })
        .filter(|tick| (from..=to).contains(&tick.0))
        .collect()
}

/// The first days of months. January says its year.
fn months(from: i64, to: i64, room: i64) -> Vec<(i64, String)> {
    let every = [1, 2, 3, 6, 12].into_iter().find(|n| n * 30 * DAY >= room);
    let every = every.unwrap_or(12);
    let (first, last) = (
        month_number(clock::date(from)),
        month_number(clock::date(to)),
    );
    (first..=last)
        .filter(|number| number % every == 0)
        .map(|number| {
            let date = month(number);
            let word = if number % 12 == 0 { "%Y" } else { "%b" };
            (clock::start_of(date), date.strftime(word).to_string())
        })
        .filter(|tick| (from..=to).contains(&tick.0))
        .collect()
}

/// Months counted from the year 0, so that one can calculate with them.
pub fn month_number(date: Date) -> i64 {
    i64::from(date.year()) * 12 + i64::from(date.month()) - 1
}

/// The first day of a month with this number.
pub fn month(number: i64) -> Date {
    let (year, month) = (number.div_euclid(12), number.rem_euclid(12) + 1);
    Date::new(year as i16, month as i8, 1).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_round_local_times() {
        let start = clock::start_of(Date::constant(2026, 12, 24));
        let day = ticks(start - HOUR, start + DAY, 5 * HOUR);
        assert_eq!((day[0].0, day[0].1.as_str()), (start, "24 Dec"));
        assert_eq!(day[1].1, "06:00");
        let year = ticks(start - 370 * DAY, start, 40 * DAY);
        assert_eq!(year[0].1, "2026");
        assert_eq!(year[1].1, "Mar");
        assert!(ticks(start, start, HOUR).len() <= 1);
    }

    #[test]
    fn months_have_numbers() {
        let date = Date::constant(2026, 12, 24);
        assert_eq!(month(month_number(date)), Date::constant(2026, 12, 1));
        assert_eq!(month(month_number(date) + 1), Date::constant(2027, 1, 1));
    }
}
