//! `pocketop why`: what this machine does out of the ordinary, and which programs cause it. With
//! `--at`, what happened around a moment in the past. The agent finds out, this puts it into words.

use std::collections::HashMap;
use std::io;

use pocketop_alerts::{clock, utc_offset};
use pocketop_core::protocol::{Alert, Reply, Request};
use pocketop_core::{
    Change, Event, EventKind, Finding, LogLine, LogQuery, ProgramChange, Severity, TimeRange, Why,
    WhyAt, now,
};
use pocketop_daemon::around::alike;

use crate::client::{call, clean, connect, duration, unexpected};
use crate::{Result, install};

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const DAY: i64 = 24 * 60 * MINUTE;
/// What fits on a screen. The lines about programs come from the agent, which limits them.
const EVENTS_SHOWN: usize = 10;
const ERRORS_SHOWN: usize = 8;
/// Of a line of the log.
const LONGEST: usize = 110;
/// Lines of the log that are looked at, the newest ones.
const MOST_LINES: usize = 5000;
/// Failed services and crashes are told for this long.
const EVENTS: i64 = 60 * MINUTE;

pub async fn explain() -> Result {
    let mut agent = connect().await?;
    let now = now();
    let Reply::Why(why) = call(&mut agent, Request::Why).await? else {
        return unexpected();
    };
    let Reply::Alerts(alerts) = call(&mut agent, Request::Alerts).await? else {
        return unexpected();
    };
    let events = Request::Events {
        range: TimeRange {
            from: now - EVENTS,
            to: now,
        },
        // Alerts are told apart from these.
        kinds: vec![
            EventKind::Agent,
            EventKind::Service,
            EventKind::Crash,
            EventKind::OutOfMemory,
        ],
        limit: 100,
    };
    let Reply::Events(events) = call(&mut agent, events).await? else {
        return unexpected();
    };
    print!("{}", text(&why, &alerts, &events, now));
    Ok(())
}

fn text(why: &Why, alerts: &[Alert], events: &[Event], now: i64) -> String {
    let mut text = String::new();
    for alert in alerts {
        let since = duration(now - alert.since);
        text += &format!("Alert for {since}: {}\n", clean(&alert.message));
    }
    for event in events {
        if event.severity >= Severity::Warning {
            let ago = duration(now - event.time);
            text += &format!("{ago} ago: {}\n", clean(&event.message));
        }
    }

    if !why.recorded {
        text += "Pocketop has recorded nothing in the last 10 minutes.\n";
        return text;
    }
    if why.known < 60 * MINUTE {
        text += "Pocketop needs an hour of history to know what is usual here.\n";
        return text;
    }
    for finding in &why.unusual {
        text += &line(finding);
        for program in &finding.programs {
            let (now, usual) = (&program.now, &program.usual);
            text += &format!("    {}: {now}, on average {usual}\n", clean(&program.name));
        }
    }
    if text.is_empty() {
        let ordinary: String = why.ordinary.iter().map(line).collect();
        text = format!("Nothing is out of the ordinary in the last 10 minutes.\n{ordinary}");
    }
    if why.known < 24 * 60 * MINUTE {
        let known = duration(why.known);
        text += &format!("What is usual comes from only {known} of history.\n");
    }
    text
}

