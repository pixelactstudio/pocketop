//! Messages between the agent and its clients. The local TUI, faces and paired devices use the
//! same ones: as one JSON text per WebSocket message, or one per line on the local socket and in
//! `pocketop api`.

use std::collections::{HashMap, HashSet};

use crate::types::wire;
use crate::{
    Battery, Busiest, Container, Cpu, Disk, Event, EventKind, Fan, Gpu, GroupBy, HistoryQuery,
    LogLine, LogQuery, Memory, Needs, Network, Port, Process, ProcessDetails, ProcessesAt, Run,
    Series, Service, Severity, Snapshot, Temperature, TimeRange, UsageQuery, UsageSeries,
    UsageTotal, Why, WhyAt,
};

/// Goes up when something that existed changes or goes away, not when something is added.
pub const VERSION: u32 = 1;

/// What this agent understands. An agent hangs up when it gets a request that it does not know, so
/// `welcome` carries this number, and a client asks for nothing newer. It goes up when a request, a
/// metric or a field of a request is added.
///
/// 1: everything before this number existed. 2: logs, details, recording, names, usage over time,
/// runs, fans, watts of the processor, the busiest programs and the services that `watch` names.
/// 3: usage data and crash reports.
/// 4: the metrics for how busy a disk is and how many of its inodes are used.
/// 5: the request `why`.
/// 6: the request `whyAt`.
/// 7: the metrics for how worn a battery is.
/// 8: the metrics for the health of a disk.
/// 9: devices with the right `invite` may list, pair and remove devices. `pair` names networks.
pub const LEVEL: u32 = 9;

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
        /// Change alert rules, receivers and the quiet hours.
        pub alerts: bool,
        /// Read the log of the system. It can hold passwords.
        pub logs: bool,
        /// Change what is recorded and for how long.
        pub settings: bool,
        /// Let other devices in, with at most its own rights, and remove such devices.
        pub invite: bool,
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
        /// Version of the kernel, such as `6.12.63-amd64`, or of Windows, such as `25H2`.
        pub kernel: Option<String>,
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
        /// All addresses of the machine that a device could reach, without ports. Empty from an
        /// older agent.
        #[serde(default)]
        pub addresses: Vec<String>,
        /// What is missing and why, such as network use per process without permission.
        pub problems: Vec<String>,
        /// SHA-256 of the certificate that devices recognize this machine by, base64url. Missing
        /// when access for devices is off, and from an older agent.
        pub fingerprint: Option<String>,
        /// Minutes that the clock on the wall of the machine is ahead of UTC now. The quiet hours
        /// follow it. Missing when the machine does not know, and from an older agent.
        pub utc_offset: Option<i32>,
        /// The version of a newer release, such as `1.2.0`. Missing when there is none, when the
        /// agent does not look for one, and from an older agent.
        pub update: Option<String>,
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
        /// Why the last message did not arrive. Never holds an address or a token.
        pub problem: Option<String>,
    }

    /// What is recorded. Only what a device may see and change: remote access, secrets and how much
    /// of a command line is kept can only be changed on the machine.
    pub struct Recording {
        pub values: RecordingValues,
        /// What `values` would be without changes by a client.
        pub before: RecordingValues,
        /// Names of the fields that the config file sets to something else than the default. They
        /// can only be changed there.
        pub in_file: Vec<String>,
    }

    /// Times and sizes are texts such as `14d` and `500MB`, as in the config file.
    pub struct RecordingValues {
        pub history: bool,
        pub temperatures: bool,
        pub gpus: bool,
        pub processes: bool,
        pub traffic: bool,
        pub services: bool,
        pub ports: bool,
        pub containers: bool,
        /// How often CPU, memory, disks, network and sensors are read.
        pub every_system: String,
        /// How often processes, services and ports are read.
        pub every_processes: String,
        pub keep_raw: String,
        pub keep_minute: String,
        pub keep_quarter_hour: String,
        pub keep_events: String,
        pub keep_alerts: String,
        pub max_size: String,
        /// Such as `22:00-07:00`, in the time of the machine.
        pub quiet_hours: Option<String>,
    }

    /// Whether the machine sends usage data and crash reports to the makers of Pocketop.
    pub struct Telemetry {
        /// Whether usage data is sent.
        pub usage: bool,
        /// Whether crash reports are sent.
        pub crashes: bool,
        /// Somebody has decided. Otherwise the country does, and a client can ask.
        pub chosen: bool,
        /// Whether nothing is sent before somebody has agreed, because of the country. Missing while
        /// the machine does not know its country yet. Nothing is sent then either.
        pub asks: Option<bool>,
        /// `usage` and `crashes`, as far as the config file turns them off. They can only be turned
        /// on there. With a mistake in the file, it is both.
        pub in_file: Vec<String>,
        /// When something was sent last, in Unix milliseconds.
        pub last_sent: Option<i64>,
    }

    /// What the terminal interface knows when it crashes. The agent takes private things out of it
    /// and sends it, if crash reports are on.
    #[derive(Default)]
    #[serde(default)]
    pub struct Crash {
        pub message: String,
        /// Such as `crates/tui/src/app.rs`.
        pub file: String,
        pub line: u32,
        /// Addresses in the program, the innermost first.
        pub frames: Vec<String>,
        pub image: Option<CrashImage>,
    }

    /// Which program the addresses of a crash belong to.
    pub struct CrashImage {
        pub debug_id: String,
        /// Where it was loaded, and where it wanted to be.
        pub address: String,
        pub wanted: String,
        #[cfg_attr(feature = "ts", ts(type = "number"))]
        pub size: u64,
    }

    /// How many lines there are in one minute.
    #[derive(Copy)]
    pub struct LogMinute {
        /// Start of the minute. Minutes without lines are left out.
        pub time: i64,
        pub lines: u32,
        pub warnings: u32,
        pub errors: u32,
    }

    /// The name that belongs to an address, as the machine finds it.
    pub struct HostName {
        pub address: String,
        pub name: Option<String>,
    }

    pub struct Pairing {
        /// Works once. The QR code shows the same text.
        pub link: String,
        /// Unix milliseconds.
        pub expires: i64,
    }

    pub struct PairingOptions {
        /// False when the config file turns access for devices off.
        pub enabled: bool,
        /// The networks a device can use right now, the best one first.
        pub networks: Vec<PairingNetwork>,
    }

    pub struct PairingNetwork {
        pub route: Route,
        /// `tailscale`, `lan` or the name of an interface, as `pair` takes it.
        #[serde(default)]
        pub name: String,
        /// Of this machine, without a port.
        pub address: String,
    }

    pub struct Device {
        pub id: String,
        pub name: String,
        pub permissions: Permissions,
        /// Unix milliseconds.
        pub paired: i64,
        pub last_seen: Option<i64>,
        pub online: bool,
        /// The name under `people` in the config file, for a device that is not paired and comes in
        /// because of whose it is.
        pub person: Option<String>,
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
        pub fans: Option<Vec<Fan>>,
        pub busiest: Option<Busiest>,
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
        /// The only services that are wanted, by name, at most 50. All of them when left out.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[cfg_attr(feature = "ts", ts(as = "Option<Vec<String>>", optional))]
        services: Vec<String>,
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
    /// What programs, services or containers used, in steps.
    UsageOver {
        query: UsageQuery,
    },
    /// Every process of a program in a range. The one that started last comes first.
    Runs {
        range: TimeRange,
        app: String,
        limit: u32,
    },
    /// Lines of the log per minute, for the whole range. `pocketop api` answers this itself.
    LogActivity {
        range: TimeRange,
        service: Option<String>,
    },
    /// Asks the resolver of the machine for the names of addresses. At most 50.
    Names {
        addresses: Vec<String>,
    },
    Alerts,
    AlertRules,
    Receivers,
    Recording,
    /// What is out of the ordinary, compared with the week before, and which programs cause it.
    /// Alerts and events are not part of it.
    Why,
    /// What happened around a moment in the past, in Unix milliseconds. A request of its own, so
    /// that an agent that does not know it does not answer about now instead.
    WhyAt {
        time: i64,
    },

    /// Changes what is recorded. A shorter time or a smaller size deletes older history for good.
    /// Fails when `from` is not what counts now, because then somebody else was faster.
    SetRecording {
        /// All values as the client got them.
        from: Box<RecordingValues>,
        values: Box<RecordingValues>,
    },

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
    /// Everything the current user may see of one process. `pocketop api` answers this itself. The
    /// agent only answers devices.
    ProcessDetails {
        pid: u32,
        /// Guards against a PID that was given to another process. Devices have to say it.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        started: Option<u64>,
    },
    /// The journal or the event log, oldest first. `pocketop api` answers this itself. The agent
    /// only answers devices.
    Logs {
        query: LogQuery,
    },

    /// Whether usage data and crash reports are sent.
    Telemetry,
    /// Turns them on or off. What is left out stays. Every device may turn them off.
    SetTelemetry {
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        usage: Option<bool>,
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        crashes: Option<bool>,
    },
    /// Exactly what would be sent now, as JSON.
    TelemetryReport,
    /// Counts what is used of the terminal interface, such as `page history`. Unknown names are
    /// left out. Only on the machine itself.
    Used {
        what: Vec<String>,
    },
    /// The terminal interface has crashed. Only on the machine itself.
    Crashed {
        crash: Crash,
    },

    TestReceiver {
        name: String,
    },
    /// Over which networks a device could be paired.
    PairingOptions,
    /// Without `networks` and `route`, the device can use Tailscale and the local network, as far as
    /// the machine is in them. When a device asks, the networks that it uses itself.
    Pair {
        route: Option<Route>,
        /// Names from `pairingOptions`. They count more than `route`.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        networks: Option<Vec<String>>,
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
    // This one, `ProcessDetails` and `Recording` are much larger than the others.
    Status(Box<Status>),
    History(Vec<Series>),
    ProcessesAt(ProcessesAt),
    Usage(Vec<UsageTotal>),
    Events(Vec<Event>),
    Alerts(Vec<Alert>),
    AlertRules(Vec<AlertRule>),
    Receivers(Vec<ReceiverInfo>),
    UsageOver(Vec<UsageSeries>),
    Runs(Vec<Run>),
    LogActivity(Vec<LogMinute>),
    Names(Vec<HostName>),
    Recording(Box<Recording>),
    Why(Why),
    WhyAt(Box<WhyAt>),
    Telemetry(Telemetry),
    TelemetryReport(String),
    PairingOptions(PairingOptions),
    Pairing(Pairing),
    Devices(Vec<Device>),
    ProcessDetails(Box<ProcessDetails>),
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
        /// See [`LEVEL`]. Missing from an older version.
        level: Option<u32>,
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
            | Request::UsageOver { .. }
            | Request::Runs { .. }
            | Request::Names { .. }
            | Request::Recording
            | Request::Why
            | Request::WhyAt { .. }
            | Request::Alerts
            | Request::AlertRules
            | Request::Receivers
            | Request::Telemetry
            | Request::TelemetryReport => true,
            // Nobody needs a right to stop it.
            Request::SetTelemetry { usage, crashes } => match self {
                Self::Local { .. } => true,
                Self::Device { permissions, .. } => {
                    permissions.settings || ![usage, crashes].contains(&&Some(true))
                }
            },
            Request::Used { .. } | Request::Crashed { .. } => matches!(self, Self::Local { .. }),
            Request::SetRule { .. }
            | Request::RemoveRule { .. }
            | Request::SwitchRule { .. }
            | Request::SetReceiver { .. }
            | Request::RemoveReceiver { .. }
            | Request::TestReceiver { .. } => match self {
                Self::Local { .. } => true,
                Self::Device { permissions, .. } => permissions.alerts,
            },
            // The agent sees more than a local user. `pocketop api` answers these three itself, with
            // the rights of the user.
            Request::ProcessDetails { .. } => matches!(self, Self::Device { .. }),
            Request::Logs { .. } | Request::LogActivity { .. } => {
                matches!(self, Self::Device { permissions, .. } if permissions.logs)
            }
            // It can delete history. Quiet hours can only silence alerts, as those who may change
            // the rules can. The agent refuses it when `from` is not true.
            Request::SetRecording { from, values } => {
                let (alerts, settings) = match self {
                    Self::Local { admin } => (true, *admin),
                    Self::Device { permissions, .. } => (permissions.alerts, permissions.settings),
                };
                let has_quiet_hours = from.quiet_hours != values.quiet_hours;
                (alerts || !has_quiet_hours)
                    && (settings || (has_quiet_hours && from.differs_only_in_quiet_hours(values)))
            }
            // Local users act with their own privileges, never with those of the agent.
            Request::Kill { .. } => {
                matches!(self, Self::Device { permissions, .. } if permissions.kill)
            }
            Request::RestartService { .. } => {
                matches!(self, Self::Device { permissions, .. } if permissions.services)
            }
            // Which devices it may remove, the agent decides: none that may do more than itself.
            Request::PairingOptions | Request::Devices | Request::Revoke { .. } => match self {
                Self::Local { .. } => true,
                Self::Device { permissions, .. } => permissions.invite,
            },
            // Only `pocketop api` does this, with the rights of the user. The agent never does.
            Request::ForceKill { .. } => false,
            // Otherwise any program of the user could pair with itself, and end processes and
            // restart services with the rights of the helper.
            Request::Pair { permissions, .. } => match self {
                Self::Local { admin } => *admin || *permissions == Permissions::default(),
                Self::Device {
                    permissions: own, ..
                } => own.invite && permissions.is_within(*own),
            },
            Request::SetPermissions { permissions, .. } => {
                let gives_rights = *permissions != Permissions::default();
                matches!(self, Self::Local { admin } if *admin || !gives_rights)
            }
        }
    }
}

