use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::archive::{METRICS, Then};
use crate::clock::{self, DAY, SECOND};
use crate::{
    Alert, Api, Archive, Event, Failure, Missing, Need, Process, Rule, Series, Snapshot, Status,
    Topic, Update, Usage, Wake, clean,
};

/// Graphs start with this much of the past.
const RECENT: i64 = 4 * clock::MINUTE;
/// The archive has the processes about this often.
const SCAN: i64 = 30 * SECOND;
/// When the agent comes and goes all the time, everything is asked for again only this often.
const PAUSE: Duration = Duration::from_secs(5);

/// Whether there is an agent.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Source {
    /// Without it there is no archive, there are no alerts, and the network use of single processes is
    /// not known.
    pub agent: bool,
    /// Why it cannot be used, when it is there but does not work.
    pub problem: Option<String>,
}

/// What does not change every second. All of it needs the agent, except for the host name.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Extra {
    pub source: Source,
    pub status: Status,
    /// Alerts that are firing now.
    pub alerts: Vec<Alert>,
    pub rules: Vec<Rule>,
    /// What happened in the last 24 hours, newest first.
    pub events: Vec<Event>,
    /// The last 24 hours, about one point every five minutes.
    pub history: Vec<Series>,
    /// What each program used in the last 24 hours.
    pub usage: Vec<Usage>,
    /// What of all this could not be read. It is also among the alerts, so that every page says it.
    pub missing: Missing,
}

/// What arrives while the program runs.
#[derive(Debug, Clone)]
pub enum News {
    /// A new reading, about every second.
    Snapshot(Box<Snapshot>),
    /// The alerts that are firing changed.
    Alerts(Vec<Alert>),
    /// The agent came or went. A new [`News::Extra`] follows.
    Source(Source),
    /// About every minute.
    Extra(Box<Extra>),
    /// Pocketop has ended. Nothing new will come.
    Ended,
}

/// The computer, as it is when the program starts. After that, everything new is [`News`].
#[derive(Clone)]
pub struct Machine {
    pub api: Api,
    pub archive: Archive,
    pub extra: Extra,
    /// The last minutes and the first reading, oldest first and never empty. The processes of the past
    /// come from the archive, which has them about every 30 seconds.
    pub past: Vec<Snapshot>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Message {
    Reply {
        id: u32,
        reply: Value,
    },
    Update {
        update: Box<Update>,
    },
    Alerts {
        alerts: Vec<Alert>,
    },
    Source(Source),
    #[serde(other)]
    Unknown,
}

impl Machine {
    /// Starts `pocketop api` and reads the machine it runs on.
    pub fn open() -> Result<(Self, Receiver<News>, Child), Failure> {
        let program = std::env::var_os("POCKETOP").unwrap_or_else(|| "pocketop".into());
        let mut child = Command::new(&program)
            .arg("api")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // It would draw over the picture.
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| {
                let program = program.display();
                format!("Cannot start `{program}`: {error}.\nThis is an interface for Pocketop, which has to be installed.")
            })?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err("Cannot talk to Pocketop.".into());
        };
        let (machine, news) = Self::connect(input, output, clock::now()).inspect_err(|_| {
            let _ = child.kill();
        })?;
        Ok((machine, news, child))
    }

    /// The same for anything that speaks like `pocketop api`, with the time that it has. For tests.
    pub fn connect(
        requests: impl Write + Send + 'static,
        messages: impl Read + Send + 'static,
        now: i64,
    ) -> Result<(Self, Receiver<News>), Failure> {
        let api = Api::new(requests);
        let (to, news) = channel();
        let (changed, changes) = channel();
        let reader = api.clone();
        let feed = to.clone();
        thread::spawn(move || {
            read(BufReader::new(messages), &reader, &feed, &changed);
            reader.end();
            let _ = feed.send(News::Ended);
        });

        api.watch(&Need::ALL);
        let recent = Recent::ask(&api, now);
        let mut extra = Extra::ask(&api, now);
        let mut end = Instant::now() + Duration::from_secs(60);
        let mut first: Option<Snapshot> = None;
        let first = loop {
            let left = end.saturating_duration_since(Instant::now());
            match news.recv_timeout(left) {
                Ok(News::Snapshot(next)) => {
                    let is_unnamed = next.processes.iter().any(|p| p.container.is_some());
                    if !is_unnamed || !next.containers.is_empty() {
                        break *next;
                    }
                    // The names of containers can take a moment longer, and a program that changes its
                    // name later would look like a new one.
                    if first.replace(*next).is_none() {
                        end = Instant::now() + Duration::from_secs(1);
                    }
                }
                Ok(News::Alerts(alerts)) => extra.alerts = Ok(alerts),
                Ok(News::Source(source)) => extra.source = source,
                Ok(News::Extra(_)) => {}
                Ok(News::Ended) | Err(_) => {
                    if let Some(first) = first {
                        break first;
                    }
                    return Err(
                        "Pocketop did not send anything. Try `pocketop api </dev/null`.".into(),
                    );
                }
            }
        };
        let machine = Self {
            archive: Archive(api.clone()),
            past: recent.wait(&api, &first),
            extra: extra.wait(&api),
            api: api.clone(),
        };
        let source = machine.extra.source.clone();
        thread::spawn(move || follow(&api, source, &changes, &to));
        Ok((machine, news))
    }

    /// Who to tell that an answer has arrived. [`crate::run`] does this by itself.
    pub fn wake_with(&self, wake: Wake) {
        self.api.wake_with(wake);
    }
}

