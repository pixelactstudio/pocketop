//! Collects system metrics. Drawing, storage and networking live in other crates.

mod battery;
mod collector;
mod gpu;

pub use battery::{Battery, BatteryState};
pub use collector::Collector;
pub use gpu::Gpu;

/// Which metrics to collect. Everything is off by default, so a caller pays only for what it asks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Needs {
    pub cpu: bool,
    pub memory: bool,
    pub disks: bool,
    pub networks: bool,
    pub temperatures: bool,
    pub batteries: bool,
    pub gpus: bool,
    pub processes: bool,
}

/// One reading of the machine. Metrics that were not in [`Needs`] stay empty.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub uptime_secs: u64,
    pub cpu: Option<Cpu>,
    pub memory: Option<Memory>,
    pub disks: Vec<Disk>,
    pub networks: Vec<Network>,
    pub temperatures: Vec<Temperature>,
    pub batteries: Vec<Battery>,
    pub gpus: Vec<Gpu>,
    pub processes: Vec<Process>,
}

#[derive(Debug, Clone, Default)]
pub struct Cpu {
    pub model: String,
    /// Percent of the whole machine, 0 to 100.
    pub usage: f32,
    /// Percent per logical core, 0 to 100.
    pub cores: Vec<f32>,
    /// 1, 5 and 15 minute load averages. Windows has none.
    pub load: Option<[f64; 3]>,
}

/// Bytes.
#[derive(Debug, Clone, Default)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub swap_total: u64,
    pub swap_used: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Disk {
    pub mount: String,
    pub total: u64,
    pub used: u64,
    /// Bytes per second.
    pub read_rate: f64,
    pub write_rate: f64,
}

#[derive(Debug, Clone, Default)]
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

#[derive(Debug, Clone, Default)]
pub struct Temperature {
    pub label: String,
    pub celsius: f32,
    pub critical: Option<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct Process {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    /// Program and arguments, or the name when the system does not share them.
    pub command: String,
    pub user: String,
    /// Percent of one core, so a busy multi-threaded process passes 100.
    pub cpu: f32,
    pub memory: u64,
    /// Bytes per second.
    pub read_rate: f64,
    pub write_rate: f64,
    /// Seconds since the Unix epoch.
    pub started: u64,
    pub running_secs: u64,
}

pub fn host_name() -> String {
    sysinfo::System::host_name().unwrap_or_else(|_| "this machine".into())
}