pub async fn around(at: &str) -> Result {
    let now = now();
    let at = moment(at, now, ahead)?;
    let mut agent = connect().await?;
    let reply = call(&mut agent, Request::WhyAt { time: at }).await;
    let reply = reply.map_err(|error| {
        // An agent hangs up when it gets a request that it does not know.
        let gone = error.downcast_ref::<io::Error>().is_some_and(|error| {
            use io::ErrorKind::{BrokenPipe, ConnectionReset, UnexpectedEof};
            matches!(error.kind(), UnexpectedEof | ConnectionReset | BrokenPipe)
        });
        match gone {
            true => format!(
                "the agent closed the connection. It is probably older than this program and \
                 cannot look back yet. {}",
                install::advice("install")
            )
            .into(),
            false => error,
        }
    })?;
    let Reply::WhyAt(found) = reply else {
        return unexpected();
    };
    // With the rights of whoever asks, so the agent does not hand out what they may not read.
    let log = pocketop_core::logs(&LogQuery {
        after: Some(found.range.from - 1),
        before: Some(found.range.to + 1),
        severity: Some(Severity::Critical),
        limit: MOST_LINES,
        ..LogQuery::default()
    });
    let limit = pocketop_core::log_limit();
    print!("{}", story(&found, log.as_deref(), limit, at, now));
    Ok(())
}

/// How far the clock of this machine is ahead of UTC at a time.
fn ahead(time: i64) -> i64 {
    i64::from(utc_offset(time).unwrap_or(0)) * MINUTE
}

