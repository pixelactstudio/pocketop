//! Sockets, and the processes they belong to.

#[cfg(target_os = "linux")]
use std::collections::HashMap;
use std::net::SocketAddr;

use crate::{Port, PortProtocol, Process};

/// One line of the socket tables of the system.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Socket {
    pub protocol: PortProtocol,
    pub local: SocketAddr,
    /// Port 0 when there is no other side.
    pub remote: SocketAddr,
    pub state: &'static str,
    pub listens: bool,
    /// The PID on Windows. On Linux the number of the socket, which its processes link to.
    pub owner: u64,
}

impl Socket {
    pub(crate) fn port(&self, pid: Option<u32>, process: Option<String>) -> Port {
        Port {
            protocol: self.protocol,
            address: self.local.ip().to_string(),
            port: self.local.port(),
            pid,
            process,
        }
    }
}

/// Remembers who owns a socket, because finding out means looking at every open file.
#[derive(Default)]
pub(crate) struct Ports {
    /// PID and file descriptor by socket. Nothing when the owner cannot be seen.
    #[cfg(target_os = "linux")]
    owners: HashMap<u64, Option<(u32, u32)>>,
    #[cfg(target_os = "linux")]
    opened: HashMap<u32, Opened>,
}

/// The CPU time of a process at the last look, and its sockets with their file descriptors.
#[cfg(target_os = "linux")]
type Opened = (u64, Vec<(u64, u32)>);

impl Ports {
    /// Takes the names of the owners from `processes`.
    pub(crate) fn read(&mut self, processes: &[Process]) -> Vec<Port> {
        let sockets = listening();
        self.find_owners(&sockets);
        let mut ports: Vec<_> = sockets
            .iter()
            .map(|socket| {
                let owner = self
                    .owner(socket)
                    .and_then(|pid| processes.iter().find(|process| process.pid == pid));
                socket.port(
                    owner.map(|process| process.pid),
                    owner.map(|process| process.name.clone()),
                )
            })
            .collect();
        sort(&mut ports);
        ports
    }

    #[cfg(target_os = "linux")]
    fn find_owners(&mut self, sockets: &[Socket]) {
        // A process can pass its socket on to another one and end, so check that it is still there.
        self.owners.retain(|socket, owner| {
            sockets.iter().any(|open| open.owner == *socket)
                && owner.is_none_or(|(pid, file)| socket_at(pid, file) == Some(*socket))
        });
        let mut missing: Vec<_> = sockets
            .iter()
            .map(|socket| socket.owner)
            .filter(|socket| !self.owners.contains_key(socket))
            .collect();
        missing.sort_unstable();
        missing.dedup();
        if missing.is_empty() {
            return;
        }
        // Whoever has a port often opens the next one. After that, low PIDs come first, which
        // finds the main process of a server before its workers.
        let mut likely: Vec<_> = self
            .owners
            .values()
            .flatten()
            .map(|(pid, _)| *pid)
            .collect();
        likely.sort_unstable();
        likely.dedup();
        let pids = crate::procfs::pids();
        self.opened.retain(|pid, _| pids.binary_search(pid).is_ok());
        for pid in likely.into_iter().chain(pids) {
            for (socket, file) in look_at(&mut self.opened, pid) {
                if let Ok(index) = missing.binary_search(socket) {
                    missing.remove(index);
                    self.owners.insert(*socket, Some((pid, *file)));
                }
            }
            if missing.is_empty() {
                return;
            }
        }
        self.owners
            .extend(missing.into_iter().map(|socket| (socket, None)));
    }

    #[cfg(target_os = "linux")]
    fn owner(&self, socket: &Socket) -> Option<u32> {
        self.owners.get(&socket.owner).copied()?.map(|(pid, _)| pid)
    }

    #[cfg(not(target_os = "linux"))]
    fn find_owners(&mut self, _: &[Socket]) {}

    #[cfg(not(target_os = "linux"))]
    fn owner(&self, socket: &Socket) -> Option<u32> {
        u32::try_from(socket.owner).ok()
    }
}

/// Remembers the sockets of a process, because one that has not run since the last look cannot
/// have opened another.
#[cfg(target_os = "linux")]
fn look_at(opened: &mut HashMap<u32, Opened>, pid: u32) -> &[(u64, u32)] {
    let Some(cpu_time) = crate::procfs::cpu_time(pid) else {
        return &[];
    };
    let (seen_at, sockets) = opened.entry(pid).or_insert((u64::MAX, Vec::new()));
    if *seen_at != cpu_time {
        *seen_at = cpu_time;
        *sockets = open_files(pid)
            .into_iter()
            .flatten()
            .filter_map(|file| Some((socket_at(pid, file)?, file)))
            .collect();
    }
    sockets
}

