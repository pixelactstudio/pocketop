//! `pocketop why`: what this machine does out of the ordinary, and which programs cause it. A program
//! that shows numbers cannot tell whether 60% is much here. The history can.

use pocketop_core::protocol::{Alert, Reply, Request};
use pocketop_core::{
    Event, EventKind, GroupBy, HistoryQuery, Metric, Series, Severity, TimeRange, UsageTotal, now,
};
use pocketop_ipc::Client;

use crate::Result;
use crate::client::{call, clean, connect, duration, size, unexpected};

const MINUTE: i64 = 60_000;
/// What counts as now. The history has the programs every 30 seconds, so much less says little.
const RECENT: i64 = 10 * MINUTE;
/// What counts as usual is the week before.
const USUAL: i64 = 7 * 24 * 60 * MINUTE;
/// As long as `RECENT` each, because an average over less time goes higher.
const POINTS: u32 = (USUAL / RECENT) as u32;
/// Failed services are told for this long.
const EVENTS: i64 = 60 * MINUTE;

struct Look {
    metric: Metric,
    says: &'static str,
    unit: fn(f64) -> String,
    /// How far above the usual it has to be. Without this, 3% instead of 1% would be news.
    least: f64,
    cause: Option<Cause>,
}

/// What a program used per second, to find out who is behind it.
struct Cause {
    amount: fn(&UsageTotal, seconds: f64) -> f64,
    unit: fn(f64) -> String,
}

const PROCESSOR: Cause = Cause {
    amount: |app, seconds| app.cpu_ms as f64 / seconds / 10.0,
    unit: |value| format!("{value:.0}% of one core"),
};
const MEMORY: Cause = Cause {
    amount: |app, _| app.memory_average as f64,
    unit: |value| size(value as u64),
};
const DISKS: Cause = Cause {
    amount: |app, seconds| (app.read_bytes + app.written_bytes) as f64 / seconds,
    unit: rate,
};
const RECEIVED: Cause = Cause {
    amount: |app, seconds| app.down_bytes as f64 / seconds,
    unit: rate,
};
const SENT: Cause = Cause {
    amount: |app, seconds| app.up_bytes as f64 / seconds,
    unit: rate,
};

#[rustfmt::skip]
const LOOKS: [Look; 9] = [
    Look { metric: Metric::CpuUsed, says: "The processor was {value} busy", unit: percent, least: 10.0, cause: Some(PROCESSOR) },
    Look { metric: Metric::MemoryUsed, says: "Memory was {value} full", unit: percent, least: 10.0, cause: Some(MEMORY) },
    Look { metric: Metric::SwapUsed, says: "Swap was {value} full", unit: percent, least: 10.0, cause: Some(MEMORY) },
    Look { metric: Metric::DiskBusy, says: "The disk {which} was busy {value} of the time", unit: percent, least: 20.0, cause: Some(DISKS) },
    Look { metric: Metric::DiskUsed, says: "The disk {which} is {value} full", unit: percent, least: 5.0, cause: None },
    Look { metric: Metric::NetworkDown, says: "{which} received {value}", unit: rate, least: 1e6, cause: Some(RECEIVED) },
    Look { metric: Metric::NetworkUp, says: "{which} sent {value}", unit: rate, least: 1e6, cause: Some(SENT) },
    Look { metric: Metric::GpuUsed, says: "{which} was {value} busy", unit: percent, least: 20.0, cause: None },
    Look { metric: Metric::Temperature, says: "The sensor {which} was at {value}", unit: |value| format!("{value:.0} °C"), least: 10.0, cause: None },
];

fn percent(value: f64) -> String {
    format!("{value:.0}%")
}

fn rate(value: f64) -> String {
    if value < 1e5 {
        return format!("{:.0} KB/s", value / 1024.0);
    }
    format!("{}/s", size(value as u64))
}

pub async fn explain() -> Result {
    let mut agent = connect().await?;
    let now = now();
    let recent = TimeRange {
        from: now - RECENT,
        to: now,
    };
    let usual = TimeRange {
        from: recent.from - USUAL,
        to: recent.from,
    };
    let recent = Past::ask(&mut agent, recent).await?;
    let usual = Past::ask(&mut agent, usual).await?;
    let Reply::Alerts(alerts) = call(&mut agent, Request::Alerts).await? else {
        return unexpected();
    };
    let events = Request::Events {
        range: TimeRange {
            from: now - EVENTS,
            to: now,
        },
        // Alerts are told apart from these.
        kinds: vec![EventKind::Agent, EventKind::Service],
        limit: 100,
    };
    let Reply::Events(events) = call(&mut agent, events).await? else {
        return unexpected();
    };
    print!("{}", text(&recent, &usual, &alerts, &events, now));
    Ok(())
}

struct Past {
    series: Vec<Series>,
    apps: Vec<UsageTotal>,
}

impl Past {
    async fn ask(agent: &mut Client, range: TimeRange) -> Result<Self> {
        let query = HistoryQuery {
            range,
            points: POINTS,
            metrics: LOOKS.iter().map(|look| look.metric).collect(),
        };
        let Reply::History(series) = call(agent, Request::History { query }).await? else {
            return unexpected();
        };
        let usage = Request::Usage {
            range,
            by: GroupBy::App,
            app: None,
        };
        let Reply::Usage(apps) = call(agent, usage).await? else {
            return unexpected();
        };
        Ok(Self { series, apps })
    }

