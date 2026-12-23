//! The events of the Windows provider `Microsoft-Windows-Kernel-Network`, as its manifest
//! describes them.

use std::net::IpAddr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transfer {
    pub pid: u32,
    pub remote: IpAddr,
    pub down: u64,
    pub up: u64,
}

/// Nothing for events about anything else than sent or received data.
pub fn parse(id: u16, version: u8, data: &[u8]) -> Option<Transfer> {
    // All of them start with PID, size, destination address and source address. The destination is
    // the remote end, but for received UDP packets it is this computer.
    let (received, remote_is_source, address_size) = match (id, version) {
        // TCP: sent, received.
        (10, 0) => (false, false, 4),
        (11, 0) => (true, false, 4),
        (26, 0) => (false, false, 16),
        (27, 0) => (true, false, 16),
        // UDP: sent, received.
        (42, 0) => (false, false, 4),
        (43, 0) => (true, true, 4),
        (58, 0) => (false, false, 16),
        (59, 0) => (true, true, 16),
        _ => return None,
    };
    let number = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let start = 8 + if remote_is_source { address_size } else { 0 };
    let address = data.get(start..start + address_size)?;
    let remote = match address_size {
        4 => IpAddr::from(<[u8; 4]>::try_from(address).ok()?),
        _ => IpAddr::from(<[u8; 16]>::try_from(address).ok()?),
    };
    let size = number(4)?.into();
    let (down, up) = if received { (size, 0) } else { (0, size) };
    Some(Transfer {
        pid: number(0)?,
        remote,
        down,
        up,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_both_ends_of_all_events() {
        let far: [IpAddr; 2] = ["192.0.2.1".parse().unwrap(), "2001:db8::1".parse().unwrap()];
        let near: [IpAddr; 2] = ["10.0.0.5".parse().unwrap(), "fd00::5".parse().unwrap()];
        let event = |destination: IpAddr, source: IpAddr| {
            let mut data = Vec::from(4321_u32.to_le_bytes());
            data.extend(1500_u32.to_le_bytes());
            for address in [destination, source] {
                match address {
                    IpAddr::V4(ip) => data.extend(ip.octets()),
                    IpAddr::V6(ip) => data.extend(ip.octets()),
                }
            }
            // Ports and what else follows.
            data.extend([0; 12]);
            data
        };
        for ((far, near), [tcp_sent, tcp_received, udp_sent, udp_received]) in far
            .into_iter()
            .zip(near)
            .zip([[10, 11, 42, 43], [26, 27, 58, 59]])
        {
            let transfer = |down, up| {
                Some(Transfer {
                    pid: 4321,
                    remote: far,
                    down,
                    up,
                })
            };
            assert_eq!(parse(tcp_sent, 0, &event(far, near)), transfer(0, 1500));
            assert_eq!(parse(tcp_received, 0, &event(far, near)), transfer(1500, 0));
            assert_eq!(parse(udp_sent, 0, &event(far, near)), transfer(0, 1500));
            assert_eq!(parse(udp_received, 0, &event(near, far)), transfer(1500, 0));
            // Connected, or a layout of the future.
            assert_eq!(parse(tcp_sent + 2, 0, &event(far, near)), None);
            assert_eq!(parse(tcp_sent, 1, &event(far, near)), None);
        }
        let data = event(near[1], far[1]);
        for end in 0..8 + 16 + 16 {
            assert_eq!(parse(59, 0, &data[..end]), None);
        }
    }
}
