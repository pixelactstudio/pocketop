//! Sockets, and the processes they belong to.

use std::net::SocketAddr;

#[cfg(target_os = "linux")]
use crate::ByNumber;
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
    /// By socket. Nothing when the owner cannot be seen.
    #[cfg(target_os = "linux")]
    owners: ByNumber<u64, Option<Owner>>,
    #[cfg(target_os = "linux")]
    opened: ByNumber<u32, Opened>,
    /// How often the owners were looked at.
    #[cfg(target_os = "linux")]
    looks: u32,
    #[cfg(target_os = "linux")]
    pids: crate::procfs::Pids,
    #[cfg(target_os = "linux")]
    tables: diag::Tables,
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
struct Owner {
    pid: u32,
    /// The file descriptor.
    file: u32,
    /// The CPU time of the process when it was seen to have the socket.
    seen_at: u64,
}

/// The CPU time of a process at the last look, and its sockets with their file descriptors.
#[cfg(target_os = "linux")]
type Opened = (u64, Vec<(u64, u32)>);

/// UDP ports from here on are mostly the near ends of outgoing traffic, which come and go.
const FIRST_EPHEMERAL: u16 = 32_768;

impl Port {
    /// Whether it is one that a program offers. The others are not recorded.
    pub fn is_lasting(&self) -> bool {
        is_lasting(self.protocol, self.port)
    }
}

fn is_lasting(protocol: PortProtocol, port: u16) -> bool {
    protocol == PortProtocol::Tcp || port < FIRST_EPHEMERAL
}

impl Ports {
    /// Takes the names of the owners from `processes`. Without `every_owner`, only for ports that
    /// last, because for the others it means a look at every open file again and again. Then a new
    /// owner of the same port can also be noticed a few readings later.
    pub(crate) fn read(
        &mut self,
        processes: &[Process],
        every_owner: bool,
        buffer: &mut Vec<u8>,
    ) -> Vec<Port> {
        let sockets = self.listening(buffer);
        self.find_owners(&sockets, every_owner);
        let mut ports: Vec<_> = sockets
            .iter()
            .map(|socket| {
                let owner = self
                    .owner(socket)
                    .and_then(|pid| processes.iter().find(|process| process.pid == pid));
                socket.port(
                    owner.map(|process| process.pid),
                    owner.map(|process| process.name.to_string()),
                )
            })
            .collect();
        sort(&mut ports);
        ports
    }

    #[cfg(target_os = "linux")]
    fn listening(&mut self, buffer: &mut Vec<u8>) -> Vec<Socket> {
        self.tables.listening(buffer).unwrap_or_else(listening)
    }

    #[cfg(not(target_os = "linux"))]
    fn listening(&mut self, _: &mut Vec<u8>) -> Vec<Socket> {
        listening()
    }

