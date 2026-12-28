//! Runs the real collectors on whatever system the tests run on.

use std::{thread::sleep, time::Duration};

use pocketop_core::actions::{end_process, restart_service};
use pocketop_core::{
    Collector, LogQuery, Needs, PortProtocol, Reader, ServiceState, TimeRange, logs,
    process_details, process_details_as,
};

const EVERYTHING: Needs = Needs {
    cpu: true,
    memory: true,
    disks: true,
    networks: true,
    temperatures: true,
    batteries: true,
    gpus: true,
    processes: true,
    services: true,
    containers: true,
    ports: true,
    fans: true,
    // Only the agent fills it in.
    busiest: false,
};

#[test]
fn reads_this_machine() {
    let mut collector = Collector::new().unwrap();
    let first = collector.collect(EVERYTHING);
    assert!(first.disks.iter().all(|disk| disk.read_rate == 0.0));
    assert!(
        first
            .networks
            .iter()
            .all(|network| network.down_rate == 0.0)
    );
    assert!(
        first
            .processes
            .iter()
            .all(|process| process.read_rate == 0.0)
    );

    // Keep one core busy, so this process must show CPU usage.
    let until = std::time::Instant::now() + Duration::from_millis(500);
    while std::time::Instant::now() < until {
        std::hint::black_box(0);
    }
    let snapshot = collector.collect(EVERYTHING);
    // Visible with `--nocapture`, to see what each system in CI reports.
    println!(
        "{:#?}\n{:#?}\n{:#?}\n{:#?}\n{:#?}\n{:#?}\n{:#?}\n{:#?}\n{} processes",
        snapshot.cpu,
        snapshot.memory,
        snapshot.disks,
        snapshot.networks,
        snapshot.temperatures,
        snapshot.fans,
        snapshot.batteries,
        snapshot.gpus,
        snapshot.processes.len(),
    );
    let mut busiest = snapshot.processes.clone();
    busiest.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
    for process in busiest.iter().take(8) {
        println!(
            "{:>6.1}% {} {} {:?} {:?}",
            process.cpu, process.user, process.name, process.service, process.container
        );
    }

    let cpu = snapshot.cpu.unwrap();
    assert!(!cpu.cores.is_empty());
    assert!(cpu.usage > 0.0 && cpu.usage <= 100.0, "{}", cpu.usage);
    assert!(cpu.cores.iter().all(|core| (0.0..=100.0).contains(core)));

    let memory = snapshot.memory.unwrap();
    assert!(memory.used > 0 && memory.used <= memory.total);
    assert!(memory.swap_used <= memory.swap_total);
    assert!(snapshot.uptime_secs > 0);

    assert!(!snapshot.disks.is_empty());
    assert!(snapshot.disks.iter().all(|disk| disk.used <= disk.total));
    assert!(snapshot.networks.iter().any(|network| network.physical));

    let me = snapshot
        .processes
        .iter()
        .find(|process| process.pid == std::process::id())
        .expect("the test process is listed");
    // It was busy all the time, but shares the machine with other tests.
    assert!(me.cpu > 20.0 && me.cpu < 400.0, "{}", me.cpu);
    assert!(me.memory > 0);
    assert!(!me.name.is_empty() && !me.command.is_empty() && !me.user.is_empty());
    assert!(me.parent.is_some());
    // Its own start time is close to now, in the same unit.
    let age = snapshot.time / 1000 - me.started as i64;
    assert!((-2..3600).contains(&age), "{age}");
}

