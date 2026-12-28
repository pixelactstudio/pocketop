//! Counts in the kernel with eBPF programs. The meter only collects the sums.

mod programs;

use crate::{ADDRESSES, Totals};
use pocketop_bpf::asm;
use pocketop_bpf::btf::Btf;
use pocketop_bpf::sys::{self, HASH, LRU_HASH, Place};
use programs::{Bytes, Call, Key, Layout, Maps, TABLES};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::os::fd::{AsFd, OwnedFd};
use std::time::Duration;

/// TCP sockets that are remembered.
/// shortcut: when more than these are in use at the same time, what new connections receive is
/// counted wrongly, raise it when such a server is monitored.
const SOCKETS: u32 = 16384;
/// Threads that can be inside a function at once. An entry lives for less than a microsecond.
const INNER_CALLS: u32 = 1024;

/// Where to count what is sent, and what is received over UDP.
const CALLS: [(&str, Call); 6] = [
    ("tcp_sendmsg_locked", Call::TcpSend),
    // Only before Linux 6.5, for files that the kernel sends.
    ("do_tcp_sendpages", Call::TcpSend),
    ("udp_sendmsg", Call::UdpSend),
    ("udpv6_sendmsg", Call::UdpSendV6),
    ("udp_recvmsg", Call::UdpReceive),
    ("udpv6_recvmsg", Call::UdpReceive),
];

pub struct Meter {
    /// Open as long as the programs shall run.
    _running: Vec<OwnedFd>,
    /// Which map each table uses now.
    tables: OwnedFd,
    /// For each table the map that the programs fill, and an empty one.
    maps: [[OwnedFd; 2]; TABLES as usize],
}

impl Meter {
    pub fn start() -> Result<Self, String> {
        let description = std::fs::read("/sys/kernel/btf/vmlinux").map_err(|e| {
            format!(
                "This Linux kernel does not describe its data types (/sys/kernel/btf/vmlinux: \
                 {e}). Use a kernel with CONFIG_DEBUG_INFO_BTF, such as the standard kernel of \
                 your distribution, to see network use per process."
            )
        })?;
        let btf = Btf::parse(&description)
            .ok_or("Pocketop cannot read how this Linux kernel describes its data types.")?;
        let mut meter = Self::attach(&btf)?;
        match meter.sees_everything() {
            Ok(true) => Ok(meter),
            Ok(false) => Err(
                "This Linux kernel was built in a way that hides its network functions from \
                 Pocketop. Use the standard kernel of your distribution to see network use per \
                 process. In a container it also needs the process numbers of the host \
                 (--pid=host)."
                    .into(),
            ),
            Err(e) => Err(format!(
                "The network meter could not test itself over loopback: {e}. Allow local \
                 connections to 127.0.0.1 and ::1."
            )),
        }
    }

    fn attach(btf: &Btf) -> Result<Self, String> {
        let layout = Layout::new(btf).map_err(|missing| {
            format!("This Linux kernel is unknown to the network meter: it has no {missing}.")
        })?;
        let new_map =
            |kind, (key, value), entries| sys::create_map(kind, key, value, entries, None);
        let create = || -> io::Result<_> {
            let entry = (size_of::<Key>() as u32, size_of::<Bytes>() as u32);
            let table = || new_map(HASH, entry, ADDRESSES as u32);
            let maps = [[table()?, table()?], [table()?, table()?]];
            let inner = Some(maps[0][0].as_fd());
            let tables = sys::create_map(sys::ARRAY_OF_MAPS, 4, 4, TABLES, inner)?;
            for (index, [active, _]) in (0..).zip(&maps) {
                sys::use_map(tables.as_fd(), index, active.as_fd())?;
            }
            let sockets = new_map(LRU_HASH, programs::SOCKET, SOCKETS)?;
            let inner_calls = new_map(HASH, programs::INNER_CALL, INNER_CALLS)?;
            Ok((maps, tables, sockets, inner_calls))
        };
        let (maps, tables, sockets, inner_calls) = create().map_err(|e| refused("a map", &e))?;
        let shared = Maps {
            tables: tables.as_fd(),
            sockets: sockets.as_fd(),
            inner_calls: inner_calls.as_fd(),
        };

        let run = |name: &str, place, code: &[asm::Instruction]| {
            let program = sys::load_program(name, place, code).map_err(|(error, log)| match log {
                Some(log) => format!(
                    "The Linux kernel rejected a program of the network meter ({name}: {error}). \
                     Please report this with the following text.\n{log}"
                ),
                None => refused(name, &error),
            })?;
            sys::attach(program.as_fd(), place).map_err(|e| refused(name, &e))
        };
        let tcp_received = programs::tcp_received(&shared, &layout);
        let event = Place::Tracepoint(c"tcp_rcv_space_adjust");
        let mut running = vec![run("tcp_received", event, &tcp_received)?];
        for (name, call) in CALLS {
            // Not every kernel has all of them. The test finds out if one is missing that matters.
            let code = |function| programs::returned(call, function, &shared, &layout);
            if let Some(function) = btf.function(name)
                && let Some(code) = code(&function)
            {
                running.push(run(name, Place::Return(function.number), &code)?);
            }
        }
        Ok(Self {
            _running: running,
            tables,
            maps,
        })
    }

