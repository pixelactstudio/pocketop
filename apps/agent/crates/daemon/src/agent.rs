//! What all clients share, and the answers to their requests.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;

use pocketop_alerts::Notifier;
use pocketop_core::protocol::{
    Access, Alert, AlertRule, Permissions, ReceiverInfo, Reply, Request, Status,
};
use pocketop_core::{EventKind, HistoryQuery, Severity, TimeRange, log, now};
use pocketop_remote::Remote;
use pocketop_remote::helper::{self, Action};
use tokio::sync::{Semaphore, oneshot, watch};

use crate::changes::{Limits, event};
use crate::clients::Watched;
use crate::collecting::{Command, Live};
use crate::history::{History, Turn};
use crate::own::{Own, process_name};
use crate::problems::Problems;

/// More than any screen has, and what a phone gets.
const MAX_POINTS: u32 = 2_000;
const MAX_DEVICE_POINTS: u32 = 500;
const MAX_EVENTS: u32 = 1_000;

pub struct Agent {
    pub history: History,
    pub notifier: Arc<Notifier>,
    pub problems: Problems,
    pub own: Arc<Mutex<Own>>,
    pub live: watch::Receiver<Option<Live>>,
    pub alerts: watch::Receiver<Vec<Alert>>,
    pub rules: watch::Receiver<Vec<AlertRule>>,
    pub receivers: watch::Receiver<Vec<ReceiverInfo>>,
    /// For the collecting thread, which has the rules.
    pub commands: Sender<Command>,
    pub watched: Watched,
    pub remote: Mutex<Option<Arc<Remote>>>,
    pub visitors: Mutex<HashSet<String>>,
    /// A device can ask for what it may not do as often as it likes.
    pub denied: Mutex<Limits>,
    /// By device, see [`Agent::turns`].
    pub turns: Mutex<HashMap<String, Arc<Semaphore>>>,
    pub host_name: String,
    pub system: String,
    pub started: i64,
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

    /// One query at a time: for a local client, or for a device with all its connections. The
    /// database works on one at a time anyway, and this way nobody has more than one in front of
    /// the others.
    pub fn turns(&self, access: &Access) -> Arc<Semaphore> {
        let new = || Arc::new(Semaphore::new(1));
        match access {
            Access::Local { .. } => new(),
            Access::Device { id, .. } => {
                let mut turns = self.turns.lock().unwrap();
                turns.entry(id.clone()).or_insert_with(new).clone()
            }
        }
    }

    /// Whether the client may ask for this. Every request has to pass here, before anything else.
    /// A refusal is recorded.
    pub fn permits(&self, access: &Access, request: &Request) -> bool {
        let is_allowed = access.allows(request);
        if !is_allowed {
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
            | Request::TestReceiver { .. } => {
                return Err("This is no question".into());
            }
            Request::Status => Reply::Status(self.status(turn).await),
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
                Reply::Usage(usage.await?)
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
            Request::AlertRules => Reply::AlertRules(self.rules.borrow().clone()),
            Request::Receivers => Reply::Receivers(self.receivers.borrow().clone()),

            Request::SetRule { .. }
            | Request::RemoveRule { .. }
            | Request::SwitchRule { .. }
            | Request::SetReceiver { .. }
            | Request::RemoveReceiver { .. } => {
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
            Request::Pair { route, permissions } => {
                Reply::Pairing(self.needed_remote()?.pair(route, permissions)?)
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
                remote.revoke(&device)?;
                self.record_device(&name, "was removed and can no longer connect");
                Reply::Done
            }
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
        let (done, result) = oneshot::channel();
        // It waits for the network. Not on a thread of the runtime, which ends the program when
        // the system has none left.
        let thread = thread::Builder::new()
            .name("test".into())
            .spawn(move || done.send(notifier.test(&name)));
        if let Err(error) = thread {
            return Reply::Failed(error.to_string());
        }
        match result.await {
            Ok(Ok(())) => Reply::Done,
            Ok(Err(error)) => Reply::Failed(error),
            Err(error) => Reply::Failed(error.to_string()),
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

    fn record_device(&self, name: &str, text: &str) {
        self.history.event(event(
            now(),
            EventKind::Device,
            Severity::Info,
            name.to_owned(),
            format!("{name} {text}"),
        ));
    }

    async fn status(&self, turn: Turn) -> Status {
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
        problems.extend(self.notifier.problems());
        problems.extend(self.remote().and_then(|remote| remote.problem()));
        Status {
            version: env!("CARGO_PKG_VERSION").into(),
            host_name: self.host_name.clone(),
            system: self.system.clone(),
            started: self.started,
            cpu,
            memory,
            database_bytes,
            oldest,
            clients: self.watched.count() as u32,
            address: self.remote().map(|remote| remote.address()),
            problems,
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
        Request::Pair { .. } => "pair a device".into(),
        Request::Devices => "list the devices".into(),
        Request::SetPermissions { .. } => "change permissions".into(),
        Request::Revoke { .. } => "remove a device".into(),
        Request::Watch { .. }
        | Request::Status
        | Request::History { .. }
        | Request::ProcessesAt { .. }
        | Request::Usage { .. }
        | Request::Events { .. }
        | Request::Alerts
        | Request::AlertRules
        | Request::Receivers
        | Request::ProcessDetails { .. }
        | Request::Logs { .. } => "look at this machine".into(),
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
    ];
    let rights = rights.iter().filter(|(may, _)| *may);
    let rights: Vec<_> = rights.map(|(_, what)| *what).collect();
    if rights.is_empty() {
        return "may now only look".into();
    }
    format!("may now {}", rights.join(", "))
}

/// Times that no clock on this machine has shown would only cause overflows.
fn sane(range: TimeRange) -> Result<TimeRange, String> {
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
    let most = match access {
        Access::Local { .. } => MAX_POINTS,
        Access::Device { .. } => MAX_DEVICE_POINTS,
    };
    query.points = query.points.clamp(1, most);
    without_repeats(&mut query.metrics);
    Ok(query)
}

fn without_repeats<T: Copy + Eq + std::hash::Hash>(list: &mut Vec<T>) {
    let mut seen = HashSet::new();
    list.retain(|item| seen.insert(*item));
}