/// Several sockets of one process can share a port. That is one line for a person.
pub(crate) fn sort(ports: &mut Vec<Port>) {
    let key = |port: &Port| {
        (
            port.port,
            port.protocol == PortProtocol::Udp,
            port.address.clone(),
            port.pid,
        )
    };
    ports.sort_by_cached_key(key);
    ports.dedup();
}

/// File descriptors of a process. Nothing when this user may not see them.
#[cfg(target_os = "linux")]
pub(crate) fn open_files(pid: u32) -> Option<impl Iterator<Item = u32>> {
    let entries = std::fs::read_dir(format!("/proc/{pid}/fd")).ok()?;
    Some(
        entries
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse().ok()),
    )
}

#[cfg(target_os = "linux")]
fn socket_at(pid: u32, file: u32) -> Option<u64> {
    socket_number(
        std::fs::read_link(format!("/proc/{pid}/fd/{file}"))
            .ok()?
            .to_str()?,
    )
}

/// `socket:[12345]` is what a file descriptor links to.
#[cfg(target_os = "linux")]
pub(crate) fn socket_number(link: &str) -> Option<u64> {
    link.strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

#[cfg(target_os = "linux")]
fn listening() -> Vec<Socket> {
    use std::io::{BufRead, BufReader};

    let mut sockets = Vec::new();
    for (name, protocol) in TABLES {
        let Ok(table) = std::fs::File::open(format!("/proc/net/{name}")) else {
            continue;
        };
        let lines = BufReader::new(table).lines().map_while(Result::ok).skip(1);
        match protocol {
            // Listening sockets come first, and a server can have a lot of the others.
            PortProtocol::Tcp => sockets.extend(
                lines
                    .map_while(|line| parse_line(&line, protocol))
                    .take_while(|socket| socket.listens),
            ),
            PortProtocol::Udp => sockets.extend(
                lines
                    .filter_map(|line| parse_line(&line, protocol))
                    .filter(|socket| socket.listens),
            ),
        }
    }
    sockets
}

/// Passes on all sockets of the network that a process is in, which can be that of a container,
/// until `each` has enough.
#[cfg(target_os = "linux")]
pub(crate) fn sockets_around(pid: u32, mut each: impl FnMut(Socket) -> bool) {
    use std::io::{BufRead, BufReader};

    for (name, protocol) in TABLES {
        let Ok(table) = std::fs::File::open(format!("/proc/{pid}/net/{name}")) else {
            continue;
        };
        let lines = BufReader::new(table).lines().map_while(Result::ok).skip(1);
        for socket in lines.filter_map(|line| parse_line(&line, protocol)) {
            if !each(socket) {
                return;
            }
        }
    }
}

#[cfg(target_os = "linux")]
const TABLES: [(&str, PortProtocol); 4] = [
    ("tcp", PortProtocol::Tcp),
    ("tcp6", PortProtocol::Tcp),
    ("udp", PortProtocol::Udp),
    ("udp6", PortProtocol::Udp),
];

/// Takes a line of `/proc/net/tcp` or one of the other three.
#[cfg(target_os = "linux")]
fn parse_line(line: &str, protocol: PortProtocol) -> Option<Socket> {
    let mut fields = line.split_ascii_whitespace().skip(1);
    let local = parse_address(fields.next()?)?;
    let remote = parse_address(fields.next()?)?;
    let state = match u8::from_str_radix(fields.next()?, 16).ok()? {
        1 => "ESTABLISHED",
        2 => "SYN_SENT",
        3 => "SYN_RECV",
        4 => "FIN_WAIT1",
        5 => "FIN_WAIT2",
        6 => "TIME_WAIT",
        7 => "CLOSE",
        8 => "CLOSE_WAIT",
        9 => "LAST_ACK",
        10 => "LISTEN",
        11 => "CLOSING",
        _ => "UNKNOWN",
    };
    Some(Socket {
        protocol,
        local,
        remote,
        state,
        listens: match protocol {
            PortProtocol::Tcp => state == "LISTEN",
            // UDP has no connections, but a socket can be tied to one other side.
            PortProtocol::Udp => remote.port() == 0,
        },
        owner: fields.nth(5)?.parse().ok()?,
    })
}

/// `0100007F:1F90` is 127.0.0.1:8080: groups of four bytes, each written as one number.
#[cfg(target_os = "linux")]
fn parse_address(text: &str) -> Option<SocketAddr> {
    let (address, port) = text.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let group = |index: usize| {
        let digits = address.get(index * 8..index * 8 + 8)?;
        Some(u32::from_str_radix(digits, 16).ok()?.to_ne_bytes())
    };
    let ip: std::net::IpAddr = if address.len() == 8 {
        group(0)?.into()
    } else {
        let groups = [group(0)?, group(1)?, group(2)?, group(3)?];
        let bytes: [u8; 16] = groups.concat().try_into().ok()?;
        std::net::IpAddr::from(bytes).to_canonical()
    };
    Some(SocketAddr::new(ip, port))
}

#[cfg(windows)]
pub(crate) use tables::sockets;

#[cfg(windows)]
fn listening() -> Vec<Socket> {
    let mut sockets = sockets();
    sockets.retain(|socket| socket.listens);
    sockets
}

#[cfg(windows)]
mod tables {
    use std::ffi::c_void;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
        MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
    };
    use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

    use super::Socket;
    use crate::PortProtocol;

    pub(crate) fn sockets() -> Vec<Socket> {
        // The upper half of a port is not used and can hold anything.
        let address = |ip: IpAddr, port: u32| SocketAddr::new(ip, u16::from_be(port as u16));
        let v4 = |ip: u32| IpAddr::from(Ipv4Addr::from(ip.to_ne_bytes()));
        let v6 = |ip: [u8; 16]| IpAddr::from(Ipv6Addr::from(ip)).to_canonical();
        let tcp = |local, remote, state, pid: u32| {
            let state = tcp_state(state);
            Socket {
                protocol: PortProtocol::Tcp,
                local,
                remote,
                state,
                listens: state == "LISTENING",
                owner: pid.into(),
            }
        };
        let udp = |local: SocketAddr, pid: u32| Socket {
            protocol: PortProtocol::Udp,
            local,
            remote: SocketAddr::new(local.ip(), 0),
            state: "",
            listens: true,
            owner: pid.into(),
        };
        let mut sockets = Vec::new();
        // SAFETY: `read` passes a buffer and its size, and the row type fits the table class and
        // the address family in each call.
        unsafe {
            let family = AF_INET.0.into();
            let table = |buffer, size| {
                GetExtendedTcpTable(buffer, size, false, family, TCP_TABLE_OWNER_PID_ALL, 0)
            };
            sockets.extend(read(table).iter().map(|row: &MIB_TCPROW_OWNER_PID| {
                tcp(
                    address(v4(row.dwLocalAddr), row.dwLocalPort),
                    address(v4(row.dwRemoteAddr), row.dwRemotePort),
                    row.dwState,
                    row.dwOwningPid,
                )
            }));
            let table = |buffer, size| {
                GetExtendedUdpTable(buffer, size, false, family, UDP_TABLE_OWNER_PID, 0)
            };
            sockets.extend(read(table).iter().map(|row: &MIB_UDPROW_OWNER_PID| {
                udp(
                    address(v4(row.dwLocalAddr), row.dwLocalPort),
                    row.dwOwningPid,
                )
            }));
            let family = AF_INET6.0.into();
            let table = |buffer, size| {
                GetExtendedTcpTable(buffer, size, false, family, TCP_TABLE_OWNER_PID_ALL, 0)
            };
            sockets.extend(read(table).iter().map(|row: &MIB_TCP6ROW_OWNER_PID| {
                tcp(
                    address(v6(row.ucLocalAddr), row.dwLocalPort),
                    address(v6(row.ucRemoteAddr), row.dwRemotePort),
                    row.dwState,
                    row.dwOwningPid,
                )
            }));
            let table = |buffer, size| {
                GetExtendedUdpTable(buffer, size, false, family, UDP_TABLE_OWNER_PID, 0)
            };
            sockets.extend(read(table).iter().map(|row: &MIB_UDP6ROW_OWNER_PID| {
                udp(
                    address(v6(row.ucLocalAddr), row.dwLocalPort),
                    row.dwOwningPid,
                )
            }));
        }
        sockets
    }

    /// As `netstat` calls them.
    fn tcp_state(state: u32) -> &'static str {
        match state {
            1 => "CLOSED",
            2 => "LISTENING",
            3 => "SYN_SENT",
            4 => "SYN_RECEIVED",
            5 => "ESTABLISHED",
            6 => "FIN_WAIT_1",
            7 => "FIN_WAIT_2",
            8 => "CLOSE_WAIT",
            9 => "CLOSING",
            10 => "LAST_ACK",
            11 => "TIME_WAIT",
            12 => "DELETE_TCB",
            _ => "UNKNOWN",
        }
    }

    /// Every table is a 32-bit count followed by the rows, which are made of 32-bit numbers.
    ///
    /// # Safety
    ///
    /// `fill` must write such a table with rows of type `Row`, and respect the size it is given.
    unsafe fn read<Row: Copy>(fill: impl Fn(Option<*mut c_void>, *mut u32) -> u32) -> Vec<Row> {
        const { assert!(align_of::<Row>() == align_of::<u32>()) };
        let mut buffer = vec![0_u32; 1];
        // The table can grow between two calls.
        for _ in 0..8 {
            let mut size = (buffer.len() * 4) as u32;
            let result = fill(Some(buffer.as_mut_ptr().cast()), &mut size);
            if result == NO_ERROR.0 {
                let count = buffer[0] as usize;
                // SAFETY: the system has written this many rows, and they are aligned.
                return unsafe {
                    std::slice::from_raw_parts(buffer.as_ptr().add(1).cast::<Row>(), count)
                }
                .to_vec();
            }
            if result != ERROR_INSUFFICIENT_BUFFER.0 {
                break;
            }
            buffer = vec![0; size as usize / 4 + 256];
        }
        Vec::new()
    }
}

