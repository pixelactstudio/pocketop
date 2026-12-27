//! Reads /proc/meminfo itself: sysinfo does not say how much is cache, and neither it nor Linux's
//! own "available" knows that the cache of ZFS can be given back.

use crate::Memory;

/// `None` when the system does not say how much memory there is or how much is available.
pub(crate) fn read() -> Option<Memory> {
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    let arc = std::fs::read_to_string("/proc/spl/kstat/zfs/arcstats").unwrap_or_default();
    parse(&meminfo, &arc)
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
    // ZFS gives back its cache down to `c_min` when a program needs memory.
    let arc = arc_value("size")
        .zip(arc_value("c_min"))
        .map_or(0, |(size, least)| size.saturating_sub(least));

    let total = value("MemTotal")?;
    let free = value("MemFree");
    // Shared memory is counted as file cache, but cannot be given back.
    let cache = value("Cached").map(|files| {
        let other = value("Buffers").unwrap_or(0) + value("SReclaimable").unwrap_or(0);
        (files + other).saturating_sub(value("Shmem").unwrap_or(0))
    });
    // Linux older than 3.14 does not say what is available.
    let available = value("MemAvailable").or_else(|| Some(free? + cache?))?;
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
    fn older_systems_do_not_say_what_is_available() {
        let old = MEMINFO.replace("MemAvailable:     600 kB\n", "");
        assert_eq!(parse(&old, "").unwrap().used, 450 * 1024);
    }
}
