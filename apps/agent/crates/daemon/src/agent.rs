//! What all clients share, and the answers to their requests.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use pocketop_alerts::Notifier;
use pocketop_config::Commands;
use pocketop_core::protocol::{
    Access, Alert, AlertRule, PairingOptions, Permissions, ReceiverInfo, Recording, Reply, Request,
    Status,
};
use pocketop_core::{EventKind, GroupBy, HistoryQuery, Severity, TimeRange, UsageQuery, log, now};
use pocketop_remote::Remote;
use pocketop_remote::helper::{self, Action};
use tokio::sync::{Semaphore, oneshot, watch};

use crate::changes::{Limits, event};
use crate::clients::Watched;
use crate::collecting::{Command, Live};
use crate::history::{History, Turn};
use crate::names::Names;
use crate::outside::aside;
use crate::own::{Own, process_name};
use crate::problems::Problems;
use crate::telemetry::{self, Telemetry};
use crate::{around, why};

/// More than any screen has, and what a phone gets.
const MAX_POINTS: u32 = 2_000;
const MAX_DEVICE_POINTS: u32 = 500;
const MAX_EVENTS: u32 = 1_000;
const MAX_NAMES: usize = 10;
const MAX_RUNS: u32 = 200;
const WRITTEN_LATE: i64 = 70 * 60_000;

pub struct Agent {
    pub history: History,
    pub notifier: Arc<Notifier>,
    pub problems: Problems,
    pub own: Arc<Mutex<Own>>,
    pub telemetry: Arc<Telemetry>,
    pub live: watch::Receiver<Option<Live>>,
    pub alerts: watch::Receiver<Vec<Alert>>,
    pub rules: watch::Receiver<Vec<AlertRule>>,
    pub receivers: watch::Receiver<Vec<ReceiverInfo>>,
    pub recording: watch::Receiver<Recording>,
    /// How much of command lines and messages devices may see.
    pub shown_commands: watch::Receiver<Commands>,
    /// For the collecting thread, which has the rules.
    pub commands: Sender<Command>,
    pub watched: Watched,
    pub remote: Mutex<Option<Arc<Remote>>>,
    /// The version of a newer release.
    pub update: Mutex<Option<String>>,
    pub visitors: Mutex<HashSet<String>>,
    /// A device can ask for what it may not do as often as it likes.
    pub denied: Mutex<Limits>,
    /// By device, see [`Agent::turns`].
    pub turns: Mutex<HashMap<String, Turns>>,
    pub names: Names,
    pub host_name: String,
    pub system: String,
    pub kernel: Option<String>,
    pub started: i64,
}

/// One at a time of each kind, and a few names.
#[derive(Clone)]
pub struct Turns {
    pub history: Arc<Semaphore>,
    pub log: Arc<Semaphore>,
    pub details: Arc<Semaphore>,
    pub names: Arc<Semaphore>,
}

impl Agent {
    pub fn remote(&self) -> Option<Arc<Remote>> {
        self.remote.lock().unwrap().clone()
    }

    /// Whether there was one before.
    pub fn set_remote(&self, remote: Option<Remote>) -> bool {
        let new = remote.map(Arc::new);
        std::mem::replace(&mut *self.remote.lock().unwrap(), new).is_some()
    }

    pub fn is_first_visit(&self, device: &str) -> bool {
        self.visitors.lock().unwrap().insert(device.to_owned())
    }

    /// What this client may do right now. The permissions of a device can have changed since it
    /// connected. Nothing when it is not paired any more.
    pub fn current(&self, access: &Access) -> Option<Access> {
        match access {
            Access::Local { .. } => Some(access.clone()),
            Access::Device { id, name, .. } => Some(Access::Device {
                id: id.clone(),
                name: name.clone(),
                permissions: self.remote()?.permissions(id)?,
            }),
        }
    }

    /// One query at a time, one look at the log and one at a process: for a local client, or for a
    /// device with all its connections. The database works on one at a time anyway, and this way
    /// nobody has more than one in front of the others.
    pub fn turns(&self, access: &Access) -> Turns {
        let new = |names| Turns {
            history: Arc::new(Semaphore::new(1)),
            log: Arc::new(Semaphore::new(1)),
            details: Arc::new(Semaphore::new(1)),
            names,
        };
        match access {
            Access::Local { .. } => new(self.names.local.clone()),
            Access::Device { id, .. } => {
                let mut turns = self.turns.lock().unwrap();
                let turns = turns.entry(id.clone());
                turns.or_insert_with(|| new(Names::turns())).clone()
            }
        }
    }

