//! Known amounts over a pair of virtual network cards, with the far end in a network namespace of
//! its own. Loopback would not do, the meter leaves it out.
#![cfg(target_os = "linux")]

use pocketop_traffic::Meter;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, Write};
use std::net::{
    IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket,
};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const NAMESPACE: &str = "pocketop-test";
const NEAR: Ipv4Addr = Ipv4Addr::new(10, 83, 1, 1);
const FAR: Ipv4Addr = Ipv4Addr::new(10, 83, 1, 2);
const NEAR_V6: Ipv6Addr = Ipv6Addr::new(0xfd83, 0, 0, 0, 0, 0, 0, 1);
const FAR_V6: Ipv6Addr = Ipv6Addr::new(0xfd83, 0, 0, 0, 0, 0, 0, 2);

/// Removes the namespace, and with it both network cards.
struct Network;

impl Network {
    fn new() -> Self {
        let _ = Command::new("ip")
            .args(["netns", "delete", NAMESPACE])
            .output();
        ip(&format!("netns add {NAMESPACE}"));
        let network = Self;
        ip(&format!(
            "link add pocketop0 type veth peer name pocketop1 netns {NAMESPACE}"
        ));
        ip(&format!("address add {NEAR}/24 dev pocketop0"));
        ip(&format!("address add {NEAR_V6}/64 dev pocketop0 nodad"));
        ip("link set pocketop0 up");
        ip(&format!(
            "-n {NAMESPACE} address add {FAR}/24 dev pocketop1"
        ));
        ip(&format!(
            "-n {NAMESPACE} address add {FAR_V6}/64 dev pocketop1 nodad"
        ));
        ip(&format!("-n {NAMESPACE} link set pocketop1 up"));
        // Goes nowhere, for packets to many addresses.
        ip(&format!("route add 10.84.0.0/16 via {FAR}"));
        network
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        ip(&format!("netns delete {NAMESPACE}"));
    }
}

fn ip(arguments: &str) {
    let status = Command::new("ip")
        .args(arguments.split(' '))
        .status()
        .unwrap();
    assert!(status.success(), "ip {arguments}");
}

/// Runs something in the namespace. Sockets stay in the namespace where they were made.
fn far<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    thread::spawn(|| {
        let namespace = File::open(format!("/run/netns/{NAMESPACE}")).unwrap();
        // SAFETY: takes a file descriptor, and changes only this thread.
        let result = unsafe { libc::setns(namespace.as_raw_fd(), libc::CLONE_NEWNET) };
        assert_eq!(result, 0, "{}", io::Error::last_os_error());
        work()
    })
    .join()
    .unwrap()
}

fn connect(near: IpAddr, far_ip: IpAddr) -> (TcpStream, TcpStream) {
    let listener = far(move || TcpListener::bind((far_ip, 0)).unwrap());
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (server, from) = listener.accept().unwrap();
    assert_eq!(from.ip(), near);
    (client, server)
}

fn udp(near: IpAddr, far_ip: IpAddr) -> (UdpSocket, UdpSocket) {
    let far = far(move || UdpSocket::bind((far_ip, 0)).unwrap());
    far.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    (UdpSocket::bind((near, 0)).unwrap(), far)
}

/// Down and up of this process by remote address.
type Counts = BTreeMap<Option<IpAddr>, (u64, u64)>;

fn read(meter: &mut Meter) -> Counts {
    let traffic = meter.read();
    let own = traffic.iter().filter(|t| t.pid == std::process::id());
    let counts: Counts = own.clone().map(|t| (t.remote, (t.down, t.up))).collect();
    assert_eq!(counts.len(), own.count(), "an address was listed twice");
    counts
}

/// Both ends are this process. So the near end sees what it exchanged with the far address, and
/// the far end the opposite with the near address.
fn expect(
    meter: &mut Meter,
    what: &str,
    (near, far): (IpAddr, IpAddr),
    sent: usize,
    received: usize,
    exchange: impl FnOnce(),
) {
    read(meter);
    let started = Instant::now();
    exchange();
    let counts = read(meter);
    println!("{what}: {counts:?} after {:?}", started.elapsed());
    let (sent, received) = (sent as u64, received as u64);
    let mut expected = Counts::new();
    expected.insert(Some(near), (sent, received));
    expected.insert(Some(far), (received, sent));
    assert_eq!(counts, expected, "{what}");
}

fn receive(mut from: &TcpStream, length: usize) {
    let mut buffer = vec![0; length];
    from.read_exact(&mut buffer).unwrap();
}

