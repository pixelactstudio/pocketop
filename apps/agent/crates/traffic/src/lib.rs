//! Network use per process.
//!
//! The numbers are the payload that a process sent or received over TCP and UDP (so also QUIC),
//! without the headers of the packets and without retransmissions. The total of a network
//! interface is therefore a few percent higher.
//!
//! Not seen: other protocols (ping, multipath TCP), and packets that the kernel makes itself, such
//! as the outside of a VPN tunnel. Files that the kernel sends or fetches (NFS) count for its own
//! threads.

use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;

#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod system;

#[cfg(windows)]
#[path = "windows.rs"]
mod system;
/// Whoever turns this source of events on needs `TRACELOG_GUID_ENABLE` in its access list.
#[cfg(windows)]
pub use system::PROVIDER;
#[cfg(any(windows, test))]
mod windows_events;

#[cfg(not(any(target_os = "linux", windows)))]
mod system {
    pub struct Meter;

    impl Meter {
        pub fn start() -> Result<Self, String> {
            Err("Network use per process is not available on this system.".into())
        }

        pub fn read(&mut self, _: &mut super::Totals) {}
    }
}

/// How many addresses are kept apart between two readings.
const ADDRESSES: usize = 4096;

/// What one process exchanged with one address since the last reading. Loopback is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Traffic {
    pub pid: u32,
    /// Nothing for what did not fit into the table of addresses, and where the kernel does not
    /// tell the address.
    pub remote: Option<IpAddr>,
    /// Bytes.
    pub down: u64,
    pub up: u64,
}

/// Why it cannot be measured, in words for the person who runs it.
#[derive(Debug, Clone)]
pub struct Unavailable(pub String);

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Counts from the moment it starts until it is dropped.
pub struct Meter(system::Meter);

impl Meter {
    /// Takes up to a few seconds. On Linux it needs CAP_BPF and CAP_PERFMON, on Windows the rights
    /// of an administrator, or what the installer gives to the service.
    pub fn start() -> Result<Self, Unavailable> {
        system::Meter::start().map(Self).map_err(Unavailable)
    }

    /// Everything since the last reading, one entry per process and address. Waits some
    /// milliseconds for the kernel.
    pub fn read(&mut self) -> Vec<Traffic> {
        let mut totals = Totals::default();
        self.0.read(&mut totals);
        totals.take()
    }
}

/// Adds up counts by process and address.
#[derive(Default)]
struct Totals(HashMap<(u32, Option<IpAddr>), (u64, u64)>);

impl Totals {
    /// The unspecified address stands for an unknown one.
    #[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
    fn add(&mut self, pid: u32, address: IpAddr, down: u64, up: u64) {
        let address = address.to_canonical();
        if address.is_loopback() || (down == 0 && up == 0) {
            return;
        }
        let mut key = (pid, (!address.is_unspecified()).then_some(address));
        if self.0.len() >= ADDRESSES && !self.0.contains_key(&key) {
            key.1 = None;
        }
        let total = self.0.entry(key).or_default();
        total.0 += down;
        total.1 += up;
    }

    fn take(&mut self) -> Vec<Traffic> {
        std::mem::take(&mut self.0)
            .into_iter()
            .map(|((pid, remote), (down, up))| Traffic {
                pid,
                remote,
                down,
                up,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn adds_up_by_process_and_address() {
        let mut totals = Totals::default();
        totals.add(1, ip("192.0.2.1"), 10, 1);
        totals.add(1, ip("::ffff:192.0.2.1"), 20, 2);
        totals.add(1, ip("2001:db8::1"), 5, 0);
        totals.add(1, ip("::"), 3, 0);
        totals.add(1, ip("0.0.0.0"), 4, 0);
        totals.add(2, ip("192.0.2.1"), 0, 7);
        for loopback in ["127.0.0.1", "127.9.9.9", "::1", "::ffff:127.0.0.1"] {
            totals.add(1, ip(loopback), 100, 100);
        }
        let mut found = totals.take();
        found.sort_by_key(|t| (t.pid, t.remote));
        let traffic = |pid, remote: Option<&str>, down, up| Traffic {
            pid,
            remote: remote.map(ip),
            down,
            up,
        };
        assert_eq!(
            found,
            [
                traffic(1, None, 7, 0),
                traffic(1, Some("192.0.2.1"), 30, 3),
                traffic(1, Some("2001:db8::1"), 5, 0),
                traffic(2, Some("192.0.2.1"), 0, 7),
            ]
        );
        assert!(totals.take().is_empty());
    }

    #[test]
    fn a_full_table_still_counts_for_the_process() {
        let mut totals = Totals::default();
        let addresses = ADDRESSES as u32 + 100;
        for i in 0..addresses {
            totals.add(1, Ipv4Addr::from(0x0a00_0000 + i).into(), 1, 2);
        }
        totals.add(1, ip("10.0.0.0"), 1, 0);
        let found = totals.take();
        assert_eq!(found.len(), ADDRESSES + 1);
        assert_eq!(
            found.iter().map(|t| t.down).sum::<u64>(),
            u64::from(addresses) + 1
        );
        let rest = found.iter().find(|t| t.remote.is_none()).unwrap();
        assert_eq!((rest.down, rest.up), (100, 200));
    }
}
