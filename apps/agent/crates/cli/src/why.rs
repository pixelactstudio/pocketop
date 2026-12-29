//! `pocketop why`: what this machine does out of the ordinary, and which programs cause it. The
//! agent compares, this puts it into words.

use pocketop_core::protocol::{Alert, Reply, Request};
use pocketop_core::{Event, EventKind, Finding, Severity, TimeRange, Why, now};

use crate::Result;
use crate::client::{call, clean, connect, duration, unexpected};

const MINUTE: i64 = 60_000;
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

fn line(finding: &Finding) -> String {
    let says = clean(&finding.says);
    format!("{says}. Usually it stays below {}.\n", finding.usual)
}

#[cfg(test)]
mod tests {
    use pocketop_core::{Metric, Point, Series, UsageTotal};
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
}