#[test]
#[ignore = "needs root"]
fn counts_what_was_sent() {
    let _network = Network::new();
    let started = Instant::now();
    let mut meter = Meter::start().unwrap_or_else(|reason| panic!("{reason}"));
    println!("started in {:?}", started.elapsed());

    let v4 = (IpAddr::V4(NEAR), IpAddr::V4(FAR));
    let v6 = (IpAddr::V6(NEAR_V6), IpAddr::V6(FAR_V6));
    for ips in [v4, v6] {
        tcp(&mut meter, ips);
        datagrams(&mut meter, ips);
    }
    unusual_tcp(&mut meter, v4);
    unusual_udp(&mut meter, v4);
    leaves_out_loopback(&mut meter);
    keeps_all_counts_while_read(&mut meter, v4);
    more_addresses_than_fit(&mut meter);
}

fn tcp(meter: &mut Meter, ips: (IpAddr, IpAddr)) {
    let (sent, received) = (3_000_000, 1_000_000);
    expect(meter, "TCP", ips, sent, received, || {
        let (mut client, mut server) = connect(ips.0, ips.1);
        thread::scope(|scope| {
            scope.spawn(|| {
                receive(&server, sent);
                (&server).write_all(&vec![1; received]).unwrap();
            });
            client.write_all(&vec![1; sent]).unwrap();
            receive(&client, received);
        });
        // Closing must not count.
        client.shutdown(Shutdown::Both).unwrap();
        assert_eq!(server.read(&mut [0]).unwrap(), 0);
    });
}

fn datagrams(meter: &mut Meter, ips: (IpAddr, IpAddr)) {
    expect(meter, "UDP", ips, 5 * 1200, 700, || {
        let (near, far) = udp(ips.0, ips.1);
        let mut buffer = [0; 2000];
        for _ in 0..3 {
            near.send_to(&[1; 1200], far.local_addr().unwrap()).unwrap();
            let (length, from) = far.recv_from(&mut buffer).unwrap();
            assert_eq!((length, from), (1200, near.local_addr().unwrap()));
        }
        near.connect(far.local_addr().unwrap()).unwrap();
        far.connect(near.local_addr().unwrap()).unwrap();
        for _ in 0..2 {
            near.send(&[1; 1200]).unwrap();
            assert_eq!(far.recv(&mut buffer).unwrap(), 1200);
        }
        far.send(&[1; 700]).unwrap();
        assert_eq!(near.recv(&mut buffer).unwrap(), 700);
    });
}

fn unusual_tcp(meter: &mut Meter, ips: (IpAddr, IpAddr)) {
    expect(meter, "only looked at", ips, 1000, 0, || {
        let (mut client, server) = connect(ips.0, ips.1);
        client.write_all(&[1; 1000]).unwrap();
        for _ in 0..3 {
            assert_ne!(server.peek(&mut [0; 1000]).unwrap(), 0);
        }
        receive(&server, 1000);
    });

    expect(meter, "one read of many parts", ips, 100_000, 0, || {
        let (mut client, server) = connect(ips.0, ips.1);
        thread::scope(|scope| {
            scope.spawn(|| {
                let mut buffer = vec![0_u8; 100_000];
                // SAFETY: the buffer has the given length.
                let length = unsafe {
                    let start = buffer.as_mut_ptr().cast();
                    libc::recv(server.as_raw_fd(), start, buffer.len(), libc::MSG_WAITALL)
                };
                assert_eq!(length, 100_000);
            });
            for _ in 0..100 {
                client.write_all(&[1; 1000]).unwrap();
                thread::sleep(Duration::from_millis(1));
            }
        });
    });

    // A write that is only partly accepted.
    read(meter);
    let (mut client, server) = connect(ips.0, ips.1);
    client.set_nonblocking(true).unwrap();
    let data = vec![1; 50_000_000];
    let mut accepted = 0;
    let error = loop {
        match client.write(&data) {
            Ok(length) => accepted += length,
            Err(e) => break e,
        }
    };
    assert_eq!(error.kind(), ErrorKind::WouldBlock);
    assert!(accepted < data.len());
    let up = read(meter)[&Some(ips.1)].1;
    println!("partly accepted: {up} of {}", data.len());
    assert_eq!(up, accepted as u64);
    drop((client, server));

    expect(meter, "sendfile and splice", ips, 200_000, 0, || {
        let (mut client, server) = connect(ips.0, ips.1);
        let mut file = temporary_file(200_000);
        thread::scope(|scope| {
            scope.spawn(|| splice(&server, 200_000));
            assert_eq!(io::copy(&mut file, &mut client).unwrap(), 200_000);
        });
    });
}

fn temporary_file(length: usize) -> File {
    // SAFETY: the name is a C string, and the kernel makes a new file descriptor.
    let mut file = unsafe {
        let fd = libc::memfd_create(c"pocketop-test".as_ptr(), 0);
        assert!(fd >= 0);
        File::from(OwnedFd::from_raw_fd(fd))
    };
    file.write_all(&vec![1; length]).unwrap();
    file.rewind().unwrap();
    file
}

