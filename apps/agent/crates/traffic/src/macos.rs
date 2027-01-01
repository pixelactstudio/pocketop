//! On macOS, `nettop` tells what each connection has exchanged since it began. It comes with the
//! system, needs no rights, and also knows what programs send without a socket of the kernel, as
//! browsers do. What begins and ends between two readings is not seen.

use std::collections::HashMap;
use std::net::IpAddr;

/// What `nettop` prints first, for the columns that it is asked for.
const HEAD: &str = ",bytes_in,bytes_out,";

/// Received and sent, by process and connection.
type Flows = HashMap<(u32, String), (u64, u64)>;

#[cfg(target_os = "macos")]
pub struct Meter(Flows);

#[cfg(target_os = "macos")]
impl Meter {
    pub fn start() -> Result<Self, String> {
        look().map(Self)
    }

    pub fn read(&mut self, totals: &mut super::Totals) {
        if let Ok(now) = look() {
            add(&self.0, &now, totals);
            self.0 = now;
        }
    }
}

#[cfg(target_os = "macos")]
fn look() -> Result<Flows, String> {
    let output = std::process::Command::new("/usr/bin/nettop")
        // One look, as numbers, without names of addresses.
        .args(["-L", "1", "-n", "-x", "-J", "bytes_in,bytes_out"])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("Network use per process needs nettop: {error}"))?;
    parse(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| "Network use per process is missing: nettop gives no answer.".into())
}

/// A line for each process, such as `curl.1603,2898,520,`, and below it one for each connection,
/// such as `tcp4 192.0.2.7:49167<->192.0.2.1:443,2898,520,`.
fn parse(text: &str) -> Option<Flows> {
    let mut lines = text.lines();
    lines.find(|line| *line == HEAD)?;
    let mut flows = Flows::new();
    let mut process = None;
    for line in lines {
        let mut columns = line.rsplitn(4, ',').skip(1);
        let (Some(up), Some(down), Some(name)) = (columns.next(), columns.next(), columns.next())
        else {
            continue;
        };
        if !is_connection(name) {
            process = name.rsplit_once('.').and_then(|(_, pid)| pid.parse().ok());
        } else if let (Some(pid), Ok(down), Ok(up)) =
            (process, down.parse::<u64>(), up.parse::<u64>())
        {
            // A process can have several that look the same, such as `udp4 *:*<->*:*`.
            let flow: &mut (u64, u64) = flows.entry((pid, name.to_owned())).or_default();
            flow.0 += down;
            flow.1 += up;
        }
    }
    Some(flows)
}

fn is_connection(name: &str) -> bool {
    ["tcp4 ", "tcp6 ", "udp4 ", "udp6 "]
        .iter()
        .any(|start| name.starts_with(start))
        && name.contains("<->")
}

/// Takes what is new since the last look. Less than before counts as nothing: of several that look
/// the same, one has ended.
fn add(before: &Flows, now: &Flows, totals: &mut super::Totals) {
    for (key, (down, up)) in now {
        let (old_down, old_up) = before.get(key).copied().unwrap_or_default();
        let (pid, name) = key;
        totals.add(
            *pid,
            remote(name),
            down.saturating_sub(old_down),
            up.saturating_sub(old_up),
        );
    }
}

/// The address at the other end: `192.0.2.1:443`, or `2001:db8::1.443`. The unspecified one where
/// there is none.
fn remote(name: &str) -> IpAddr {
    let separator = if name.as_bytes().get(3) == Some(&b'4') {
        ':'
    } else {
        '.'
    };
    let other = name.rsplit_once("<->").map_or("", |(_, other)| other);
    let address = other.rsplit_once(separator).map_or("", |(ip, _)| ip);
    let address = address.split('%').next().unwrap_or_default();
    address.parse().unwrap_or(IpAddr::from([0, 0, 0, 0]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Totals;

    #[test]
    fn counts_what_is_new() {
        let look = |lines: &str| parse(&format!("{HEAD}\n{lines}")).unwrap();
        let before = look(
            "launchd.1,0,0,\ntcp4 *:22<->*:*,,,\n\
             My App, 2.10.77,500,50,\n\
             tcp4 192.0.2.7:49167<->192.0.2.1:443,500,50,\n\
             udp4 *:*<->*:*,10,10,\nudp4 *:*<->*:*,90,0,\n",
        );
        let now = look(
            "My App, 2.10.77,0,0,\n\
             tcp4 192.0.2.7:49167<->192.0.2.1:443,700,50,\n\
             tcp6 2001:db8::7.50000<->2001:db8::1.443,30,3,\n\
             tcp6 fe80::7%en0.50001<->fe80::1%en0.80,4,0,\n\
             udp4 *:*<->*:*,10,10,\n\
             curl.80,1,2,\n\
             tcp4 127.0.0.1:50002<->127.0.0.1:8080,9,9,\n\
             udp4 *:5353<->*:*,1,2,\n",
        );
        let mut totals = Totals::default();
        add(&before, &now, &mut totals);
        let mut found: Vec<_> = totals
            .take()
            .into_iter()
            .map(|one| (one.pid, one.remote, one.down, one.up))
            .collect();
        found.sort();
        let ip = |text: &str| Some(text.parse().unwrap());
        assert_eq!(
            found,
            [
                (77, ip("192.0.2.1"), 200, 0),
                (77, ip("2001:db8::1"), 30, 3),
                (77, ip("fe80::1"), 4, 0),
                (80, None, 1, 2),
            ]
        );
        assert_eq!(parse("nettop: some error"), None);
    }

    /// Through an address of this machine that is not a loopback one, so no network is needed.
    #[cfg(target_os = "macos")]
    #[test]
    fn counts_what_was_sent() {
        use std::io::{Read, Write};
        use std::net::{TcpListener, TcpStream, UdpSocket};

        // Sends nothing. It only chooses the address that the machine would use.
        let chooser = UdpSocket::bind("0.0.0.0:0").unwrap();
        chooser.connect("192.0.2.1:9").unwrap();
        let listener = TcpListener::bind((chooser.local_addr().unwrap().ip(), 0)).unwrap();
        let mut meter = crate::Meter::start().unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        let sent = 3_000_000;
        std::thread::scope(|scope| {
            scope.spawn(|| server.read_exact(&mut vec![0; sent]).unwrap());
            client.write_all(&vec![1; sent]).unwrap();
        });
        let (mut down, mut up) = (0, 0);
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(200));
            for one in meter.read() {
                if one.pid == std::process::id() {
                    down += one.down;
                    up += one.up;
                }
            }
        }
        println!("down {down}, up {up}");
        let expected = sent as u64..=sent as u64 * 11 / 10;
        assert!(
            expected.contains(&down) && expected.contains(&up),
            "{down} {up}"
        );
    }
}
