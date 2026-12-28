//! Network interfaces and what went through them, asked from the kernel in one go. sysinfo opens
//! ten files for each interface, and for most of them the driver asks the card again.

use std::collections::HashMap;
use std::ffi::CStr;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::collector::{addresses, is_physical};
use crate::kept::Kept;
use crate::netlink::{Socket, attributes, number};
use crate::{ByNumber, Network};

/// Bytes received and sent.
type Bytes = (u64, u64);

pub(crate) struct Interfaces {
    /// Answers questions.
    questions: Option<Socket>,
    /// Says when an interface or an address comes, goes or changes.
    changes: Option<Socket>,
    known: Vec<Interface>,
    /// For systems that do not answer, such as some that only look like Linux.
    table: Kept,
}

struct Interface {
    index: u32,
    name: String,
    is_physical: bool,
    addresses: Vec<String>,
}

impl Default for Interfaces {
    fn default() -> Self {
        /// Interfaces, and addresses of IPv4 and IPv6.
        const GROUPS: u32 = 0x1 | 0x10 | 0x100;

        Self {
            questions: Socket::open(libc::NETLINK_ROUTE, 0).ok(),
            changes: Socket::open(libc::NETLINK_ROUTE, GROUPS).ok(),
            known: Vec::new(),
            table: Kept::new("/proc/net/dev"),
        }
    }
}

impl Interfaces {
    /// All of them, without rates. Nothing when the system does not say.
    pub(crate) fn read(&mut self, buffer: &mut Vec<u8>) -> Option<Vec<Network>> {
        // Without anybody who says it, they can always have changed.
        let has_news = self.changes.as_ref().is_none_or(|changes| {
            changes.has_news(buffer, |kind, body| !is_known(&self.known, kind, body))
        });
        if has_news || self.known.is_empty() {
            // Without an answer, the next reading asks again.
            self.known = list(&self.known).unwrap_or_default();
        }
        let mut bytes = self.bytes(buffer)?;
        // One that came a moment ago, before the kernel has told it.
        if self.known.len() != bytes.len() {
            self.known = list(&self.known).unwrap_or_default();
            bytes = self.bytes(buffer)?;
        }
        let networks = self.known.iter().filter_map(|interface| {
            let (down_total, up_total) = *bytes.get(&interface.index)?;
            Some(Network {
                name: interface.name.clone(),
                physical: interface.is_physical,
                addresses: interface.addresses.clone(),
                down_total,
                up_total,
                down_rate: 0.0,
                up_rate: 0.0,
            })
        });
        Some(networks.collect())
    }

