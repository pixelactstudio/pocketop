//! Finds the interface to listen on. Never all of them, and never a public address.

use std::net::IpAddr;

#[derive(Debug, Clone, PartialEq)]
pub struct Interface {
    pub name: String,
    /// Changes when the interface is made anew, for example when Tailscale restarts.
    pub index: Option<u32>,
    /// Tunnels and the loopback interface have no hardware address.
    pub is_hardware: bool,
    /// The best one comes first.
    pub addresses: Vec<IpAddr>,
}

/// Looks for `tailscale`, `lan` or the interface with this name. What it finds has at least one
/// address, and only addresses that are not public.
pub fn find(wanted: &str) -> Result<Interface, String> {
    let all = all().map_err(|error| format!("cannot list the network interfaces: {error}"))?;
    let defaults = if wanted == "lan" {
        default_routes(&all)
    } else {
        Vec::new()
    };
    choose(wanted, all, &defaults)
}

/// Where devices could reach this machine, those of the local network first. Without the machine
/// itself, addresses that only work on one cable, and networks that only exist inside.
pub fn addresses() -> Vec<String> {
    let all = all().unwrap_or_default();
    let mut found = reachable(&all, is_inside);
    found.sort_by_key(|address| (address.is_ipv6(), !is_private(*address)));
    found.iter().map(IpAddr::to_string).collect()
}

/// The other interfaces that a device could use, such as of WireGuard. Without those named in
/// `known`, this machine itself, and networks that only exist inside.
pub fn others(known: &[String]) -> Vec<Interface> {
    others_of(&all().unwrap_or_default(), known, is_inside)
}

fn others_of(
    all: &[Interface],
    known: &[String],
    is_inside: impl Fn(&Interface) -> bool,
) -> Vec<Interface> {
    all.iter()
        .filter(|interface| !known.contains(&interface.name) && !is_inside(interface))
        .filter(|interface| !interface.addresses.iter().all(IpAddr::is_loopback))
        .filter_map(|interface| choose(&interface.name, all.to_vec(), &[]).ok())
        .collect()
}

fn reachable(all: &[Interface], is_inside: impl Fn(&Interface) -> bool) -> Vec<IpAddr> {
    let outside = all.iter().filter(|interface| !is_inside(interface));
    let addresses = outside.flat_map(|interface| interface.addresses.iter().copied());
    let can_be_reached = |address: &IpAddr| {
        let is_link_local = match address {
            IpAddr::V4(address) => address.is_link_local(),
            IpAddr::V6(address) => address.is_unicast_link_local(),
        };
        !address.is_loopback() && !address.is_unspecified() && !is_link_local
    };
    addresses.filter(can_be_reached).collect()
}

/// A bridge that connects containers or virtual machines, and no real cable.
#[cfg(target_os = "linux")]
fn is_inside(interface: &Interface) -> bool {
    let network = std::path::Path::new("/sys/class/net");
    let bridge = network.join(&interface.name);
    let ports = std::fs::read_dir(bridge.join("brif"));
    bridge.join("bridge").exists()
        && !ports
            .into_iter()
            .flatten()
            .flatten()
            .any(|port| network.join(port.file_name()).join("device").exists())
}

/// By the names that Docker Desktop and Windows itself give them.
#[cfg(not(target_os = "linux"))]
fn is_inside(interface: &Interface) -> bool {
    let name = interface.name.to_lowercase();
    ["wsl", "default switch", "docker", "(nat)", "bridge"]
        .iter()
        .any(|part| name.contains(part))
}

fn all() -> std::io::Result<Vec<Interface>> {
    let mut all: Vec<Interface> = Vec::new();
    for found in if_addrs::get_if_addrs()? {
        let address = found.ip();
        match all.iter_mut().find(|known| known.name == found.name) {
            Some(known) => known.addresses.push(address),
            None => all.push(Interface {
                index: found.index,
                is_hardware: found.mac_addr.is_some_and(|mac| !mac.is_zero()),
                addresses: vec![address],
                name: found.name,
            }),
        }
    }
    Ok(all)
}

