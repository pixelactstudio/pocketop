use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Answer, Api, Event, Failure, LogLine, Missing, Series, Status, Topic, Usage};

pub(crate) const METRICS: [&str; 14] = [
    "cpu.used_percent",
    "cpu.load",
    "memory.used_percent",
    "swap.used_percent",
    "disk.used_percent",
    "disk.read_rate",
    "disk.write_rate",
    "network.down_rate",
    "network.up_rate",
    "temperature.celsius",
    "gpu.used_percent",
    "gpu.memory_used_percent",
    "gpu.celsius",
    "battery.percent",
];

/// Everything that was recorded on the machine. All of it waits for answers, so ask from a thread of its
/// own, and call [`Api::wake`] when it is there. Without an agent, everything fails.
#[derive(Clone)]
pub struct Archive(pub(crate) Api);

/// What the machine did in a range of time.
#[derive(Debug, Clone, Default)]
pub struct Window {
    /// Times without records have no point.
    pub series: Vec<Series>,
    /// Newest first: services that started or failed, ports, alerts, the agent itself.
    pub events: Vec<Event>,
    /// What each program used in this range, heaviest first.
    pub usage: Vec<Usage>,
    /// What of all this could not be read.
    pub missing: Missing,
}

/// The programs at one moment in the past. Amounts are for the time `from..to`.
#[derive(Debug, Clone, Default)]
pub struct Moment {
    pub from: i64,
    pub to: i64,
    /// False for old times: then an entry is a program without a PID, in totals of 15 minutes.
    pub exact: bool,
    pub processes: Vec<Then>,
}

/// A process back then.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Then {
    pub pid: u32,
    /// Unix seconds.
    pub started: u64,
    pub parent: Option<u32>,
    pub name: String,
    pub command: String,
    pub user: String,
    pub service: Option<String>,
    pub container: Option<String>,
    /// Milliseconds of processor time. One busy core uses 1000 per second.
    pub cpu_ms: u64,
    pub memory: u64,
    pub read_bytes: u64,
    pub written_bytes: u64,
    pub down_bytes: u64,
    pub up_bytes: u64,
}

/// What each service and container used in one part of a range. The amounts are exact, not samples.
#[derive(Debug, Clone, Default)]
pub struct Part {
    pub from: i64,
    pub to: i64,
    /// `name` is the service without `.service`, or the container: its name, or its short ID when the
    /// name is not known. What belongs to neither is called `other`.
    pub groups: Vec<Usage>,
}

impl Moment {
    pub(crate) fn name_containers(&mut self, api: &Api) {
        let own = self
            .processes
            .iter_mut()
            .filter_map(|then| then.container.as_mut());
        own.for_each(|container| api.name_container(container));
    }

    pub(crate) fn read(mut answer: Value) -> Option<Self> {
        Some(Self {
            from: answer["range"]["from"].as_i64()?,
            to: answer["range"]["to"].as_i64()?,
            exact: answer["exact"].as_bool()?,
            processes: serde_json::from_value(answer["processes"].take()).ok()?,
        })
    }
}

/// The agent never gives more events at once.
const EVENTS: usize = 1000;
/// So many answers are enough for a chart.
const PAGES: usize = 5;

fn range(from: i64, to: i64) -> Value {
    json!({"from": from, "to": to.max(from + 1)})
}

impl Archive {
    /// Start of the oldest record. Nothing when there is none.
    pub fn oldest(&self) -> Result<Option<i64>, Failure> {
        Ok(self.0.ask::<Status>(json!({"type": "status"}))?.oldest)
    }

    /// At most `points` points in each series. Fails only when nothing of it can be read.
    pub fn window(&self, from: i64, to: i64, points: usize) -> Result<Window, Failure> {
        self.window_of(from, to, points, &METRICS)
    }

    /// The same with metrics of choice, such as `cpu.core_used_percent`.
    pub fn window_of(
        &self,
        from: i64,
        to: i64,
        points: usize,
        metrics: &[&str],
    ) -> Result<Window, Failure> {
        let range = range(from, to);
        let query = json!({"range": range, "points": points.max(1), "metrics": metrics});
        let series = self.0.call(json!({"type": "history", "query": query}));
        let events = self.events_until(from, to);
        let usage = self.usage(from, to, "app").wait::<Vec<Usage>>();
        let series = series.wait::<Vec<Series>>();
        let events = events
            .wait()
            .and_then(|events| self.earlier_events(from, events));
        if let (Err(why), Err(_), Err(_)) = (&series, &events, &usage) {
            return Err(why.clone());
        }
        let mut missing = Missing::default();
        let mut window = Window {
            series: missing.take(Topic::History, series),
            events: missing.take(Topic::Events, events),
            usage: missing.take(Topic::Usage, usage),
            missing,
        };
        let usage = &mut window.usage;
        usage.sort_by_key(|one| std::cmp::Reverse(one.cpu_ms));
        Ok(window)
    }

