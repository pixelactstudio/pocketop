//! Collects system metrics, and defines the types that the other parts exchange.

pub mod actions;
mod aside;
mod battery;
#[cfg(any(target_os = "linux", test))]
mod cgroup;
mod collector;
mod containers;
#[cfg(target_os = "linux")]
mod cpu;
#[cfg(windows)]
#[path = "cpu_windows.rs"]
mod cpu;
mod details;
mod disks;
mod gpu;
mod history;
#[cfg(target_os = "linux")]
mod interfaces;
#[cfg(target_os = "linux")]
mod kept;
mod logs;
#[cfg(target_os = "linux")]
mod memory;
mod metric;
mod names;
#[cfg(target_os = "linux")]
mod netlink;
mod number;
mod ports;
#[cfg(target_os = "linux")]
mod power;
mod processes;
#[cfg(target_os = "linux")]
mod procfs;
pub mod protocol;
#[cfg(target_os = "linux")]
mod sensors;
mod services;
#[cfg(windows)]
mod swap;
#[cfg(target_os = "linux")]
mod systemd;
mod types;

pub use battery::{Battery, BatteryState};
pub use collector::Collector;
pub use details::{Connection, ProcessDetails, process_details, process_details_as};
pub use gpu::{Gpu, GpuProgram};
pub use history::*;
pub use logs::{LogLine, LogQuery, Reader, log_activity, logs};
pub use metric::{Metric, Reading};
pub use names::host_name_of;
pub use number::ByNumber;
pub use types::*;

pub fn host_name() -> String {
    sysinfo::System::host_name().unwrap_or_else(|_| "this machine".into())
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

/// Without this, glibc keeps the memory of the largest answer that a client ever got. Measured
/// after some queries: 19 MB, and 4 MB with it. It has to come before the first thread.
pub fn keep_heap_small() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: only changes options of the allocator.
    unsafe {
        // Large blocks go back to the system at once. A fixed value stops glibc from raising it.
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 << 10);
        libc::mallopt(libc::M_ARENA_MAX, 1);
    }
}

/// Gives free parts of the heap back to the system, which the allocator keeps otherwise.
pub fn give_back_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: only touches memory that nobody uses.
    unsafe {
        libc::malloc_trim(0);
    }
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