    /// Exchanges a little data with itself and looks if all of it was counted.
    fn sees_everything(&mut self) -> io::Result<bool> {
        // Different amounts, so that the sum tells if one is missing.
        const TCP: usize = 1000;
        const UDP: usize = 100;
        let mut used = vec![IpAddr::V4(Ipv4Addr::LOCALHOST)];
        exchange(used[0], TCP, UDP)?;
        let v6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
        // IPv6 can be switched off.
        if UdpSocket::bind((v6, 0)).is_ok() {
            exchange(v6, TCP, UDP)?;
            used.push(v6);
        }

        let mut counted = Vec::new();
        self.collect(|key, bytes| counted.push((key, bytes)));
        let expected = (TCP + UDP) as u64;
        Ok(used.into_iter().all(|ip| {
            counted.iter().any(|(key, bytes)| {
                key.pid == std::process::id()
                    && Ipv6Addr::from(key.address).to_canonical() == ip
                    // Another thread may use loopback, too.
                    && bytes.down >= expected
                    && bytes.up >= expected
            })
        }))
    }

    pub fn read(&mut self, totals: &mut Totals) {
        self.collect(|key, bytes| {
            let address = Ipv6Addr::from(key.address).into();
            totals.add(key.pid, address, bytes.down, bytes.up);
        });
    }

    /// Lets the programs go on with an empty map, then empties the full one. The kernel returns
    /// from the exchange when no program uses the old map any more, so no count gets lost.
    fn collect(&mut self, mut found: impl FnMut(Key, Bytes)) {
        for (table, maps) in (0..).zip(&mut self.maps) {
            // Then there is nothing to wait for. The second table is only for what did not fit. The
            // full map can have kept something when the kernel had no memory to empty it.
            if maps.iter().all(|map| sys::is_empty::<Key>(map.as_fd())) {
                continue;
            }
            // Otherwise the counts stay where they are until the next reading.
            if sys::use_map(self.tables.as_fd(), table, maps[1].as_fd()).is_ok() {
                maps.swap(0, 1);
                sys::empty_map(maps[1].as_fd(), ADDRESSES, &mut found);
            }
        }
    }
}

fn refused(what: &str, error: &io::Error) -> String {
    // SAFETY: always succeeds.
    let is_root = unsafe { libc::geteuid() } == 0;
    if error.kind() == ErrorKind::PermissionDenied && !is_root {
        "Network use per process needs more rights. Run the Pocketop service as root, or give it \
         the capabilities CAP_BPF and CAP_PERFMON."
            .into()
    } else {
        format!(
            "The Linux kernel refused {what} of the network meter: {error}. It needs Linux 5.11 \
             or newer, on ARM 6.4 or newer, and the capabilities CAP_BPF and CAP_PERFMON."
        )
    }
}