// shortcut: no ports on macOS, add libproc when macOS moves past best effort.
#[cfg(not(any(target_os = "linux", windows)))]
fn listening() -> Vec<Socket> {
    Vec::new()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_endian = "little")]
    fn parses_socket_tables() {
        let tcp = |line| parse_line(line, PortProtocol::Tcp).unwrap();
        let udp = |line| parse_line(line, PortProtocol::Udp).unwrap();

        let web = tcp(
            "   1: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 33251 1 000000003f1b2c4d 100 0 0 10 0",
        );
        assert_eq!(web.local, "127.0.0.1:8080".parse().unwrap());
        assert!(web.listens);
        assert_eq!(web.owner, 33251);

        let client = tcp(
            "  27: 3201A8C0:C350 22D8B85D:01BB 01 00000000:00000000 02:00000A6D 00000000  1000        0 912345 2 0000000000000000 24 4 30 10 -1",
        );
        assert_eq!(client.remote, "93.184.216.34:443".parse().unwrap());
        assert_eq!((client.state, client.listens), ("ESTABLISHED", false));

        let v6 = tcp(
            "   0: 00000000000000000000000000000000:0016 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 9821 1 0000000000000000 100 0 0 10 0",
        );
        assert_eq!(v6.local, "[::]:22".parse().unwrap());
        // IPv4 on an IPv6 socket reads better as IPv4.
        let mapped = tcp(
            "   3: 0000000000000000FFFF00000100007F:1538 0000000000000000FFFF00000100007F:D2F0 08 00000000:00000000 00:00000000 00000000    70        0 41 1 0000000000000000 20 4 0 10 -1",
        );
        assert_eq!(mapped.local, "127.0.0.1:5432".parse().unwrap());
        assert_eq!(mapped.state, "CLOSE_WAIT");

        let open = udp(
            " 1234: 00000000:14E9 00000000:0000 07 00000000:00000000 00:00000000 00000000   970        0 11223 2 0000000000000000 0",
        );
        assert!(open.listens);
        let tied = udp(
            " 1235: 3201A8C0:9C40 08080808:0035 01 00000000:00000000 00:00000000 00000000   970        0 11224 2 0000000000000000 0",
        );
        assert!(!tied.listens);

        assert_eq!(parse_line("", PortProtocol::Tcp), None);
        assert_eq!(parse_line("0: 01:02 03", PortProtocol::Tcp), None);
        assert_eq!(parse_address("0100007é:0016"), None);
        assert_eq!(socket_number("socket:[42]"), Some(42));
        assert_eq!(socket_number("pipe:[42]"), None);
    }

    #[test]
    fn finds_the_owner_of_a_port_again() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let number = listener.local_addr().unwrap().port();
        let me = [Process {
            pid: std::process::id(),
            name: "me".into(),
            ..Process::default()
        }];
        let mut ports = Ports::default();
        for _ in 0..2 {
            let found = ports.read(&me);
            let mine = found.iter().find(|port| port.port == number).unwrap();
            assert_eq!(mine.pid, Some(std::process::id()));
            assert_eq!(mine.process.as_deref(), Some("me"));
            assert_eq!(mine.address, "127.0.0.1");
        }
        drop(listener);
        // Another test can be starting a program right now, which holds the port until it runs.
        let is_gone = (0..500).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            ports.read(&me).iter().all(|port| port.port != number)
        });
        assert!(is_gone);
    }
}
