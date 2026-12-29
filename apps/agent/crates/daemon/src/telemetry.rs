//! Usage data and crash reports: whether they are sent, what is counted, and the sending. What is
//! collected is in `packages/telemetry/collected.json`, which people get to see.
//!
//! The law of some countries wants a question first. Our server knows the country from the
//! connection, so before anybody has decided, the agent asks it, and sends nothing until then.

use std::collections::BTreeMap;
use std::fmt::{self, Write};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use std::{env, fs, io};

use pocketop_config::Config;
use pocketop_core::protocol::{Access, Crash, Permissions, Recording, Request, RuleSource};
use pocketop_core::{Needs, Snapshot, log, now};
use pocketop_telemetry::{Unclean, address, crash_of, exception, is_known};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};

use crate::agent::Agent;
use crate::history::Turn;
use crate::outside::aside;
use crate::recording;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
/// After the start, so that a machine that starts up has its network.
const FIRST_LOOK: Duration = Duration::from_secs(10);
/// How long nothing is sent after the first start, unless somebody has agreed. So there is time to
/// turn it off.
const HEAD_START: i64 = HOUR;
/// People travel with their machines, so the country is asked for again before something is sent.
const COUNTRY_LASTS: i64 = HOUR / 6;
const RETRY_COUNTRY: Duration = Duration::from_secs(600);
/// Also the longest sleep, because the clock behind it stands still while the machine sleeps.
const RETRY: Duration = Duration::from_secs(3600);
/// For one request.
const PATIENCE: Duration = Duration::from_secs(20);
/// A service that crashes at every start must not send all day.
const MOST_CRASHES: usize = 5;
/// On a machine without a network. The first ones say the most.
const MOST_WAITING: usize = 10;

pub struct Telemetry {
    shared: Mutex<Shared>,
    /// Something is different, or there is something new to send.
    changed: Notify,
    host_name: String,
    /// Where the agent leaves what it cannot send any more.
    crash: PathBuf,
    /// There while the agent runs.
    running: PathBuf,
}

struct Shared {
    path: PathBuf,
    saved: Saved,
    in_file: pocketop_config::Telemetry,
    remote: &'static str,
    /// When the server has said something about the country, since this start.
    country_at: Option<i64>,
    /// Why the last change is not in the file.
    unsaved: Option<String>,
    seen: Seen,
}

/// By property and name.
type Counts = BTreeMap<String, BTreeMap<String, u32>>;

/// What survives a restart.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Tells machines apart, and says nothing else. Empty while nothing may be sent.
    id: String,
    /// What somebody has decided.
    usage: Option<bool>,
    crashes: Option<bool>,
    /// See [`pocketop_core::protocol::Telemetry::asks`].
    asks: Option<bool>,
    /// Unix milliseconds of the first start.
    since: i64,
    last_sent: Option<i64>,
    /// When the last report of a day was sent.
    last_day: Option<i64>,
    /// What was used since then.
    counts: Counts,
    /// Reports that wait, and when the last ones came.
    waiting: Vec<Value>,
    crashed: Vec<i64>,
}

/// What the last readings had.
#[derive(Default)]
struct Seen {
    cores: usize,
    memory: u64,
    gpus: Vec<String>,
    disks: usize,
    batteries: usize,
    fans: usize,
    processes: usize,
    services: usize,
    containers: usize,
    ports: usize,
}

/// A mistake can be in the line that forbids it. So nothing is sent before the file is right.
fn in_file(config: &Config, has_mistake: bool) -> pocketop_config::Telemetry {
    if has_mistake {
        pocketop_config::Telemetry {
            usage: Some(false),
            crashes: Some(false),
        }
    } else {
        config.telemetry
    }
}

/// The config file can only forbid what somebody has decided, or decide when nobody has.
fn is_on(in_file: Option<bool>, choice: Option<bool>, asks: Option<bool>) -> bool {
    match (in_file, choice) {
        (Some(false), _) | (_, Some(false)) => false,
        (Some(true), _) | (_, Some(true)) => true,
        (None, None) => asks == Some(false),
    }
}