impl Permissions {
    pub const ALL: Self = Self {
        kill: true,
        services: true,
        alerts: true,
        logs: true,
        settings: true,
        invite: true,
    };

    /// Whether `other` may do all of this too.
    pub fn is_within(self, other: Self) -> bool {
        let Self {
            kill,
            services,
            alerts,
            logs,
            settings,
            invite,
        } = self;
        (!kill || other.kill)
            && (!services || other.services)
            && (!alerts || other.alerts)
            && (!logs || other.logs)
            && (!settings || other.settings)
            && (!invite || other.invite)
    }
}

impl RecordingValues {
    pub fn differs_only_in_quiet_hours(&self, other: &Self) -> bool {
        let same = Self {
            quiet_hours: other.quiet_hours.clone(),
            ..self.clone()
        };
        self != other && same == *other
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
            fans: changed(needs.fans, &before.fans, &after.fans),
            busiest: changed(needs.busiest, &before.busiest, &after.busiest).flatten(),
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
        set(&mut snapshot.fans, self.fans);
        if self.busiest.is_some() {
            snapshot.busiest = self.busiest;
        }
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
                ..Permissions::default()
            })
        };
        let kill = Request::Kill { pid: 1, started: 1 };
        let restart = Request::RestartService {
            name: "nginx".into(),
        };
        let pair = Request::Pair {
            route: None,
            networks: None,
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
        for request in [
            &pair,
            &revoke,
            &raise,
            &Request::Devices,
            &Request::PairingOptions,
        ] {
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

        let host = with(Permissions {
            invite: true,
            kill: true,
            ..Permissions::default()
        });
        let pair_with = |permissions| Request::Pair {
            route: None,
            networks: None,
            permissions,
        };
        for request in [&pair, &revoke, &Request::Devices, &Request::PairingOptions] {
            assert!(host.allows(request), "{request:?}");
        }
        let same = Permissions {
            kill: true,
            invite: true,
            ..Permissions::default()
        };
        assert!(host.allows(&pair_with(same)));
        assert!(!host.allows(&pair_with(Permissions::ALL)));
        assert!(
            !host.allows(&raise),
            "it changes no rights, also not its own"
        );
        assert!(!user.allows(&pair_with(same)) && admin.allows(&pair_with(same)));

        let query = LogQuery::default();
        let range = TimeRange { from: 0, to: 1 };
        let service = None;
        let started = Some(1);
        let details = Request::ProcessDetails { pid: 1, started };
        let logs = [
            Request::Logs { query },
            Request::LogActivity { range, service },
        ];
        // The agent would show a local user more than the system does.
        for request in logs.iter().chain([&details]) {
            assert!(!user.allows(request) && !admin.allows(request));
        }
        assert!(viewer.allows(&details));
        let reader = with(Permissions {
            logs: true,
            ..Permissions::default()
        });
        let keeper = with(Permissions {
            settings: true,
            ..Permissions::default()
        });
        let others = with(Permissions {
            kill: true,
            services: true,
            alerts: true,
            ..Permissions::default()
        });
        let change = |change: fn(&mut RecordingValues)| {
            let from = Box::new(recording());
            let mut values = from.clone();
            change(&mut values);
            Request::SetRecording { from, values }
        };
        let set = change(|values| values.gpus = false);
        assert!(logs.iter().all(|request| reader.allows(request)));
        assert!(!logs.iter().any(|request| keeper.allows(request)));
        assert!(keeper.allows(&set) && admin.allows(&set) && !user.allows(&set));
        for request in logs.iter().chain([&set]) {
            assert!(!viewer.allows(request) && !others.allows(request));
        }
        assert!(!reader.allows(&set) && !keeper.allows(&kill) && !reader.allows(&raise));

        // Quiet hours silence alerts, so they belong to those.
        let quiet = change(|values| values.quiet_hours = Some("22:00-07:00".into()));
        let both = change(|values| {
            values.quiet_hours = Some("22:00-07:00".into());
            values.gpus = false;
        });
        assert!(editor.allows(&quiet) && user.allows(&quiet) && admin.allows(&quiet));
        assert!(!keeper.allows(&quiet) && !viewer.allows(&quiet) && !reader.allows(&quiet));
        for one in [&editor, &keeper, &user] {
            assert!(!one.allows(&both), "{one:?}");
        }
        let two = with(Permissions {
            alerts: true,
            settings: true,
            ..Permissions::default()
        });
        assert!(two.allows(&both) && admin.allows(&both));
        assert!(
            !editor.allows(&change(|_| {})),
            "no change needs what a change needs"
        );

        let set = |usage, crashes| Request::SetTelemetry { usage, crashes };
        for off in [set(Some(false), Some(false)), set(None, Some(false))] {
            assert!(viewer.allows(&off) && user.allows(&off));
        }
        for on in [set(Some(true), Some(false)), set(None, Some(true))] {
            assert!(!viewer.allows(&on) && !others.allows(&on));
            assert!(keeper.allows(&on) && user.allows(&on));
        }
        assert!(!keeper.allows(&Request::Used { what: Vec::new() }));

        assert!(user.allows(&pair) && user.allows(&revoke) && !user.allows(&raise));
        let force = Request::ForceKill { pid: 1, started: 1 };
        for local in [user, admin] {
            assert!(!local.allows(&kill) && !local.allows(&restart));
            assert!(!local.allows(&force));
        }
        assert!(!device(true, true).allows(&force) && !two.allows(&force));
    }

    fn recording() -> RecordingValues {
        let text = String::new;
        RecordingValues {
            history: true,
            temperatures: true,
            gpus: true,
            processes: true,
            traffic: true,
            services: true,
            ports: true,
            containers: true,
            every_system: text(),
            every_processes: text(),
            keep_raw: text(),
            keep_minute: text(),
            keep_quarter_hour: text(),
            keep_events: text(),
            keep_alerts: text(),
            max_size: text(),
            quiet_hours: None,
        }
    }

    #[test]
    fn permissions_from_before_a_right_existed_are_without_it() {
        let old = r#"{"kill":true,"services":false,"alerts":true}"#;
        let expected = Permissions {
            kill: true,
            alerts: true,
            ..Permissions::default()
        };
        assert_eq!(serde_json::from_str::<Permissions>(old).unwrap(), expected);
    }

    #[test]
    fn messages_have_a_stable_shape() {
        let call: Call = serde_json::from_str(
            r#"{"id":7,"request":{"type":"watch","needs":{"cpu":true,"processes":true}}}"#,
        )
        .unwrap();
        // As a client from before writes it, without `services`. Such a request is written like that too.
        assert!(matches!(&call.request, Request::Watch { needs, services }
            if needs.cpu && !needs.disks && services.is_empty()));
        assert!(
            !serde_json::to_string(&call)
                .unwrap()
                .contains(r#""services":["#)
        );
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