    /// By the index of the interface.
    fn bytes(&mut self, buffer: &mut Vec<u8>) -> Option<ByNumber<u32, Bytes>> {
        if let Some(questions) = &self.questions {
            // The list can change while the kernel writes it.
            for _ in 0..3 {
                match ask(questions, buffer) {
                    Ok(Some(bytes)) => return Some(bytes),
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
            self.questions = None;
        }
        let table = parse_table(self.table.read_parts(buffer)?);
        let known = self.known.iter();
        let bytes = known.filter_map(|one| Some((one.index, *table.get(&*one.name)?)));
        Some(bytes.collect())
    }
}

/// The size of `struct if_stats_msg`.
const ASKED: usize = 12;

/// Asks for the counters of all interfaces. Nothing when the list changed meanwhile.
fn ask(socket: &Socket, buffer: &mut Vec<u8>) -> io::Result<Option<ByNumber<u32, Bytes>>> {
    /// The counters that `ip -s link` shows, and nothing about bridges or cards.
    const COUNTERS: u32 = 1;

    let mut question = [0_u8; ASKED];
    question[8..].copy_from_slice(&COUNTERS.to_ne_bytes());
    let mut bytes = ByNumber::default();
    let is_whole = socket.ask(libc::RTM_GETSTATS, &question, buffer, |body| {
        bytes.extend(counters(body));
    })?;
    Ok(is_whole.then_some(bytes))
}

/// From a `struct if_stats_msg`, and `struct rtnl_link_stats64` in the attribute behind it.
fn counters(body: &[u8]) -> Option<(u32, Bytes)> {
    let index = number(body, 4)?;
    // The kernel can put an empty one in front, to align the numbers.
    let (_, numbers) = attributes(body.get(ASKED..)?).find(|(kind, _)| *kind == 1)?;
    // Packets received and sent, then bytes received and sent.
    let long = |at: usize| {
        let bytes = numbers.get(at * 8..8 + at * 8)?;
        Some(u64::from_ne_bytes(bytes.try_into().ok()?))
    };
    Some((index, (long(2)?, long(3)?)))
}

/// Whether news say something that is not new. A router confirms addresses of IPv6 several times a
/// minute, and wireless cards tell every search for networks.
fn is_known(known: &[Interface], kind: u16, body: &[u8]) -> bool {
    /// The sizes of `struct ifinfomsg` and `struct ifaddrmsg`, which both have the index at 4.
    const LINK: usize = 16;
    const ADDRESS: usize = 8;
    const NAME: u16 = 3;
    /// Between two that are connected directly, this is the address of the other end.
    const ANY: u16 = 1;
    const OWN: u16 = 2;

    let find = |start: usize, wanted: u16| {
        let mut attributes = attributes(body.get(start..)?);
        Some(attributes.find(|(kind, _)| *kind == wanted)?.1)
    };
    let index = number(body, 4);
    let Some(interface) = known.iter().find(|one| Some(one.index) == index) else {
        return false;
    };
    match kind {
        libc::RTM_NEWLINK => find(LINK, NAME)
            .is_some_and(|name| name.strip_suffix(&[0]) == Some(interface.name.as_bytes())),
        libc::RTM_NEWADDR => {
            let address = find(ADDRESS, OWN).or_else(|| find(ADDRESS, ANY));
            let address: Option<IpAddr> = address.and_then(|bytes| match bytes.len() {
                4 => Some(<[u8; 4]>::try_from(bytes).ok()?.into()),
                _ => Some(<[u8; 16]>::try_from(bytes).ok()?.into()),
            });
            // None is left of one that is not worth showing.
            address.is_some_and(|address| {
                let mut shown = addresses(std::iter::once(address)).into_iter();
                shown.all(|address| interface.addresses.contains(&address))
            })
        }
        _ => false,
    }
}

/// Lines of `<name>: <bytes received> <7 other numbers> <bytes sent> ...` after two with titles.
fn parse_table(text: &str) -> HashMap<&str, Bytes> {
    let lines = text.lines().filter_map(|line| {
        let (name, numbers) = line.rsplit_once(':')?;
        let mut numbers = numbers.split_ascii_whitespace();
        let down = numbers.next()?.parse().ok()?;
        let up = numbers.nth(7)?.parse().ok()?;
        Some((name.trim(), (down, up)))
    });
    lines.collect()
}

/// All interfaces with their addresses, in the order of the kernel. What cannot change comes from those
/// that are `known`.
fn list(known: &[Interface]) -> Option<Vec<Interface>> {
    let mut first = std::mem::MaybeUninit::uninit();
    // SAFETY: the pointer is valid for the whole call, which fills it when it succeeds.
    let first = unsafe {
        if libc::getifaddrs(first.as_mut_ptr()) != 0 {
            return None;
        }
        first.assume_init()
    };
    let mut found: Vec<(u32, String)> = Vec::new();
    let mut ips: HashMap<String, Vec<IpAddr>> = HashMap::new();
    let mut next = first;
    // SAFETY: a valid entry, or null after the last one, until `freeifaddrs`.
    while let Some(entry) = unsafe { next.as_ref() } {
        next = entry.ifa_next;
        // SAFETY: every entry has a name that ends with a zero.
        let name = unsafe { CStr::from_ptr(entry.ifa_name) };
        let name = name.to_string_lossy();
        // SAFETY: an address is null or valid, and as long as its family says.
        unsafe {
            // One without an address of its own, such as that of a VPN.
            let Some(address) = entry.ifa_addr.as_ref() else {
                let index = libc::if_nametoindex(entry.ifa_name);
                found.push((index, name.into_owned()));
                continue;
            };
            let ip: IpAddr = match i32::from(address.sa_family) {
                // Every other interface has one of these.
                libc::AF_PACKET => {
                    let address = &*entry.ifa_addr.cast::<libc::sockaddr_ll>();
                    found.push((address.sll_ifindex as u32, name.into_owned()));
                    continue;
                }
                libc::AF_INET => {
                    let address = &*entry.ifa_addr.cast::<libc::sockaddr_in>();
                    Ipv4Addr::from(u32::from_be(address.sin_addr.s_addr)).into()
                }
                libc::AF_INET6 => {
                    let address = &*entry.ifa_addr.cast::<libc::sockaddr_in6>();
                    Ipv6Addr::from(address.sin6_addr.s6_addr).into()
                }
                _ => continue,
            };
            // Addresses can have a label of their own, such as `eth0:1`.
            let name = name.split(':').next().unwrap_or_default();
            ips.entry(name.to_owned()).or_default().push(ip);
        }
    }
    // SAFETY: it comes from `getifaddrs`, and nothing refers to it any more.
    unsafe { libc::freeifaddrs(first) };
    let interfaces = found.into_iter().map(|(index, name)| Interface {
        index,
        is_physical: known
            .iter()
            .find(|one| one.index == index && one.name == name)
            .map_or_else(|| is_physical(&name), |one| one.is_physical),
        addresses: addresses(ips.remove(&name).unwrap_or_default().into_iter()),
        name,
    });
    Some(interfaces.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways_say_what_the_files_say() {
        let mut buffer = Vec::new();
        let mut asked = Interfaces::default();
        let mut read = Interfaces {
            questions: None,
            ..Interfaces::default()
        };
        let asked = asked.read(&mut buffer).unwrap();
        let read = read.read(&mut buffer).unwrap();
        let names = |list: &[Network]| -> Vec<String> {
            let mut names: Vec<_> = list.iter().map(|one| one.name.clone()).collect();
            names.sort();
            names
        };
        let folders = std::fs::read_dir("/sys/class/net").unwrap().flatten();
        let mut folders: Vec<_> = folders
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        folders.sort();
        assert_eq!(names(&asked), folders);
        assert_eq!(names(&read), folders);
        for list in [asked, read] {
            for one in list {
                let folder = format!("/sys/class/net/{}/statistics", one.name);
                for (file, total) in [("rx_bytes", one.down_total), ("tx_bytes", one.up_total)] {
                    let now = std::fs::read_to_string(format!("{folder}/{file}")).unwrap();
                    let now: u64 = now.trim().parse().unwrap();
                    // Something can have gone through it since.
                    assert!(
                        now >= total && now - total < 50 << 20,
                        "{} {file}",
                        one.name
                    );
                }
                if one.name == "lo" {
                    assert!(one.addresses.contains(&"127.0.0.1".to_owned()));
                }
            }
        }
    }

    #[test]
    fn only_changes_are_news() {
        fn message(start: &[u8], attributes: &[(u16, &[u8])]) -> Vec<u8> {
            let mut message = start.to_vec();
            message[4] = 7;
            for (kind, content) in attributes {
                message.extend((4 + content.len() as u16).to_ne_bytes());
                message.extend(kind.to_ne_bytes());
                message.extend(*content);
                message.resize(message.len().next_multiple_of(4), 0);
            }
            message
        }
        let link = |name: &[u8]| message(&[0; 16], &[(9, &[1; 5]), (3, name)]);
        let address = |ip: &str| match ip.parse().unwrap() {
            IpAddr::V4(ip) => message(&[0; 8], &[(1, &[9; 4]), (2, &ip.octets())]),
            IpAddr::V6(ip) => message(&[0; 8], &[(1, &ip.octets())]),
        };
        let known = [Interface {
            index: 7,
            name: "eth0".into(),
            is_physical: true,
            addresses: vec!["10.0.0.2".into(), "2001:db8::2".into()],
        }];
        let is_known = |kind, body: &[u8]| is_known(&known, kind, body);
        assert!(is_known(libc::RTM_NEWLINK, &link(b"eth0\0")));
        assert!(!is_known(libc::RTM_NEWLINK, &link(b"wan\0")), "renamed");
        assert!(!is_known(libc::RTM_DELLINK, &link(b"eth0\0")));
        for old in ["10.0.0.2", "2001:db8::2", "fe80::1"] {
            assert!(is_known(libc::RTM_NEWADDR, &address(old)), "{old}");
            assert!(!is_known(libc::RTM_DELADDR, &address(old)), "{old}");
        }
        assert!(!is_known(libc::RTM_NEWADDR, &address("10.0.0.3")));
        assert!(!is_known(libc::RTM_NEWADDR, &address("2001:db8::3")));
        assert!(!is_known(libc::RTM_NEWADDR, &[7; 9]));
        assert!(!is_known(libc::RTM_NEWADDR, &[]));
    }

    #[test]
    fn a_broken_answer_has_no_counters() {
        assert_eq!(counters(&[1; 30]), None);
        assert_eq!(counters(&[0; 30]), None);
    }
}