#[test]
fn reads_services_containers_and_ports() {
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let mut collector = Collector::new().unwrap();
    collector.screen = EVERYTHING;
    collector.collect(EVERYTHING);
    let snapshot = collector.collect(EVERYTHING);

    let running = |state| {
        let services = snapshot.services.iter();
        services.filter(|service| service.state == state).count()
    };
    println!(
        "{} services: {} running, {} stopped, {} failed",
        snapshot.services.len(),
        running(ServiceState::Running),
        running(ServiceState::Stopped),
        running(ServiceState::Failed),
    );
    for service in snapshot
        .services
        .iter()
        .filter(|service| service.state != ServiceState::Stopped)
        .take(15)
    {
        println!("{service:?}");
    }
    for container in &snapshot.containers {
        println!("{container:?}");
    }
    println!("{} ports", snapshot.ports.len());
    for port in snapshot.ports.iter().take(15) {
        println!("{port:?}");
    }
    let mut groups: Vec<_> = snapshot
        .processes
        .iter()
        .filter_map(|process| process.service.as_ref())
        .collect();
    groups.sort();
    groups.dedup();
    println!("processes belong to {groups:?}");

    // A build in a container has no systemd.
    let has_services = cfg!(windows) || std::path::Path::new("/run/systemd/system").exists();
    if has_services {
        assert!(running(ServiceState::Running) > 0);
        assert!(!groups.is_empty());
        let described = |service: &&pocketop_core::Service| {
            !service.name.is_empty() && !service.description.is_empty()
        };
        assert!(snapshot.services.iter().filter(described).count() > 0);
        // Processes and services use the same names.
        assert!(snapshot.services.iter().any(|service| {
            service.pid.is_some_and(|pid| {
                snapshot.processes.iter().any(|process| {
                    let of_service = process.service.as_deref();
                    process.pid == pid
                        && of_service
                            .is_some_and(|names| names.split(", ").any(|n| n == service.name))
                })
            })
        }));
    }
    if cfg!(any(target_os = "linux", windows)) {
        for (protocol, address) in [
            (PortProtocol::Tcp, tcp.local_addr().unwrap()),
            (PortProtocol::Udp, udp.local_addr().unwrap()),
        ] {
            let port = snapshot
                .ports
                .iter()
                .find(|port| port.protocol == protocol && port.port == address.port())
                .expect("the open port is listed");
            assert_eq!(port.address, "127.0.0.1");
            assert_eq!(port.pid, Some(std::process::id()));
            assert!(port.process.is_some());
        }
    }
}

#[test]
fn looks_closely_at_this_process() {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = server.local_addr().unwrap();
    let _client = std::net::TcpStream::connect(address).unwrap();

    let details = process_details(std::process::id(), None).unwrap();
    println!("{details:#?}");
    assert!(details.program.unwrap().contains("collect"));
    assert!(details.command.contains("collect"));
    assert!(!details.parents.is_empty());
    if cfg!(any(target_os = "linux", windows)) {
        assert!(details.directory.is_some());
        assert!(details.threads.unwrap() > 0);
        assert!(details.ports.iter().any(|port| port.port == address.port()));
        let remote = address.to_string();
        let connection = details
            .connections
            .iter()
            .find(|connection| connection.remote == remote)
            .unwrap();
        assert_eq!(connection.state, "ESTABLISHED");
    }
    if cfg!(target_os = "linux") && std::path::Path::new("/run/systemd/system").exists() {
        assert!(details.group.unwrap().starts_with('/'));
    }
    assert_eq!(process_details(u32::MAX - 1, None), None);

    let mut collector = Collector::new().unwrap();
    let processes = collector.collect(EVERYTHING).processes;
    let me = processes
        .iter()
        .find(|process| process.pid == std::process::id())
        .unwrap();
    let show = |name: &str, command: &str| format!("{name}|{}", command.contains("collect"));
    let details = process_details_as(me.pid, me.started, show, &|| true).unwrap();
    assert_eq!(details.command, format!("{}|true", me.name));
    assert_eq!(
        process_details_as(me.pid, me.started - 100, show, &|| true),
        None
    );
}