    #[cfg(target_os = "linux")]
    fn find_owners(&mut self, sockets: &[Socket], every_owner: bool) {
        /// How often owners that go on running are checked.
        const CHECK: u32 = 4;

        self.looks = self.looks.wrapping_add(1);
        let check = every_owner || self.looks.is_multiple_of(CHECK);
        let mut open: Vec<_> = sockets.iter().map(|socket| socket.owner).collect();
        open.sort_unstable();
        // A process can pass its socket on to another one and end or close it, so check that it
        // still has it. One that has not run since the last look does.
        let mut times: ByNumber<u32, Option<u64>> = ByNumber::default();
        self.owners.retain(|socket, owner| {
            if open.binary_search(socket).is_err() {
                return false;
            }
            let Some(owner) = owner else { return true };
            let time = times.entry(owner.pid);
            let time = time.or_insert_with(|| crate::procfs::cpu_time(owner.pid));
            let Some(time) = *time else { return false };
            if time == owner.seen_at || !check {
                return true;
            }
            owner.seen_at = time;
            socket_at(owner.pid, owner.file) == Some(*socket)
        });
        let mut missing: Vec<_> = sockets
            .iter()
            .filter(|socket| every_owner || is_lasting(socket.protocol, socket.local.port()))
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
        let owners = self.owners.values().flatten();
        let mut likely: Vec<_> = owners.map(|owner| owner.pid).collect();
        likely.sort_unstable();
        likely.dedup();
        let pids = self.pids.read();
        self.opened.retain(|pid, _| pids.binary_search(pid).is_ok());
        for pid in likely.into_iter().chain(pids) {
            let Some((seen_at, sockets)) = look_at(&mut self.opened, pid) else {
                continue;
            };
            for (socket, file) in sockets {
                if let Ok(index) = missing.binary_search(socket) {
                    missing.remove(index);
                    let (file, seen_at) = (*file, *seen_at);
                    let owner = Owner { pid, file, seen_at };
                    self.owners.insert(*socket, Some(owner));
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
        self.owners
            .get(&socket.owner)
            .copied()?
            .map(|owner| owner.pid)
    }

    #[cfg(not(target_os = "linux"))]
    fn find_owners(&mut self, _: &[Socket], _: bool) {}

    #[cfg(not(target_os = "linux"))]
    fn owner(&self, socket: &Socket) -> Option<u32> {
        u32::try_from(socket.owner).ok()
    }
}

/// Remembers the sockets of a process, because one that has not run since the last look cannot
/// have opened another.
#[cfg(target_os = "linux")]
fn look_at(opened: &mut ByNumber<u32, Opened>, pid: u32) -> Option<&Opened> {
    let cpu_time = crate::procfs::cpu_time(pid)?;
    let known = opened.entry(pid).or_insert((u64::MAX, Vec::new()));
    let (seen_at, sockets) = &mut *known;
    if *seen_at != cpu_time {
        *seen_at = cpu_time;
        *sockets = open_files(pid)
            .into_iter()
            .flatten()
            .filter_map(|file| Some((socket_at(pid, file)?, file)))
            .collect();
    }
    Some(known)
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

/// Asks the kernel for the sockets that listen. Its files in /proc/net take as long as the machine has
/// room for connections, whether there are any or not.
#[cfg(target_os = "linux")]
mod diag {
    use std::net::SocketAddr;

    use super::{Socket, address};
    use crate::PortProtocol;
    use crate::netlink::{self, number};

    #[derive(Default)]
    pub(super) struct Tables {
        socket: Option<netlink::Socket>,
        /// A kernel can be built without it, or not be allowed to load that part.
        is_missing: bool,
    }

    /// `SOCK_DIAG_BY_FAMILY`.
    const QUESTION: u16 = 20;
    /// Of a TCP socket that listens, and of a UDP socket without another side.
    const LISTEN: u8 = 10;
    const CLOSE: u8 = 7;
    /// Of `struct inet_diag_req_v2`, the last 48 bytes of which are for one socket and stay empty.
    const ASKED: usize = 56;

    impl Tables {
        /// Nothing when the kernel does not say it this way.
        pub(super) fn listening(&mut self, buffer: &mut Vec<u8>) -> Option<Vec<Socket>> {
            if self.is_missing {
                return None;
            }
            let found = self.ask(buffer);
            if found.is_none() {
                self.socket = None;
                self.is_missing = true;
            }
            found
        }

        fn ask(&mut self, buffer: &mut Vec<u8>) -> Option<Vec<Socket>> {
            let socket = match self.socket.take() {
                Some(socket) => socket,
                None => netlink::Socket::open(libc::NETLINK_SOCK_DIAG, 0).ok()?,
            };
            let mut sockets = Vec::new();
            for (protocol, number, state) in [
                (PortProtocol::Tcp, libc::IPPROTO_TCP, LISTEN),
                (PortProtocol::Udp, libc::IPPROTO_UDP, CLOSE),
            ] {
                for family in [libc::AF_INET, libc::AF_INET6] {
                    let mut question = [0; ASKED];
                    (question[0], question[1]) = (family as u8, number as u8);
                    question[4..8].copy_from_slice(&(1_u32 << state).to_ne_bytes());
                    let each = |body: &[u8]| {
                        sockets.extend(parse(body, protocol).filter(|socket| socket.listens));
                    };
                    socket.ask(QUESTION, &question, buffer, each).ok()?;
                }
            }
            self.socket = Some(socket);
            Some(sockets)
        }
    }

    /// Takes a `struct inet_diag_msg`.
    fn parse(body: &[u8], protocol: PortProtocol) -> Option<Socket> {
        let is_v4 = i32::from(*body.first()?) == libc::AF_INET;
        let state = *body.get(1)?;
        let port = |at| Some(u16::from_be_bytes([*body.get(at)?, *body.get(at + 1)?]));
        let ip = |at| address(body.get(at..at + if is_v4 { 4 } else { 16 })?);
        let remote = SocketAddr::new(ip(24)?, port(6)?);
        Some(Socket {
            protocol,
            local: SocketAddr::new(ip(8)?, port(4)?),
            remote,
            state: super::state(state),
            listens: super::listens(protocol, state, remote),
            owner: number(body, 68)?.into(),
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn says_the_same_as_the_files() {
            let _tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let _tcp6 = std::net::TcpListener::bind("[::]:0").unwrap();
            let _udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
            let me: Vec<_> = super::super::open_files(std::process::id())
                .unwrap()
                .filter_map(|file| super::super::socket_at(std::process::id(), file))
                .collect();
            // Other programs open and close sockets meanwhile.
            let mine = |sockets: Vec<Socket>| {
                let mut mine: Vec<_> = sockets.into_iter().collect();
                mine.retain(|socket| me.contains(&socket.owner));
                mine.sort_by_key(|socket| socket.owner);
                mine
            };
            let Some(asked) = Tables::default().listening(&mut Vec::new()) else {
                println!("this kernel does not tell its sockets");
                return;
            };
            let asked = mine(asked);
            assert!(asked.len() >= 3, "{asked:?}");
            assert_eq!(asked, mine(super::super::listening()));
        }

        #[test]
        fn a_short_answer_is_none() {
            assert_eq!(parse(&[2; 40], PortProtocol::Tcp), None);
            assert_eq!(parse(&[], PortProtocol::Udp), None);
        }
    }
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
    let state = u8::from_str_radix(fields.next()?, 16).ok()?;
    Some(Socket {
        protocol,
        local,
        remote,
        state: self::state(state),
        listens: listens(protocol, state, remote),
        owner: fields.nth(5)?.parse().ok()?,
    })
}

#[cfg(target_os = "linux")]
fn listens(protocol: PortProtocol, state: u8, remote: SocketAddr) -> bool {
    match protocol {
        PortProtocol::Tcp => state == 10,
        // UDP has no connections, but a socket can be tied to one other side.
        PortProtocol::Udp => remote.port() == 0,
    }
}

/// As `ss` and `netstat` call them.
#[cfg(target_os = "linux")]
fn state(state: u8) -> &'static str {
    match state {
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
    }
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
    let ip = if address.len() == 8 {
        self::address(&group(0)?)
    } else {
        self::address(&[group(0)?, group(1)?, group(2)?, group(3)?].concat())
    };
    Some(SocketAddr::new(ip?, port))
}

/// IPv4 on an IPv6 socket reads better as IPv4.
#[cfg(target_os = "linux")]
fn address(bytes: &[u8]) -> Option<std::net::IpAddr> {
    match bytes.len() {
        4 => Some(<[u8; 4]>::try_from(bytes).ok()?.into()),
        _ => {
            let bytes = <[u8; 16]>::try_from(bytes).ok()?;
            Some(std::net::IpAddr::from(bytes).to_canonical())
        }
    }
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
            let found = ports.read(&me, true, &mut Vec::new());
            let mine = found.iter().find(|port| port.port == number).unwrap();
            assert_eq!(mine.pid, Some(std::process::id()));
            assert_eq!(mine.process.as_deref(), Some("me"));
            assert_eq!(mine.address, "127.0.0.1");
        }
        drop(listener);
        // Another test can be starting a program right now, which holds the port until it runs.
        let is_gone = (0..500).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            ports
                .read(&me, true, &mut Vec::new())
                .iter()
                .all(|port| port.port != number)
        });
        assert!(is_gone);
    }
}
