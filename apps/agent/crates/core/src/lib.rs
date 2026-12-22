//! Collects system metrics, and defines the types that the other parts exchange.

pub mod actions;
mod battery;
#[cfg(any(target_os = "linux", test))]
mod cgroup;
mod collector;
mod containers;
mod details;
mod disks;
mod gpu;
mod history;
mod logs;
mod metric;
mod ports;
mod processes;
#[cfg(target_os = "linux")]
mod procfs;
pub mod protocol;
mod services;
mod types;

pub use battery::{Battery, BatteryState};
pub use collector::Collector;
pub use details::{Connection, ProcessDetails, process_details};
pub use gpu::Gpu;
pub use history::*;
pub use logs::{LogLine, LogQuery, logs};
pub use metric::{Metric, Reading};
pub use types::*;

pub fn host_name() -> String {
    sysinfo::System::host_name().unwrap_or_else(|_| "this machine".into())
}

/// Writes a line to the log. A log that is full or gone is no reason to end, which is what
/// `eprintln!` would do.
pub fn log(text: &str) {
    let _ = std::io::Write::write_all(&mut std::io::stderr(), format!("{text}\n").as_bytes());
}

/// Unix milliseconds.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64)
}
