//! Numbers and times in few letters, and texts that fit their place. Names of programs come from
//! strangers and can have wide letters, so everything here counts cells and not letters.

use std::borrow::Cow;

use kit::Date;
use kit::clock::{self, DAY, HOUR, MINUTE, SECOND};
use ratatui::buffer::CellWidth;

/// The cells that a text takes.
pub fn width(text: &str) -> u16 {
    text.cell_width()
}

fn width_of(letter: char) -> u16 {
    letter.encode_utf8(&mut [0; 4]).cell_width()
}

pub fn fit(text: &str, room: u16) -> Cow<'_, str> {
    if width(text) <= room {
        return text.into();
    }
    let mut left = room.saturating_sub(1);
    let start = text.chars().take_while(|letter| {
        let is_in = width_of(*letter) <= left;
        left = left.saturating_sub(width_of(*letter));
        is_in
    });
    let mut cut: String = start.collect();
    if room > 0 {
        cut.push('…');
    }
    cut.into()
}

/// Cuts a name that is too long. When another one would then look the same, the middle goes, so that
/// both ends are still there to tell them apart.
pub fn apart<'a>(
    text: &'a str,
    room: u16,
    mut others: impl Iterator<Item = &'a str>,
) -> Cow<'a, str> {
    let cut = fit(text, room);
    if cut == text || room < 6 || !others.any(|other| other != text && fit(other, room) == cut) {
        return cut;
    }
    let mut left = (room - 1) * 3 / 5;
    let end = text.chars().rev().take_while(|letter| {
        let is_in = width_of(*letter) <= left;
        left = left.saturating_sub(width_of(*letter));
        is_in
    });
    let end: Vec<char> = end.collect();
    let used: u16 = end.iter().map(|letter| width_of(*letter)).sum();
    let start = fit(text, room - used);
    start.chars().chain(end.into_iter().rev()).collect()
}

/// Breaks a text into lines at its spaces, and words that are longer than a line anywhere.
pub fn wrap(text: &str, room: u16) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut used = 0;
    for word in text.split_whitespace() {
        if used > 0 {
            if used + 1 + width(word) <= room {
                lines.last_mut().into_iter().for_each(|line| line.push(' '));
                used += 1;
            } else {
                lines.push(String::new());
                used = 0;
            }
        }
        for letter in word.chars() {
            let long = width_of(letter);
            if used + long > room && used > 0 {
                lines.push(String::new());
                used = 0;
            }
            lines
                .last_mut()
                .into_iter()
                .for_each(|line| line.push(letter));
            used += long;
        }
    }
    lines
}

/// Such as `862M`. Short, because it stands in columns.
pub fn bytes(amount: f64) -> String {
    let (number, unit) = split_bytes(amount);
    format!("{number}{unit}")
}

pub fn split_bytes(amount: f64) -> (String, &'static str) {
    let (mut amount, mut unit) = (amount.max(0.0), 0);
    while amount >= 999.5 && unit < 4 {
        amount /= 1024.0;
        unit += 1;
    }
    let digits = usize::from(unit > 0 && amount < 9.95);
    (
        format!("{amount:.digits$}"),
        ["B", "K", "M", "G", "T"][unit],
    )
}

pub fn per_second(amount: f64) -> String {
    format!("{}/s", bytes(amount))
}

pub fn percent(part: f64) -> String {
    if part < 0.05 {
        "0%".into()
    } else if part < 9.95 {
        format!("{part:.1}%")
    } else {
        format!("{part:.0}%")
    }
}

/// `1 process` or `3 processes`.
pub fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

/// A length of time in few letters.
pub fn short(seconds: i64) -> String {
    match seconds.max(0) {
        s @ 0..60 => format!("{s}s"),
        s @ 60..3600 => format!("{}min", s / 60),
        s @ 3600..86_400 => format!("{}h {:02}m", s / 3600, s / 60 % 60),
        s => format!("{}d {}h", s / 86_400, s / 3600 % 24),
    }
}

/// How a battery is, and whether it needs a look.
pub fn battery(battery: &kit::Battery) -> (String, bool) {
    let left = battery.seconds_left.map(|left| short(left as i64));
    let words = match (battery.state.as_str(), left) {
        ("charging", Some(left)) => format!("full in {left}"),
        ("discharging", Some(left)) => format!("{left} left"),
        ("discharging", None) => "in use".into(),
        ("idle", _) => "plugged in".into(),
        (state, _) => state.into(),
    };
    let is_low = battery.percent < 10.0 && battery.state == "discharging";
    (words, is_low)
}

/// Time of a processor in four letters.
pub fn worked(seconds: f64) -> String {
    match seconds {
        s if s < 0.5 => "·".into(),
        s if s < 99.5 => format!("{s:.0}s"),
        s if s < 5970.0 => format!("{:.0}m", s / 60.0),
        s if s < 35_820.0 => format!("{:.1}h", s / 3600.0),
        s if s < 3_596_400.0 => format!("{:.0}h", s / 3600.0),
        s => format!("{:.0}d", s / 86_400.0),
    }
}

/// A length of time in words, such as `6 hours` or `13 months`.
pub fn long(time: i64) -> String {
    let say =
        |number: i64, word: &str| format!("{number} {word}{}", if number == 1 { "" } else { "s" });
    let round = |unit: i64| (time + unit / 2) / unit;
    match time {
        ..HOUR => say(round(MINUTE), "minute"),
        time if time < DAY && time % HOUR >= 5 * MINUTE && time < 3 * HOUR => format!(
            "{} {}",
            say(time / HOUR, "hour"),
            say(time % HOUR / MINUTE, "minute")
        ),
        time if time < 2 * DAY - HOUR => say(round(HOUR), "hour"),
        time if time < 62 * DAY => say(round(DAY), "day"),
        time if (time - 365 * DAY).abs() < 3 * DAY => "1 year".into(),
        time if time < 750 * DAY => say((time as f64 / DAY as f64 / 30.44).round() as i64, "month"),
        _ => say(round(365 * DAY), "year"),
    }
}