/// `defaults` names the interfaces with a default route, the preferred one first.
fn choose(wanted: &str, all: Vec<Interface>, defaults: &[String]) -> Result<Interface, String> {
    let (found, usable): (_, fn(IpAddr) -> bool) = match wanted {
        "tailscale" => (tailscale(&all), is_tailscale),
        "lan" => (lan(&all, defaults), is_lan),
        name => (
            all.iter().find(|interface| interface.name == name),
            is_private,
        ),
    };
    let Some(found) = found else {
        return Err(match wanted {
            "tailscale" => "Tailscale is not connected on this machine. Start it with \
                `tailscale up`, or use another network."
                .into(),
            "lan" => "This machine is not in a local network, or reaches it through a VPN. Set \
                remote.interface to the name of the interface to use."
                .into(),
            name => {
                let names: Vec<_> = all.iter().map(|other| other.name.as_str()).collect();
                format!(
                    "There is no interface `{name}` with an address. Set remote.interface to one \
                     of these: {}",
                    names.join(", ")
                )
            }
        });
    };
    let mut found = found.clone();
    found.addresses.retain(|address| usable(*address));
    // Who can reach the IPv6 address can reach the IPv4 address as well. A second address would
    // only make the QR code larger.
    if found.addresses.iter().any(IpAddr::is_ipv4) {
        found.addresses.retain(IpAddr::is_ipv4);
    }
    if found.addresses.is_empty() {
        return Err(format!(
            "The interface {} only has public addresses, and Pocketop does not listen on those. \
             Use Tailscale, or an interface with a private address.",
            found.name
        ));
    }
    Ok(found)
}

/// The addresses alone do not prove that it is Tailscale. A router in the local network can make
/// machines take an IPv6 address from any range, and internet providers use the IPv4 range too.
/// So it has to be a tunnel, and without IPv6 the name has to fit. On macOS that is `utun` and a
/// number.
fn tailscale(all: &[Interface]) -> Option<&Interface> {
    let tunnels = || all.iter().filter(|interface| !interface.is_hardware);
    let has = |interface: &Interface, is: fn(&IpAddr) -> bool| {
        interface
            .addresses
            .iter()
            .any(|a| is_tailscale(*a) && is(a))
    };
    tunnels()
        .find(|interface| has(interface, IpAddr::is_ipv6))
        .or_else(|| {
            tunnels().find(|interface| {
                let name = interface.name.to_lowercase();
                has(interface, IpAddr::is_ipv4)
                    && (name.contains("tailscale") || name.starts_with("utun"))
            })
        })
}

/// A VPN can own the default route. It has no hardware address, and is not the local network.
fn lan<'a>(all: &'a [Interface], defaults: &[String]) -> Option<&'a Interface> {
    defaults
        .iter()
        .filter_map(|name| all.iter().find(|interface| interface.name == *name))
        .find(|interface| interface.is_hardware)
}

pub fn is_tailscale(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => address.octets()[0] == 100 && address.octets()[1] & 0xc0 == 64,
        IpAddr::V6(address) => address.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

fn is_lan(address: IpAddr) -> bool {
    matches!(address, IpAddr::V4(address) if address.is_private())
}

fn is_private(address: IpAddr) -> bool {
    is_tailscale(address)
        || address.is_loopback()
        || match address {
            IpAddr::V4(address) => address.is_private(),
            IpAddr::V6(address) => address.is_unique_local(),
        }
}

#[cfg(target_os = "linux")]
fn default_routes(_: &[Interface]) -> Vec<String> {
    parse_routes(&std::fs::read_to_string("/proc/net/route").unwrap_or_default())
}

#[cfg(target_os = "linux")]
fn parse_routes(table: &str) -> Vec<String> {
    let mut routes: Vec<(u32, String)> = table
        .lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            let &[name, "00000000", _, flags, _, _, metric, "00000000", ..] = &fields[..] else {
                return None;
            };
            // It is up (1), and does not reject packets (0x200).
            (u32::from_str_radix(flags, 16).ok()? & 0x201 == 1).then_some(())?;
            Some((metric.parse().ok()?, name.to_owned()))
        })
        .collect();
    routes.sort_by_key(|(metric, _)| *metric);
    routes.into_iter().map(|(_, name)| name).collect()
}

