//! Known amounts between two addresses that the test adds to the loopback interface. They are not
//! loopback addresses, so the meter counts them.
#![cfg(windows)]

use pocketop_traffic::Meter;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

const V4: [&str; 2] = ["10.83.1.1", "10.83.1.2"];
const V6: [&str; 2] = ["fd83::1", "fd83::2"];

/// The loopback interface always has the number 1.
struct Addresses;

impl Addresses {
    fn new() -> Self {
        drop(Self);
        for (family, prefix, ips) in [("ipv4", "32", V4), ("ipv6", "128", V6)] {
            for ip in ips {
                let address = format!("{ip}/{prefix}");
                let output = Command::new("netsh")
                    .args(["interface", family, "add", "address", "1"])
                    .args([&address, "store=active"])
                    .output()
                    .unwrap();
                let text = String::from_utf8_lossy(&output.stdout);
                assert!(output.status.success(), "{address}: {text}");
            }
        }
        // Windows first checks that nobody else has them.
        for ip in V4.into_iter().chain(V6) {
            let end = Instant::now() + Duration::from_secs(20);
            while let Err(e) = UdpSocket::bind((ip, 0)) {
                assert!(Instant::now() < end, "{ip}: {e}");
                thread::sleep(Duration::from_millis(200));
            }
        }
        Self
    }
}

impl Drop for Addresses {
    fn drop(&mut self) {
        for (family, ips) in [("ipv4", V4), ("ipv6", V6)] {
            for ip in ips {
                let _ = Command::new("netsh")
                    .args(["interface", family, "delete", "address", "1"])
                    .args([ip, "store=active"])
                    .output();
            }
        }
    }
}

/// Down and up of this process by remote address.
type Counts = BTreeMap<IpAddr, (u64, u64)>;

/// Events arrive late. Waits until none came for a while.
fn read(meter: &mut Meter) -> Counts {
    let mut counts = Counts::new();
    let mut quiet_since = Instant::now();
    while quiet_since.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(100));
        for t in meter.read() {
            if t.pid == std::process::id()
                && let Some(remote) = t.remote
            {
                let count = counts.entry(remote).or_default();
                count.0 += t.down;
                count.1 += t.up;
                quiet_since = Instant::now();
            }
        }
    }
    counts
}

#[test]
#[ignore = "needs administrator rights"]
fn counts_what_was_sent() {
    let _addresses = Addresses::new();
    // The second start must end what the first one left behind.
    std::mem::forget(Meter::start().unwrap_or_else(|reason| panic!("{reason}")));
    let mut meter = Meter::start().unwrap_or_else(|reason| panic!("{reason}"));
    thread::sleep(Duration::from_secs(1));

    for [near, far] in [V4, V6] {
        let (near, far): (IpAddr, IpAddr) = (near.parse().unwrap(), far.parse().unwrap());

        read(&mut meter);
        let (from, to) = (udp(near), udp(far));
        let mut buffer = [0; 2000];
        for _ in 0..5 {
            from.send_to(&[1; 1200], to.local_addr().unwrap()).unwrap();
            assert_eq!(to.recv_from(&mut buffer).unwrap().0, 1200);
        }
        to.send_to(&[1; 700], from.local_addr().unwrap()).unwrap();
        assert_eq!(from.recv_from(&mut buffer).unwrap().0, 700);
        expect("UDP", &read(&mut meter), (near, far), 6000, 700);

        // Windows chooses the address of the near end, so it is the far one here, too.
        let (sent, received) = (3_000_000, 1_000_000);
        let listener = TcpListener::bind((far, 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut server, client_address) = listener.accept().unwrap();
        thread::scope(|scope| {
            scope.spawn(|| {
                server.read_exact(&mut vec![0; sent]).unwrap();
                server.write_all(&vec![1; received]).unwrap();
            });
            client.write_all(&vec![1; sent]).unwrap();
            client.read_exact(&mut vec![0; received]).unwrap();
        });
        let counts = read(&mut meter);
        let ends = (client_address.ip(), far);
        if ends.0 == ends.1 {
            println!("TCP: {counts:?}");
            let total = (sent + received) as u64;
            assert!(close(counts[&far].0, total), "down");
            assert!(close(counts[&far].1, total), "up");
        } else {
            expect("TCP", &counts, ends, sent as u64, received as u64);
        }
    }

    read(&mut meter);
    let (from, to) = (udp([127, 0, 0, 1].into()), udp([127, 0, 0, 1].into()));
    from.send_to(&[1; 1000], to.local_addr().unwrap()).unwrap();
    assert_eq!(read(&mut meter), Counts::new());
}

fn udp(ip: IpAddr) -> UdpSocket {
    let socket = UdpSocket::bind((ip, 0)).unwrap();
    let timeout = Some(Duration::from_secs(5));
    socket.set_read_timeout(timeout).unwrap();
    socket
}

/// Both ends are this process. So the near end sees what it exchanged with the far address, and
/// the far end the opposite with the near address.
fn expect(what: &str, counts: &Counts, (near, far): (IpAddr, IpAddr), sent: u64, received: u64) {
    println!("{what}: {counts:?}, sent {sent} and received {received}");
    for (ip, down, up) in [(far, received, sent), (near, sent, received)] {
        let counted = counts.get(&ip).copied().unwrap_or_default();
        assert!(close(counted.0, down), "{what}, down from {ip}");
        assert!(close(counted.1, up), "{what}, up to {ip}");
    }
}

fn close(counted: u64, expected: u64) -> bool {
    (expected..=expected + expected / 10).contains(&counted)
}