/// Asks for everything again every minute, and when the agent came or went.
fn follow(api: &Api, mut source: Source, changes: &Receiver<Source>, to: &Sender<News>) {
    let mut asked: Option<Instant> = None;
    loop {
        match changes.recv_timeout(Duration::from_secs(60)) {
            Ok(new) => {
                source = new;
                // Only the last one of many changes counts.
                let end = asked.map(|asked| asked + PAUSE);
                while let Some(left) =
                    end.and_then(|end| end.checked_duration_since(Instant::now()))
                {
                    match changes.recv_timeout(left) {
                        Ok(new) => source = new,
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                if to.send(News::Source(source.clone())).is_err() {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        asked = Some(Instant::now());
        let mut extra = Extra::ask(api, clock::now());
        extra.source = source.clone();
        if to.send(News::Extra(Box::new(extra.wait(api)))).is_err() {
            return;
        }
    }
}

/// Until Pocketop ends, or nobody listens.
fn read(messages: impl BufRead, api: &Api, to: &Sender<News>, changed: &Sender<Source>) {
    let mut now = Snapshot::default();
    let mut processes: BTreeMap<u32, Process> = BTreeMap::new();
    let mut is_first = true;
    for line in messages.lines().map_while(Result::ok) {
        // A message that this version does not understand is no reason to stop.
        let Ok(message) = serde_json::from_str(&clean(&line)) else {
            continue;
        };
        let news = match message {
            Message::Reply { id, reply } => {
                if api.answered(id, reply) {
                    processes.clear();
                    now.processes.clear();
                }
                continue;
            }
            Message::Update { mut update } => {
                let changed = update.processes.iter_mut().flat_map(|all| &mut all.changed);
                changed.for_each(|process| name_container(api, process));
                if let Some(containers) = &update.containers {
                    api.learn_containers(containers);
                    // The names can arrive later than the processes.
                    processes
                        .values_mut()
                        .for_each(|process| name_container(api, process));
                    update
                        .processes
                        .get_or_insert_default()
                        .changed
                        .iter_mut()
                        .for_each(|p| name_container(api, p));
                }
                update.apply(&mut now, &mut processes);
                News::Snapshot(Box::new(now.clone()))
            }
            Message::Alerts { mut alerts } => {
                alerts.extend(api.notes());
                News::Alerts(alerts)
            }
            // The first one says how it is, and was asked for at the start anyway.
            Message::Source(source) if std::mem::take(&mut is_first) => News::Source(source),
            Message::Source(source) => {
                let _ = changed.send(source);
                continue;
            }
            Message::Unknown => continue,
        };
        if to.send(news).is_err() {
            return;
        }
    }
}

fn name_container(api: &Api, process: &mut Process) {
    if let Some(container) = &mut process.container {
        api.name_container(container);
    }
}

/// Questions about [`Extra`] that are on their way.
struct Asked {
    now: i64,
    source: Source,
    status: crate::Answer,
    alerts: Result<Vec<Alert>, crate::Answer>,
    rules: crate::Answer,
    events: crate::Answer,
    history: crate::Answer,
    usage: crate::Answer,
}

impl Extra {
    fn ask(api: &Api, now: i64) -> Asked {
        let range = json!({"from": now - DAY, "to": now});
        let history = json!({"range": range, "points": 300, "metrics": METRICS});
        Asked {
            now,
            source: Source::default(),
            status: api.call(json!({"type": "status"})),
            alerts: Err(api.call(json!({"type": "alerts"}))),
            rules: api.call(json!({"type": "alertRules"})),
            events: api.call(json!({"type": "events", "range": range, "kinds": [], "limit": 500})),
            history: api.call(json!({"type": "history", "query": history})),
            usage: api.call(json!({"type": "usage", "range": range, "by": "app", "app": null})),
        }
    }
}

impl Asked {
    /// Without an agent, all of these fail and nothing is known.
    fn wait(self, api: &Api) -> Extra {
        let mut status: Status = self.status.wait().unwrap_or_default();
        if status.host_name.is_empty() {
            status.host_name = host_name();
        }
        let mut missing = Missing::default();
        let alerts = self.alerts.or_else(crate::Answer::wait);
        let mut extra = Extra {
            source: self.source,
            status,
            alerts: missing.take(Topic::Alerts, alerts),
            rules: missing.take(Topic::Rules, self.rules.wait()),
            events: missing.take(Topic::Events, self.events.wait()),
            history: missing.take(Topic::History, self.history.wait()),
            usage: missing.take(Topic::Usage, self.usage.wait()),
            missing,
        };
        // Each page says by itself that there is no agent.
        if !extra.source.agent {
            extra.missing = Missing::default();
        }
        api.note(extra.missing.alerts(self.now));
        extra.alerts.extend(api.notes());
        extra
    }
}

fn host_name() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "this computer".into())
}

/// Questions about the last minutes that are on their way.
struct Recent {
    history: crate::Answer,
    moments: Vec<crate::Answer>,
}

impl Recent {
    fn ask(api: &Api, now: i64) -> Self {
        let query = json!({
            "range": {"from": now - RECENT, "to": now}, "points": RECENT / SECOND,
            "metrics": ["cpu.used_percent", "cpu.core_used_percent", "memory.used_percent",
                "swap.used_percent", "disk.read_rate", "disk.write_rate", "network.down_rate",
                "network.up_rate", "temperature.celsius", "gpu.used_percent",
                "gpu.memory_used_percent"],
        });
        let times = (1..=RECENT / SCAN).map(|back| now - back * SCAN);
        Self {
            history: api.call(json!({"type": "history", "query": query})),
            moments: times
                .map(|time| api.call(json!({"type": "processesAt", "time": time})))
                .collect(),
        }
    }

    fn wait(self, api: &Api, first: &Snapshot) -> Vec<Snapshot> {
        let mut moments: Vec<_> = self
            .moments
            .into_iter()
            .filter_map(|moment| moment.wait::<Value>().ok())
            .filter_map(crate::Moment::read)
            .filter(|moment| moment.exact && moment.to > moment.from)
            .collect();
        moments
            .iter_mut()
            .for_each(|moment| moment.name_containers(api));
        let series: Vec<Series> = self.history.wait().unwrap_or_default();
        let mut all: BTreeMap<i64, Snapshot> = BTreeMap::new();
        for one in &series {
            for point in one.points.iter().filter(|point| point.time < first.time) {
                let at = all.entry(point.time).or_insert_with(|| Snapshot {
                    time: point.time,
                    uptime_secs: first
                        .uptime_secs
                        .saturating_sub((first.time - point.time) as u64 / 1000),
                    processes: Vec::new(),
                    ..first.clone()
                });
                set(at, &one.metric, &one.label, point.average);
            }
        }
        for (time, at) in &mut all {
            // The newest scan is a little old, and one can be late.
            let distance =
                |moment: &&crate::Moment| (i64::midpoint(moment.from, moment.to) - time).abs();
            let nearest = moments.iter().min_by_key(distance);
            if let Some(moment) = nearest.filter(|moment| distance(moment) < 3 * SCAN / 2) {
                let seconds = (moment.to - moment.from) as f64 / 1000.0;
                at.processes = moment
                    .processes
                    .iter()
                    .map(|then| then.live(seconds))
                    .collect();
            }
        }
        all.into_values().chain([first.clone()]).collect()
    }
}

fn set(at: &mut Snapshot, metric: &str, label: &str, value: f64) {
    let disk = at.disks.iter_mut().find(|disk| disk.mount == label);
    let network = at.networks.iter_mut().find(|network| network.name == label);
    let gpu = at.gpus.iter_mut().find(|gpu| gpu.name == label);
    let part = |total: u64| (total as f64 * value / 100.0) as u64;
    match metric {
        "cpu.used_percent" => _ = at.cpu.as_mut().map(|cpu| cpu.usage = value as f32),
        "cpu.core_used_percent" => {
            let core = label.parse::<usize>().ok();
            if let Some(cpu) = &mut at.cpu
                && let Some(core) = core.and_then(|core| cpu.cores.get_mut(core))
            {
                *core = value as f32;
            }
        }
        "memory.used_percent" => _ = at.memory.as_mut().map(|m| m.used = part(m.total)),
        "swap.used_percent" => _ = at.memory.as_mut().map(|m| m.swap_used = part(m.swap_total)),
        "disk.read_rate" => _ = disk.map(|disk| disk.read_rate = value),
        "disk.write_rate" => _ = disk.map(|disk| disk.write_rate = value),
        "network.down_rate" => _ = network.map(|network| network.down_rate = value),
        "network.up_rate" => _ = network.map(|network| network.up_rate = value),
        "temperature.celsius" => {
            let sensor = at
                .temperatures
                .iter_mut()
                .find(|sensor| sensor.label == label);
            _ = sensor.map(|sensor| sensor.celsius = value as f32);
        }
        "gpu.used_percent" => _ = gpu.map(|gpu| gpu.usage = Some(value as f32)),
        "gpu.memory_used_percent" => {
            _ = gpu.map(|gpu| gpu.memory_used = gpu.memory_total.map(part))
        }
        _ => {}
    }
}

impl Then {
    /// As it was measured live, from what it used in some seconds.
    fn live(&self, seconds: f64) -> Process {
        let rate = |amount: u64| amount as f64 / seconds;
        Process {
            pid: self.pid,
            parent: self.parent,
            name: self.name.clone(),
            command: self.command.clone(),
            user: self.user.clone(),
            service: self.service.clone(),
            container: self.container.clone(),
            cpu: (rate(self.cpu_ms) / 10.0) as f32,
            memory: self.memory,
            read_rate: rate(self.read_bytes),
            write_rate: rate(self.written_bytes),
            down_rate: Some(rate(self.down_bytes)),
            up_rate: Some(rate(self.up_bytes)),
            started: self.started,
        }
    }
}
