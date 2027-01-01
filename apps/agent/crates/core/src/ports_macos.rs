//! The sockets of a Mac, with the process of each, as `netstat` gets them. Any user may ask.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use crate::PortProtocol;
use crate::ports::Socket;

/// What a part of the answer is about, from `sys/socketvar.h` of the kernel. A socket comes as
/// several of them, and the address is the first.
const ADDRESS: u32 = 0x10;
const SOCKET: u32 = 0x01;
const TCP: u32 = 0x20;

#[cfg(target_os = "macos")]
pub(crate) fn sockets() -> Vec<Socket> {
    let mut sockets = Vec::new();
    for (name, protocol) in [
        (c"net.inet.tcp.pcblist_n", PortProtocol::Tcp),
        (c"net.inet.udp.pcblist_n", PortProtocol::Udp),
    ] {
        sockets.extend(parse(&ask(name).unwrap_or_default(), protocol));
    }
    sockets
}

#[cfg(target_os = "macos")]
fn ask(name: &std::ffi::CStr) -> Option<Vec<u8>> {
    use std::ptr::null_mut;

    // The list can grow between two calls.
    for _ in 0..8 {
        let mut size = 0;
        // SAFETY: the name ends with a zero. Without a buffer, it only tells the size.
        let asked =
            unsafe { libc::sysctlbyname(name.as_ptr(), null_mut(), &mut size, null_mut(), 0) };
        if asked != 0 {
            return None;
        }
        size += 16 << 10;
        let mut answer = vec![0_u8; size];
        let buffer = answer.as_mut_ptr().cast();
        // SAFETY: as above, and the buffer has the size that it is given.
        let got = unsafe { libc::sysctlbyname(name.as_ptr(), buffer, &mut size, null_mut(), 0) };
        if got == 0 {
            answer.truncate(size);
            return Some(answer);
        }
    }
    None
}

/// Every part begins with its length and its kind, and the next one begins at a multiple of eight.
fn parse(answer: &[u8], protocol: PortProtocol) -> Vec<Socket> {
    let mut sockets: Vec<Socket> = Vec::new();
    let Some(head) = number(answer, 0) else {
        return sockets;
    };
    let mut left = answer.get(next(head)..).unwrap_or_default();
    // False after an address that says nothing, so that what follows is not taken for the one before.
    let mut is_known = false;
    while let (Some(length), Some(kind)) = (number(left, 0), number(left, 4)) {
        // The end is the head once more, which is shorter than any part with an address.
        let Some(part) = left.get(..length as usize).filter(|part| part.len() >= 32) else {
            break;
        };
        if kind == ADDRESS {
            let socket = address(part, protocol);
            is_known = socket.is_some();
            sockets.extend(socket);
        } else if let Some(socket) = sockets.last_mut().filter(|_| is_known) {
            match kind {
                SOCKET => socket.owner = number(part, 68).unwrap_or_default().into(),
                TCP => {
                    socket.state = state(number(part, 36).unwrap_or(u32::MAX));
                    socket.listens = socket.state == "LISTEN";
                }
                _ => {}
            }
        }
        left = left.get(next(length)..).unwrap_or_default();
    }
    sockets
}