pub fn to_seconds(time: i64) -> String {
    clock::text(time, "%H:%M:%S")
}

pub fn to_minutes(time: i64) -> String {
    clock::text(time, "%H:%M")
}

/// Such as `Thu 24 Dec`.
pub fn weekday(time: i64) -> String {
    clock::text(time, "%a %-d %b")
}

/// Such as `24 Dec 2026`.
pub fn date(time: i64) -> String {
    clock::text(time, "%-d %b %Y")
}

/// The time of something in a range of this length, as exact as the range needs it.
pub fn moment(time: i64, range: i64) -> String {
    let format = match range {
        _ if range <= 6 * HOUR => "%H:%M:%S",
        _ if range <= DAY + HOUR => "%H:%M",
        _ if range <= 300 * DAY => "%-d %b %H:%M",
        _ => "%-d %b %Y",
    };
    clock::text(time, format)
}

/// Round moments between two times, about `room` milliseconds or more apart, with their words.
pub fn ticks(from: i64, to: i64, room: i64) -> Vec<(i64, String)> {
    // Long times are cut at the start of months.
    if room > 12 * DAY {
        let by = [1, 2, 3, 6, 12]
            .into_iter()
            .find(|months| i64::from(*months) * 30 * DAY >= room)
            .unwrap_or(12);
        let first = clock::date(from);
        let months = (0..).map(|n| i32::from(first.month() - 1) / by * by + n * by);
        return months
            .map_while(|month| {
                let year = first.year() + (month / 12) as i16;
                Date::new(year, (month % 12 + 1) as i8, 1).ok()
            })
            .map(|date| {
                let format = if date.month() == 1 { "%Y" } else { "%b" };
                (clock::start_of(date), date.strftime(format).to_string())
            })
            .skip_while(|tick| tick.0 < from)
            .take_while(|tick| tick.0 <= to)
            .collect();
    }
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
    let step = STEPS
        .into_iter()
        .find(|step| *step >= room)
        .unwrap_or(14 * DAY);
    let ahead = clock::ahead(from);
    let first = (from + ahead).div_euclid(step) * step;
    (0..)
        .map(|n| first + n * step)
        // The clocks can change on the way.
        .map(|local| local - clock::ahead(local - ahead))
        .skip_while(|time| *time < from)
        .take_while(|time| *time <= to)
        .map(|time| {
            let is_midnight = (time + clock::ahead(time)).rem_euclid(DAY) == 0;
            let format = if is_midnight && step >= HOUR {
                "%-d %b"
            } else if step < MINUTE {
                "%H:%M:%S"
            } else {
                "%H:%M"
            };
            (time, clock::text(time, format))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cut_by_cells() {
        assert_eq!(fit("firefox", 7), "firefox");
        assert_eq!(fit("firefox", 5), "fire…");
        assert_eq!(fit("日本語日本語", 6), "日本…");
        for room in 0..14 {
            assert!(width(&fit("a日本語 ~é🦀 b", room)) <= room);
        }
        let all = [
            "shop-dev-postgres-1",
            "shop-dev-postgres-2",
            "a-long-name-of-one",
        ];
        let cut = |n: usize| apart(all[n], 12, all.into_iter());
        assert_eq!(
            [cut(0), cut(1), cut(2)],
            ["shop-…gres-1", "shop-…gres-2", "a-long-name…"]
        );
    }

    #[test]
    fn long_words_break_too() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(
            wrap("a /very/long/path b", 6),
            ["a", "/very/", "long/p", "ath b"]
        );
        assert_eq!(wrap("日本語日本", 4), ["日本", "語日", "本"]);
        assert_eq!(wrap("", 4), [""]);
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!(bytes(1023.0 * 1024.0), "1.0M");
        assert_eq!(bytes(0.0), "0B");
        assert_eq!(percent(9.96), "10%");
        assert!(
            [1e3, 1e5, 9.9e6, 1e9, 1e12]
                .map(bytes)
                .iter()
                .all(|text| text.len() <= 4)
        );
    }

    #[test]
    fn lengths_in_words() {
        let times = [
            5 * MINUTE,
            HOUR,
            90 * MINUTE,
            6 * HOUR,
            DAY,
            7 * DAY,
            90 * DAY,
            365 * DAY,
            397 * DAY,
        ];
        let words = [
            "5 minutes",
            "1 hour",
            "1 hour 30 minutes",
            "6 hours",
            "24 hours",
            "7 days",
            "3 months",
            "1 year",
            "13 months",
        ];
        assert_eq!(times.map(long), words);
    }

    #[test]
    fn marks_of_time_are_round() {
        let (from, to) = (1_767_989_730_000, 1_767_989_730_000 + 6 * HOUR);
        let hours = ticks(from, to, 50 * MINUTE);
        assert!((5..=7).contains(&hours.len()));
        assert!(
            hours
                .iter()
                .all(|tick| tick.1.ends_with(":00") || !tick.1.contains(':'))
        );
        let months = ticks(from - 397 * DAY, from, 29 * DAY);
        assert_eq!(months.len(), 13);
        assert!(
            months.iter().any(|tick| tick.1 == "2025") && months.iter().any(|tick| tick.1 == "Mar")
        );
        assert_eq!(ticks(from - 397 * DAY, from, 80 * DAY).len(), 5);
    }
}