impl Shared {
    fn usage(&self) -> bool {
        is_on(self.in_file.usage, self.saved.usage, self.saved.asks)
    }

    fn crashes(&self) -> bool {
        is_on(self.in_file.crashes, self.saved.crashes, self.saved.asks)
    }

    fn is_chosen(&self) -> bool {
        self.in_file.usage.or(self.saved.usage).is_some()
            && self.in_file.crashes.or(self.saved.crashes).is_some()
    }

    /// Whether nobody has decided, and what is known about the country is older than this.
    fn needs_country(&self, age: i64) -> bool {
        let is_known = |at: i64| (0..age).contains(&(now() - at));
        !self.is_chosen() && !self.country_at.is_some_and(is_known)
    }

    /// Milliseconds until something may be sent and there is something, or nothing without any.
    fn wait(&self) -> Option<i64> {
        let first = if self.is_chosen() {
            0
        } else {
            (self.saved.since + HEAD_START - now()).clamp(0, HEAD_START)
        };
        if self.saved.waiting.is_empty() {
            self.usage().then(|| first.max(self.wait_for_day()))
        } else {
            Some(first)
        }
    }

    fn wait_for_day(&self) -> i64 {
        let next = self.saved.last_day.map_or(0, |sent| sent + DAY);
        // More than a day is a clock that was wrong when it was sent.
        let wait = next - now();
        if wait > DAY { 0 } else { wait.max(0) }
    }

    /// After every change of what is on. What is off leaves nothing behind.
    fn tidy(&mut self) {
        if !self.usage() {
            self.saved.counts.clear();
        }
        if !self.crashes() {
            self.saved.waiting.clear();
        }
        if !self.usage() && !self.crashes() {
            self.saved.id.clear();
            self.saved.last_sent = None;
            self.saved.last_day = None;
        } else if self.saved.id.is_empty() {
            self.saved.id = random_id();
        }
    }

    fn save(&mut self) {
        let written = serde_json::to_string(&self.saved)
            .map_err(io::Error::other)
            .and_then(|text| pocketop_alerts::write(&self.path, &text));
        self.unsaved = written
            .err()
            .map(|error| format!("Cannot write {}: {error}", self.path.display()));
        if let Some(problem) = &self.unsaved {
            log(problem);
        }
    }

    fn add_crash(&mut self, report: Value) {
        self.saved
            .crashed
            .retain(|at| (0..DAY).contains(&(now() - at)));
        if self.crashes() && self.saved.crashed.len() < MOST_CRASHES {
            self.saved.crashed.push(now());
            if self.saved.waiting.len() < MOST_WAITING {
                self.saved.waiting.push(report);
            }
        }
    }
}

