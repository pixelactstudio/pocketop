//! What the machine looks like at one moment. These types are also sent to clients.

use crate::{Battery, Gpu, Text};

/// Types that travel between the agent and its clients, and end up in TypeScript.
macro_rules! wire {
    ($($item:item)*) => {$(
        #[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
        #[serde(rename_all = "camelCase")]
        $item
    )*};
}
pub(crate) use wire;

wire! {
    /// Which metrics to collect. Everything is off by default, so a caller pays only for what it
    /// asks.
    #[derive(Copy, Default, Eq)]
    #[serde(default)]
    pub struct Needs {
        pub cpu: bool,
        pub memory: bool,
        pub disks: bool,
        pub networks: bool,
        pub temperatures: bool,
        pub batteries: bool,
        pub gpus: bool,
        pub processes: bool,
        pub services: bool,
        pub containers: bool,
        pub ports: bool,
        pub fans: bool,
        /// Only the programs that use the most, for a screen that does not list all processes.
        pub busiest: bool,
    }

    /// One reading of the machine. Metrics that were not in [`Needs`] stay empty.
    #[derive(Default)]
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
        pub fans: Vec<Fan>,
        pub busiest: Option<Busiest>,
    }

    /// The programs that use the most of anything, each one once.
    #[derive(Default)]
    pub struct Busiest {
        /// All processes of the machine.
        pub processes: u32,
        pub programs: Vec<Program>,
    }

    /// All processes with the same name, user, service and container, added up.
    #[derive(Default)]
    pub struct Program {
        pub name: String,
        pub user: String,
        pub service: Option<String>,
        pub container: Option<String>,
        pub processes: u32,
        /// Percent of one core.
        pub cpu: f32,
        pub memory: u64,
        /// Bytes per second.
        pub read_rate: f64,
        pub write_rate: f64,
        pub down_rate: Option<f64>,
        pub up_rate: Option<f64>,
    }

    #[derive(Default)]
    pub struct Fan {
        pub label: String,
        /// Turns per minute.
        pub rpm: u32,
    }

    #[derive(Default)]
    pub struct Cpu {
        pub model: String,
        /// Percent of the whole machine, 0 to 100.
        pub usage: f32,
        /// Percent per logical core, 0 to 100.
        pub cores: Vec<f32>,
        /// 1, 5 and 15 minute load averages. Windows has none.
        pub load: Option<[f64; 3]>,
        /// What the processor draws, where it says so.
        pub watts: Option<f32>,
        /// Mean of the cores that are switched on. Only on Linux, and only read for a screen.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub clock_mhz: Option<u32>,
        /// Percent of the time in which the cores had nothing to do but wait for a disk. Only
        /// on Linux.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub io_wait: Option<f32>,
        /// Percent of the time that the host of a virtual machine took away. Only on Linux.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub steal: Option<f32>,
    }

    /// Bytes.
    #[derive(Default)]
    pub struct Memory {
        pub total: u64,
        /// The total without what is available to programs.
        pub used: u64,
        pub swap_total: u64,
        pub swap_used: u64,
        /// Files kept in memory and the like, which the system gives back when a program needs
        /// the room.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub cache: Option<u64>,
        /// What holds nothing at all.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub free: Option<u64>,
    }

    #[derive(Default)]
    pub struct Disk {
        pub mount: String,
        pub total: u64,
        pub used: u64,
        /// Bytes per second.
        pub read_rate: f64,
        pub write_rate: f64,
        /// Percent of the time in which the disk had something to do. Only on Linux.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub busy: Option<f32>,
        /// Percent used of the files that the file system can hold. Only on Linux, and not
        /// where there is no fixed number.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub inodes_used_percent: Option<f32>,
        /// What the drives below say about themselves. Missing when it is not known, which does not
        /// mean that they are well.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub health: Option<DiskHealth>,
    }

    /// The health of the drives that a disk is on (SMART).
    #[derive(Default)]
    pub struct DiskHealth {
        /// What the system calls the drives that the values are about, such as `nvme0n1`: those that
        /// fail, or all when none does.
        pub drives: Vec<String>,
        /// A drive says that it is failing, or about to.
        pub failing: bool,
        /// Percent of the life of an SSD that is used, as its maker counts it. It can pass 100. The
        /// highest one of several drives.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub wear_percent: Option<u8>,
        /// Hours in use. The most of several drives.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub hours: Option<u64>,
        /// How often an NVMe drive could not read data that it had stored.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub media_errors: Option<u64>,
        /// Sectors of a SATA drive that are broken or could not be read.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub bad_sectors: Option<u64>,
    }

    #[derive(Default)]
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
        /// IP addresses, IPv4 first, without the link-local ones of IPv6.
        #[serde(default)]
        #[cfg_attr(feature = "ts", ts(as = "Option<Vec<String>>", optional = nullable))]
        pub addresses: Vec<String>,
    }

    #[derive(Default)]
    pub struct Temperature {
        pub label: String,
        pub celsius: f32,
        pub critical: Option<f32>,
    }

    #[derive(Default)]
    pub struct Process {
        pub pid: u32,
        pub parent: Option<u32>,
        #[cfg_attr(feature = "ts", ts(as = "String"))]
        pub name: Text,
        /// Program and arguments, or the name when the system does not share them.
        #[cfg_attr(feature = "ts", ts(as = "String"))]
        pub command: Text,
        #[cfg_attr(feature = "ts", ts(as = "String"))]
        pub user: Text,
        /// The service it belongs to: a systemd unit or a Windows service.
        #[cfg_attr(feature = "ts", ts(as = "Option<String>"))]
        pub service: Option<Text>,
        /// Name of its container, or the short ID when the name is not known.
        #[cfg_attr(feature = "ts", ts(as = "Option<String>"))]
        pub container: Option<Text>,
        /// Percent of one core, so a busy multi-threaded process passes 100.
        pub cpu: f32,
        pub memory: u64,
        /// Bytes per second.
        pub read_rate: f64,
        pub write_rate: f64,
        /// Bytes per second over the network. Nothing when it is not measured.
        pub down_rate: Option<f64>,
        pub up_rate: Option<f64>,
        /// Unix seconds.
        pub started: u64,
    }

    #[derive(Default)]
    pub struct Service {
        /// What the system calls it, such as `nginx.service` or `Spooler`.
        pub name: String,
        pub description: String,
        pub state: ServiceState,
        pub pid: Option<u32>,
        /// Whether it starts with the system.
        pub enabled: Option<bool>,
        pub memory: Option<u64>,
        pub restarts: Option<u32>,
        /// Unix milliseconds of the last state change.
        pub since: Option<i64>,
    }

    #[derive(Copy, Default, Eq)]
    pub enum ServiceState {
        Running,
        /// Finished its work, or was stopped on purpose.
        #[default]
        Stopped,
        Failed,
        /// Starting, stopping or reloading.
        Changing,
    }

    #[derive(Default)]
    pub struct Container {
        /// Short ID.
        pub id: String,
        pub name: String,
        pub image: String,
        pub running: bool,
        /// As the engine says it, such as `Up 3 hours (healthy)`.
        pub status: String,
        /// Percent of one core.
        pub cpu: Option<f32>,
        pub memory: Option<u64>,
    }

    /// A port that something listens on.
    #[derive(Eq)]
    pub struct Port {
        pub protocol: PortProtocol,
        pub address: String,
        pub port: u16,
        /// Unknown when it belongs to another user and this one may not look.
        pub pid: Option<u32>,
        pub process: Option<String>,
    }

    #[derive(Copy, Eq)]
    pub enum PortProtocol {
        Tcp,
        Udp,
    }
}