    /// Whether the client may ask for this. Every request has to pass here, before anything else.
    /// A refusal is recorded.
    pub fn permits(&self, access: &Access, request: &Request) -> bool {
        let is_allowed = access.allows(request);
        if is_allowed {
            self.telemetry.count_request(access, request);
        } else {
            self.record_denied(access, request);
        }
        is_allowed
    }

    /// Answers a permitted request that changes nothing outside of the agent.
    pub async fn answer(&self, access: &Access, request: Request, turn: Turn) -> Reply {
        let answer = self.try_answer(access, request, turn).await;
        answer.unwrap_or_else(Reply::Failed)
    }

    async fn try_answer(
        &self,
        access: &Access,
        request: Request,
        turn: Turn,
    ) -> Result<Reply, String> {
        Ok(match request {
            Request::Watch { .. }
            | Request::Kill { .. }
            | Request::RestartService { .. }
            | Request::ForceKill { .. }
            | Request::ProcessDetails { .. }
            | Request::Logs { .. }
            | Request::LogActivity { .. }
            | Request::Names { .. }
            | Request::TestReceiver { .. } => {
                return Err("This is no question for the history".into());
            }
            Request::Status => Reply::Status(Box::new(self.status(turn).await)),
            Request::History { query } => {
                let query = limited(query, access)?;
                let series = self.history.ask(turn, move |store| store.history(&query));
                Reply::History(series.await?)
            }
            Request::ProcessesAt { time } => {
                let time = time.clamp(0, now());
                let found = self
                    .history
                    .ask(turn, move |store| store.processes_at(time));
                Reply::ProcessesAt(found.await?.ok_or("Nothing was recorded at that time")?)
            }
            Request::Usage { range, by, app } => {
                let range = sane(range)?;
                let usage = self
                    .history
                    .ask(turn, move |store| store.usage(range, by, app.as_deref()));
                let usage = usage.await?;
                if by == GroupBy::Remote {
                    let names = usage.iter().map(|total| total.name.parse());
                    self.names.give(names.flatten());
                }
                Reply::Usage(usage)
            }
            Request::UsageOver { query } => {
                let query = limited_usage(query, access)?;
                let series = self
                    .history
                    .ask(turn, move |store| store.usage_over(&query));
                Reply::UsageOver(series.await?)
            }
            Request::Runs { range, app, limit } => {
                let range = sane(range)?;
                let limit = limit.min(MAX_RUNS);
                let runs = self
                    .history
                    .ask(turn, move |store| store.runs(range, &app, limit));
                Reply::Runs(runs.await?)
            }
            Request::Events {
                range,
                mut kinds,
                limit,
            } => {
                let range = sane(range)?;
                without_repeats(&mut kinds);
                let limit = limit.min(MAX_EVENTS);
                let events = self
                    .history
                    .ask(turn, move |store| store.events(range, &kinds, limit));
                Reply::Events(events.await?)
            }
            Request::Alerts => Reply::Alerts(self.alerts.borrow().clone()),
            Request::Why => {
                let why = self.history.ask(turn, |store| why::explain(store, now()));
                Reply::Why(why.await?)
            }
            Request::WhyAt { time } => {
                let now = now();
                // Processes that have just started are still in memory, for as long as `write` in
                // the config file says, which is an hour at most.
                if time <= now && now.saturating_sub(time) < WRITTEN_LATE {
                    self.history.flush();
                }
                let found = self
                    .history
                    .ask(turn, move |store| around::explain(store, time, now));
                Reply::WhyAt(Box::new(found.await??))
            }
            Request::AlertRules => Reply::AlertRules(self.rules.borrow().clone()),
            Request::Receivers => {
                let mut problems = self.notifier.problems();
                let mut receivers = self.receivers.borrow().clone();
                for receiver in &mut receivers {
                    receiver.problem = problems.remove(&receiver.name);
                }
                Reply::Receivers(receivers)
            }
            Request::Recording => {
                // Without the file, nobody knows what can be changed.
                if let Some(problem) = self.problems.get("config") {
                    return Err(problem);
                }
                Reply::Recording(Box::new(self.recording.borrow().clone()))
            }

            Request::Telemetry => Reply::Telemetry(self.telemetry.state()),
            Request::TelemetryReport => Reply::TelemetryReport(telemetry::report(self, turn).await),
            Request::SetTelemetry { usage, crashes } => {
                // Every device may ask, as often as it likes. Only a change is recorded, or it
                // could push all other events out of the history.
                if self.telemetry.set(usage, crashes)? {
                    let what = describe(&request);
                    self.record_action(access, Severity::Info, format!("asked to {what}"));
                }
                Reply::Done
            }
            Request::Used { what } => {
                self.telemetry.count_used(&what);
                Reply::Done
            }
            Request::Crashed { crash } => {
                self.telemetry.crashed(&crash);
                Reply::Done
            }

            Request::SetRule { .. }
            | Request::RemoveRule { .. }
            | Request::SwitchRule { .. }
            | Request::SetReceiver { .. }
            | Request::RemoveReceiver { .. }
            | Request::SetRecording { .. } => {
                let who = who(access);
                // Recorded over there, because the client can be gone before it is done.
                let record = event(
                    now(),
                    EventKind::Action,
                    Severity::Info,
                    who.into(),
                    format!("{who} asked to {}", describe(&request)),
                );
                let (done, result) = oneshot::channel();
                let sent = self
                    .commands
                    .send(Command::Edit(Box::new(request), record, done));
                sent.map_err(|_| "The agent is about to stop")?;
                result.await.map_err(|_| "The agent is about to stop")??;
                Reply::Done
            }
            Request::PairingOptions => Reply::PairingOptions(self.pairing_options()?),
            Request::Pair {
                route,
                networks,
                permissions,
            } => {
                let asker = match access {
                    Access::Local { .. } => None,
                    Access::Device { id, .. } => Some(id.as_str()),
                };
                let remote = self.needed_remote()?;
                let pairing = remote.pair(route, networks, asker, permissions)?;
                if asker.is_some() {
                    let text = "asked for a code to pair another device".to_owned();
                    self.record_action(access, Severity::Info, text);
                }
                Reply::Pairing(pairing)
            }
            Request::Devices => Reply::Devices(self.needed_remote()?.devices()),
            Request::SetPermissions {
                device,
                permissions,
            } => {
                let remote = self.needed_remote()?;
                let name = device_name(&remote, &device);
                remote.set_permissions(&device, permissions)?;
                self.record_device(&name, &may(permissions));
                Reply::Done
            }
            Request::Revoke { device } => {
                let remote = self.needed_remote()?;
                let name = device_name(&remote, &device);
                let text = match access {
                    Access::Local { .. } => "was removed and can no longer connect".into(),
                    Access::Device {
                        name: by,
                        permissions,
                        ..
                    } => {
                        // Otherwise a phone that may only look could lock out all others.
                        let its = remote.permissions(&device);
                        if its.is_some_and(|its| !its.is_within(*permissions)) {
                            return Err(format!(
                                "{name} may do more here than this device, so only the machine \
                                 itself can remove it"
                            ));
                        }
                        format!("was removed by {by} and can no longer connect")
                    }
                };
                remote.revoke(&device)?;
                self.record_device(&name, &text);
                Reply::Done
            }
        })
    }