impl Telemetry {
    /// Also finds out how the agent ended the last time. `uptime` is that of the machine in
    /// seconds, and `has_mistake` is about the config file.
    pub fn open(
        state_dir: &Path,
        config: &Config,
        has_mistake: bool,
        host_name: &str,
        uptime: u64,
    ) -> Self {
        let path = state_dir.join("telemetry.json");
        let saved = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).ok(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Some(Saved {
                since: now(),
                ..Saved::default()
            }),
            Err(_) => None,
        };
        // Somebody may have said no in there.
        let saved = saved.unwrap_or_else(|| {
            log(&format!(
                "Cannot read {}, so no usage data and no crash reports are sent",
                path.display()
            ));
            Saved {
                usage: Some(false),
                crashes: Some(false),
                since: now(),
                ..Saved::default()
            }
        });
        let telemetry = Self {
            shared: Mutex::new(Shared {
                path,
                saved,
                in_file: in_file(config, has_mistake),
                remote: remote(config),
                country_at: None,
                unsaved: None,
                seen: Seen::default(),
            }),
            changed: Notify::new(),
            host_name: host_name.to_owned(),
            crash: state_dir.join("crash.json"),
            running: state_dir.join("running"),
        };
        let left = telemetry.what_was_left(uptime);
        let mut shared = telemetry.lock();
        shared.tidy();
        if let Some(left) = left {
            shared.add_crash(left);
        }
        shared.save();
        drop(shared);
        telemetry
    }

    /// The report of a panic, or that the agent ended without a word.
    fn what_was_left(&self, uptime: u64) -> Option<Value> {
        let crash = fs::read(&self.crash).ok();
        let _ = fs::remove_file(&self.crash);
        let ran = fs::metadata(&self.running).and_then(|file| file.modified());
        if let Err(error) = fs::write(&self.running, "") {
            log(&format!("Cannot write {}: {error}", self.running.display()));
        }
        if let Some(crash) = crash.and_then(|crash| serde_json::from_slice::<Crash>(&crash).ok()) {
            return Some(self.report_of(&crash, "service"));
        }
        let ago = ran.ok()?.elapsed().unwrap_or_default();
        let how = if ago.as_secs() > uptime {
            Unclean::Machine
        } else {
            Unclean::Service
        };
        Some(with_facts(how.exception(), "service"))
    }

    fn report_of(&self, crash: &Crash, program: &str) -> Value {
        with_facts(exception(crash, &self.host_name), program)
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_config(&self, config: &Config, has_mistake: bool) {
        let mut shared = self.lock();
        shared.remote = remote(config);
        let in_file = in_file(config, has_mistake);
        if shared.in_file != in_file {
            shared.in_file = in_file;
            shared.tidy();
            shared.save();
            self.changed.notify_one();
        }
    }

    pub fn state(&self) -> pocketop_core::protocol::Telemetry {
        let shared = self.lock();
        let in_file = [
            ("usage", shared.in_file.usage),
            ("crashes", shared.in_file.crashes),
        ];
        pocketop_core::protocol::Telemetry {
            usage: shared.usage(),
            crashes: shared.crashes(),
            chosen: shared.is_chosen(),
            asks: shared.saved.asks,
            in_file: in_file
                .iter()
                .filter(|(_, set)| *set == Some(false))
                .map(|(name, _)| (*name).to_owned())
                .collect(),
            last_sent: shared.saved.last_sent,
        }
    }

    /// What is not given stays. Says whether there was something new to save, also from an earlier
    /// time when that did not work.
    pub fn set(&self, usage: Option<bool>, crashes: Option<bool>) -> Result<bool, String> {
        let mut shared = self.lock();
        for (name, wanted, in_file) in [
            ("usage", usage, shared.in_file.usage),
            ("crashes", crashes, shared.in_file.crashes),
        ] {
            if wanted == Some(true) && in_file == Some(false) {
                return Err(format!(
                    "{} turns telemetry.{name} off, or has a mistake. It can only be turned on there",
                    pocketop_config::path().display()
                ));
            }
        }
        let before = (shared.saved.usage, shared.saved.crashes);
        shared.saved.usage = usage.or(shared.saved.usage);
        shared.saved.crashes = crashes.or(shared.saved.crashes);
        let is_new =
            before != (shared.saved.usage, shared.saved.crashes) || shared.unsaved.is_some();
        if is_new {
            shared.tidy();
            shared.save();
            self.changed.notify_one();
        }
        match &shared.unsaved {
            None => Ok(is_new),
            Some(problem) => Err(format!(
                "It is changed, but a restart of the agent can undo that. {problem}"
            )),
        }
    }

    fn count(&self, property: &str, name: &str) {
        let mut shared = self.lock();
        if shared.usage() {
            let names = shared.saved.counts.entry(property.into()).or_default();
            *names.entry(name.into()).or_default() += 1;
        }
    }

    pub fn count_request(&self, access: &Access, request: &Request) {
        let property = match access {
            Access::Local { .. } => "requests",
            Access::Device { .. } => "requests_devices",
        };
        // Crashes have a switch of their own.
        if matches!(
            request,
            Request::Used { .. } | Request::Telemetry | Request::Crashed { .. }
        ) {
            return;
        }
        let mut name = FirstWord::default();
        // It ends with an error after the first word.
        let _ = write!(name, "{request:?}");
        self.count(property, &name.0);
    }

    pub fn count_used(&self, what: &[String]) {
        for used in what.iter().filter(|used| is_known(used)).take(10) {
            self.count("interface", used);
        }
    }

    pub fn count_alert(&self, rule: &str) {
        let is_preset = pocketop_alerts::presets()
            .iter()
            .any(|preset| preset.name == rule);
        self.count("alerts", if is_preset { rule } else { "own rule" });
    }

    pub fn crashed(&self, crash: &Crash) {
        let report = self.report_of(crash, "interface");
        let mut shared = self.lock();
        shared.add_crash(report);
        shared.save();
        self.changed.notify_one();
    }

    /// `needs` is what was read this time.
    pub fn see(&self, needs: Needs, snapshot: &Snapshot) {
        let mut shared = self.lock();
        let seen = &mut shared.seen;
        if let Some(cpu) = &snapshot.cpu {
            seen.cores = cpu.cores.len();
        }
        if let Some(memory) = &snapshot.memory {
            seen.memory = memory.total;
        }
        if needs.gpus && !snapshot.gpus.iter().map(|gpu| &gpu.name).eq(&seen.gpus) {
            seen.gpus = snapshot.gpus.iter().map(|gpu| gpu.name.clone()).collect();
        }
        for (needed, count, list) in [
            (needs.disks, &mut seen.disks, snapshot.disks.len()),
            (
                needs.batteries,
                &mut seen.batteries,
                snapshot.batteries.len(),
            ),
            (needs.fans, &mut seen.fans, snapshot.fans.len()),
            (
                needs.processes,
                &mut seen.processes,
                snapshot.processes.len(),
            ),
            (needs.services, &mut seen.services, snapshot.services.len()),
            (
                needs.containers,
                &mut seen.containers,
                snapshot.containers.len(),
            ),
            (needs.ports, &mut seen.ports, snapshot.ports.len()),
        ] {
            if needed {
                *count = list;
            }
        }
    }

    /// The agent ends as it should.
    pub fn stopped(&self) {
        self.lock().save();
        let _ = fs::remove_file(&self.running);
    }

    /// Leaves a report for the next start, because after a panic there is no time to send one. Call
    /// it in the hook.
    pub fn leave(state_dir: &Path, info: &PanicHookInfo<'_>) {
        if let Ok(text) = serde_json::to_string(&crash_of(info)) {
            let _ = pocketop_alerts::write(&state_dir.join("crash.json"), &text);
        }
    }
}

