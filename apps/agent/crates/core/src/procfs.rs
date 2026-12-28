//! Reads /proc directly. sysinfo opens four files per process on every reading, and most
//! processes have not even run since the last one.

use std::fs::File;
use std::io::{self, Read};

use crate::kept::{entries, names};

/// Linux reports times to programs in hundredths of a second, whatever the kernel uses itself.
const TICKS_PER_SECOND: u64 = 100;

pub(crate) struct Stat {
    pub name: String,
    pub parent: u32,
    /// Part of the kernel, not a program.
    pub kernel: bool,
    /// Nanoseconds of CPU time of children that have ended, and of theirs. In hundredths of a
    /// second, because the kernel shows no more.
    pub children_time: u64,
    pub threads: u32,
    /// Seconds after boot.
    pub started: u64,
    /// Pages in memory, as far as every processor has reported them. It changes when the exact number
    /// does, which costs more.
    pub pages: u64,
}

/// Fills `buffer` with one read, which is all it takes for the small files in /proc.
pub(crate) fn read<'a>(path: &str, buffer: &'a mut [u8]) -> io::Result<&'a [u8]> {
    let length = File::open(path)?.read(buffer)?;
    Ok(&buffer[..length])
}

/// The list of processes, from a folder that stays open.
#[derive(Default)]
pub(crate) struct Pids {
    folder: Option<File>,
    buffer: Vec<u8>,
}

impl Pids {
    /// In ascending order.
    pub(crate) fn read(&mut self) -> Vec<u32> {
        if self.folder.is_none() {
            self.folder = File::open("/proc").ok();
        }
        let folder = self.folder.as_ref();
        let length = folder.and_then(|folder| entries(folder, &mut self.buffer).ok());
        let names = names(&self.buffer[..length.unwrap_or(0)]);
        let mut pids: Vec<u32> = names
            .filter_map(|name| str::from_utf8(name).ok()?.parse().ok())
            .collect();
        pids.sort_unstable();
        pids
    }
}

pub(crate) fn stat(pid: u32, buffer: &mut [u8]) -> Option<Stat> {
    parse_stat(read(&format!("/proc/{pid}/stat"), buffer).ok()?)
}

fn parse_stat(text: &[u8]) -> Option<Stat> {
    const KERNEL_THREAD: u32 = 0x0020_0000;

    // A name can hold spaces and brackets itself.
    let open = text.iter().position(|byte| *byte == b'(')?;
    let close = text.iter().rposition(|byte| *byte == b')')?;
    let name = String::from_utf8_lossy(text.get(open + 1..close)?).into_owned();
    let rest = str::from_utf8(text.get(close + 2..)?).ok()?;
    let mut fields = rest.split_ascii_whitespace();
    // `nth` counts on from the field before.
    let parent = fields.nth(1)?.parse().ok()?;
    let flags: u32 = fields.nth(4)?.parse().ok()?;
    let children = [
        fields.nth(6)?.parse::<u64>().ok()?,
        fields.next()?.parse().ok()?,
    ];
    let threads = fields.nth(2)?.parse().ok()?;
    let started: u64 = fields.nth(1)?.parse().ok()?;
    let pages = fields.nth(1)?.parse().ok()?;
    Some(Stat {
        name,
        parent,
        kernel: flags & KERNEL_THREAD != 0,
        children_time: children.iter().sum::<u64>() * (1_000_000_000 / TICKS_PER_SECOND),
        threads,
        started: started / TICKS_PER_SECOND,
        pages,
    })
}

/// Nanoseconds of CPU time that a process has used. One system call, no file, and allowed for
/// processes of every user.
pub(crate) fn cpu_time(pid: u32) -> Option<u64> {
    // This is what `clock_getcpuclockid` returns, which would ask the kernel a second time.
    const SCHEDULER_CLOCK: libc::clockid_t = 2;
    clock((!libc::pid_t::try_from(pid).ok()? << 3) | SCHEDULER_CLOCK)
}

/// Milliseconds of CPU time of this process, and its bytes in memory.
pub(crate) fn own_usage() -> Option<(u64, u64)> {
    let time = clock(libc::CLOCK_PROCESS_CPUTIME_ID)?;
    let pages = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = pages.split(' ').nth(1)?.parse().ok()?;
    // SAFETY: only asks for a number.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
    Some((time / 1_000_000, pages * page))
}

/// Unix seconds of the start of the system, by the clock as it is set now.
pub(crate) fn boot_time() -> u64 {
    let uptime = clock(libc::CLOCK_BOOTTIME).unwrap_or(0);
    let now = clock(libc::CLOCK_REALTIME).unwrap_or(0);
    now.saturating_sub(uptime) / 1_000_000_000
}

fn clock(id: libc::clockid_t) -> Option<u64> {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the pointer is valid for the whole call.
    let result = unsafe { libc::clock_gettime(id, &mut time) };
    (result == 0).then(|| time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stat_with_a_hostile_name() {
        let text =
            b"4242 (a) S 1 (b\xff) S 17 4242 4242 0 -1 4194560 2391 0 5 0 41 12 250 31 20 0 9 \
            0 123456 1234567 890 18446744073709551615 1 1 0 0 0 0 0 0 0 0 0 0 17 3 0 0 0 0 0";
        let stat = parse_stat(text).unwrap();
        assert_eq!(stat.name, "a) S 1 (b\u{fffd}");
        assert_eq!(stat.parent, 17);
        assert_eq!(stat.children_time, 2_810_000_000);
        assert_eq!(stat.threads, 9);
        assert_eq!(stat.started, 1234);
        assert!(!stat.kernel);

        let kernel = b"2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 5 0 0 20 0 1 0 0 0 0";
        assert!(parse_stat(kernel).unwrap().kernel);
        assert!(parse_stat(b"").is_none());
        assert!(parse_stat(b"1 (x)").is_none());
        assert!(parse_stat(b"1 )x( S").is_none());
    }

    #[test]
    fn lists_every_process() {
        let mut pids = Pids::default();
        for _ in 0..2 {
            let found = pids.read();
            assert!(found.is_sorted());
            assert!(found.contains(&1) && found.contains(&std::process::id()));
        }
    }

    #[test]
    fn cpu_time_matches_the_kernel_files() {
        let me = std::process::id();
        let until = std::time::Instant::now() + std::time::Duration::from_millis(100);
        while std::time::Instant::now() < until {
            std::hint::black_box(0);
        }
        let before = cpu_time(me).unwrap();
        let text = std::fs::read_to_string("/proc/self/stat").unwrap();
        let after = cpu_time(me).unwrap();
        let mut fields = text.rsplit(") ").next().unwrap().split(' ').skip(11);
        let ticks: u64 = (0..2)
            .map(|_| fields.next().unwrap().parse::<u64>().unwrap())
            .sum();
        // The file rounds down to hundredths, for time in the program and in the kernel.
        let file = ticks * 10_000_000;
        assert!(file <= after + 10_000_000 && file + 40_000_000 >= before);
        assert_eq!(cpu_time(u32::MAX), None);
    }
}