    fn pairing_options(&self) -> Result<PairingOptions, String> {
        // Why it could not start is in there.
        let is_off = self.remote().is_none() && self.problems.get("remote").is_none();
        Ok(PairingOptions {
            enabled: !is_off,
            networks: if is_off {
                Vec::new()
            } else {
                self.needed_remote()?.networks()?
            },
        })
    }

    fn needed_remote(&self) -> Result<Arc<Remote>, String> {
        self.remote().ok_or_else(|| {
            self.problems.get("remote").unwrap_or_else(|| {
                "Access for other devices is off. Set enabled = true under [remote] in the \
                 config file"
                    .into()
            })
        })
    }

    /// Takes up to 30 seconds.
    pub async fn test_receiver(&self, name: String) -> Reply {
        let notifier = self.notifier.clone();
        // It waits for the network.
        match aside("test", move |_| notifier.test(&name)).await {
            Ok(Ok(())) => Reply::Done,
            Ok(Err(error)) | Err(error) => Reply::Failed(error),
        }
    }

    /// Ends a process or restarts a service.
    pub async fn act(&self, access: &Access, request: &Request) -> Reply {
        let action = match request {
            Request::Kill { pid, started } => Action::Kill {
                pid: *pid,
                started: *started,
            },
            Request::RestartService { name } => Action::RestartService { name: name.clone() },
            _ => return Reply::Failed("This is no action".into()),
        };
        let what = describe(request);
        // The device can have lost the right since it asked. From here on, nothing waits before
        // the helper is asked.
        let current = self.current(access);
        if !current.is_some_and(|access| access.allows(request)) {
            self.record_denied(access, request);
            return Reply::Denied;
        }
        // Recorded before it happens, because it can end the agent itself.
        self.record_action(access, Severity::Info, format!("asked to {what}"));
        match helper::ask(action).await {
            Ok(()) => Reply::Done,
            Err(error) => {
                let text = format!("asked to {what}, which failed: {error}");
                self.record_action(access, Severity::Warning, text);
                Reply::Failed(error)
            }
        }
    }