/// Takes the name of the variant out of the text of a request. What follows can be private.
#[derive(Default)]
struct FirstWord(String);

impl Write for FirstWord {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = text.find(|c: char| !c.is_ascii_alphanumeric());
        self.0.push_str(&text[..end.unwrap_or(text.len())]);
        end.map_or(Ok(()), |_| Err(fmt::Error))
    }
}

/// The standard library seeds its hash maps from the random numbers of the system.
fn random_id() -> String {
    let [a, b] = [(); 2].map(|()| RandomState::new().build_hasher().finish());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        a >> 16 & 0xffff,
        a & 0xfff,
        b >> 48 & 0x3fff | 0x8000,
        b & 0xffff_ffff_ffff
    )
}

/// The name of an interface can say something about its owner.
fn remote(config: &Config) -> &'static str {
    match &*config.remote.interface {
        _ if !config.remote.enabled => "off",
        "auto" => "auto",
        "tailscale" => "tailscale",
        "lan" => "lan",
        _ => "interface",
    }
}

/// What every crash report has.
fn with_facts(mut report: Value, program: &str) -> Value {
    report["program"] = program.into();
    report["version"] = env!("CARGO_PKG_VERSION").into();
    report["os"] = env::consts::OS.into();
    report["arch"] = env::consts::ARCH.into();
    report
}

