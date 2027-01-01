//! Collects system metrics, and defines the types that the other parts exchange.

pub mod actions;
mod aside;
mod battery;
#[cfg(any(target_os = "linux", test))]
mod cgroup;
mod collector;
mod containers;
#[cfg(windows)]
#[path = "counter_windows.rs"]
mod counter;
#[cfg(target_os = "linux")]
mod cpu;
#[cfg(windows)]
#[path = "cpu_windows.rs"]
mod cpu;
#[cfg(unix)]
mod crash_reasons;
#[cfg(any(windows, test))]
#[path = "crashes_windows.rs"]
mod crashes;
#[cfg(all(unix, any(target_os = "macos", test)))]
#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "only its parts are tested")
)]
mod crashes_macos;
mod details;
mod disks;
mod gpu;
mod health;
mod history;
#[cfg(target_os = "linux")]
mod interfaces;
#[cfg(target_os = "linux")]
mod kept;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code, reason = "only its parts are tested"))]
mod libre_hardware;
mod logs;
#[cfg(target_os = "linux")]
mod memory;
mod metric;
mod names;
#[cfg(target_os = "linux")]
mod netlink;
mod number;
mod ports;
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "only its parts are tested")
)]
mod ports_macos;
#[cfg(target_os = "linux")]
mod power;
mod processes;
#[cfg(target_os = "linux")]
mod procfs;
pub mod protocol;
#[cfg(target_os = "linux")]
mod sensors;
#[cfg(windows)]
#[path = "sensors_windows.rs"]
mod sensors;
mod services;
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "only its parts are tested")
)]
mod services_macos;
#[cfg(windows)]
mod swap;
#[cfg(target_os = "linux")]
mod systemd;
mod text;
mod types;

pub use battery::{Battery, BatteryState};
pub use collector::Collector;
pub use details::{Connection, ProcessDetails, process_details, process_details_as};
pub use gpu::{Gpu, GpuProgram};
pub use history::*;
pub use logs::{LogLine, LogQuery, Reader, log_activity, log_limit, logs};
pub use metric::{Metric, Reading};
pub use names::host_name_of;
pub use number::ByNumber;
pub use text::Text;
pub use types::*;

pub fn host_name() -> String {
    sysinfo::System::host_name().unwrap_or_else(|_| "this machine".into())
}

/// Changes with every start of the machine, also when the clock is wrong. Nothing when the system
/// does not tell, and on macOS.
pub fn boot_id() -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{
            HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
        };
        use windows::core::w;

        let mut count = 0_u32;
        let mut size = size_of_val(&count) as u32;
        // SAFETY: the number is valid for the whole call and has this size.
        let result = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(
                    r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management\PrefetchParameters"
                ),
                w!("BootId"),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut count).cast()),
                Some(&mut size),
            )
        };
        result.is_ok().then(|| count.to_string())
    }
    #[cfg(not(windows))]
    {
        let id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
        Some(id.trim().to_owned()).filter(|id| !id.is_empty())
    }
}

/// Version of the kernel, or of Windows, such as `25H2`.
pub fn kernel() -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
        use windows::core::w;

        let mut text = [0_u16; 64];
        let mut size = size_of_val(&text) as u32;
        // SAFETY: the buffer is valid for the whole call and has this size.
        let result = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
                w!("DisplayVersion"),
                RRF_RT_REG_SZ,
                None,
                Some(text.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        let end = text.iter().position(|letter| *letter == 0)?;
        result
            .is_ok()
            .then(|| String::from_utf16_lossy(&text[..end]))
    }
    #[cfg(not(windows))]
    sysinfo::System::kernel_version().ok()
}

/// Milliseconds of CPU time that this process has used, and its bytes in memory. Nothing where only
/// sysinfo can tell.
pub fn own_usage() -> Option<(u64, u64)> {
    #[cfg(target_os = "linux")]
    return procfs::own_usage();
    #[cfg(not(target_os = "linux"))]
    None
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