    fn record_denied(&self, access: &Access, request: &Request) {
        let what = describe(request);
        let who = who(access);
        let event = event(
            now(),
            EventKind::Action,
            Severity::Warning,
            who.to_owned(),
            format!("{who} asked to {what}, which is not permitted"),
        );
        let passed = self.denied.lock().unwrap().pass(event);
        if let Some(event) = passed {
            log(&event.message);
            self.history.event(event);
        }
    }

    fn record_action(&self, access: &Access, severity: Severity, text: String) {
        let who = who(access);
        let message = format!("{who} {text}");
        log(&message);
        self.history.event(event(
            now(),
            EventKind::Action,
            severity,
            who.into(),
            message,
        ));
    }

    /// Also in the log of the system, because the history can be off.
    pub fn record_device(&self, name: &str, text: &str) {
        let message = format!("{name} {text}");
        log(&message);
        self.history.event(event(
            now(),
            EventKind::Device,
            Severity::Info,
            name.to_owned(),
            message,
        ));
    }

    pub async fn status(&self, turn: Turn) -> Status {
        let database = self
            .history
            .ask(turn, |store| Ok((store.size(), store.oldest()?)));
        let (database_bytes, oldest) = database.await.unwrap_or_default();
        let (cpu, memory, silence) = {
            let mut own = self.own.lock().unwrap();
            let (cpu, memory) = own.usage();
            (cpu, memory, own.silence())
        };
        let mut problems = self.problems.list();
        problems.extend(silence.map(|silence| {
            format!(
                "The machine was not read for {} min, so nothing is recorded and no alert is sent. \
                 A disk or a driver may hang",
                silence.as_secs().div_ceil(60)
            )
        }));
        let receivers = self.notifier.problems().into_iter();
        problems.extend(receivers.map(|(name, problem)| format!("receiver `{name}`: {problem}")));
        let remote = self.remote();
        let from_remote = remote.iter().flat_map(|remote| remote.problems());
        problems.extend(from_remote.map(|problem| format!("Devices cannot connect: {problem}")));
        problems.extend(remote.iter().filter_map(|remote| remote.copy()));
        Status {
            version: env!("CARGO_PKG_VERSION").into(),
            host_name: self.host_name.clone(),
            system: self.system.clone(),
            kernel: self.kernel.clone(),
            started: self.started,
            cpu,
            memory,
            database_bytes,
            oldest,
            clients: self.watched.count() as u32,
            fingerprint: remote.as_ref().map(|remote| remote.fingerprint()),
            address: remote.and_then(|remote| remote.address()),
            addresses: pocketop_remote::addresses(),
            problems,
            utc_offset: pocketop_alerts::utc_offset(now()),
            update: self.update.lock().unwrap().clone(),
        }
    }
}