/// Only the number, because people give their own kernels names.
fn number(version: &str) -> &str {
    let end = version.find(|c: char| !c.is_ascii_alphanumeric() && c != '.');
    &version[..end.unwrap_or(version.len()).min(20)]
}

fn installed() -> &'static str {
    let program = env::current_exe().unwrap_or_default();
    match program.parent().and_then(Path::to_str) {
        Some("/usr/bin") => "package",
        Some("/usr/local/bin" | r"C:\Program Files\pocketop") => "installer",
        _ => "other",
    }
}

fn event(name: &str, id: &str, properties: Value) -> Value {
    json!({
        "event": name,
        "distinct_id": id,
        "uuid": random_id(),
        "timestamp": now(),
        "properties": properties,
    })
}

/// What was used and how it is set up, for one day. Also only the first.
async fn day(agent: &Agent, turn: Turn) -> (Value, Counts) {
    let status = agent.status(turn).await;
    let mut rules = BTreeMap::new();
    let mut rules_off = Vec::new();
    for rule in agent.rules.borrow().iter() {
        let (kind, is_ours) = match rule.source {
            RuleSource::Preset => ("ready-made", true),
            RuleSource::Changed => ("changed", true),
            RuleSource::Own => ("own", false),
            RuleSource::File => ("config file", false),
        };
        *rules.entry(kind).or_insert(0) += 1;
        if is_ours && !rule.on {
            rules_off.push(rule.settings.name.clone());
        }
    }
    let mut receivers = BTreeMap::new();
    for receiver in agent.receivers.borrow().iter() {
        *receivers.entry(receiver.kind.clone()).or_insert(0) += 1;
    }
    let (recording, quiet_hours) = changed(&agent.recording.borrow());
    let devices = agent
        .remote()
        .map_or_else(Vec::new, |remote| remote.devices());
    let with = |right: fn(&Permissions) -> bool| {
        let devices = devices.iter().map(|device| &device.permissions);
        devices.filter(|permissions| right(permissions)).count()
    };
    let megabytes = |bytes: u64| bytes >> 20;
    let days = |since: i64| (now() - since).max(0) / DAY;

    let shared = agent.telemetry.lock();
    let seen = &shared.seen;
    let mut properties = json!({
        "os": env::consts::OS,
        "os_name": agent.system,
        "kernel": agent.kernel.as_deref().map(number),
        "arch": env::consts::ARCH,
        "cores": seen.cores,
        "memory_gb": (seen.memory as f64 / f64::from(1 << 30)).round(),
        "gpu_models": seen.gpus,
        "disks": seen.disks,
        "batteries": seen.batteries,
        "fans": seen.fans,

        "version": status.version,
        "installed": installed(),
        "age_days": days(shared.saved.since),
        "own_cpu": (f64::from(status.cpu) * 1000.0).round() / 1000.0,
        "own_memory_mb": megabytes(status.memory),
        "database_mb": megabytes(status.database_bytes),
        "history_days": status.oldest.map_or(0, days),

        "recording": recording,
        "quiet_hours": quiet_hours,
        "remote": shared.remote,
        "rules": rules,
        "rules_off": rules_off,
        "receivers": receivers,

        "processes": seen.processes,
        "services": seen.services,
        "containers": seen.containers,
        "ports": seen.ports,
        "devices": devices.len(),
        "rights": {
            "kill": with(|may| may.kill),
            "services": with(|may| may.services),
            "alerts": with(|may| may.alerts),
            "logs": with(|may| may.logs),
            "settings": with(|may| may.settings),
        },

        "problems": agent.problems.parts(),
    });
    let counts = shared.saved.counts.clone();
    for (property, names) in &counts {
        properties[property] = json!(names);
    }
    (event("service day", &shared.saved.id, properties), counts)
}

