//! What gets recorded, and what can be asked about the past. All times are Unix milliseconds.

use crate::types::wire;
use crate::{Metric, Process, Reading, Text};

/// Everything that happened between two moments, ready to be stored.
///
/// System metrics are read more often than processes, so most samples have no process scan.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sample {
    pub start: i64,
    pub end: i64,
    pub readings: Vec<Reading>,
    pub scan: Option<Scan>,
}

/// All processes, with what each one used since the scan before.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scan {
    pub start: i64,
    pub end: i64,
    pub processes: Vec<ProcessUsage>,
    /// Network traffic by process and remote address, for processes that still run and for
    /// those that ended since the last scan.
    pub remotes: Vec<RemoteUsage>,
    /// Of processes that an earlier scan had, as far as the system says when they ended.
    pub ended: Vec<ProcessEnd>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProcessEnd {
    pub pid: u32,
    /// As in [`Process`].
    pub started: u64,
    pub time: i64,
}

/// How processes ended since the reading before.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ended {
    pub processes: Vec<ProcessEnd>,
    pub crashes: Vec<ProgramCrash>,
}

/// A program that crashed, or that the system killed because memory ran out. The same again and again in
/// a short time is one of these.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgramCrash {
    pub name: Text,
    pub service: Option<Text>,
    pub container: Option<Text>,
    /// The last one.
    pub pid: u32,
    pub time: i64,
    pub count: u64,
    /// What the program did, such as `it used memory that is not its own (SIGSEGV)`. Nothing when
    /// memory ran out.
    pub reason: Option<&'static str>,
}