fn next(length: u32) -> usize {
    (length as usize).next_multiple_of(8)
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// Nothing for a socket that has no port yet.
fn address(part: &[u8], protocol: PortProtocol) -> Option<Socket> {
    const IPV6: u8 = 2;

    // One that takes both kinds says so, and has an address of IPv6.
    let is_v4 = part.get(44)? & IPV6 == 0;
    let side = |port: usize, address: usize| {
        let port = u16::from_be_bytes(part.get(port..port + 2)?.try_into().ok()?);
        let bytes: [u8; 16] = part.get(address..address + 16)?.try_into().ok()?;
        let address = if is_v4 {
            let [.., a, b, c, d] = bytes;
            IpAddr::V4(Ipv4Addr::new(a, b, c, d))
        } else {
            IpAddr::V6(without_zone(bytes)).to_canonical()
        };
        Some(SocketAddr::new(address, port))
    };
    let (remote, local) = (side(16, 48)?, side(18, 64)?);
    (local.port() != 0).then_some(Socket {
        protocol,
        local,
        remote,
        state: "",
        // Those of TCP say it themselves.
        listens: protocol == PortProtocol::Udp && remote.port() == 0,
        owner: 0,
    })
}

/// The kernel keeps the number of the interface inside addresses that only work on one.
fn without_zone(mut bytes: [u8; 16]) -> Ipv6Addr {
    if Ipv6Addr::from(bytes).is_unicast_link_local() {
        (bytes[2], bytes[3]) = (0, 0);
    }
    bytes.into()
}

/// As `netstat` calls them.
fn state(state: u32) -> &'static str {
    match state {
        0 => "CLOSED",
        1 => "LISTEN",
        2 => "SYN_SENT",
        3 => "SYN_RCVD",
        4 => "ESTABLISHED",
        5 => "CLOSE_WAIT",
        6 => "FIN_WAIT_1",
        7 => "CLOSING",
        8 => "LAST_ACK",
        9 => "FIN_WAIT_2",
        10 => "TIME_WAIT",
        _ => "UNKNOWN",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One part, with numbers at some places.
    fn part(length: usize, kind: u32, fields: &[(usize, &[u8])]) -> Vec<u8> {
        let mut part = vec![0; length.next_multiple_of(8)];
        part[..4].copy_from_slice(&(length as u32).to_le_bytes());
        part[4..8].copy_from_slice(&kind.to_le_bytes());
        for (at, bytes) in fields {
            part[*at..at + bytes.len()].copy_from_slice(bytes);
        }
        part
    }

    #[test]
    fn finds_sockets_and_their_owners() {
        let head = part(24, 0, &[]);
        let mut link_local = [0; 16];
        link_local[..4].copy_from_slice(&[0xfe, 0x80, 0, 5]);
        link_local[15] = 7;
        let tcp = [
            head.clone(),
            part(
                104,
                ADDRESS,
                &[(18, &[0x1f, 0x90]), (44, &[1]), (76, &[127, 0, 0, 1])],
            ),
            part(104, SOCKET, &[(68, &1368_u32.to_le_bytes())]),
            part(32, 0x02, &[]),
            part(204, TCP, &[(36, &[1])]),
            // Without a port, so its owner belongs to nobody.
            part(104, ADDRESS, &[(44, &[1])]),
            part(104, SOCKET, &[(68, &[9])]),
            part(
                104,
                ADDRESS,
                &[
                    (16, &[1, 0xbb]),
                    (18, &[0xc0, 0x0b]),
                    (44, &[2]),
                    (48, &link_local),
                    (64, &link_local),
                ],
            ),
            part(104, SOCKET, &[(68, &[42])]),
            part(204, TCP, &[(36, &[4])]),
            head.clone(),
        ];
        let found = parse(&tcp.concat(), PortProtocol::Tcp);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].local, "127.0.0.1:8080".parse().unwrap());
        assert!(found[0].listens);
        assert_eq!(found[0].owner, 1368);
        assert_eq!(found[1].local, "[fe80::7]:49163".parse().unwrap());
        assert_eq!(found[1].remote, "[fe80::7]:443".parse().unwrap());
        assert_eq!((found[1].state, found[1].listens), ("ESTABLISHED", false));
        assert_eq!(found[1].owner, 42);

        let udp = [head, part(104, ADDRESS, &[(18, &[0, 53]), (44, &[2])])].concat();
        assert!(parse(&udp, PortProtocol::Udp)[0].listens);

        // Whatever is cut or wrong does not stop it.
        let all = tcp.concat();
        for end in 0..all.len() {
            parse(&all[..end], PortProtocol::Tcp);
        }
        assert!(parse(&[0xff; 64], PortProtocol::Tcp).is_empty());
    }
}