/// What is not recorded as by default, and whether there are quiet hours. When they are is private.
fn changed(recording: &Recording) -> (Map<String, Value>, bool) {
    let default = recording::map(&recording::values(&Config::default()));
    let mut values = recording::map(&recording.values);
    let has_quiet_hours = recording.values.quiet_hours.is_some();
    values.retain(|field, value| field != "quietHours" && default.get(field) != Some(value));
    (values, has_quiet_hours)
}

/// What would be sent now if it was time. Also while it is off, for those who have to decide.
pub async fn report(agent: &Agent, turn: Turn) -> String {
    let mut events = agent.telemetry.waiting();
    events.push(day(agent, turn).await.0);
    serde_json::to_string_pretty(&json!({ "events": events })).unwrap_or_default()
}

impl Telemetry {
    fn waiting(&self) -> Vec<Value> {
        let shared = self.lock();
        let reports = shared.saved.waiting.iter();
        reports
            .map(|report| event("$exception", &shared.saved.id, report.clone()))
            .collect()
    }

    // These two let go of the lock at once, which an `if` around an `await` would not.
    fn needs_country(&self, age: i64) -> bool {
        self.lock().needs_country(age)
    }

    fn wait(&self) -> Option<i64> {
        self.lock().wait()
    }

    /// Such as after the disk was full.
    fn save_again(&self) {
        let mut shared = self.lock();
        if shared.unsaved.is_some() {
            shared.save();
        }
    }

    fn set_country(&self, asks: bool) {
        let mut shared = self.lock();
        shared.country_at = Some(now());
        if shared.saved.asks != Some(asks) {
            shared.saved.asks = Some(asks);
            shared.tidy();
            shared.save();
        }
    }
}

/// Sends what there is to send, for as long as the agent runs. Sleeps nearly all the time.
pub async fn keep(agent: Arc<Agent>) {
    let Some(address) = address() else {
        return;
    };
    sleep(FIRST_LOOK).await;
    loop {
        let pause = step(&agent, &address).await;
        let _ = timeout(pause.min(RETRY), agent.telemetry.changed.notified()).await;
    }
}

/// Returns how long there is nothing to do.
pub async fn step(agent: &Agent, address: &str) -> Duration {
    let telemetry = &agent.telemetry;
    telemetry.save_again();
    // Once after the start, so that clients know whether they have to ask.
    if telemetry.needs_country(i64::MAX) && !look_up_country(telemetry, address).await {
        return RETRY_COUNTRY;
    }
    match telemetry.wait() {
        Some(0) => {}
        Some(wait) => return Duration::from_millis(wait as u64),
        None => return RETRY,
    }
    if telemetry.needs_country(COUNTRY_LASTS) && !look_up_country(telemetry, address).await {
        return RETRY;
    }

    // What the country has just turned off is gone by now.
    let crashes = telemetry.waiting();
    if !crashes.is_empty() {
        let sent = crashes.len();
        let status = send(address, crashes).await;
        // Reports that the server refuses would be in the way of all that follow.
        let is_refused = matches!(status, Some(400..=499)) && !matches!(status, Some(408 | 429));
        if !has_arrived(status) && !is_refused {
            return RETRY;
        }
        let mut shared = telemetry.lock();
        // Somebody can have turned it off meanwhile, which empties the list.
        let sent = sent.min(shared.saved.waiting.len());
        shared.saved.waiting.drain(..sent);
        if !is_refused {
            shared.saved.last_sent = Some(now());
        }
        shared.save();
    }
    if telemetry.wait() == Some(0) {
        let turns = agent.turns(&Access::Local { admin: false });
        let Ok(turn) = turns.history.acquire_owned().await else {
            return RETRY;
        };
        let (day, counted) = day(agent, turn).await;
        // Somebody can have turned it off while the report was made.
        if !telemetry.state().usage || !has_arrived(send(address, vec![day]).await) {
            return RETRY;
        }
        let mut shared = telemetry.lock();
        if shared.usage() {
            shared.saved.last_sent = Some(now());
            shared.saved.last_day = shared.saved.last_sent;
            forget(&mut shared.saved.counts, &counted);
            shared.save();
        }
    }
    RETRY
}

