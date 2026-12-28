//! What this machine does out of the ordinary, and which programs cause it. A screen that shows
//! numbers cannot tell whether 60% is much here. The history can. `pocketop why` and paired
//! devices get the same answer.

use pocketop_core::{
    Culprit, Finding, GroupBy, HistoryQuery, Metric, Series, TimeRange, UsageTotal, Why,
};
use pocketop_store::{Error, Store};

const MINUTE: i64 = 60_000;
/// What counts as now. The history has the programs every 30 seconds, so much less says little.
pub const RECENT: i64 = 10 * MINUTE;
/// What counts as usual is the week before.
const USUAL: i64 = 7 * 24 * 60 * MINUTE;
/// As long as `RECENT` each, because an average over less time goes higher.
const POINTS: u32 = (USUAL / RECENT) as u32;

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

pub fn size(bytes: u64) -> String {
    let megabytes = bytes as f64 / f64::from(1 << 20);
    // From here on it would be rounded to 1024.0 MB.
    if megabytes < 1023.95 {
        return format!("{megabytes:.1} MB");
    }
    format!("{:.1} GB", megabytes / 1024.0)
}

/// What the history has about a range.
pub struct Past {
    pub series: Vec<Series>,
    pub apps: Vec<UsageTotal>,
}

impl Past {
    fn read(store: &Store, range: TimeRange) -> Result<Self, Error> {
        let query = HistoryQuery {
            range,
            points: POINTS,
            metrics: LOOKS.iter().map(|look| look.metric).collect(),
        };
        Ok(Self {
            series: store.history(&query)?,
            apps: store.usage(range, GroupBy::App, None)?,
        })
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

pub(crate) fn explain(store: &Store, now: i64) -> Result<Why, Error> {
    let recent = TimeRange {
        from: now - RECENT,
        to: now,
    };
    let usual = TimeRange {
        from: recent.from - USUAL,
        to: recent.from,
    };
    Ok(compare(
        &Past::read(store, recent)?,
        &Past::read(store, usual)?,
    ))
}

pub fn compare(recent: &Past, usual: &Past) -> Why {
    let known = usual.seconds();
    let mut why = Why {
        recorded: !recent.series.is_empty(),
        known: (known * 1000.0) as i64,
        unusual: Vec::new(),
        ordinary: Vec::new(),
    };
    if !why.recorded || known < 3600.0 {
        return why;
    }
    let mut last_programs = Vec::new();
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
            let finding = Finding {
                metric: look.metric,
                says: says.replace("{which}", &series.label),
                usual: (look.unit)(limit),
                programs: Vec::new(),
            };
            // Close to 100% there is less room, and less of it matters more.
            let least = match look.metric.name().ends_with("percent") {
                true => look.least.min((100.0 - limit) / 2.0),
                false => look.least,
            };
            if value > limit && value >= limit + least {
                unusual.push((value - limit, finding));
            } else if [Metric::CpuUsed, Metric::MemoryUsed].contains(&look.metric) {
                why.ordinary.push(finding);
            }
        }
        if look.metric == Metric::Temperature {
            // When a processor gets warm, so do the sensors of all its cores.
            unusual.sort_by(|(a, _), (b, _)| b.total_cmp(a));
            unusual.truncate(1);
        }
        let mut unusual: Vec<Finding> = unusual.into_iter().map(|(_, finding)| finding).collect();
        if let (Some(cause), Some(last)) = (&look.cause, unusual.last_mut()) {
            let programs = culprits(cause, recent, usual, known);
            // Full memory and full swap have the same programs behind them.
            if programs != last_programs {
                last.programs = programs.clone();
                last_programs = programs;
            }
        }
        why.unusual.append(&mut unusual);
    }
    why
}

/// What a reading stays below for 95% of the time.
fn most(series: &Series) -> Option<f64> {
    let mut values: Vec<f64> = series.points.iter().map(|point| point.average).collect();
    values.sort_by(f64::total_cmp);
    values.get(values.len() * 95 / 100).copied()
}

/// The programs that use so much more than usual that they matter, at most three.
fn culprits(cause: &Cause, recent: &Past, usual: &Past, known: f64) -> Vec<Culprit> {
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
        .map(|(app, now, before)| Culprit {
            name: app.name.clone(),
            now: (cause.unit)(*now),
            usual: (cause.unit)(*before),
        })
        .collect()
}