    /// The time in which the agent was running. The middle one of the gaps between readings is how long
    /// each stands for: the first is often cut short, and a machine that slept leaves a long one.
    fn seconds(&self) -> f64 {
        let cpu = self.series.iter().find(|one| one.metric == Metric::CpuUsed);
        let points = cpu.map_or(&[][..], |cpu| &cpu.points);
        let gaps = points.windows(2).map(|pair| pair[1].time - pair[0].time);
        let mut gaps: Vec<i64> = gaps.collect();
        gaps.sort_unstable();
        let gap = gaps.get(gaps.len() / 2).copied().unwrap_or_default();
        (gap * points.len() as i64) as f64 / 1000.0
    }
}

fn text(recent: &Past, usual: &Past, alerts: &[Alert], events: &[Event], now: i64) -> String {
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

    if recent.series.is_empty() {
        text += "Pocketop has recorded nothing in the last 10 minutes.\n";
        return text;
    }
    let known = usual.seconds();
    if known < 3600.0 {
        text += "Pocketop needs an hour of history to know what is usual here.\n";
        return text;
    }
    let mut ordinary = String::new();
    let mut last_cause = String::new();
    for look in &LOOKS {
        // Each with how far above the usual it is.
        let mut unusual = Vec::new();
        for series in recent
            .series
            .iter()
            .filter(|one| one.metric == look.metric && !one.points.is_empty())
        {
            let is_same = |one: &&Series| one.metric == series.metric && one.label == series.label;
            let Some(limit) = usual.series.iter().find(is_same).and_then(most) else {
                continue;
            };
            let sum: f64 = series.points.iter().map(|point| point.average).sum();
            let value = sum / series.points.len() as f64;
            let says = look.says.replace("{value}", &(look.unit)(value));
            let says = says.replace("{which}", &clean(&series.label));
            let line = format!("{says}. Usually it stays below {}.\n", (look.unit)(limit));
            // Close to 100% there is less room, and less of it matters more.
            let least = match look.metric.name().ends_with("percent") {
                true => look.least.min((100.0 - limit) / 2.0),
                false => look.least,
            };
            if value > limit && value >= limit + least {
                unusual.push((value - limit, line));
            } else if [Metric::CpuUsed, Metric::MemoryUsed].contains(&look.metric) {
                ordinary += &line;
            }
        }
        if look.metric == Metric::Temperature {
            // When a processor gets warm, so do the sensors of all its cores.
            unusual.sort_by(|(a, _), (b, _)| b.total_cmp(a));
            unusual.truncate(1);
        }
        text.extend(unusual.iter().map(|(_, line)| &**line));
        if let (Some(cause), false) = (&look.cause, unusual.is_empty()) {
            let causes = causes(cause, recent, usual, known);
            // Full memory and full swap have the same programs behind them.
            if causes != last_cause {
                text += &causes;
                last_cause = causes;
            }
        }
    }
    if text.is_empty() {
        text = format!("Nothing is out of the ordinary in the last 10 minutes.\n{ordinary}");
    }
    if known < 24.0 * 3600.0 {
        let known = duration((known * 1000.0) as i64);
        text += &format!("What is usual comes from only {known} of history.\n");
    }
    text
}

/// What a reading stays below for 95% of the time.
fn most(series: &Series) -> Option<f64> {
    let mut values: Vec<f64> = series.points.iter().map(|point| point.average).collect();
    values.sort_by(f64::total_cmp);
    values.get(values.len() * 95 / 100).copied()
}

/// The programs that use so much more than usual that they matter, at most three.
fn causes(cause: &Cause, recent: &Past, usual: &Past, known: f64) -> String {
    let before = |name: &str| {
        let app = usual.apps.iter().find(|app| app.name == name);
        app.map_or(0.0, |app| (cause.amount)(app, known))
    };
    // The machine can have slept for a part of it. A single reading does not say how long it stands for.
    let seconds = match recent.seconds() {
        0.0 => RECENT as f64 / 1000.0,
        seconds => seconds,
    };
    let mut apps: Vec<_> = recent
        .apps
        .iter()
        // What was too little to record under its name.
        .filter(|app| app.name != "other")
        .map(|app| (app, (cause.amount)(app, seconds), before(&app.name)))
        .filter(|(_, now, before)| now > before && (cause.unit)(*now) != (cause.unit)(*before))
        .collect();
    apps.sort_by(|(_, a, a_before), (_, b, b_before)| (b - b_before).total_cmp(&(a - a_before)));
    let most = apps.first().map_or(0.0, |(_, now, before)| now - before);
    apps.iter()
        .take(3)
        .filter(|(_, now, before)| now - before >= most / 10.0)
        .map(|(app, now, before)| {
            let (now, before) = ((cause.unit)(*now), (cause.unit)(*before));
            format!("    {}: {now}, on average {before}\n", clean(&app.name))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use pocketop_core::Point;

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
        text(recent, usual, &[], &[], 0)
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
        let told = text(&recent, &usual, &[alert], &[], 120_000);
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