fn exchange(ip: IpAddr, tcp: usize, udp: usize) -> io::Result<()> {
    let timeout = Duration::from_secs(2);
    let mut buffer = vec![0; tcp];

    let listener = TcpListener::bind((ip, 0))?;
    let mut client = TcpStream::connect_timeout(&listener.local_addr()?, timeout)?;
    let (mut server, _) = listener.accept()?;
    server.set_read_timeout(Some(timeout))?;
    client.write_all(&buffer)?;
    server.read_exact(&mut buffer)?;

    let any: SocketAddr = (ip, 0).into();
    let (from, to) = (UdpSocket::bind(any)?, UdpSocket::bind(any)?);
    to.set_read_timeout(Some(timeout))?;
    from.send_to(&buffer[..udp], to.local_addr()?)?;
    to.recv_from(&mut buffer)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use asm::Instruction;
    use std::fs::File;

    #[test]
    fn programs_are_well_formed() {
        let Ok(description) = std::fs::read("/sys/kernel/btf/vmlinux") else {
            return;
        };
        let btf = Btf::parse(&description).unwrap();
        let layout = Layout::new(&btf).unwrap();
        let file = File::open("/dev/null").unwrap();
        let maps = Maps {
            tables: file.as_fd(),
            sockets: file.as_fd(),
            inner_calls: file.as_fd(),
        };
        check(&programs::tcp_received(&maps, &layout));
        for (name, call) in CALLS {
            let function = btf.function(name);
            assert!(function.is_some() || name == "do_tcp_sendpages", "{name}");
            if let Some(function) = function {
                assert_eq!(function.parameters[0], b"sk", "{name}");
                if call != Call::TcpSend {
                    assert_eq!(function.parameters[1], b"msg", "{name}");
                }
                check(&programs::returned(call, &function, &maps, &layout).unwrap());
            }
        }
    }

    /// What the verifier of the kernel demands and a mistake in the assembler would break.
    fn check(code: &[Instruction]) {
        const STACK: u8 = 10;
        assert_eq!(code.last().unwrap().code, 0x95, "ends with exit");
        let second_halves: Vec<usize> = (0..code.len())
            .filter(|&at| at > 0 && code[at - 1].code == 0x18)
            .collect();
        for (at, instruction) in code.iter().enumerate() {
            let (class, to) = (instruction.code & 7, instruction.registers & 15);
            let from = instruction.registers >> 4;
            let is_jump = class == 5 && !matches!(instruction.code, 0x85 | 0x95);
            if is_jump {
                let target = at as i64 + 1 + i64::from(instruction.offset);
                assert!(target > at as i64, "no loops, at {at}");
                assert!(
                    (target as usize) < code.len(),
                    "leaves the program, at {at}"
                );
                assert!(!second_halves.contains(&(target as usize)), "at {at}");
            }
            let on_stack = match class {
                1 => from == STACK,
                2 | 3 => to == STACK,
                _ => false,
            };
            if on_stack {
                let size = match instruction.code & 0x18 {
                    0x00 => 4,
                    0x08 => 2,
                    0x10 => 1,
                    _ => 8,
                };
                assert!((-512..0).contains(&instruction.offset), "at {at}");
                assert_eq!(instruction.offset % size, 0, "not aligned, at {at}");
            }
            if !matches!(class, 2 | 3 | 5) {
                assert_ne!(to, STACK, "writes the stack pointer, at {at}");
            }
        }
    }

    #[test]
    #[ignore = "needs root"]
    fn a_rejected_program_comes_with_the_reason() {
        let mut code = asm::Assembler::default();
        code.copy(asm::Register::R1, asm::Register::R2);
        code.exit();
        let place = Place::Tracepoint(c"tcp_rcv_space_adjust");
        let (error, log) = sys::load_program("wrong", place, &code.finish()).unwrap_err();
        let log = log.unwrap();
        println!("{error}\n{log}");
        assert!(log.contains("R2 !read_ok"));
    }

    /// With the needed rights it starts. What it counts then is tested in `tests/linux.rs`.
    #[test]
    fn says_what_is_missing() {
        if let Err(reason) = Meter::start() {
            println!("{reason}");
            assert!(
                reason.len() > 40 && !reason.contains("rejected"),
                "{reason}"
            );
        }
    }
}