/// Reads without copying to this process, through a pipe.
fn splice(from: &TcpStream, length: usize) {
    let (mut reader, writer) = io::pipe().unwrap();
    let mut done = 0;
    while done < length {
        let none = std::ptr::null_mut();
        // SAFETY: takes file descriptors and no offsets.
        let part = unsafe {
            libc::splice(
                from.as_raw_fd(),
                none,
                writer.as_raw_fd(),
                none,
                length - done,
                0,
            )
        };
        assert!(part > 0, "{}", io::Error::last_os_error());
        reader.read_exact(&mut vec![0; part as usize]).unwrap();
        done += part as usize;
    }
}

fn unusual_udp(meter: &mut Meter, ips: (IpAddr, IpAddr)) {
    expect(meter, "UDP, only looked at", ips, 500, 0, || {
        let (near, far) = udp(ips.0, ips.1);
        near.send_to(&[1; 500], far.local_addr().unwrap()).unwrap();
        let mut buffer = [0; 1000];
        for _ in 0..3 {
            assert_eq!(far.peek_from(&mut buffer).unwrap().0, 500);
        }
        assert_eq!(far.recv_from(&mut buffer).unwrap().0, 500);
        far.set_nonblocking(true).unwrap();
        assert!(far.recv_from(&mut buffer).is_err());
    });

    expect(meter, "IPv4 through an IPv6 socket", ips, 600, 300, || {
        let far = far(|| UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0)).unwrap());
        let near = UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0)).unwrap();
        let port = far.local_addr().unwrap().port();
        near.send_to(&[1; 600], (FAR.to_ipv6_mapped(), port))
            .unwrap();
        let mut buffer = [0; 1000];
        let (length, from) = far.recv_from(&mut buffer).unwrap();
        assert_eq!(length, 600);
        far.send_to(&[1; 300], from).unwrap();
        assert_eq!(near.recv_from(&mut buffer).unwrap().0, 300);
    });
}

fn leaves_out_loopback(meter: &mut Meter) {
    read(meter);
    for ip in [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ] {
        let listener = TcpListener::bind((ip, 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        client.write_all(&[1; 1000]).unwrap();
        receive(&listener.accept().unwrap().0, 1000);
    }
    assert_eq!(read(meter), Counts::new());
}

fn keeps_all_counts_while_read(meter: &mut Meter, ips: (IpAddr, IpAddr)) {
    read(meter);
    let connections: Vec<_> = (0..4).map(|_| connect(ips.0, ips.1)).collect();
    let stop = AtomicBool::new(false);
    let mut readings = Vec::new();
    let sent: usize = thread::scope(|scope| {
        let senders: Vec<_> = connections
            .iter()
            .map(|(client, server)| {
                scope.spawn(|| io::copy(&mut &*server, &mut io::sink()).unwrap());
                scope.spawn(|| {
                    let mut sent = 0;
                    while !stop.load(Ordering::Relaxed) {
                        sent += (&*client).write(&[1; 100]).unwrap();
                    }
                    sent
                })
            })
            .collect();
        let end = Instant::now() + Duration::from_secs(2);
        while Instant::now() < end {
            readings.push(read(meter));
        }
        stop.store(true, Ordering::Relaxed);
        let sent: usize = senders.into_iter().map(|s| s.join().unwrap()).sum();
        // A kernel can skip a program when threads compete for a processor. The next use of the
        // connection makes up for it.
        for (client, _) in &connections {
            thread::sleep(Duration::from_millis(20));
            assert_eq!((&*client).write(&[1; 100]).unwrap(), 100);
            thread::sleep(Duration::from_millis(20));
            client.shutdown(Shutdown::Write).unwrap();
        }
        sent + 100 * connections.len()
    });
    readings.push(read(meter));
    let (mut up, mut down) = (0, 0);
    for counts in &readings {
        up += counts.get(&Some(ips.1)).map_or(0, |counts| counts.1);
        down += counts.get(&Some(ips.0)).map_or(0, |counts| counts.0);
    }
    println!(
        "sent {sent}, counted {up} up and {down} down in {} readings",
        readings.len()
    );
    assert_eq!((up, down), (sent as u64, sent as u64));
}

fn more_addresses_than_fit(meter: &mut Meter) {
    read(meter);
    let socket = UdpSocket::bind((NEAR, 0)).unwrap();
    let mut sent = 0;
    for i in 0..5000 {
        let ip = Ipv4Addr::from(u32::from(Ipv4Addr::new(10, 84, 0, 1)) + i);
        sent += socket.send_to(&[1; 10], SocketAddr::from((ip, 9))).unwrap();
    }
    let counts = read(meter);
    let unknown = counts.get(&None).map_or(0, |counts| counts.1);
    println!(
        "{} addresses, {unknown} bytes without address",
        counts.len()
    );
    assert!(counts.len() > 3000 && unknown > 0);
    assert_eq!(
        counts.values().map(|counts| counts.1).sum::<u64>(),
        sent as u64
    );
}