/// Unix milliseconds of a time on the clock of this machine: `15:37` is the last time it was that
/// late, with seconds or with a date in front if need be.
fn moment(text: &str, now: i64, ahead: impl Fn(i64) -> i64) -> std::result::Result<i64, String> {
    let wrong = || format!("`{text}` is no time such as 15:37, 15:37:12 or \"2026-12-29 15:37\"");
    let number = |part: &str, most: i64| {
        let is_number = (1..=4).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
        let value = is_number.then(|| part.parse::<i64>().ok()).flatten();
        value.filter(|value| *value <= most).ok_or_else(wrong)
    };
    let (date, time) = match text.trim().split_once([' ', 'T']) {
        Some((date, time)) => (Some(date), time.trim()),
        None => (None, text.trim()),
    };
    let parts: Vec<&str> = time.split(':').collect();
    let (hour, minute, second) = match parts[..] {
        [hour, minute] => (number(hour, 23)?, number(minute, 59)?, 0),
        [hour, minute, second] => (number(hour, 23)?, number(minute, 59)?, number(second, 59)?),
        _ => return Err(wrong()),
    };
    let of_day = (hour * 60 + minute) * MINUTE + second * SECOND;
    // The offset can be another one there than now. A clock that is set back shows a time twice,
    // and then it is the later one, if that has passed.
    let utc = |local: i64| {
        let either = [local - DAY, local + DAY].map(|near| local - ahead(near));
        let shown = either
            .into_iter()
            .filter(|time| time + ahead(*time) == local && *time <= now);
        shown
            .max()
            .unwrap_or_else(|| local - ahead(local - ahead(local)))
    };
    let Some(date) = date else {
        let today = (now + ahead(now)).div_euclid(DAY) * DAY;
        let time = utc(today + of_day);
        let time = if time > now {
            utc(today - DAY + of_day)
        } else {
            time
        };
        return Ok(time);
    };
    let parts: Vec<&str> = date.split('-').collect();
    let [year, month, day] = parts[..] else {
        return Err(wrong());
    };
    let (year, month, day) = (number(year, 9999)?, number(month, 12)?, number(day, 31)?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let length = match month {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if year < 1970 || month < 1 || day < 1 || day > length {
        return Err(wrong());
    }
    // Days since 1970, after Howard Hinnant's `days_from_civil`. Years start in March there.
    let shifted = year - i64::from(month < 3);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_era = shifted % 400;
    let of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let days = shifted / 400 * 146_097 + of_era - 719_468;
    Ok(utc(days * DAY + of_day))
}

/// `15:37:12`, on the clock of this machine.
fn seconds(time: i64) -> String {
    let local = time + ahead(time);
    let of_day = local.rem_euclid(DAY) / SECOND;
    let (hour, minute, second) = (of_day / 3600, of_day / 60 % 60, of_day % 60);
    format!("{hour:02}:{minute:02}:{second:02}")
}

/// A line of the story.
struct Entry {
    time: i64,
    label: &'static str,
    text: String,
}

fn story(
    found: &WhyAt,
    log: std::result::Result<&[LogLine], &String>,
    log_limit: Option<&str>,
    at: i64,
    now: i64,
) -> String {
    let WhyAt { range, .. } = found;
    let mut text = format!(
        "Around {}, from {} to {}. Each line is a fact of its own, not a cause of the next.\n\n",
        clock(at, now),
        seconds(range.from),
        seconds(range.to),
    );
    let mut entries: Vec<Entry> = found.programs.iter().map(program).collect();
    entries.extend(found.gaps.iter().map(|gap| {
        let until = match gap.to >= range.to {
            true => "for the rest of this time".to_owned(),
            false => format!("until {}", seconds(gap.to)),
        };
        Entry {
            time: gap.from,
            label: "gap",
            text: format!(
                "nothing was recorded {until}: the machine was off or asleep, or the agent did \
                 not run"
            ),
        }
    }));
    let (events, more_events) = events(&found.events, at);
    let more_events = more_events + found.left_out.events as usize;
    entries.extend(events);
    let (errors, more_errors) = errors(log.unwrap_or_default(), at);
    entries.extend(errors);

    entries.sort_by_key(|entry| entry.time);
    for entry in &entries {
        let time = seconds(entry.time);
        // The agent can say how a gap ended much later, also on another day.
        let time = match entry.time > range.to + DAY / 2 {
            true => clock(entry.time, now),
            false => time,
        };
        text += &format!("{time}  {:<9} {}\n", entry.label, clean(&entry.text));
    }
    if entries.is_empty() {
        text += "Nothing happened that is worth a line.\n";
    }

    let mut notes = Vec::new();
    let left_out = &found.left_out;
    if left_out.starts > 0 || left_out.ends > 0 {
        let often: Vec<String> = left_out
            .often
            .iter()
            .map(|often| format!("{} {}", often.starts, clean(&often.name)))
            .collect();
        let often = match often.is_empty() {
            true => String::new(),
            false => format!(", most often {}", often.join(", ")),
        };
        notes.push(format!(
            "Not listed: {} starts and {} ends of processes{often}.",
            left_out.starts, left_out.ends
        ));
    }
    if more_events > 0 {
        notes.push(format!(
            "{more_events} more events: see `events` in `pocketop api`."
        ));
    }
    if more_errors > 0 {
        notes.push(format!(
            "{more_errors} more kinds of errors are in the log."
        ));
    }
    match found.processes_since {
        None => notes.push(
            "No single processes are recorded or kept for this time, so starts and ends are not \
             listed, and short times without records may not show."
                .into(),
        ),
        Some(since) if since > range.from => notes.push(format!(
            "Single processes are kept only from {} on.",
            clock(since, now)
        )),
        Some(since) if range.from - since < DAY => notes.push(format!(
            "Single processes are kept from only {} before this, too little to tell which \
             programs run rarely.",
            duration(range.from - since)
        )),
        Some(_) => {}
    }
    if let Some(limit) = log_limit {
        notes.push(format!("Errors of others are missing. {limit}"));
    }
    match log {
        Err(problem) => notes.push(format!("The log could not be read: {}", clean(problem))),
        Ok(lines) if lines.len() >= MOST_LINES => {
            notes.push("There were so many errors in the log that only the last are told.".into());
        }
        Ok(_) => {}
    }
    for note in notes {
        text += &note;
        text.push('\n');
    }
    text + "\n" + &load(&found.why, range)
}

fn program(change: &ProgramChange) -> Entry {
    let label = match change.change {
        Change::Started => "started",
        Change::Ended => "ended",
        Change::LastSeen => "last seen",
        Change::Booted => {
            return Entry {
                time: change.time,
                label: "started",
                text: format!(
                    "the machine came up, and {} processes with it",
                    change.count
                ),
            };
        }
    };
    let named = change.names.len() as u32;
    let mut text = match &change.names[..] {
        [name] if change.count > 1 => format!("{name} ×{}", change.count),
        [most @ .., last] if change.count == named && !most.is_empty() => {
            format!("{} and {last}", most.join(", "))
        }
        names if change.count > named => {
            format!("{} and {} more", names.join(", "), change.count - named)
        }
        names => names.join(", "),
    };
    if let Some(service) = &change.service {
        text = format!("{text} ({service})");
    }
    if let Some(container) = &change.container {
        let new = if change.new_container { "new " } else { "" };
        text = format!("in {new}container {container}: {text}");
    }
    if let Some(before) = change.before {
        text = format!("{text}; the one before was last seen {}", seconds(before));
    }
    Entry {
        time: change.time,
        label,
        text,
    }
}

/// The most severe and then the closest ones, each kind once. And how many more there are.
fn events(events: &[Event], at: i64) -> (Vec<Entry>, usize) {
    let mut alike_ones = HashMap::new();
    let mut found: Vec<(&Event, u32)> = Vec::new();
    for event in events {
        let place = *alike_ones
            .entry((event.kind, alike(&event.message)))
            .or_insert(found.len());
        match found.get_mut(place) {
            Some((kept, count)) => {
                *count += 1;
                if event.time.abs_diff(at) < kept.time.abs_diff(at) {
                    *kept = event;
                }
            }
            None => found.push((event, 1)),
        }
    }
    found.sort_by_key(|(event, _)| (std::cmp::Reverse(event.severity), event.time.abs_diff(at)));
    let more = found.len().saturating_sub(EVENTS_SHOWN);
    found.truncate(EVENTS_SHOWN);
    let entries = found.into_iter().map(|(event, count)| {
        let label = match event.kind {
            EventKind::Crash => "crash",
            EventKind::OutOfMemory => "memory",
            EventKind::Service => "service",
            EventKind::Container => "container",
            EventKind::AlertFiring | EventKind::AlertResolved => "alert",
            EventKind::Agent => "machine",
            EventKind::Port | EventKind::Device | EventKind::Action => "action",
        };
        let mut text = event.message.clone();
        if count > 1 {
            text += &format!(" (and {} like it)", count - 1);
        }
        Entry {
            time: event.time,
            label,
            text,
        }
    });
    (entries.collect(), more)
}

/// Errors in the log, the same one once with a count. The closest ones.
fn errors(lines: &[LogLine], at: i64) -> (Vec<Entry>, usize) {
    let mut alike_ones = HashMap::new();
    let mut found: Vec<(&LogLine, &str, u32)> = Vec::new();
    for line in lines {
        // A report of a crash goes on for pages.
        let first = line.message.lines().next().unwrap_or_default().trim();
        if first.is_empty() {
            continue;
        }
        let source = line.source.split('@').next().unwrap_or_default();
        let place = *alike_ones
            .entry((alike(source), alike(first)))
            .or_insert(found.len());
        match found.get_mut(place) {
            Some((kept, text, count)) => {
                *count += 1;
                if line.time.abs_diff(at) < kept.time.abs_diff(at) {
                    (*kept, *text) = (line, first);
                }
            }
            None => found.push((line, first, 1)),
        }
    }
    found.sort_by_key(|(line, ..)| line.time.abs_diff(at));
    let more = found.len().saturating_sub(ERRORS_SHOWN);
    found.truncate(ERRORS_SHOWN);
    let entries = found.into_iter().map(|(line, first, count)| {
        let source = line.source.split('@').next().unwrap_or_default();
        let short: String = first.chars().take(LONGEST).collect();
        let cut = if short.len() < first.len() { "…" } else { "" };
        let mut text = format!("{source}: {short}{cut}");
        if count > 1 {
            text += &format!(" ({count} times)");
        }
        Entry {
            time: line.time,
            label: "error",
            text,
        }
    });
    (entries.collect(), more)
}

fn load(why: &Why, range: &TimeRange) -> String {
    if !why.recorded {
        return "The load of this time was not recorded.\n".into();
    }
    if why.known < 60 * MINUTE {
        return "The load cannot be compared: less than an hour of history is from before.\n"
            .into();
    }
    let mut text = format!(
        "Load from {} to {}, compared with the week before:\n",
        seconds(range.from),
        seconds(range.to)
    );
    for finding in &why.unusual {
        text += &line(finding);
        for program in &finding.programs {
            let (now, usual) = (&program.now, &program.usual);
            text += &format!("    {}: {now}, on average {usual}\n", clean(&program.name));
        }
    }
    if why.unusual.is_empty() {
        text += "Nothing was out of the ordinary.\n";
        text += &why.ordinary.iter().map(line).collect::<String>();
    }
    if why.known < 24 * 60 * MINUTE {
        let known = duration(why.known);
        text += &format!("What is usual comes from only {known} of history.\n");
    }
    text
}

fn line(finding: &Finding) -> String {
    let says = clean(&finding.says);
    format!("{says}. Usually it stays below {}.\n", finding.usual)
}

#[cfg(test)]
mod tests {
    use pocketop_core::{LeftOut, Metric, Often, Point, Series, UsageTotal};
    use pocketop_daemon::why::{Past, RECENT, compare};

    use super::*;

    fn series(
        metric: Metric,
        label: &str,
        gap: i64,
        values: impl IntoIterator<Item = f64>,
    ) -> Series {
        let point = |(index, average)| Point {
            time: index as i64 * gap,
            average,
            peak: average,
        };
        Series {
            metric,
            label: label.into(),
            points: values.into_iter().enumerate().map(point).collect(),
        }
    }

    /// The same value for two days, or for ten minutes.
    fn usually(metric: Metric, label: &str, value: f64) -> Series {
        series(metric, label, RECENT, [value; 288])
    }
    fn lately(metric: Metric, label: &str, value: f64) -> Series {
        series(metric, label, 10_000, [value; 60])
    }

    fn app(name: &str, cpu_ms: u64, down_bytes: u64) -> UsageTotal {
        UsageTotal {
            name: name.into(),
            cpu_ms,
            down_bytes,
            ..UsageTotal::default()
        }
    }

    fn say(recent: &Past, usual: &Past) -> String {
        text(&compare(recent, usual), &[], &[], 0)
    }

    #[test]
    fn large_sizes_are_in_gigabytes() {
        let sizes =
            [23 << 20, 1023 << 20, (1 << 30) - 1, 1 << 30, 12_700 << 20].map(crate::client::size);
        assert_eq!(
            sizes,
            ["23.0 MB", "1023.0 MB", "1.0 GB", "1.0 GB", "12.4 GB"]
        );
    }

    #[test]
    fn names_what_is_unusual_and_who_causes_it() {
        // Busy in less than 5% of the time, so that is not usual.
        let cpu = (0..288).map(|at| if at < 10 { 90.0 } else { f64::from(at % 20) });
        let mut usual = Past {
            series: vec![
                series(Metric::CpuUsed, "", RECENT, cpu),
                usually(Metric::MemoryUsed, "", 50.0),
                usually(Metric::NetworkDown, "eth0", 2048.0),
            ],
            // 2% of one core, and 50%.
            apps: vec![app("rustc", 3_456_000, 0), app("firefox", 86_400_000, 0)],
        };
        let mut recent = Past {
            series: vec![
                lately(Metric::NetworkDown, "eth0", 9e6),
                lately(Metric::CpuUsed, "", 75.0),
                lately(Metric::MemoryUsed, "", 55.0),
                // Was not there before.
                lately(Metric::DiskBusy, "/new", 99.0),
            ],
            apps: vec![
                app("firefox", 306_000, 0),
                app("cu\x1brl", 3000, 5 << 30),
                app("other", 9_000_000, 0),
                app("rustc", 1_800_000, 0),
            ],
        };
        let expected = "The processor was 75% busy. Usually it stays below 19%.\n    \
             rustc: 300% of one core, on average 2% of one core\n\
             eth0 received 8.6 MB/s. Usually it stays below 2 KB/s.\n    \
             cu?rl: 8.5 MB/s, on average 0 KB/s\n";
        assert_eq!(say(&recent, &usual), expected);
        // The store cuts the first step where the week begins.
        usual.series[0].points[0].time = RECENT - 1000;
        assert_eq!(say(&recent, &usual), expected);
        // It slept until two minutes ago.
        recent.series[1].points.truncate(12);
        recent.apps = vec![app("rustc", 360_000, 0)];
        assert!(say(&recent, &usual).contains("rustc: 300% of one core"));
    }

    #[test]
    fn says_when_there_is_nothing_to_tell() {
        let past = |series| Past {
            series,
            apps: Vec::new(),
        };
        let usual = past(vec![
            usually(Metric::CpuUsed, "", 19.0),
            usually(Metric::MemoryUsed, "", 50.0),
        ]);
        let recent = past(vec![
            lately(Metric::CpuUsed, "", 20.0),
            lately(Metric::MemoryUsed, "", 55.0),
        ]);
        let nothing = "Nothing is out of the ordinary in the last 10 minutes.\n\
             The processor was 20% busy. Usually it stays below 19%.\n\
             Memory was 55% full. Usually it stays below 50%.\n";
        assert_eq!(say(&recent, &usual), nothing);

        let alert = Alert {
            rule: "disk".into(),
            subject: "/".into(),
            severity: Severity::Critical,
            message: "/ is 97% full".into(),
            since: 0,
        };
        let told = text(&compare(&recent, &usual), &[alert], &[], 120_000);
        assert_eq!(told, "Alert for 2m 0s: / is 97% full\n");

        // Such as when the history was turned off.
        let empty = past(Vec::new());
        let told = say(&empty, &usual);
        assert_eq!(
            told,
            "Pocketop has recorded nothing in the last 10 minutes.\n"
        );
        assert!(say(&recent, &empty).contains("needs an hour"));
        let hours = past(vec![series(Metric::CpuUsed, "", RECENT, [20.0; 12])]);
        assert!(say(&recent, &hours).ends_with("only 2h 0m of history.\n"));
    }

    #[test]
    fn full_is_told_and_warm_only_once() {
        let past = |series| Past {
            series,
            apps: Vec::new(),
        };
        let usual = past(vec![
            usually(Metric::CpuUsed, "", 10.0),
            usually(Metric::MemoryUsed, "", 92.0),
            usually(Metric::DiskUsed, "/", 100.0),
            usually(Metric::Temperature, "core 0", 40.0),
            usually(Metric::Temperature, "core 1", 40.0),
        ]);
        let recent = past(vec![
            lately(Metric::MemoryUsed, "", 97.0),
            lately(Metric::DiskUsed, "/", 100.0),
            lately(Metric::Temperature, "core 0", 60.0),
            lately(Metric::Temperature, "core 1", 61.0),
        ]);
        assert_eq!(
            say(&recent, &usual),
            "Memory was 97% full. Usually it stays below 92%.\n\
             The sensor core 1 was at 61 °C. Usually it stays below 40 °C.\n"
        );
    }

    #[test]
    fn a_time_alone_is_the_last_time_it_was_that() {
        let now = moment("2026-06-15 12:00", 0, ahead).unwrap();
        let at = |text| moment(text, now, ahead).unwrap();
        assert_eq!(at("11:30"), now - 30 * MINUTE);
        assert_eq!(at("12:00:05"), now - DAY + 5 * SECOND);
        assert_eq!(at(" 2026-06-15T12:00 "), now);
        assert_eq!(seconds(at("09:05:07")), "09:05:07");
        assert_eq!(at("2028-02-29 00:00") - at("2028-02-28 00:00"), DAY);
        for wrong in [
            "",
            "9",
            "24:00",
            "12:60",
            "-1:00",
            "12:00:00:00",
            "yesterday",
            "2026-06-15",
            "2026-02-29 10:00",
            "2026-13-01 10:00",
        ] {
            assert!(moment(wrong, now, ahead).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_time_that_the_clock_shows_twice_is_the_later_one_that_has_passed() {
        let midnight = moment("2026-10-25 00:00", i64::MAX, |_| 0).unwrap();
        let hour = 60 * MINUTE;
        // Set back from two hours ahead to one, when it shows 03:00.
        let set_back = |time| {
            if time < midnight + hour {
                2 * hour
            } else {
                hour
            }
        };
        let at = |now| moment("02:30", now, set_back).unwrap();
        assert_eq!(at(midnight + 45 * MINUTE), midnight + 30 * MINUTE);
        assert_eq!(at(midnight + 2 * hour), midnight + 90 * MINUTE);
    }

    #[test]
    fn a_story_is_told_in_time_order_and_says_what_it_leaves_out() {
        let at = moment("2026-06-15 12:00", 0, ahead).unwrap();
        let program = |after, change, names: &[&str], count| ProgramChange {
            time: at + after * SECOND,
            change,
            names: names.iter().map(|name| (*name).into()).collect(),
            count,
            service: None,
            container: None,
            new_container: false,
            before: None,
        };
        let found = WhyAt {
            range: TimeRange {
                from: at - 5 * MINUTE,
                to: at + 5 * MINUTE,
            },
            processes_since: Some(at - 7 * DAY),
            gaps: vec![TimeRange {
                from: at + MINUTE,
                to: at + 5 * MINUTE,
            }],
            events: vec![Event {
                time: at + 2 * SECOND,
                kind: EventKind::Crash,
                severity: Severity::Warning,
                subject: "xserver".into(),
                message: "xserver crashed".into(),
                about: None,
            }],
            programs: vec![
                ProgramChange {
                    container: Some("web".into()),
                    new_container: true,
                    ..program(0, Change::Started, &["init", "devd"], 16)
                },
                ProgramChange {
                    service: Some("display.service".into()),
                    before: Some(at - 2 * SECOND),
                    ..program(3, Change::Started, &["xserver"], 1)
                },
                program(4, Change::LastSeen, &["editor", "shell"], 2),
                program(5, Change::Ended, &["cc"], 4),
            ],
            left_out: LeftOut {
                starts: 30,
                ends: 20,
                often: vec![Often {
                    name: "cc".into(),
                    starts: 25,
                }],
                events: 0,
            },
            why: Why {
                recorded: false,
                known: 0,
                unusual: Vec::new(),
                ordinary: Vec::new(),
            },
        };
        let line = |after, message: &str| LogLine {
            time: at + after * SECOND,
            severity: Severity::Critical,
            source: "kernel".into(),
            message: message.into(),
        };
        let log = [line(1, "flip timeout 1\nmore"), line(9, "flip timeout 2")];
        assert_eq!(
            story(&found, Ok(&log), None, at, at + 60 * MINUTE),
            "Around 12:00, from 11:55:00 to 12:05:00. \
             Each line is a fact of its own, not a cause of the next.\n\n\
             12:00:00  started   in new container web: init, devd and 14 more\n\
             12:00:01  error     kernel: flip timeout 1 (2 times)\n\
             12:00:02  crash     xserver crashed\n\
             12:00:03  started   xserver (display.service); \
             the one before was last seen 11:59:58\n\
             12:00:04  last seen editor and shell\n\
             12:00:05  ended     cc ×4\n\
             12:01:00  gap       nothing was recorded for the rest of this time: \
             the machine was off or asleep, or the agent did not run\n\
             Not listed: 30 starts and 20 ends of processes, most often 25 cc.\n\n\
             The load of this time was not recorded.\n"
        );
    }
}