wire! {
    /// What one process used during an interval. Amounts, not rates, so they can be added up.
    #[derive(Default)]
    pub struct ProcessUsage {
        pub pid: u32,
        /// Unix seconds.
        pub started: u64,
        pub parent: Option<u32>,
        #[cfg_attr(feature = "ts", ts(as = "String"))]
        pub name: Text,
        #[cfg_attr(feature = "ts", ts(as = "String"))]
        pub command: Text,
        #[cfg_attr(feature = "ts", ts(as = "String"))]
        pub user: Text,
        #[cfg_attr(feature = "ts", ts(as = "Option<String>"))]
        pub service: Option<Text>,
        #[cfg_attr(feature = "ts", ts(as = "Option<String>"))]
        pub container: Option<Text>,
        /// Milliseconds of CPU time. One busy core uses 1000 per second.
        pub cpu_ms: u64,
        /// Bytes at the end of the interval.
        pub memory: u64,
        pub read_bytes: u64,
        pub written_bytes: u64,
        pub down_bytes: u64,
        pub up_bytes: u64,
    }

    pub struct RemoteUsage {
        /// Name of the program.
        pub name: String,
        pub address: std::net::IpAddr,
        pub down_bytes: u64,
        pub up_bytes: u64,
    }

    #[derive(Copy, Eq)]
    pub struct TimeRange {
        pub from: i64,
        pub to: i64,
    }

    pub struct HistoryQuery {
        pub range: TimeRange,
        /// Upper limit for the points per series. The agent picks the best tier for it.
        pub points: u32,
        pub metrics: Vec<Metric>,
    }

    pub struct Series {
        pub metric: Metric,
        pub label: String,
        pub points: Vec<Point>,
    }

    #[derive(Copy)]
    pub struct Point {
        /// Start of the interval. Intervals without data are left out.
        pub time: i64,
        pub average: f64,
        pub peak: f64,
    }

    /// The processes at one moment in the past.
    pub struct ProcessesAt {
        pub range: TimeRange,
        /// False when only 15-minute totals are left. Then an entry is an app and has no PID.
        pub exact: bool,
        pub processes: Vec<ProcessUsage>,
    }

    #[derive(Copy, Eq)]
    pub enum GroupBy {
        App,
        User,
        Service,
        Container,
        /// Remote address. Only network amounts are filled in.
        Remote,
    }

    /// Everything one group used in a range, for questions such as "what used the network".
    #[derive(Default)]
    pub struct UsageTotal {
        pub name: String,
        pub cpu_ms: u64,
        pub memory_average: u64,
        pub memory_peak: u64,
        pub read_bytes: u64,
        pub written_bytes: u64,
        pub down_bytes: u64,
        pub up_bytes: u64,
    }

    /// What the machine does out of the ordinary: the last 10 minutes against the week before.
    pub struct Why {
        /// False when nothing was recorded in the last 10 minutes.
        pub recorded: bool,
        /// From how much history the usual comes, in milliseconds. Under an hour, nothing is
        /// compared.
        pub known: i64,
        pub unusual: Vec<Finding>,
        /// How the processor and the memory did, as far as that is not unusual.
        pub ordinary: Vec<Finding>,
    }

    /// What happened around a moment in the past: five minutes before it and five after. It
    /// holds facts that are close in time, and does not say that one caused another. Lines of
    /// the log are not part of it, see `logs`.
    pub struct WhyAt {
        pub range: TimeRange,
        /// From when on single processes are kept, or nothing without any before the end of
        /// `range`. `programs` says nothing about an earlier time. With less than a day of them
        /// before `range`, it is not known well which programs rarely run.
        pub processes_since: Option<i64>,
        /// Times in the range in which nothing was recorded, such as while the machine was off.
        pub gaps: Vec<TimeRange>,
        /// Oldest first, without ports and paired devices. When the range ends in a gap, the
        /// events of the agent that say how the gap ended are last, although they are later.
        pub events: Vec<Event>,
        /// Starts and ends of programs that rarely run, oldest first.
        pub programs: Vec<ProgramChange>,
        /// The starts and ends that are not in `programs`. Threads of the kernel do not count.
        pub left_out: LeftOut,
        /// The load in the range compared with the week before it, as in `why`.
        pub why: Why,
    }

    /// Programs that started or ended together: those of one container or service, or else
    /// processes of one program.
    pub struct ProgramChange {
        /// Of the first one. For starts and exact ends it is known to the second.
        pub time: i64,
        pub change: Change,
        /// The ones that run rarely first, then by start. At most three, or eight for a new
        /// container.
        pub names: Vec<String>,
        /// Processes, including those that are not named.
        pub count: u32,
        pub service: Option<String>,
        pub container: Option<String>,
        /// Nothing of this container ran in the week before. Only said with a day or more of
        /// single processes before the range.
        pub new_container: bool,
        /// For a start: when one like it, of the same program, service and container, ended or
        /// was last seen, at most a minute before.
        pub before: Option<i64>,
    }

    #[derive(Copy, Eq)]
    pub enum Change {
        Started,
        Ended,
        /// Seen for the last time then. It ended later, but before the next look at the processes.
        LastSeen,
        /// The machine came up, and `count` programs started with it. There are no names.
        Booted,
    }

    #[derive(Default)]
    pub struct LeftOut {
        pub starts: u32,
        pub ends: u32,
        /// Of the programs that often run, those that started most, at most five.
        pub often: Vec<Often>,
        /// Events that did not fit in `events`: the least severe, furthest from the moment.
        pub events: u32,
    }

    pub struct Often {
        pub name: String,
        pub starts: u32,
    }

    /// One reading, compared with what is usual on this machine.
    pub struct Finding {
        pub metric: Metric,
        /// Such as `The processor was 75% busy`.
        pub says: String,
        /// What it stays below for 95% of the time, such as `19%`.
        pub usual: String,
        /// The programs that use so much more than usual that they matter, at most three. They are
        /// known for a metric, not for each disk or interface, so they are on its last finding.
        /// Findings with the same programs behind them list them once.
        pub programs: Vec<Culprit>,
    }

    /// A program that is behind a finding.
    pub struct Culprit {
        pub name: String,
        /// Such as `300% of one core` or `8.5 MB/s`.
        pub now: String,
        /// Its average in the week before, in the same form.
        pub usual: String,
    }

    /// What some programs, services or containers used over time.
    pub struct UsageQuery {
        pub range: TimeRange,
        pub by: GroupBy,
        /// Each gets its own series. At most ten.
        pub names: Vec<String>,
        /// Upper limit for the points per series.
        pub points: u32,
    }

    pub struct UsageSeries {
        pub name: String,
        pub points: Vec<UsagePoint>,
    }

    /// Amounts within one interval, and memory as the average over it.
    #[derive(Copy, Default)]
    pub struct UsagePoint {
        /// Start of the interval. Intervals without records are left out.
        pub time: i64,
        /// Length of the interval that was recorded, in milliseconds.
        pub lasting: u64,
        pub cpu_ms: u64,
        pub memory: u64,
        pub read_bytes: u64,
        pub written_bytes: u64,
        pub down_bytes: u64,
        pub up_bytes: u64,
    }

    /// One process of a program, from its start to its end.
    pub struct Run {
        pub pid: u32,
        /// Unix milliseconds.
        pub started: i64,
        /// Nothing while it still runs.
        pub ended: Option<i64>,
        /// Whether it ended right then. Otherwise it was seen for the last time then, and ended later.
        #[serde(default)]
        pub exact: bool,
        pub cpu_ms: u64,
        pub memory_peak: u64,
    }

    /// Something that happened, as opposed to something that was measured.
    pub struct Event {
        pub time: i64,
        pub kind: EventKind,
        pub severity: Severity,
        /// The service, container, port, rule, device or program it is about.
        pub subject: String,
        pub message: String,
        /// For an alert: which disk, sensor, process or service. The rule is in `subject`. Missing
        /// for alerts that were recorded before this was kept. For a program that crashed or was
        /// killed: its container, or else its service, if it has one.
        pub about: Option<String>,
    }

    #[derive(Copy, Eq, Hash)]
    pub enum EventKind {
        /// The agent started, stopped, or was not running for a while.
        Agent,
        Service,
        Container,
        Port,
        AlertFiring,
        AlertResolved,
        /// A device paired, connected for the first time, or was revoked.
        Device,
        /// A device killed a process or restarted a service, or was not allowed to.
        Action,
        /// A program ended because of a mistake that it made.
        Crash,
        /// The system killed a program because memory ran out.
        OutOfMemory,
    }

    #[derive(Copy, Default, Eq, PartialOrd, Ord, Hash)]
    pub enum Severity {
        Info,
        #[default]
        Warning,
        Critical,
    }
}

impl ProcessUsage {
    /// What a process used over `seconds`, from its rates in that time.
    pub fn over(process: &Process, seconds: f64) -> Self {
        let amount = |rate: f64| (rate * seconds).round() as u64;
        Self {
            pid: process.pid,
            started: process.started,
            parent: process.parent,
            name: process.name.clone(),
            command: process.command.clone(),
            user: process.user.clone(),
            service: process.service.clone(),
            container: process.container.clone(),
            // A hundred percent is 1000 ms per second.
            cpu_ms: amount(f64::from(process.cpu) * 10.0),
            memory: process.memory,
            read_bytes: amount(process.read_rate),
            written_bytes: amount(process.write_rate),
            down_bytes: amount(process.down_rate.unwrap_or(0.0)),
            up_bytes: amount(process.up_rate.unwrap_or(0.0)),
        }
    }
}
