//! Runs the real collectors on whatever system the tests run on.

use std::{thread::sleep, time::Duration};

use pocketop_core::{Collector, Needs};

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
        "{:#?}\n{:#?}\n{:#?}\n{:#?}\n{:#?}\n{:#?}\n{:#?}\n{} processes",
        snapshot.cpu,
        snapshot.memory,
        snapshot.disks,
        snapshot.networks,
        snapshot.temperatures,
        snapshot.batteries,
        snapshot.gpus,
        snapshot.processes.len(),
    );
    let mut busiest = snapshot.processes.clone();
    busiest.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
    for process in busiest.iter().take(8) {
        println!("{:>6.1}% {} {}", process.cpu, process.user, process.name);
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
