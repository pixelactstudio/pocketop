//! The data of `pocketop api`, version 1. They are the types of the service, without the ones that no
//! face here needs. A test compares them with the service, so they cannot drift apart.
//!
//! Kinds and severities are plain texts, so that a new one is no mistake.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

macro_rules! wire {
    ($($item:item)*) => {$(
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        $item
    )*};
}

wire! {
    /// One reading of the machine.
    #[derive(Default)]
    #[serde(default)]
    pub struct Snapshot {
        /// Unix milliseconds.
        pub time: i64,
        pub uptime_secs: u64,
        pub cpu: Option<Cpu>,
        pub memory: Option<Memory>,
        pub disks: Vec<Disk>,
        pub networks: Vec<Network>,
        pub temperatures: Vec<Temperature>,
        pub batteries: Vec<Battery>,
        pub gpus: Vec<Gpu>,
        pub processes: Vec<Process>,
        pub services: Vec<Service>,
        pub containers: Vec<Container>,
        pub ports: Vec<Port>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Cpu {
        pub model: String,
        /// Percent of the whole machine, 0 to 100.
        pub usage: f32,
        /// Percent per logical core, 0 to 100. There can be 4 or 128.
        pub cores: Vec<f32>,
        /// 1, 5 and 15 minute load averages.
        pub load: Option<[f64; 3]>,
        /// Clock speed per logical core.
        pub mhz: Option<Vec<u32>>,
        /// What the whole processor draws.
        pub watts: Option<f32>,
    }

    /// Bytes.
    #[derive(Default)]
    #[serde(default)]
    pub struct Memory {
        pub total: u64,
        pub used: u64,
        pub swap_total: u64,
        pub swap_used: u64,
        pub available: Option<u64>,
        #[serde(rename = "cache")]
        pub cached: Option<u64>,
        pub free: Option<u64>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Disk {
        pub mount: String,
        pub total: u64,
        pub used: u64,
        /// Bytes per second.
        pub read_rate: f64,
        pub write_rate: f64,
        /// Percent of the time in which it had something to do, 0 to 100.
        pub busy: Option<f32>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Network {
        pub name: String,
        /// False for loopback, bridges, containers and VPNs. Their traffic also passes through a
        /// physical interface, so adding both would count it twice.
        pub physical: bool,
        /// Bytes per second.
        pub down_rate: f64,
        pub up_rate: f64,
        /// Bytes since the interface came up.
        pub down_total: u64,
        pub up_total: u64,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Temperature {
        pub label: String,
        pub celsius: f32,
        pub critical: Option<f32>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Battery {
        pub percent: f32,
        /// `charging`, `discharging`, `full` and so on.
        pub state: String,
        pub watts: Option<f32>,
        pub seconds_left: Option<u64>,
        /// How much of its original capacity it still holds, 0 to 100.
        pub health: Option<f32>,
        pub cycles: Option<u32>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Gpu {
        pub name: String,
        /// Powered down by the system.
        pub asleep: bool,
        /// 0 to 100. Old cards say only their temperature.
        pub usage: Option<f32>,
        pub memory_used: Option<u64>,
        pub memory_total: Option<u64>,
        pub celsius: Option<f32>,
        pub watts: Option<f32>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Process {
        pub pid: u32,
        pub parent: Option<u32>,
        pub name: String,
        pub command: String,
        pub user: String,
        /// The systemd unit it belongs to.
        pub service: Option<String>,
        /// Name of its container.
        pub container: Option<String>,
        /// Percent of one core, so a busy multi-threaded process passes 100.
        pub cpu: f32,
        pub memory: u64,
        /// Bytes per second.
        pub read_rate: f64,
        pub write_rate: f64,
        pub down_rate: Option<f64>,
        pub up_rate: Option<f64>,
        /// Unix seconds.
        pub started: u64,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Service {
        pub name: String,
        pub description: String,
        pub state: ServiceState,
        pub pid: Option<u32>,
        pub enabled: Option<bool>,
        pub memory: Option<u64>,
        pub restarts: Option<u32>,
        /// Unix milliseconds of the last state change.
        pub since: Option<i64>,
    }

    #[derive(Copy, Default, Eq)]
    pub enum ServiceState {
        Running,
        #[default]
        Stopped,
        Failed,
        Changing,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Container {
        pub id: String,
        pub name: String,
        pub image: String,
        pub running: bool,
        /// Such as `Up 3 hours (healthy)`.
        pub status: String,
        pub cpu: Option<f32>,
        pub memory: Option<u64>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Port {
        /// `tcp` or `udp`.
        pub protocol: String,
        pub address: String,
        pub port: u16,
        pub pid: Option<u32>,
        pub process: Option<String>,
    }

    /// The agent itself.
    #[derive(Default)]
    #[serde(default)]
    pub struct Status {
        pub version: String,
        pub host_name: String,
        /// Such as `Arch Linux` or `Windows 11 Pro`.
        pub system: String,
        /// Start of the oldest record.
        pub oldest: Option<i64>,
        /// What is missing and why, such as network use per process without permission.
        pub problems: Vec<String>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Alert {
        pub rule: String,
        pub subject: String,
        /// `info`, `warning` or `critical`.
        pub severity: String,
        pub message: String,
        /// Unix milliseconds since it is firing.
        pub since: i64,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Rule {
        pub settings: RuleSettings,
        pub on: bool,
        pub goes_to: Vec<String>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct RuleSettings {
        pub name: String,
        /// Such as `disk.used_percent > 90`.
        pub when: String,
        pub severity: String,
        pub lasting: Option<String>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Event {
        pub time: i64,
        /// `agent`, `service`, `container`, `port`, `alert` and so on.
        pub kind: String,
        pub severity: String,
        pub subject: String,
        pub message: String,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Series {
        /// `cpu.used_percent`, `cpu.load`, `memory.used_percent`, `swap.used_percent`,
        /// `disk.used_percent`, `disk.read_rate`, `disk.write_rate`, `network.down_rate`,
        /// `network.up_rate`, `temperature.celsius`, `gpu.used_percent`,
        /// `gpu.memory_used_percent`.
        pub metric: String,
        /// Mount, interface, sensor or card. Empty when there is only one.
        pub label: String,
        pub points: Vec<Point>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Point {
        pub time: i64,
        pub average: f64,
        pub peak: f64,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Usage {
        pub name: String,
        pub cpu_ms: u64,
        pub memory_average: u64,
        pub memory_peak: u64,
        pub read_bytes: u64,
        pub written_bytes: u64,
        pub down_bytes: u64,
        pub up_bytes: u64,
    }

    /// One line of the system log.
    #[derive(Default)]
    #[serde(default)]
    pub struct LogLine {
        pub time: i64,
        /// `info`, `warning` or `critical`.
        pub severity: String,
        /// The service or program that wrote it.
        pub source: String,
        pub message: String,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct ProcessDetails {
        /// Full path of the program.
        pub program: Option<String>,
        pub directory: Option<String>,
        pub command: String,
        pub threads: Option<u32>,
        /// PID and name, from the direct parent up to the first process.
        pub parents: Vec<(u32, String)>,
        pub files: Option<Vec<String>>,
        pub ports: Vec<Port>,
        pub connections: Vec<Connection>,
    }

    #[derive(Default)]
    #[serde(default)]
    pub struct Connection {
        pub protocol: String,
        pub local: String,
        pub remote: String,
        pub state: String,
    }

    /// What changed since the update before. Missing sections did not change.
    #[derive(Default)]
    #[serde(default)]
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
    #[serde(default)]
    pub struct ProcessChanges {
        pub changed: Vec<Process>,
        /// PIDs that no longer exist.
        pub gone: Vec<u32>,
    }
}

impl Update {
    /// `processes` is what is known so far, by PID.
    pub fn apply(self, to: &mut Snapshot, processes: &mut BTreeMap<u32, Process>) {
        to.time = self.time;
        to.uptime_secs = self.uptime_secs;
        if self.cpu.is_some() {
            to.cpu = self.cpu;
        }
        if self.memory.is_some() {
            to.memory = self.memory;
        }
        macro_rules! set {
            ($($field:ident)*) => {$(if let Some(value) = self.$field { to.$field = value; })*};
        }
        set!(disks networks temperatures batteries gpus services containers ports);
        if let Some(changes) = self.processes {
            for pid in changes.gone {
                processes.remove(&pid);
            }
            processes.extend(changes.changed.into_iter().map(|p| (p.pid, p)));
            to.processes = processes.values().cloned().collect();
        }
    }
}