/// Whether the server has answered.
async fn look_up_country(telemetry: &Telemetry, address: &str) -> bool {
    let address = format!("{address}/region");
    let Ok(Some(asks)) = aside("telemetry", move |_| region(&address)).await else {
        return false;
    };
    telemetry.set_country(asks);
    true
}

/// Takes away what was sent. What was counted meanwhile stays.
fn forget(counts: &mut Counts, sent: &Counts) {
    for (property, names) in counts.iter_mut() {
        names.retain(|name, count| {
            let sent = sent.get(property).and_then(|names| names.get(name));
            *count -= sent.copied().unwrap_or(0).min(*count);
            *count > 0
        });
    }
    counts.retain(|_, names| !names.is_empty());
}

/// Whether the law wants a question first where this machine is. The request says nothing about it.
fn region(address: &str) -> Option<bool> {
    let mut response = pocketop_alerts::http(PATIENCE, 0)
        .get(address)
        .header("user-agent", "pocketop")
        .call()
        .ok()?;
    let text = response.body_mut().read_to_string().ok()?;
    serde_json::from_str::<Value>(&text).ok()?["asks"].as_bool()
}

fn has_arrived(status: Option<u16>) -> bool {
    matches!(status, Some(200..=299))
}

/// The status of the answer, if there was one.
async fn send(address: &str, events: Vec<Value>) -> Option<u16> {
    let address = format!("{address}/service");
    let body = json!({ "events": events }).to_string();
    let sent = aside("telemetry", move |_| {
        let request = pocketop_alerts::http(PATIENCE, 0).post(&address);
        let response = request
            .header("content-type", "application/json")
            .send(&body);
        response.ok().map(|response| response.status().as_u16())
    });
    sent.await.ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_always_wins_and_the_country_comes_last() {
        let (on, off) = (Some(true), Some(false));
        for (in_file, choice, asks, expected) in [
            (None, None, None, false),
            (None, None, on, false),
            (None, None, off, true),
            (None, on, on, true),
            (None, on, None, true),
            (None, off, off, false),
            (on, None, on, true),
            (on, off, off, false),
            (off, on, off, false),
        ] {
            assert_eq!(
                is_on(in_file, choice, asks),
                expected,
                "{in_file:?} {choice:?} {asks:?}"
            );
        }
    }

    #[test]
    fn requests_are_counted_by_their_name_alone() {
        let mut name = FirstWord::default();
        let request = Request::Kill { pid: 1, started: 2 };
        let _ = write!(name, "{request:?}");
        assert_eq!(name.0, "Kill");
        let mut name = FirstWord::default();
        let _ = write!(name, "{:?}", Request::Status);
        assert_eq!(name.0, "Status");
    }

    #[test]
    fn numbers_of_a_machine_say_nothing_about_it() {
        let ids = [random_id(), random_id()];
        assert_ne!(ids[0], ids[1]);
        for id in ids {
            assert_eq!(id.len(), 36, "{id}");
            assert!(
                id.as_bytes()[14] == b'4' && b"89ab".contains(&id.as_bytes()[19]),
                "{id}"
            );
        }
        assert_eq!(number("6.12.63-anns-kernel"), "6.12.63");
        assert_eq!(number("25H2"), "25H2");
    }

    #[test]
    fn what_was_counted_while_sending_stays() {
        let counts = |list: &[(&str, u32)]| {
            let names = list.iter().map(|(name, count)| ((*name).into(), *count));
            BTreeMap::from([("requests".to_owned(), names.collect())])
        };
        let mut now = counts(&[("Status", 5), ("Usage", 2), ("Runs", 1)]);
        forget(&mut now, &counts(&[("Status", 3), ("Usage", 2)]));
        assert_eq!(now, counts(&[("Status", 2), ("Runs", 1)]));
        forget(&mut now, &counts(&[("Status", 9), ("Runs", 1)]));
        assert!(now.is_empty());
    }
}