#[test]
fn reads_the_newest_log_lines() {
    let query = LogQuery {
        limit: 5,
        ..LogQuery::default()
    };
    // Not every system has a log that this user may read, so this mostly shows what CI sees.
    match logs(&query) {
        Ok(lines) => {
            println!("{lines:#?}");
            assert!(lines.len() <= 5);
            assert!(lines.is_sorted_by_key(|line| line.time));
            assert!(lines.iter().all(|line| !line.source.is_empty()));
            if let Some(newest) = lines.last() {
                let after = LogQuery {
                    after: Some(newest.time),
                    ..query.clone()
                };
                let later = logs(&after).unwrap();
                assert!(later.iter().all(|line| line.time > newest.time));
                let before = LogQuery {
                    before: Some(newest.time + 1),
                    ..query.clone()
                };
                let earlier = logs(&before).unwrap();
                assert!(!earlier.is_empty(), "the newest one is before that");
                assert!(earlier.iter().all(|line| line.time <= newest.time));
            }
        }
        Err(reason) => println!("no log: {reason}"),
    }
    let now = pocketop_core::now();
    let range = TimeRange {
        from: now - 3_600_000,
        to: now,
    };
    let reader = Reader {
        show: &str::to_owned,
        is_wanted: &|| true,
        patience: Duration::from_secs(60),
        longest_message: 100,
        most_bytes: 100_000,
        advice: None,
    };
    match reader.activity(range, None) {
        Ok(minutes) => {
            println!("{minutes:?}");
            assert!(minutes.len() <= 61 && minutes.is_sorted_by_key(|minute| minute.time));
            assert!(minutes.iter().all(|m| m.warnings + m.errors <= m.lines));
        }
        Err(reason) => println!("no log: {reason}"),
    }
    if cfg!(windows) {
        assert!(logs(&query).is_ok_and(|lines| !lines.is_empty()));
        // Always there, and always running.
        let service = LogQuery {
            service: Some("EventLog".into()),
            ..query
        };
        let lines = logs(&service).unwrap();
        println!("{lines:#?}");
        assert!(!lines.is_empty());
    }
}

#[test]
fn ends_the_right_process_only() {
    let (program, arguments) = if cfg!(windows) {
        ("ping", ["-n", "60", "127.0.0.1"].as_slice())
    } else {
        ("sleep", ["60"].as_slice())
    };
    let mut child = std::process::Command::new(program)
        .args(arguments)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let started = Collector::new()
        .unwrap()
        .collect(EVERYTHING)
        .processes
        .iter()
        .find(|process| process.pid == child.id())
        .unwrap()
        .started;

    let refused = end_process(child.id(), started - 100, true).unwrap_err();
    println!("{refused}");
    assert!(child.try_wait().unwrap().is_none());
    end_process(child.id(), started, true).unwrap();
    assert!(!child.wait().unwrap().success());
    // The system, and this program.
    assert!(end_process(1, 0, true).is_err());
    assert!(end_process(std::process::id(), 0, true).is_err());
}

#[test]
fn a_missing_service_is_not_restarted() {
    let name = if cfg!(target_os = "linux") {
        "pocketop-does-not-exist.service"
    } else {
        "pocketop-does-not-exist"
    };
    let reason = restart_service(name).unwrap_err();
    println!("{reason}");
    assert!(!reason.is_empty());
}

#[test]
fn collects_only_what_is_needed() {
    let mut collector = Collector::new().unwrap();
    let snapshot = collector.collect(Needs {
        memory: true,
        ..Needs::default()
    });
    assert!(snapshot.memory.is_some());
    assert!(snapshot.cpu.is_none());
    assert!(snapshot.disks.is_empty());
    assert!(snapshot.networks.is_empty());
    assert!(snapshot.processes.is_empty());
}

#[test]
fn process_cpu_stays_correct_after_a_break() {
    let mut collector = Collector::new().unwrap();
    let with_processes = Needs {
        cpu: true,
        processes: true,
        ..Needs::default()
    };
    let without_processes = Needs {
        cpu: true,
        ..Needs::default()
    };
    collector.collect(with_processes);
    // One second at 50% of a core, while only the CPU is read.
    for _ in 0..4 {
        let until = std::time::Instant::now() + Duration::from_millis(125);
        while std::time::Instant::now() < until {
            std::hint::black_box(0);
        }
        sleep(Duration::from_millis(125));
        collector.collect(without_processes);
    }
    let me = collector
        .collect(with_processes)
        .processes
        .into_iter()
        .find(|process| process.pid == std::process::id())
        .unwrap();
    // Measured against the last CPU reading, this would be several hundred percent.
    // Other tests run in this process too, so the limit is loose.
    assert!(me.cpu < 250.0, "{}", me.cpu);
}