/// Goes after "asked to". Must not wait for anything.
fn describe(request: &Request) -> String {
    match request {
        Request::Kill { pid, started } | Request::ForceKill { pid, started } => {
            match process_name(*pid, *started) {
                Some(name) => format!("end {name} ({pid})"),
                None => format!("end the process {pid}"),
            }
        }
        Request::RestartService { name } => format!("restart {}", shown(name)),
        Request::SetRule { rule, .. } => format!("set the alert rule {}", shown(&rule.name)),
        Request::RemoveRule { name } => format!("remove the alert rule {}", shown(name)),
        Request::SwitchRule { name, on } => {
            let state = if *on { "on" } else { "off" };
            format!("switch the alert rule {} {state}", shown(name))
        }
        Request::SetReceiver { name, .. } => format!("set the receiver {}", shown(name)),
        Request::RemoveReceiver { name } => format!("remove the receiver {}", shown(name)),
        Request::TestReceiver { .. } => "send a test message".into(),
        Request::PairingOptions | Request::Pair { .. } => "pair a device".into(),
        Request::Devices => "list the devices".into(),
        Request::SetPermissions { .. } => "change permissions".into(),
        Request::Revoke { .. } => "remove a device".into(),
        Request::SetRecording { from, values } if from.differs_only_in_quiet_hours(values) => {
            "change the quiet hours".into()
        }
        Request::SetRecording { .. } => "change what is recorded".into(),
        Request::SetTelemetry { usage, crashes } => {
            let of = |name, set: &Option<bool>| {
                set.map(|on| format!("{name} {}", if on { "on" } else { "off" }))
            };
            let parts = [of("usage data", usage), of("crash reports", crashes)];
            let parts: Vec<_> = parts.into_iter().flatten().collect();
            format!("turn {}", parts.join(" and "))
        }
        Request::ProcessDetails { pid, .. } => format!("look at the process {pid}"),
        Request::Logs { .. } | Request::LogActivity { .. } => "read the log".into(),
        Request::Names { .. } => "look up names of addresses".into(),
        Request::Watch { .. }
        | Request::Status
        | Request::History { .. }
        | Request::ProcessesAt { .. }
        | Request::Usage { .. }
        | Request::UsageOver { .. }
        | Request::Runs { .. }
        | Request::Recording
        | Request::Why
        | Request::WhyAt { .. }
        | Request::Events { .. }
        | Request::Alerts
        | Request::AlertRules
        | Request::Receivers
        | Request::Telemetry
        | Request::TelemetryReport
        | Request::Used { .. }
        | Request::Crashed { .. } => "look at this machine".into(),
    }
}

/// It comes from the client and can be anything.
fn shown(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(100).collect()
}

fn who(access: &Access) -> &str {
    match access {
        Access::Local { .. } => "A local program",
        Access::Device { name, .. } => name,
    }
}

fn device_name(remote: &Remote, id: &str) -> String {
    let device = remote.devices().into_iter().find(|device| device.id == id);
    device.map_or_else(|| id.to_owned(), |device| device.name)
}

fn may(permissions: Permissions) -> String {
    let rights = [
        (permissions.kill, "end processes"),
        (permissions.services, "restart services"),
        (permissions.alerts, "change alerts"),
        (permissions.logs, "read the log"),
        (permissions.settings, "change what is recorded"),
        (permissions.invite, "let other devices in"),
    ];
    let rights = rights.iter().filter(|(may, _)| *may);
    let rights: Vec<_> = rights.map(|(_, what)| *what).collect();
    if rights.is_empty() {
        return "may now only look".into();
    }
    format!("may now {}", rights.join(", "))
}

/// Times that no clock on this machine has shown would only cause overflows.
pub fn sane(range: TimeRange) -> Result<TimeRange, String> {
    if range.from >= range.to {
        return Err("The time range is empty".into());
    }
    let now = now();
    Ok(TimeRange {
        from: range.from.clamp(0, now),
        to: range.to.clamp(1, now + 1),
    })
}

fn limited(mut query: HistoryQuery, access: &Access) -> Result<HistoryQuery, String> {
    query.range = sane(query.range)?;
    query.points = query.points.clamp(1, most_points(access));
    without_repeats(&mut query.metrics);
    Ok(query)
}

fn limited_usage(mut query: UsageQuery, access: &Access) -> Result<UsageQuery, String> {
    query.range = sane(query.range)?;
    query.points = query.points.clamp(1, most_points(access));
    if query.names.len() > MAX_NAMES {
        return Err(format!("At most {MAX_NAMES} names at once"));
    }
    Ok(query)
}

fn most_points(access: &Access) -> u32 {
    match access {
        Access::Local { .. } => MAX_POINTS,
        Access::Device { .. } => MAX_DEVICE_POINTS,
    }
}

fn without_repeats<T: Copy + Eq + std::hash::Hash>(list: &mut Vec<T>) {
    let mut seen = HashSet::new();
    list.retain(|item| seen.insert(*item));
}