/// To connect a UDP socket sends nothing, but fails without a route. When the socket has the
/// address of an interface, these systems only look at the routes through that interface.
#[cfg(not(target_os = "linux"))]
fn default_routes(all: &[Interface]) -> Vec<String> {
    use std::net::{Ipv4Addr, UdpSocket};

    let source = |from: IpAddr| {
        let socket = UdpSocket::bind((from, 0)).ok()?;
        // Reserved for documentation, so only the default route leads there.
        socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
        Some(socket.local_addr().ok()?.ip())
    };
    let preferred = source(Ipv4Addr::UNSPECIFIED.into());
    let mut found: Vec<_> = all
        .iter()
        .filter(|interface| {
            let mut addresses = interface.addresses.iter();
            addresses.any(|address| is_lan(*address) && source(*address).is_some())
        })
        .collect();
    found.sort_by_key(|interface| !interface.addresses.iter().any(|a| Some(*a) == preferred));
    found
        .into_iter()
        .map(|interface| interface.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interface(name: &str, is_hardware: bool, addresses: &[&str]) -> Interface {
        Interface {
            name: name.into(),
            index: None,
            is_hardware,
            addresses: addresses.iter().map(|a| a.parse().unwrap()).collect(),
        }
    }

    fn machine() -> Vec<Interface> {
        vec![
            interface("lo", false, &["127.0.0.1", "::1"]),
            interface("docker0", true, &["172.17.0.1", "fe80::1"]),
            // The provider uses the same range as Tailscale.
            interface("ppp0", false, &["100.80.1.1"]),
            interface("vpn0", false, &["10.8.0.2"]),
            // The last address is what a hostile router would hand out.
            interface(
                "enp2s0",
                true,
                &["fe80::2", "192.168.1.5", "fd7a:115c:a1e0:1::9"],
            ),
            interface("eth9", true, &["203.0.113.9", "2001:db8::1", "fe80::3"]),
            interface(
                "tailscale0",
                false,
                &["fd7a:115c:a1e0::7", "100.64.0.7", "fe80::4"],
            ),
            interface("wg0", false, &["fd00::5", "fe80::5"]),
        ]
    }

    fn addresses(wanted: &str, defaults: &[&str]) -> Result<String, String> {
        let defaults: Vec<_> = defaults.iter().map(|name| (*name).to_owned()).collect();
        let found = choose(wanted, machine(), &defaults)?;
        let addresses: Vec<_> = found.addresses.iter().map(IpAddr::to_string).collect();
        Ok(format!("{} {}", found.name, addresses.join(" ")))
    }

    #[test]
    fn picks_the_wanted_interface() {
        assert_eq!(
            addresses("tailscale", &[]).unwrap(),
            "tailscale0 100.64.0.7"
        );
        assert_eq!(
            addresses("lan", &["vpn0", "enp2s0", "docker0"]).unwrap(),
            "enp2s0 192.168.1.5"
        );
        assert_eq!(addresses("wg0", &[]).unwrap(), "wg0 fd00::5");
        assert_eq!(addresses("vpn0", &[]).unwrap(), "vpn0 10.8.0.2");
    }

    #[test]
    fn finds_other_networks() {
        let known = ["enp2s0".to_owned(), "tailscale0".to_owned()];
        let found = others_of(&machine(), &known, |one| one.name == "docker0");
        let names: Vec<_> = found.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(
            names,
            ["ppp0", "vpn0", "wg0"],
            "none with only public addresses"
        );
    }

    #[test]
    fn lists_only_addresses_that_devices_could_reach() {
        let found = reachable(&machine(), |interface| interface.name == "docker0");
        let found: Vec<_> = found.iter().map(IpAddr::to_string).collect();
        assert_eq!(
            found,
            [
                "100.80.1.1",
                "10.8.0.2",
                "192.168.1.5",
                "fd7a:115c:a1e0:1::9",
                "203.0.113.9",
                "2001:db8::1",
                "fd7a:115c:a1e0::7",
                "100.64.0.7",
                "fd00::5"
            ]
        );
        println!("{:?}", super::addresses());
    }

    #[test]
    fn never_picks_a_public_or_wrong_address() {
        for (wanted, defaults, expected) in [
            ("eth9", &[][..], "only has public addresses"),
            ("lan", &["eth9"], "only has public addresses"),
            ("lan", &["vpn0"], "not in a local network"),
            ("lan", &[], "not in a local network"),
            ("eth7", &[], "enp2s0, eth9"),
        ] {
            let error = addresses(wanted, defaults).unwrap_err();
            assert!(error.contains(expected), "{wanted}: {error}");
        }
        for public in [
            "0.0.0.0",
            "::",
            "100.128.0.1",
            "172.32.0.1",
            "fe80::1",
            "8.8.8.8",
        ] {
            assert!(!is_private(public.parse().unwrap()), "{public}");
        }

        let mut without: Vec<_> = machine();
        without.retain(|interface| interface.name != "tailscale0");
        let error = choose("tailscale", without, &[]).unwrap_err();
        assert!(error.contains("tailscale up"), "{error}");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn reads_default_routes_in_order() {
        let table = "\
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
wlp3s0\t00000000\t011FA8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
docker0\t000011AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0
enp2s0\t00000000\t011FA8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0
tun0\t00000000\t00000000\t0001\t0\t0\t50\t00000080\t0\t0\t0
eth1\t00000000\t011FA8C0\t0002\t0\t0\t1\t00000000\t0\t0\t0
";
        assert_eq!(parse_routes(table), ["enp2s0", "wlp3s0"]);
    }
}
