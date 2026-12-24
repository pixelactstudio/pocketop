//! Messages between the agent and its clients. The local TUI, frontends and paired devices use the
//! same ones: as one JSON text per WebSocket message, or one per line on the local socket and in
//! `pocketop api`.

use std::collections::{HashMap, HashSet};

use crate::types::wire;
use crate::{
    Battery, Container, Cpu, Disk, Event, EventKind, Gpu, GroupBy, HistoryQuery, LogLine, LogQuery,
    Memory, Needs, Network, Port, Process, ProcessDetails, ProcessesAt, Series, Service, Severity,
    Snapshot, Temperature, TimeRange, UsageTotal,
};

/// Goes up when something that existed changes or goes away, not when something is added.
pub const VERSION: u32 = 1;

wire! {
    /// Client to agent. Every call gets exactly one [`Message::Reply`] with the same ID.
    pub struct Call {
        pub id: u32,
        pub request: Request,
    }

    #[derive(Copy, Default, Eq)]
    #[serde(default)]
    pub struct Permissions {
        /// End processes.
        pub kill: bool,
        /// Restart services.
        pub services: bool,
        /// Change alert rules and receivers.
        pub alerts: bool,
    }

    #[derive(Copy, Eq)]
    pub enum Route {
        Tailscale,
        Lan,
    }

    pub struct Status {
        pub version: String,
        pub host_name: String,
        /// Such as `Arch Linux` or `Windows 11 Pro`.
        pub system: String,
        /// Unix milliseconds.
        pub started: i64,
        /// Percent of one core over the last minutes.
        pub cpu: f32,
        pub memory: u64,
        pub database_bytes: u64,
        /// Start of the oldest record.
        pub oldest: Option<i64>,
        pub clients: u32,
        /// Where paired devices connect, when remote access is on.
        pub address: Option<String>,
        /// What is missing and why, such as network use per process without permission.
        pub problems: Vec<String>,
    }

    pub struct Alert {
        pub rule: String,
        /// Which disk, sensor, process or service. Empty when there is only one.
        pub subject: String,
        pub severity: Severity,
        pub message: String,
        /// Unix milliseconds since it is firing.
        pub since: i64,
    }

    pub struct AlertRule {
        pub settings: RuleSettings,
        pub source: RuleSource,
        pub on: bool,
        /// Names of the receivers it goes to, after the routes of the config file.
        pub goes_to: Vec<String>,
    }

    /// What a person fills in. Times are texts such as `5m`, and the default when missing.
    pub struct RuleSettings {
        pub name: String,
        /// Such as `disk.used_percent > 90`.
        pub when: String,
        pub severity: Severity,
        /// How long it must hold. `for` in the config file.
        pub lasting: Option<String>,
        /// Time between two messages about the same thing.
        pub cooldown: Option<String>,
        /// Names of disks, services and so on to leave out.
        pub except: Vec<String>,
        /// Names of receivers. When missing, the routes of the config file decide.
        pub notify: Option<Vec<String>>,
        /// Replaces the text of the alert.
        pub message: Option<String>,
    }

    #[derive(Copy, Eq)]
    pub enum RuleSource {
        /// Comes with Pocketop.
        Preset,
        /// A preset that somebody changed. Removing it brings the preset back.
        Changed,
        /// Made by a client.
        Own,
        /// From the config file, and can only be changed there.
        File,
    }

    pub struct ReceiverInfo {
        pub name: String,
        /// The `type` of [`ReceiverSettings`]. Addresses and tokens are never sent.
        pub kind: String,
        /// From the config file, and can only be changed there.
        pub in_file: bool,
    }

    pub struct Pairing {
        /// Works once. The QR code shows the same text.
        pub link: String,
        /// Unix milliseconds.
        pub expires: i64,
    }

    pub struct Device {
        pub id: String,
        pub name: String,
        pub permissions: Permissions,
        /// Unix milliseconds.
        pub paired: i64,
        pub last_seen: Option<i64>,
        pub online: bool,
    }

    /// What changed since the update before. Missing sections did not change.
    #[derive(Default)]
    pub struct Update {
        pub time: i64,
        pub uptime_secs: u64,
        pub cpu: Option<Cpu>,
        pub memory: Option<Memory>,
        pub disks: Option<Vec<Disk>>,
        pub networks: Option<Vec<Network>>,
        pub temperatures: Option<Vec<Temperature>>,
        pub batteries: Option<Vec<Battery>>,
        pub gpus: Option<Vec<Gpu>>,
        pub processes: Option<ProcessChanges>,
        pub services: Option<Vec<Service>>,
        pub containers: Option<Vec<Container>>,
        pub ports: Option<Vec<Port>>,
    }

    #[derive(Default)]
    pub struct ProcessChanges {
        /// New processes, and those that changed.
        pub changed: Vec<Process>,
        /// PIDs that no longer exist.
        pub gone: Vec<u32>,
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Request {
    /// Streams these metrics from now on. Asking for nothing stops the stream.
    Watch {
        needs: Needs,
    },
    Status,
    History {
        query: HistoryQuery,
    },
    ProcessesAt {
        time: i64,
    },
    Usage {
        range: TimeRange,
        by: GroupBy,
        /// Only this program, such as to see which addresses it talked to.
        app: Option<String>,
    },
    /// Newest first. All kinds when `kinds` is empty.
    Events {
        range: TimeRange,
        kinds: Vec<EventKind>,
        limit: u32,
    },
    Alerts,
    AlertRules,
    Receivers,

    /// Makes a rule, or changes the one that was called `before`.
    SetRule {
        before: Option<String>,
        rule: RuleSettings,
    },
    /// Brings the preset back when it is a changed one.
    RemoveRule {
        name: String,
    },
    SwitchRule {
        name: String,
        on: bool,
    },
    /// Without `replace`, a name that is taken is refused.
    SetReceiver {
        name: String,
        replace: bool,
        receiver: ReceiverSettings,
    },
    RemoveReceiver {
        name: String,
    },

    /// The start time guards against a PID that was given to another process.
    Kill {
        pid: u32,
        started: u64,
    },
    RestartService {
        name: String,
    },
    /// Ends a process at once, without a chance to save anything. Only in `pocketop api`.
    ForceKill {
        pid: u32,
        started: u64,
    },
    /// Everything the current user may see of one process. Only in `pocketop api`.
    ProcessDetails {
        pid: u32,
    },
    /// The journal or the event log, oldest first. Only in `pocketop api`.
    Logs {
        query: LogQuery,
    },

    TestReceiver {
        name: String,
    },
    Pair {
        route: Option<Route>,
        permissions: Permissions,
    },
    Devices,
    SetPermissions {
        device: String,
        permissions: Permissions,
    },
    Revoke {
        device: String,
    },
}

/// How to reach a receiver. Goes only from a client to the agent, never back. Unlike in the config
/// file, a secret is always the text itself: otherwise a client could make the agent read any file
/// and send it somewhere.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ReceiverSettings {
    Ntfy {
        /// With the topic, such as `https://ntfy.sh/my-topic`.
        url: String,
        token: Option<String>,
    },
    Telegram {
        token: String,
        chat: String,
    },
    Discord {
        url: String,
    },
    Slack {
        url: String,
    },
    Gotify {
        url: String,
        token: String,
    },
    Email {
        host: String,
        port: Option<u16>,
        user: Option<String>,
        password: Option<String>,
        from: String,
        to: Vec<String>,
    },
    Webhook {
        url: String,
        body: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Reply {
    Done,
    Status(Status),
    History(Vec<Series>),
    ProcessesAt(ProcessesAt),
    Usage(Vec<UsageTotal>),
    Events(Vec<Event>),
    Alerts(Vec<Alert>),
    AlertRules(Vec<AlertRule>),
    Receivers(Vec<ReceiverInfo>),
    Pairing(Pairing),
    Devices(Vec<Device>),
    ProcessDetails(ProcessDetails),
    Logs(Vec<LogLine>),
    /// The client may not do this.
    Denied,
    Failed(String),
}

/// Agent to client.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Message {
    Reply {
        id: u32,
        reply: Reply,
    },
    Update {
        update: Box<Update>,
    },
    /// The list of firing alerts changed.
    Alerts {
        alerts: Vec<Alert>,
    },
    /// Where the numbers come from. Only in `pocketop api`, at the start and when it changes.
    Source {
        /// False when there is no agent. Then there is no history, there are no alerts, and
        /// network use per process is not measured.
        agent: bool,
        /// Why the agent cannot be used, when it is there but does not work.
        problem: Option<String>,
    },
}

/// Who is on the other end of a connection.
#[derive(Debug, Clone, PartialEq)]
pub enum Access {
    /// The local socket. The operating system decides who can open it.
    Local {
        /// Root, or an elevated administrator on Windows.
        admin: bool,
    },
    Device {
        id: String,
        name: String,
        permissions: Permissions,
    },
}

impl Access {
    /// The one place that decides what a client may do. There is no catch-all on purpose: a new
    /// request does not compile until someone decides who may send it.
    pub fn allows(&self, request: &Request) -> bool {
        match request {
            Request::Watch { .. }
            | Request::Status
            | Request::History { .. }
            | Request::ProcessesAt { .. }
            | Request::Usage { .. }
            | Request::Events { .. }
            | Request::Alerts
            | Request::AlertRules
            | Request::Receivers => true,
            Request::SetRule { .. }
            | Request::RemoveRule { .. }
            | Request::SwitchRule { .. }
            | Request::SetReceiver { .. }
            | Request::RemoveReceiver { .. }
            | Request::TestReceiver { .. } => match self {
                Self::Local { .. } => true,
                Self::Device { permissions, .. } => permissions.alerts,
            },
            // Local users act with their own privileges, never with those of the agent.
            Request::Kill { .. } => {
                matches!(self, Self::Device { permissions, .. } if permissions.kill)
            }
            Request::RestartService { .. } => {
                matches!(self, Self::Device { permissions, .. } if permissions.services)
            }
            Request::Devices | Request::Revoke { .. } => {
                matches!(self, Self::Local { .. })
            }
            // `pocketop api` answers these itself, with the rights of the user. The agent never does.
            Request::ForceKill { .. } | Request::ProcessDetails { .. } | Request::Logs { .. } => {
                false
            }
            // Otherwise any program of the user could pair with itself, and end processes and
            // restart services with the rights of the helper.
            Request::Pair { permissions, .. } | Request::SetPermissions { permissions, .. } => {
                let gives_rights = *permissions != Permissions::default();
                matches!(self, Self::Local { admin } if *admin || !gives_rights)
            }
        }
    }
}

impl Update {
    /// What a client that has `before` needs in order to have `after`. Only looks at `needs`.
    pub fn between(before: &Snapshot, after: &Snapshot, needs: Needs) -> Self {
        fn changed<T: PartialEq + Clone>(needed: bool, before: &T, after: &T) -> Option<T> {
            (needed && before != after).then(|| after.clone())
        }
        Self {
            time: after.time,
            uptime_secs: after.uptime_secs,
            cpu: changed(needs.cpu, &before.cpu, &after.cpu).flatten(),
            memory: changed(needs.memory, &before.memory, &after.memory).flatten(),
            disks: changed(needs.disks, &before.disks, &after.disks),
            networks: changed(needs.networks, &before.networks, &after.networks),
            temperatures: changed(
                needs.temperatures,
                &before.temperatures,
                &after.temperatures,
            ),
            batteries: changed(needs.batteries, &before.batteries, &after.batteries),
            gpus: changed(needs.gpus, &before.gpus, &after.gpus),
            processes: (needs.processes && before.processes != after.processes)
                .then(|| ProcessChanges::between(&before.processes, &after.processes)),
            services: changed(needs.services, &before.services, &after.services),
            containers: changed(needs.containers, &before.containers, &after.containers),
            ports: changed(needs.ports, &before.ports, &after.ports),
        }
    }

    pub fn apply(self, snapshot: &mut Snapshot) {
        fn set<T>(target: &mut T, value: Option<T>) {
            if let Some(value) = value {
                *target = value;
            }
        }
        snapshot.time = self.time;
        snapshot.uptime_secs = self.uptime_secs;
        if self.cpu.is_some() {
            snapshot.cpu = self.cpu;
        }
        if self.memory.is_some() {
            snapshot.memory = self.memory;
        }
        set(&mut snapshot.disks, self.disks);
        set(&mut snapshot.networks, self.networks);
        set(&mut snapshot.temperatures, self.temperatures);
        set(&mut snapshot.batteries, self.batteries);
        set(&mut snapshot.gpus, self.gpus);
        set(&mut snapshot.services, self.services);
        set(&mut snapshot.containers, self.containers);
        set(&mut snapshot.ports, self.ports);
        if let Some(changes) = self.processes {
            changes.apply(&mut snapshot.processes);
        }
    }
}

impl ProcessChanges {
    fn between(before: &[Process], after: &[Process]) -> Self {
        let old: HashMap<u32, &Process> = before.iter().map(|old| (old.pid, old)).collect();
        let new: HashMap<u32, &Process> = after.iter().map(|new| (new.pid, new)).collect();
        Self {
            changed: after
                .iter()
                .filter(|new| old.get(&new.pid) != Some(new))
                .cloned()
                .collect(),
            gone: before
                .iter()
                .map(|old| old.pid)
                .filter(|pid| !new.contains_key(pid))
                .collect(),
        }
    }

    fn apply(self, processes: &mut Vec<Process>) {
        let gone: HashSet<u32> = self.gone.into_iter().collect();
        processes.retain(|process| !gone.contains(&process.pid));
        let places: HashMap<u32, usize> = processes
            .iter()
            .enumerate()
            .map(|(place, process)| (process.pid, place))
            .collect();
        for process in self.changed {
            match places.get(&process.pid) {
                Some(&place) => processes[place] = process,
                None => processes.push(process),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, cpu: f32) -> Process {
        Process {
            pid,
            cpu,
            ..Process::default()
        }
    }

    #[test]
    fn updates_carry_only_changes_and_rebuild_the_snapshot() {
        let needs = Needs {
            memory: true,
            disks: true,
            processes: true,
            ..Needs::default()
        };
        let mut client = Snapshot::default();
        let first = Snapshot {
            time: 1,
            memory: Some(Memory::default()),
            disks: vec![Disk::default()],
            processes: vec![process(1, 0.0), process(2, 5.0), process(3, 0.0)],
            ports: vec![Port {
                protocol: crate::PortProtocol::Tcp,
                address: "::".into(),
                port: 22,
                pid: None,
                process: None,
            }],
            ..Snapshot::default()
        };
        let update = Update::between(&client, &first, needs);
        assert_eq!(update.ports, None, "nobody asked for ports");
        update.apply(&mut client);
        assert_eq!(client.processes, first.processes);
        assert_eq!(client.memory, first.memory);

        let second = Snapshot {
            time: 2,
            processes: vec![process(1, 0.0), process(3, 9.0), process(4, 1.0)],
            ..first.clone()
        };
        let update = Update::between(&first, &second, needs);
        assert_eq!((&update.memory, &update.disks), (&None, &None));
        let changes = update.processes.as_ref().unwrap();
        assert_eq!(changes.changed, [process(3, 9.0), process(4, 1.0)]);
        assert_eq!(changes.gone, [2]);
        update.apply(&mut client);
        assert_eq!(client.processes, second.processes);
        assert_eq!(client.time, 2);
    }

    #[test]
    fn devices_do_only_what_they_are_permitted() {
        let with = |permissions| Access::Device {
            id: "1".into(),
            name: "phone".into(),
            permissions,
        };
        let device = |kill, services| {
            with(Permissions {
                kill,
                services,
                alerts: false,
            })
        };
        let kill = Request::Kill { pid: 1, started: 1 };
        let restart = Request::RestartService {
            name: "nginx".into(),
        };
        let pair = Request::Pair {
            route: None,
            permissions: Permissions::default(),
        };
        let revoke = Request::Revoke { device: "1".into() };
        let raise = Request::SetPermissions {
            device: "1".into(),
            permissions: Permissions {
                alerts: true,
                ..Permissions::default()
            },
        };
        let switch = Request::SwitchRule {
            name: "disk full".into(),
            on: false,
        };
        let test = Request::TestReceiver { name: "a".into() };

        let viewer = device(false, false);
        assert!(viewer.allows(&Request::Status) && viewer.allows(&Request::Alerts));
        assert!(!viewer.allows(&kill) && !viewer.allows(&restart));
        assert!(device(true, false).allows(&kill) && !device(true, false).allows(&restart));
        assert!(device(false, true).allows(&restart) && !device(false, true).allows(&kill));
        let user = Access::Local { admin: false };
        let admin = Access::Local { admin: true };
        for request in [&pair, &revoke, &raise, &Request::Devices] {
            assert!(!device(true, true).allows(request), "{request:?}");
            assert!(admin.allows(request), "{request:?}");
        }
        let editor = with(Permissions {
            alerts: true,
            ..Permissions::default()
        });
        for request in [&switch, &test] {
            assert!(!device(true, true).allows(request), "{request:?}");
            assert!(editor.allows(request) && user.allows(request));
        }
        assert!(!editor.allows(&kill) && !editor.allows(&raise));
        assert!(user.allows(&pair) && user.allows(&revoke) && !user.allows(&raise));
        for local in [user, admin] {
            assert!(!local.allows(&kill) && !local.allows(&restart));
            assert!(!local.allows(&Request::ProcessDetails { pid: 1 }));
        }
        let details = Request::ProcessDetails { pid: 1 };
        assert!(!device(true, true).allows(&details));
    }

    #[test]
    fn messages_have_a_stable_shape() {
        let call: Call = serde_json::from_str(
            r#"{"id":7,"request":{"type":"watch","needs":{"cpu":true,"processes":true}}}"#,
        )
        .unwrap();
        assert!(matches!(call.request, Request::Watch { needs } if needs.cpu && !needs.disks));
        assert_eq!(
            serde_json::to_string(&Message::Reply {
                id: 7,
                reply: Reply::Failed("no".into()),
            })
            .unwrap(),
            r#"{"type":"reply","id":7,"reply":{"type":"failed","value":"no"}}"#
        );
    }
}