    fn events_until(&self, from: i64, to: i64) -> Answer {
        let range = range(from, to);
        self.0
            .call(json!({"type": "events", "range": range, "kinds": [], "limit": EVENTS}))
    }

    /// An answer holds the newest events only, so a long range needs several.
    fn earlier_events(&self, from: i64, mut events: Vec<Event>) -> Result<Vec<Event>, Failure> {
        let mut added = events.len();
        while added >= EVENTS && events.len() < EVENTS * PAGES {
            let time = events[events.len() - 1].time;
            // Events of the same moment can be on both sides, so all of that moment come again.
            let known = events.partition_point(|event| event.time > time);
            if known == 0 {
                break;
            }
            events.truncate(known);
            let more: Vec<Event> = self.events_until(from, time).wait()?;
            added = more.len();
            events.extend(more);
        }
        Ok(events)
    }

    fn usage(&self, from: i64, to: i64, by: &str) -> Answer {
        self.0
            .call(json!({"type": "usage", "range": range(from, to), "by": by, "app": null}))
    }

    /// Who used the machine, for `count` equal parts of the range, such as one for each column of a
    /// chart. Takes about 3 ms for each part.
    pub fn who(&self, from: i64, to: i64, count: usize) -> Result<Vec<Part>, Failure> {
        let count = count.max(1) as i64;
        let at = |part: i64| from + (to - from) * part / count;
        let mut parts = Vec::new();
        // Several questions at once, so that the answers follow each other without a pause. Not all:
        // an agent that is slow for a while would seem to be gone.
        for some in (0..count).collect::<Vec<_>>().chunks(8) {
            let asked: Vec<_> = some
                .iter()
                .map(|part| {
                    let (from, to) = (at(*part), at(part + 1));
                    let by = |by| self.usage(from, to, by);
                    (from, to, by("service"), by("container"))
                })
                .collect();
            for (from, to, services, containers) in asked {
                let mut containers: Vec<Usage> = containers.wait()?;
                for container in &mut containers {
                    self.0.name_container(&mut container.name);
                }
                parts.push(Part {
                    from,
                    to,
                    groups: merge(services.wait()?, containers),
                });
            }
        }
        Ok(parts)
    }

    /// What ran at a moment, and what it used around then.
    pub fn moment(&self, time: i64) -> Result<Moment, Failure> {
        let answer = self.0.ask(json!({"type": "processesAt", "time": time}))?;
        let mut moment = Moment::read(answer).ok_or("Unexpected answer.")?;
        moment.name_containers(&self.0);
        Ok(moment)
    }

    /// The last `limit` lines of the system log in the range, oldest first. Works without an agent.
    pub fn logs(&self, from: i64, to: i64, limit: usize) -> Result<Vec<LogLine>, Failure> {
        let query = json!({"after": from - 1, "before": to + 1, "limit": limit});
        self.0.ask(json!({"type": "logs", "query": query}))
    }
}

/// The containers are part of `other` among the services, so they are taken out there.
fn merge(mut groups: Vec<Usage>, mut containers: Vec<Usage>) -> Vec<Usage> {
    containers.retain(|one| one.name != "other");
    for group in &mut groups {
        if let Some(name) = group.name.strip_suffix(".service") {
            group.name = name.into();
        } else if group.name == "other" {
            for one in &containers {
                let take = |from: &mut u64, amount: u64| *from = from.saturating_sub(amount);
                take(&mut group.cpu_ms, one.cpu_ms);
                take(&mut group.memory_average, one.memory_average);
                take(&mut group.memory_peak, one.memory_peak);
                take(&mut group.read_bytes, one.read_bytes);
                take(&mut group.written_bytes, one.written_bytes);
                take(&mut group.down_bytes, one.down_bytes);
                take(&mut group.up_bytes, one.up_bytes);
            }
        }
    }
    groups.extend(containers);
    groups
}
