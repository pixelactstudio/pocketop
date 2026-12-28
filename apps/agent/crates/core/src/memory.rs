//! Reads /proc/meminfo itself: sysinfo does not say how much is cache, and neither it nor Linux's
//! own "available" knows that the cache of ZFS can be given back.

use std::sync::OnceLock;

use crate::Memory;
use crate::kept::{Kept, Missing};

pub(crate) struct Source {
    meminfo: Kept,
    /// The cache of ZFS.
    arc: Kept,
    arc_buffer: Vec<u8>,
    arc_missing: Missing,
}

impl Default for Source {
    fn default() -> Self {
        Self {
            meminfo: Kept::new("/proc/meminfo"),
            arc: Kept::new("/proc/spl/kstat/zfs/arcstats"),
            arc_buffer: Vec::new(),
            arc_missing: Missing::default(),
        }
    }
}

impl Source {
    /// `None` when the system does not say how much memory there is or how much is available.
    pub(crate) fn read(&mut self, buffer: &mut Vec<u8>) -> Option<Memory> {
        // Once, because a container does not move to another system while it runs.
        static REPLACED: OnceLock<bool> = OnceLock::new();
        let replaced = *REPLACED.get_or_init(|| {
            let mounts = std::fs::read("/proc/self/mountinfo").unwrap_or_default();
            meminfo_is_replaced(&String::from_utf8_lossy(&mounts))
        });
        let arc = match replaced || self.arc_missing.is_recent() {
            true => None,
            false => self.arc.read(&mut self.arc_buffer),
        };
        self.arc_missing.set(arc.is_none());
        parse(self.meminfo.read(buffer)?, arc.unwrap_or_default())
    }
}

/// lxcfs gives a container a meminfo of its own, while the numbers of ZFS stay those of the host.
fn meminfo_is_replaced(mountinfo: &str) -> bool {
    // The fifth field is where something is mounted.
    let mut places = mountinfo.lines().map(|line| line.split(' ').nth(4));
    places.any(|place| place == Some("/proc/meminfo"))
}

fn parse(meminfo: &str, arcstats: &str) -> Option<Memory> {
    // "MemTotal:       32768000 kB", which means KiB.
    let value = |name: &str| {
        meminfo.lines().find_map(|line| {
            let rest = line.strip_prefix(name)?.strip_prefix(':')?;
            let kib: u64 = rest.split_whitespace().next()?.parse().ok()?;
            Some(kib * 1024)
        })
    };
    // Lines of name, type and value.
    let arc_value = |name: &str| {
        arcstats.lines().find_map(|line| {
            let mut fields = line.split_whitespace();
            (fields.next()? == name).then(|| fields.nth(1)?.parse::<u64>().ok())?
        })
    };
    let total = value("MemTotal")?;
    let free = value("MemFree");
    // Shared memory is counted as file cache, but cannot be given back.
    let cache = value("Cached").map(|files| {
        let other = value("Buffers").unwrap_or(0) + value("SReclaimable").unwrap_or(0);
        (files + other).saturating_sub(value("Shmem").unwrap_or(0))
    });
    // Linux older than 3.14 does not say what is available.
    let available = value("MemAvailable").or_else(|| Some(free? + cache?))?;
    // ZFS gives back its cache down to `c_min` when a program needs memory. A cache larger than
    // what is used cannot be that of this machine.
    let arc = arc_value("size")
        .zip(arc_value("c_min"))
        .filter(|(size, _)| *size <= total.saturating_sub(available))
        .map_or(0, |(size, least)| size.saturating_sub(least));
    let swap_total = value("SwapTotal").unwrap_or(0);
    Some(Memory {
        total,
        used: total.saturating_sub(available + arc),
        swap_total,
        swap_used: swap_total.saturating_sub(value("SwapFree").unwrap_or(0)),
        cache: cache.map(|cache| cache + arc),
        free,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEMINFO: &str = "MemTotal:        1000 kB\nMemFree:          100 kB\n\
        MemAvailable:     600 kB\nBuffers:           10 kB\nCached:           450 kB\n\
        SwapCached:         5 kB\nShmem:             40 kB\nSReclaimable:      30 kB\n\
        SwapTotal:        200 kB\nSwapFree:         150 kB\n";

    #[test]
    fn says_what_is_used_cached_and_free() {
        let memory = parse(MEMINFO, "").unwrap();
        assert_eq!(memory.total, 1000 * 1024);
        assert_eq!(memory.used, 400 * 1024, "total without available");
        assert_eq!(memory.cache, Some(450 * 1024), "without shared memory");
        assert_eq!(memory.free, Some(100 * 1024));
        assert_eq!(memory.swap_used, 50 * 1024);
        assert_eq!(parse("", ""), None);
    }

    #[test]
    fn the_cache_of_zfs_above_its_minimum_is_not_used() {
        let arc = "name type data\nc_min 4 51200\nc_max 4 999999\nsize 4 153600\n";
        let memory = parse(MEMINFO, arc).unwrap();
        assert_eq!(memory.used, 300 * 1024);
        assert_eq!(memory.cache, Some(550 * 1024));
    }

    #[test]
    fn the_cache_of_zfs_of_a_host_is_left_out() {
        let lxc = "1 0 8:1 / / rw - ext4 /dev/sda1 rw\n\
            2 1 0:50 /proc/meminfo /proc/meminfo rw,relatime - fuse.lxcfs lxcfs rw\n";
        assert!(meminfo_is_replaced(lxc));
        assert!(!meminfo_is_replaced("1 0 8:1 / / rw - ext4 /dev/sda1 rw\n"));
        // And where that is not seen: more cache than what is used.
        let arc = "name type data\nc_min 4 51200\nsize 4 512000\n";
        let memory = parse(MEMINFO, arc).unwrap();
        assert_eq!(memory.used, 400 * 1024);
        assert_eq!(memory.cache, Some(450 * 1024));
    }

    #[test]
    fn older_systems_do_not_say_what_is_available() {
        let old = MEMINFO.replace("MemAvailable:     600 kB\n", "");
        assert_eq!(parse(&old, "").unwrap().used, 450 * 1024);
    }
}
