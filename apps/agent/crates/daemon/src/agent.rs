//! What all clients share, and the answers to their requests.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use pocketop_alerts::Notifier;
use pocketop_core::protocol::{Access, Alert, AlertRule, Permissions, Reply, Request, Status};
use pocketop_core::{EventKind, HistoryQuery, Severity, TimeRange, now};
use pocketop_remote::Remote;
use pocketop_remote::helper::{self, Action};
use tokio::sync::watch;

use crate::changes::{Limits, event};
use crate::clients::Watched;
use crate::collecting::Live;
use crate::history::History;
use crate::own::Own;
use crate::problems::Problems;

/// More than any screen has.
const MAX_POINTS: u32 = 2_000;
const MAX_EVENTS: u32 = 1_000;

pub struct Agent {
    pub history: History,
    pub notifier: Arc<Notifier>,
    pub problems: Problems,
    pub own: Arc<Mutex<Own>>,
    pub live: watch::Receiver<Option<Live>>,
    pub alerts: watch::Receiver<Vec<Alert>>,
    pub rules: watch::Receiver<Vec<AlertRule>>,
    pub watched: Watched,
    pub remote: Mutex<Option<Arc<Remote>>>,
    pub visitors: Mutex<HashSet<String>>,
    /// A device can ask for what it may not do as often as it likes.
    pub denied: Mutex<Limits>,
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

    /// The only way to a request.
    pub async fn answer(&self, access: &Access, request: Request) -> Reply {
        if !access.allows(&request) {
            self.record_denied(access, &request).await;
            return Reply::Denied;
        }
        self.perform(access, request)
            .await
            .unwrap_or_else(Reply::Failed)
    }

    async fn perform(&self, access: &Access, request: Request) -> Result<Reply, String> {
        Ok(match request {
            // Answered where the updates are sent.
            Request::Watch { .. } => Reply::Done,
            Request::Status => Reply::Status(self.status().await),
            Request::History { query } => {
                let query = limited(query)?;
                Reply::History(self.history.ask(move |store| store.history(&query)).await?)
            }
            Request::ProcessesAt { time } => {
                let time = time.clamp(0, now());
                let found = self.history.ask(move |store| store.processes_at(time));
                Reply::ProcessesAt(found.await?.ok_or("Nothing was recorded at that time")?)
            }
            Request::Usage { range, by, app } => {
                let range = sane(range)?;
                Reply::Usage(
                    self.history
                        .ask(move |store| store.usage(range, by, app.as_deref()))
                        .await?,
                )
            }
            Request::Events {
                range,
                mut kinds,
                limit,
            } => {
                let range = sane(range)?;
                without_repeats(&mut kinds);
                let limit = limit.min(MAX_EVENTS);
                let events = self.history.ask(move |s| s.events(range, &kinds, limit));
                Reply::Events(events.await?)
            }
            Request::Alerts => Reply::Alerts(self.alerts.borrow().clone()),
            Request::AlertRules => Reply::AlertRules(self.rules.borrow().clone()),

            Request::Kill { pid, started } => {
                let what = self.describe(&request).await;
                self.act(access, &what, Action::Kill { pid, started })
                    .await?
            }
            Request::RestartService { ref name } => {
                let action = Action::RestartService { name: name.clone() };
                let what = self.describe(&request).await;
                self.act(access, &what, action).await?
            }

            Request::TestReceiver { name } => {
                let notifier = self.notifier.clone();
                // It waits for the network.
                tokio::task::spawn_blocking(move || notifier.test(&name))
                    .await
                    .map_err(|error| error.to_string())??;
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

    /// Recorded before it happens, because it can end the agent itself.
    async fn act(&self, access: &Access, what: &str, action: Action) -> Result<Reply, String> {
        self.record_action(access, Severity::Info, format!("asked to {what}"));
        match helper::ask(action).await {
            Ok(()) => Ok(Reply::Done),
            Err(error) => {
                let text = format!("asked to {what}, which failed: {error}");
                self.record_action(access, Severity::Warning, text);
                Err(error)
            }
        }
    }

    async fn record_denied(&self, access: &Access, request: &Request) {
        let what = self.describe(request).await;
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
            crate::log(&event.message);
            self.history.event(event);
        }
    }

    fn record_action(&self, access: &Access, severity: Severity, text: String) {
        let who = who(access);
        let message = format!("{who} {text}");
        crate::log(&message);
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

    /// Goes after "asked to".
    async fn describe(&self, request: &Request) -> String {
        match request {
            Request::Kill { pid, started } => {
                let (pid, started) = (*pid, *started);
                let scan = self.history.ask(move |store| store.processes_at(now()));
                let processes = scan.await.ok().flatten().map(|scan| scan.processes);
                let mut processes = processes.into_iter().flatten();
                match processes.find(|process| (process.pid, process.started) == (pid, started)) {
                    Some(process) => format!("end {} ({pid})", process.name),
                    None => format!("end the process {pid}"),
                }
            }
            Request::RestartService { name } => {
                // It comes from the client and can be anything.
                let name: String = name.chars().filter(|c| !c.is_control()).take(100).collect();
                format!("restart {name}")
            }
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
            | Request::AlertRules => "look at this machine".into(),
        }
    }

    async fn status(&self) -> Status {
        let database = self
            .history
            .ask(|store| Ok((store.size(), store.oldest()?)));
        let (database_bytes, oldest) = database.await.unwrap_or_default();
        let (cpu, memory) = self.own.lock().unwrap().usage();
        let mut problems = self.problems.list();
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
    let what = match (permissions.kill, permissions.services) {
        (false, false) => "only look",
        (true, false) => "end processes",
        (false, true) => "restart services",
        (true, true) => "end processes and restart services",
    };
    format!("may now {what}")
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

fn limited(mut query: HistoryQuery) -> Result<HistoryQuery, String> {
    query.range = sane(query.range)?;
    query.points = query.points.clamp(1, MAX_POINTS);
    without_repeats(&mut query.metrics);
    Ok(query)
}

fn without_repeats<T: Copy + Eq + std::hash::Hash>(list: &mut Vec<T>) {
    let mut seen = HashSet::new();
    list.retain(|item| seen.insert(*item));
}
