//! Simulated machines, with a clock that only moves with the samples.

use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;

use pocketop_config::{Period, Size};
use pocketop_core::{
    GroupBy, HistoryQuery, Metric, ProcessEnd, ProcessUsage, Reading, RemoteUsage, Run, Scan,
    TimeRange, UsageQuery, UsageTotal,
};

use super::*;

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// Start of a quarter hour.
const START: i64 = 1_800_000_000_000;
const MB: u64 = 1 << 20;

/// A directory that is removed at the end of the test.
struct Directory(PathBuf);

impl Directory {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("pocketop-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file(&self) -> PathBuf {
        self.0.join("history.db")
    }

    fn open(&self, limits: &History) -> Store {
        Store::open(&self.file(), limits).unwrap()
    }

    /// The files as they are at this moment, as if the machine had crashed.
    fn copy(&self, name: &str) -> Self {
        let copy = Self::new(name);
        for file in ["history.db", "history.db-wal"] {
            let _ = fs::copy(self.0.join(file), copy.0.join(file));
        }
        copy
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn range(from: i64, to: i64) -> TimeRange {
    TimeRange { from, to }
}

const ALL: TimeRange = TimeRange {
    from: 0,
    to: i64::MAX,
};

fn process(pid: u32, name: &str) -> ProcessUsage {
    ProcessUsage {
        pid,
        started: START as u64 / 1000 - 1000,
        name: name.into(),
        command: format!("/usr/bin/{name} --run").into(),
        user: "me".into(),
        ..ProcessUsage::default()
    }
}

fn scan(start: i64, end: i64, processes: Vec<ProcessUsage>) -> Sample {
    Sample {
        start,
        end,
        scan: Some(Scan {
            start,
            end,
            processes,
            remotes: Vec::new(),
            ended: Vec::new(),
        }),
        ..Sample::default()
    }
}

fn reading(start: i64, end: i64, value: f64) -> Sample {
    Sample {
        start,
        end,
        readings: vec![Reading {
            metric: Metric::CpuUsed,
            label: String::new(),
            value,
        }],
        scan: None,
    }
}

fn event(time: i64, kind: EventKind) -> Event {
    Event {
        time,
        kind,
        severity: Severity::Info,
        subject: "it".into(),
        message: time.to_string(),
        about: None,
    }
}

/// Amounts of everything, or of one group.
fn amounts<'a>(totals: impl IntoIterator<Item = &'a UsageTotal>) -> [u64; 5] {
    totals.into_iter().fold([0; 5], |sum, total| {
        [
            sum[0] + total.cpu_ms,
            sum[1] + total.read_bytes,
            sum[2] + total.written_bytes,
            sum[3] + total.down_bytes,
            sum[4] + total.up_bytes,
        ]
    })
}

fn named<'a>(totals: &'a [UsageTotal], name: &str) -> &'a UsageTotal {
    totals.iter().find(|total| total.name == name).unwrap()
}

fn check_file(store: &Store) {
    let sql = "PRAGMA integrity_check";
    let result: String = store.db.query_row(sql, [], |row| row.get(0)).unwrap();
    assert_eq!(result, "ok");
}

fn count(store: &Store, table: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {table}");
    store.db.query_row(&sql, [], |row| row.get(0)).unwrap()
}

/// Reproducible numbers that look random.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % limit
    }
}

/// A machine with processes that come and go.
struct Machine {
    random: Random,
    time: i64,
    processes: Vec<ProcessUsage>,
    next_pid: u32,
    /// Processes that do something in each scan, and those that start and end within it.
    active: usize,
    short_lived: usize,
    remotes: u32,
    readings: usize,
    /// Amounts of all scans by their end.
    recorded: Vec<(i64, [u64; 5])>,
    by_app: HashMap<String, u64>,
}

impl Machine {
    fn new(processes: u32, active: usize, short_lived: usize, remotes: u32) -> Self {
        let mut random = Random(42);
        let processes = (0..processes)
            .map(|pid| ProcessUsage {
                memory: random.below(64) * random.below(64) * random.below(1024) * 4096,
                service: pid.is_multiple_of(3).then(|| format!("unit-{}.service", pid / 9).into()),
                parent: Some(1),
                command: format!("/usr/lib/app-{}/bin/app --type=worker --id={pid} --config /etc/app/config.toml", pid / 3).into(),
                ..process(pid + 1, &format!("app-{}", pid / 3))
            })
            .collect::<Vec<_>>();
        Self {
            random,
            time: START,
            next_pid: processes.len() as u32 + 1,
            processes,
            active,
            short_lived,
            remotes,
            readings: 30,
            recorded: Vec::new(),
            by_app: HashMap::new(),
        }
    }

    fn scan(&mut self, start: i64, end: i64) -> Scan {
        let random = &mut self.random;
        for process in &mut self.processes {
            process.cpu_ms = 0;
            process.read_bytes = 0;
            process.written_bytes = 0;
            process.down_bytes = 0;
            process.up_bytes = 0;
        }
        for turn in 0..self.active {
            // Half of the work is always done by the same processes.
            let count = self.processes.len() as u64;
            let index = if turn % 2 == 0 {
                turn as u64
            } else {
                random.below(count)
            };
            let process = &mut self.processes[index as usize];
            process.cpu_ms += 1 + random.below(500);
            process.memory = (process.memory + random.below(64) * 4096).min(4 << 30);
            if turn % 4 == 0 {
                process.read_bytes += random.below(1 << 22);
                process.written_bytes += random.below(1 << 24);
            }
            if turn % 6 == 0 {
                process.down_bytes += random.below(1 << 24);
                process.up_bytes += random.below(1 << 18);
            }
        }
        // Now and then something is restarted.
        if random.below(20) == 0 {
            let index = random.below(self.processes.len() as u64) as usize;
            self.processes[index].pid = self.next_pid;
            self.processes[index].started = end as u64 / 1000;
            self.next_pid += 1;
        }
        let mut processes = self.processes.clone();
        for _ in 0..self.short_lived {
            let name = ["cc1plus", "sh", "ld", "make", "sed"][random.below(5) as usize];
            processes.push(ProcessUsage {
                started: end as u64 / 1000 - 1,
                cpu_ms: random.below(900),
                written_bytes: random.below(1 << 20),
                memory: random.below(20_000) * 4096,
                command: format!("/usr/bin/{name} -O2 -std=c++20 -I/usr/include -Isrc -DNDEBUG -fPIC -Wall -Wextra -c src/module/file-{}.cpp -o target/file.o", self.next_pid).into(),
                ..process(self.next_pid, name)
            });
            self.next_pid += 1;
        }
        let mut sum = [0; 5];
        for process in &processes {
            let one = Usage::of(process, 1).amounts;
            sum = std::array::from_fn(|index| sum[index] + one[index]);
            *self.by_app.entry(process.name.to_string()).or_default() += process.cpu_ms;
        }
        self.recorded.push((end, sum));
        let remotes = (0..self.remotes)
            .map(|_| RemoteUsage {
                name: "browser".into(),
                // Some hosts are used much more than others.
                address: {
                    let spread = 1 + random.below(12);
                    let host = random.below(1 << spread) as u32;
                    if host.is_multiple_of(2) {
                        Ipv4Addr::from(0x0808_0000 + host).into()
                    } else {
                        let network = 0x2a00_1450_4001_0800_u128 + u128::from(host);
                        Ipv6Addr::from(network << 64 | u128::from(host * 7919)).into()
                    }
                },
                down_bytes: random.below(1 << 20),
                up_bytes: random.below(1 << 14),
            })
            .collect();
        Scan {
            start,
            end,
            processes,
            remotes,
            ended: Vec::new(),
        }
    }

    /// The next 10 seconds, and every 30 seconds a scan.
    fn sample(&mut self) -> Sample {
        let start = self.time;
        self.time += 10 * SECOND;
        let end = self.time;
        let readings = (0..self.readings)
            .map(|index| Reading {
                metric: [Metric::CpuCoreUsed, Metric::DiskRead, Metric::Temperature][index % 3],
                label: format!("label-{}", index / 3),
                value: match index % 9 {
                    1 | 4 => 0.0,
                    2 | 5 => 40.0 + self.random.below(20) as f64,
                    _ => self.random.below(1_000_000) as f64 / 10_007.0,
                },
            })
            .collect();
        let scan = (end % (30 * SECOND) == 0).then(|| self.scan(end - 30 * SECOND, end));
        Sample {
            start,
            end,
            readings,
            scan,
        }
    }

    /// Records until a moment, with a flush per minute.
    fn run(&mut self, store: &mut Store, until: i64) {
        while self.time < until {
            store.record(self.sample());
            if self.time % MINUTE == 0 {
                store.flush().unwrap();
            }
        }
    }

    fn total(&self, from: i64, to: i64) -> [u64; 5] {
        self.recorded
            .iter()
            .filter(|(end, _)| *end > from && *end <= to)
            .fold([0; 5], |sum, (_, one)| {
                std::array::from_fn(|index| sum[index] + one[index])
            })
    }
}

use crate::blob::Usage;

fn short_limits(days: u64) -> History {
    History {
        raw: Period::seconds(3600),
        minute: Period::seconds(6 * 3600),
        quarter_hour: Period::days(days),
        ..History::default()
    }
}

#[test]
fn nothing_is_lost_or_counted_twice() {
    let directory = Directory::new("sums");
    let mut store = directory.open(&short_limits(2));
    let mut machine = Machine::new(40, 12, 3, 8);
    let end = START + 30 * HOUR + 7 * MINUTE;
    machine.run(&mut store, end);

    let usage = |from, to| store.usage(range(from, to), GroupBy::App, None).unwrap();
    // All tiers are in use.
    assert!((120..=150).contains(&count(&store, "scan_raw")));
    assert!((360..=390).contains(&count(&store, "scan_minute")));
    assert_eq!(count(&store, "scan_quarter"), 30 * 4);

    let all = usage(0, i64::MAX);
    assert_eq!(amounts(&all), machine.total(0, i64::MAX));
    for (app, cpu) in &machine.by_app {
        let found = all.iter().find(|total| total.name == *app);
        assert_eq!(found.map_or(0, |total| total.cpu_ms), *cpu, "{app}");
    }
    for by in [GroupBy::User, GroupBy::Service, GroupBy::Container] {
        let totals = store.usage(ALL, by, None).unwrap();
        assert_eq!(amounts(&totals), machine.total(0, i64::MAX), "{by:?}");
    }

    // Exact down to a scan where the raw rows are still there, to a minute, and to 15 minutes.
    for (from, to) in [
        (end - 47 * MINUTE + 30 * SECOND, end - 90 * SECOND),
        (end - 5 * HOUR - 3 * MINUTE, end - 30 * SECOND),
        (START + 45 * MINUTE, end - 3 * HOUR + MINUTE),
        (START, START + 15 * MINUTE),
    ] {
        assert_eq!(amounts(&usage(from, to)), machine.total(from, to));
    }

    // The same in steps, whichever tier they come from.
    let addresses = store.usage(ALL, GroupBy::Remote, None).unwrap();
    let address = addresses.iter().find(|total| total.name != "other");
    let address = &*address.unwrap().name;
    for (from, to, points) in [
        (START, end, 400),
        (START, end, 1),
        (START + 5 * MINUTE, end - 90 * SECOND, 37),
        (end - 47 * MINUTE + 30 * SECOND, end - 90 * SECOND, 500),
        (end - 5 * HOUR - 3 * MINUTE, end, 200),
    ] {
        let range = range(from, to);
        for (by, name) in [
            (GroupBy::App, "app-0"),
            (GroupBy::App, "cc1plus"),
            (GroupBy::User, "me"),
            (GroupBy::Service, "unit-1.service"),
            (GroupBy::Remote, address),
        ] {
            let query = UsageQuery {
                range,
                by,
                names: vec!["other".into(), name.into(), name.into(), "nobody".into()],
                points,
            };
            let series = store.usage_over(&query).unwrap();
            let names: Vec<_> = series.iter().map(|series| &*series.name).collect();
            assert_eq!(names, [name, "nobody"]);
            let totals = store.usage(range, by, None).unwrap();
            let total = totals.iter().find(|total| total.name == name);
            let expected = total.map_or([0; 5], |total| amounts([total]));
            let series_points = &series[0].points;
            assert!((1..=points as usize).contains(&series_points.len()));
            assert!(series_points.is_sorted_by(|a, b| a.time < b.time));
            let sum = series_points.iter().fold([0; 5], |sum, point| {
                let point = [
                    point.cpu_ms,
                    point.read_bytes,
                    point.written_bytes,
                    point.down_bytes,
                    point.up_bytes,
                ];
                std::array::from_fn(|kind| sum[kind] + point[kind])
            });
            for (sum, expected) in sum.into_iter().zip(expected) {
                // Fractions of the first and the last row are added up in another order.
                assert!(
                    sum.abs_diff(expected) <= 1,
                    "{by:?} {name}: {sum} {expected}"
                );
            }
            let lasting: u64 = series_points.iter().map(|point| point.lasting).sum();
            assert!(lasting.abs_diff((to - from) as u64) < 500, "{lasting}");
            let memory: f64 = series_points
                .iter()
                .map(|point| point.memory as f64 * point.lasting as f64)
                .sum();
            let average = total.map_or(0, |total| total.memory_average);
            let found = (memory / lasting as f64) as u64;
            assert!(
                found.abs_diff(average) <= 1 + average / 1000,
                "{found} {average}"
            );
        }
    }

    // Where only quarter hours are left, a part of one counts in proportion.
    let whole = machine.total(START, START + 15 * MINUTE);
    let third = amounts(&usage(START, START + 5 * MINUTE));
    for (part, whole) in third.into_iter().zip(whole) {
        // Each app is rounded on its own.
        assert!(part.abs_diff(whole / 3) < 30, "{part} {whole}");
    }
    assert!(usage(end, end + HOUR).is_empty());
    assert!(usage(end, START).is_empty(), "the wrong way round");
}

#[test]
fn rows_expire_by_age_and_nothing_stays_behind() {
    let directory = Directory::new("expiry");
    let mut store = directory.open(&short_limits(2));
    let mut machine = Machine::new(20, 6, 4, 5);
    machine.readings = 5;
    let end = START + 80 * HOUR;
    machine.run(&mut store, end);

    let quarters = count(&store, "scan_quarter");
    assert!((192..=194).contains(&quarters), "two days: {quarters}");
    assert_eq!(quarters, count(&store, "metrics_quarter"));
    let raw = count(&store, "metrics_raw");
    assert!((360..=540).contains(&raw), "an hour: {raw}");
    let newest = store.newest().unwrap().unwrap();
    assert!((end - HOUR..=end).contains(&newest));
    let oldest = store.oldest().unwrap().unwrap();
    assert!((end - 49 * HOUR..=end - 47 * HOUR).contains(&oldest));
    // Processes go with the minutes.
    let sessions = count(&store, "session");
    assert!(sessions < 7 * 120 * 4 + 200, "{sessions}");
    let running: i64 = store
        .db
        .query_row(
            "SELECT count(*) FROM session WHERE ended = ?1",
            [write::RUNNING],
            |row| row.get(0),
        )
        .unwrap();
    assert!((20..=24).contains(&running), "{running}");
    assert_eq!(
        amounts(&store.usage(ALL, GroupBy::App, None).unwrap()),
        machine.total(oldest, end)
    );

    // Texts that nothing refers to are removed as well.
    store.record(scan(end, end + 30 * SECOND, vec![process(1, "last")]));
    store.record(scan(
        end + 20 * DAY,
        end + 20 * DAY + 30 * SECOND,
        vec![process(1, "last")],
    ));
    for quarter in 0..120 {
        let start = end + 20 * DAY + quarter * 15 * MINUTE;
        store.record(scan(start, start + 30 * SECOND, vec![process(1, "last")]));
        store.record(reading(start, start + 30 * SECOND, 1.0));
        store.flush().unwrap();
    }
    let start = end + 40 * DAY;
    for quarter in 0..120 {
        let start = start + quarter * 15 * MINUTE;
        store.record(scan(start, start + 30 * SECOND, vec![process(1, "last")]));
        store.record(reading(start, start + 30 * SECOND, 1.0));
        store.flush().unwrap();
    }
    assert!(count(&store, "scan_quarter") <= 120);
    assert_eq!(count(&store, "app"), 1);
    assert_eq!(count(&store, "series"), 1);
}

#[test]
fn a_crash_neither_repeats_nor_skips_averages() {
    let mut directory = Directory::new("crash");
    let mut store = directory.open(&short_limits(2));
    let mut machine = Machine::new(20, 6, 2, 3);
    // At any point: within a quarter hour, right at its end, and just after it.
    for (index, minutes) in [7, 15, 16, 44, 45, 46, 130].into_iter().enumerate() {
        machine.run(&mut store, START + minutes * MINUTE);
        // This one is lost with the crash.
        let time = machine.time;
        store.record(scan(time, time + 30 * SECOND, vec![process(1, "lost")]));

        // Go on with a copy, as the agent does when it starts again.
        let copy = directory.copy(&format!("crash-{index}"));
        store = copy.open(&short_limits(2));
        directory = copy;
        let totals = store.usage(ALL, GroupBy::App, None).unwrap();
        assert_eq!(amounts(&totals), machine.total(0, i64::MAX));
    }
    machine.run(&mut store, START + 200 * MINUTE);
    let totals = store.usage(ALL, GroupBy::App, None).unwrap();
    assert_eq!(amounts(&totals), machine.total(0, i64::MAX));
    assert_eq!(count(&store, "scan_quarter"), 13);
    check_file(&store);
    // Processes that ran the whole time are not listed again after each start.
    let first: i64 = store
        .db
        .query_row(
            "SELECT count(*) FROM session WHERE appeared < ?1 AND ended = ?2",
            [START + MINUTE, write::RUNNING],
            |row| row.get(0),
        )
        .unwrap();
    assert!(first >= 10, "{first}");
}

#[test]
fn a_clock_that_jumps_confuses_nothing() {
    let directory = Directory::new("clock");
    let mut store = directory.open(&History::default());
    let mut machine = Machine::new(20, 6, 0, 0);
    machine.run(&mut store, START + 50 * MINUTE);
    // Back into quarter hours that have been averaged.
    machine.time = START + 20 * MINUTE;
    machine.run(&mut store, START + 70 * MINUTE);
    // Ahead and far back, for a moment.
    machine.time = START + DAY;
    machine.run(&mut store, START + DAY + 2 * MINUTE);
    machine.time = 90 * MINUTE;
    machine.run(&mut store, 92 * MINUTE);
    machine.time = START + 72 * MINUTE;
    machine.run(&mut store, START + 120 * MINUTE);

    let recorded = |from, to| amounts(&store.usage(range(from, to), GroupBy::App, None).unwrap());
    let all = START + 121 * MINUTE;
    assert_eq!(recorded(START, all), machine.total(START, all));
    let part = (START + 10 * MINUTE, START + 40 * MINUTE);
    assert_eq!(recorded(part.0, part.1), machine.total(part.0, part.1));

    // A scan that ends before it starts counts, but not for long.
    let time = START + 120 * MINUTE;
    let mut app = process(9, "app");
    app.cpu_ms = 77;
    store.record(scan(time, time - 10 * SECOND, vec![app]));
    let totals = store.usage(range(START, all), GroupBy::App, None).unwrap();
    assert_eq!(named(&totals, "app").cpu_ms, 77);

    // Years ahead for two minutes, in which everything looks expired. Only a little is removed.
    machine.time = START + 5000 * DAY;
    machine.run(&mut store, START + 5000 * DAY + 2 * MINUTE);
    machine.time = START + 125 * MINUTE;
    machine.run(&mut store, START + 145 * MINUTE);
    let totals = store.usage(
        range(START + 75 * MINUTE, START + 119 * MINUTE),
        GroupBy::App,
        None,
    );
    let expected = machine.total(START + 75 * MINUTE, START + 119 * MINUTE);
    assert_eq!(amounts(&totals.unwrap()), expected);
}

#[test]
fn time_asleep_is_a_gap_and_averages_count_real_time() {
    let directory = Directory::new("sleep");
    let mut store = directory.open(&History::default());
    let mut time = START;
    let mut record = |store: &mut Store, length: i64, value: f64| {
        store.record(reading(time, time + length, value));
        time += length;
    };
    // Awake for ten minutes at 10, then one sample that spans the night, then 50.
    for _ in 0..60 {
        record(&mut store, 10 * SECOND, 10.0);
    }
    record(&mut store, 8 * HOUR, 50.0);
    for _ in 0..119 {
        record(&mut store, 10 * SECOND, 50.0);
    }
    record(&mut store, 10 * SECOND, 90.0);
    for _ in 0..60 {
        record(&mut store, 15 * SECOND, 50.0);
    }
    store.flush().unwrap();

    let ask = |points, from, to| {
        let query = HistoryQuery {
            range: range(from, to),
            points,
            metrics: vec![Metric::CpuUsed],
        };
        store.history(&query).unwrap().remove(0).points
    };
    let one = ask(1, START, time);
    assert_eq!(one.len(), 1);
    // 10 minutes at 10, 35 at 50, and 10 seconds at 90.
    let expected = (600.0 * 10.0 + 2100.0 * 50.0 + 10.0 * 90.0) / 2710.0;
    assert!((one[0].average - expected).abs() < 0.01, "{one:?}");
    assert_eq!(one[0].peak, 90.0);

    let night = ask(1000, START, time);
    assert!(night.iter().all(|point| {
        point.time < START + 10 * MINUTE || point.time > START + 8 * HOUR + 9 * MINUTE
    }));
}

#[test]
fn history_takes_the_tier_that_fits_and_fills_from_coarser_ones() {
    let directory = Directory::new("history");
    let mut store = directory.open(&short_limits(2));
    let end = START + 12 * HOUR;
    let mut time = START;
    while time < end {
        // One spike per hour.
        let value = if time % HOUR == 10 * SECOND {
            100.0
        } else {
            20.0
        };
        store.record(reading(time, time + 10 * SECOND, value));
        time += 10 * SECOND;
        if time % MINUTE == 0 && time < end {
            store.flush().unwrap();
        }
    }
    let ask = |points, from, to| {
        let query = HistoryQuery {
            range: range(from, to),
            points,
            metrics: vec![Metric::CpuUsed, Metric::SwapUsed],
        };
        let mut series = store.history(&query).unwrap();
        assert_eq!(series.len(), 1, "there is no swap");
        let points = series.remove(0).points;
        assert!(points.is_sorted_by_key(|point| point.time));
        assert!(points.iter().all(|point| (from..to).contains(&point.time)));
        points
    };
    // Raw, one point per sample, with the last minute that was not written yet.
    let raw = ask(61, end - 10 * MINUTE, end);
    assert_eq!(raw.len(), 60);
    assert_eq!(raw[59].time, end - 10 * SECOND);
    // Merged.
    let merged = ask(100, end - 50 * MINUTE, end);
    assert!((90..=100).contains(&merged.len()), "{}", merged.len());
    // Minutes.
    let minutes = ask(241, end - 4 * HOUR, end);
    assert_eq!(minutes.len(), 240);
    let spikes = minutes.iter().filter(|point| point.peak == 100.0);
    assert_eq!(spikes.count(), 4);
    let spike = minutes.iter().find(|point| point.peak == 100.0).unwrap();
    assert!((spike.average - (100.0 + 5.0 * 20.0) / 6.0).abs() < 0.001);
    // No gaps where only minutes and quarter hours are left.
    let all = ask(2000, START, end);
    assert!((1990..=2000).contains(&all.len()), "{}", all.len());
    let step = 12 * HOUR / 1999 + 1;
    assert!(all.windows(2).all(|two| two[1].time - two[0].time <= step));
}

#[test]
fn a_chart_shows_the_past_at_its_time() {
    let directory = Directory::new("on-time");
    let mut store = directory.open(&short_limits(2));
    // Readings never start at a full minute.
    let mut time = START + 4 * SECOND;
    let end = START + 12 * HOUR;
    let busy = |time| (START + 6 * HOUR..START + 6 * HOUR + 15 * MINUTE).contains(&time);
    while time < end {
        let value = if busy(time) { 80.0 } else { 0.0 };
        store.record(reading(time, time + 10 * SECOND, value));
        time += 10 * SECOND;
        if time % MINUTE < 10 * SECOND {
            store.flush().unwrap();
        }
    }
    // From quarter hours, minutes and samples.
    for step in [15 * MINUTE, 5 * MINUTE, MINUTE, 30 * SECOND] {
        let span = (step * 1000).min(12 * HOUR);
        let from = (START + 6 * HOUR - span / 2).max(START);
        let query = HistoryQuery {
            range: range(from, from + span),
            points: (span / step + 1) as u32,
            metrics: vec![Metric::CpuUsed],
        };
        let points = store.history(&query).unwrap().remove(0).points;
        assert_eq!(points.len() as i64, span / step, "{step}");
        for point in points {
            let expected = if busy(point.time) { 80.0 } else { 0.0 };
            // A row can reach a few seconds into the next step.
            let near = (point.average - expected).abs() <= 80.0 * 10_000.0 / step as f64;
            assert!(near, "{step} {} {}", point.time - START, point.average);
        }
    }

    // Where the busy time ends, a few seconds of it are still in the range. They hardly count.
    let query = HistoryQuery {
        range: range(START + 6 * HOUR + 15 * MINUTE, START + 9 * HOUR),
        points: 12,
        metrics: vec![Metric::CpuUsed],
    };
    let first = store.history(&query).unwrap()[0].points[0].average;
    assert!(first < 2.0, "{first}");
}

#[test]
fn processes_at_any_moment() {
    let directory = Directory::new("processes");
    let mut store = directory.open(&short_limits(2));
    let end = START + 12 * HOUR;
    let mut time = START;
    while time < end {
        let mut busy = process(1, "busy");
        busy.cpu_ms = 100;
        busy.memory = 30 * MB;
        busy.service = Some("busy.service".into());
        let mut large = process(2, "large");
        large.memory = 900 * MB;
        let mut processes = vec![
            busy,
            large,
            process(3, "tiny"),
            process(4, "kworker/1:2-events"),
        ];
        // Runs for a while in the middle.
        if (START + HOUR..START + 11 * HOUR + 30 * MINUTE).contains(&time) {
            processes.push(process(5, "visitor"));
        }
        store.record(scan(time, time + 30 * SECOND, processes));
        time += 30 * SECOND;
        if time % MINUTE == 0 && time < end {
            store.flush().unwrap();
        }
    }
    let at = |time| store.processes_at(time).unwrap().unwrap();
    let names = |found: &pocketop_core::ProcessesAt| {
        let mut names: Vec<_> = found.processes.iter().map(|p| p.name.clone()).collect();
        names.sort();
        names.join(" ")
    };

    let raw = at(end - 40 * MINUTE);
    assert!(raw.exact);
    assert_eq!(
        raw.range,
        range(end - 40 * MINUTE - 30 * SECOND, end - 40 * MINUTE)
    );
    assert_eq!(names(&raw), "busy kworker large tiny visitor");
    let find = |found: &pocketop_core::ProcessesAt, name: &str| {
        let found = found.processes.iter().find(|p| p.name == name);
        found.unwrap().clone()
    };
    let busy = find(&raw, "busy");
    assert_eq!((busy.pid, busy.cpu_ms, busy.memory), (1, 100, 30 * MB));
    assert_eq!(busy.command, "/usr/bin/busy --run");
    assert_eq!(busy.service.as_deref(), Some("busy.service"));
    assert_eq!(find(&raw, "large").memory, 900 * MB, "idle, but large");
    assert_eq!(find(&raw, "tiny").pid, 3, "idle and small, but there");
    assert_eq!(names(&at(end - 10 * MINUTE)), "busy kworker large tiny");

    let minute = at(end - 4 * HOUR);
    assert!(minute.exact);
    assert_eq!(minute.range.to - minute.range.from, MINUTE);
    assert_eq!(names(&minute), "busy kworker large tiny visitor");
    assert_eq!(find(&minute, "busy").cpu_ms, 200);

    let quarter = at(START + 20 * MINUTE);
    assert!(!quarter.exact);
    assert_eq!(
        quarter.range,
        range(START + 15 * MINUTE, START + 30 * MINUTE)
    );
    let busy = find(&quarter, "busy");
    assert_eq!((busy.pid, busy.cpu_ms, busy.memory), (0, 3000, 30 * MB));

    // Not flushed yet, and outside of what was recorded.
    assert_eq!(at(end).range.to, end);
    assert_eq!(at(end + DAY).range.to, end);
    assert_eq!(at(0).range.from, START);
    let empty = Directory::new("processes-empty");
    assert_eq!(empty.open(&short_limits(2)).processes_at(START), Ok(None));
}

#[test]
fn bursts_are_bounded_and_still_add_up() {
    let directory = Directory::new("burst");
    // Fewer than the machine has, so that some are cut.
    let limits = History {
        names: 512,
        ..short_limits(2)
    };
    let mut store = directory.open(&limits);
    let mut machine = Machine::new(700, 650, 3000, 400);
    machine.run(&mut store, START + 32 * MINUTE);

    let totals = store.usage(ALL, GroupBy::App, None).unwrap();
    assert_eq!(amounts(&totals), machine.total(0, i64::MAX));
    // These all fit, so their sums are exact although most processes are not listed.
    for app in ["cc1plus", "sh", "ld", "make", "sed"] {
        assert_eq!(named(&totals, app).cpu_ms, machine.by_app[app]);
    }
    let listed = count(&store, "session");
    assert!(listed < 700 + 64 * 20, "{listed}");
    let largest: i64 = store
        .db
        .query_row("SELECT max(length(data)) FROM scan_raw", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert!(largest < 12_000, "{largest}");
}

#[test]
fn the_config_says_how_many_are_listed_by_name() {
    /// Processes, apps and addresses in the newest row of a table.
    fn listed(store: &Store, table: &str) -> [usize; 3] {
        let sql = format!("SELECT data FROM {table} ORDER BY id DESC LIMIT 1");
        let data: Vec<u8> = store.db.query_row(&sql, [], |row| row.get(0)).unwrap();
        let mut listed = [0; 3];
        crate::blob::read_totals(&data, |item| {
            listed[match item {
                crate::blob::Item::Process(..) => 0,
                crate::blob::Item::App(..) => 1,
                crate::blob::Item::Remote(..) => 2,
            }] += 1;
        })
        .unwrap();
        listed
    }

    for names in [64, 3000] {
        let directory = Directory::new(&format!("names-{names}"));
        let limits = History {
            names,
            ..History::default()
        };
        let mut store = directory.open(&limits);
        let processes = (1..=8000).map(|pid| ProcessUsage {
            cpu_ms: pid.into(),
            ..process(pid, &format!("app-{pid}"))
        });
        let mut sample = scan(START, START + 30 * SECOND, processes.collect());
        sample
            .scan
            .as_mut()
            .unwrap()
            .remotes
            .extend((0..2000u32).map(|host| RemoteUsage {
                name: "browser".into(),
                address: Ipv4Addr::from(0x0101_0000 + host).into(),
                down_bytes: host.into(),
                up_bytes: 1,
            }));
        store.record(sample);
        // Ends the quarter hour.
        store.record(scan(START + 15 * MINUTE, START + 16 * MINUTE, Vec::new()));
        store.flush().unwrap();

        // "other" can come on top, so one more.
        let about = |wanted: usize, found: usize| (wanted..=wanted + 1).contains(&found);
        let [processes, apps, addresses] = listed(&store, "scan_minute");
        assert_eq!(processes, names);
        assert!(about(names / 2, apps), "{apps}");
        assert!(about(names / 5, addresses), "{addresses}");
        let [processes, apps, _] = listed(&store, "scan_quarter");
        assert_eq!(processes, 0);
        assert!(about(names / 2, apps), "{apps}");
        let totals = store.usage(ALL, GroupBy::App, None).unwrap();
        assert_eq!(amounts(&totals)[0], (1..=8000).sum::<u64>());
    }
}

#[test]
fn addresses_are_bounded_with_the_rest_in_other() {
    let directory = Directory::new("remotes");
    let mut store = directory.open(&short_limits(2));
    let mut sums = [0; 2];
    for turn in 0..64 {
        let start = START + turn * 30 * SECOND;
        let mut sample = scan(start, start + 30 * SECOND, vec![process(1, "browser")]);
        for host in 0..500u32 {
            let large = host < 5;
            let down = if large { 1 << 20 } else { u64::from(host) };
            sums[0] += down;
            sums[1] += 1;
            sample.scan.as_mut().unwrap().remotes.push(RemoteUsage {
                name: "browser".into(),
                // As a socket for both kinds of addresses reports them.
                address: Ipv4Addr::from(0x0101_0100 + host).to_ipv6_mapped().into(),
                down_bytes: down,
                up_bytes: 1,
            });
        }
        store.record(sample);
        if turn < 63 {
            store.flush().unwrap();
        }
    }
    let totals = store.usage(ALL, GroupBy::Remote, None).unwrap();
    let [.., down, up] = amounts(&totals);
    assert_eq!([down, up], sums);
    assert_eq!(totals[0].down_bytes, 64 << 20);
    assert_eq!(named(&totals, "1.1.1.4").down_bytes, 64 << 20);
    assert!(named(&totals, "other").down_bytes > 0);
}

#[test]
fn totals_of_one_program() {
    let directory = Directory::new("one-program");
    let mut store = directory.open(&short_limits(2));
    // The first scan ends up in the file, the second one is still waiting.
    for turn in 0..2 {
        let start = START + turn * 30 * SECOND;
        let mut sample = scan(
            start,
            start + 30 * SECOND,
            vec![process(1, "browser"), process(2, "mail")],
        );
        sample.scan.as_mut().unwrap().processes[1].cpu_ms = 50;
        for (name, host) in [("browser", 1), ("browser", 2), ("mail", 2)] {
            sample.scan.as_mut().unwrap().remotes.push(RemoteUsage {
                name: name.into(),
                address: Ipv4Addr::new(1, 1, 1, host).into(),
                down_bytes: 1000,
                up_bytes: 10,
            });
        }
        store.record(sample);
        if turn == 0 {
            store.flush().unwrap();
        }
    }
    let mail = store.usage(ALL, GroupBy::Remote, Some("mail")).unwrap();
    assert_eq!(mail.len(), 1);
    assert_eq!((&*mail[0].name, mail[0].down_bytes), ("1.1.1.2", 2000));
    let apps = store.usage(ALL, GroupBy::App, Some("mail")).unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!((&*apps[0].name, apps[0].cpu_ms), ("mail", 100));
    assert!(
        store
            .usage(ALL, GroupBy::Remote, Some("nothing"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn runs_go_from_start_to_end() {
    let directory = Directory::new("runs");
    let mut store = directory.open(&short_limits(2));
    let end = START + 40 * MINUTE;
    // Whole pages, as the store counts them.
    let memory = |scan: i64| 50 * MB + scan as u64 * 16 * 1024;
    for start in (START..end).step_by(30_000) {
        let mut processes = vec![process(1, "server"), process(9, "mail")];
        // Moved to a service later, which is no new process.
        if start >= START + 10 * MINUTE {
            processes[0].service = Some("server.service".into());
        }
        if start < START + 5 * MINUTE {
            processes.push(ProcessUsage {
                started: START as u64 / 1000 - 500,
                ..process(2, "server")
            });
        }
        for process in &mut processes {
            process.cpu_ms = 100;
            process.memory = memory((start - START) / 30_000);
        }
        store.record(scan(start, start + 30_000, processes));
        store.flush().unwrap();
    }
    let runs = store.runs(ALL, "server", 9).unwrap();
    let first = Run {
        pid: 1,
        started: START - 1_000_000,
        ended: None,
        exact: false,
        cpu_ms: 8_000,
        memory_peak: memory(79),
    };
    let second = Run {
        pid: 2,
        started: START - 500_000,
        ended: Some(START + 5 * MINUTE),
        exact: false,
        cpu_ms: 1_000,
        memory_peak: memory(9),
    };
    assert_eq!(runs, [second.clone(), first.clone()]);
    let later = range(START + 20 * MINUTE, end);
    assert_eq!(store.runs(later, "server", 9).unwrap(), [first]);
    assert_eq!(store.runs(ALL, "server", 1).unwrap(), [second]);
    assert!(store.runs(ALL, "server", 0).unwrap().is_empty());
    assert!(store.runs(ALL, "nothing", 9).unwrap().is_empty());
}

#[test]
fn an_end_is_exact_only_when_somebody_saw_it() {
    let directory = Directory::new("ends");
    let mut store = directory.open(&short_limits(2));
    let at = |scan: i64| START + scan * 30 * SECOND;
    let seen = ["crashed", "ended", "busy"];
    let processes = |count: usize| {
        let all = (1..).zip(seen).take(count);
        all.map(|(pid, name)| process(pid, name)).collect()
    };
    store.record(scan(at(0), at(1), processes(3)));
    store.flush().unwrap();
    let mut second = scan(at(1), at(2), processes(0));
    // It did something in the time before it ended, so the scan has it.
    let ended = second.scan.as_mut().unwrap();
    ended.processes.push(ProcessUsage {
        cpu_ms: 100,
        ..process(3, "busy")
    });
    let end = |pid, time| ProcessEnd {
        pid,
        started: process(pid, "").started,
        time,
    };
    // Nobody has seen the last one before.
    ended.ended = vec![end(1, at(1) + 4_321), end(3, at(1) + 5), end(7, at(1))];
    store.record(second);
    store.record(scan(at(2), at(3), vec![process(4, "other")]));
    store.flush().unwrap();

    let last = |store: &Store, name| {
        let runs = store.runs(ALL, name, 9).unwrap();
        assert_eq!(runs.len(), 1, "{name}");
        (runs[0].ended, runs[0].exact)
    };
    assert_eq!(last(&store, "crashed"), (Some(at(1) + 4_321), true));
    assert_eq!(last(&store, "busy"), (Some(at(1) + 5), true));
    assert_eq!(last(&store, "ended"), (Some(at(1)), false));
    assert_eq!(last(&store, "other"), (None, false));

    // The machine went off, and another agent goes on later.
    drop(store);
    let mut store = directory.open(&short_limits(2));
    store.record(scan(at(100), at(101), Vec::new()));
    store.flush().unwrap();
    assert_eq!(last(&store, "other"), (Some(at(3)), false));
}

#[test]
fn what_started_and_ended_in_a_range_and_where_nothing_was_recorded() {
    let directory = Directory::new("lived");
    let mut store = directory.open(&short_limits(2));
    let at = |scan: i64| START + scan * 30 * SECOND;
    assert_eq!(store.processes_since().unwrap(), None);
    let new = ProcessUsage {
        started: at(1) as u64 / 1000,
        ..process(2, "new")
    };
    store.record(scan(
        at(0),
        at(1),
        vec![process(1, "old"), process(3, "shell")],
    ));
    // Also while it still waits in memory.
    assert_eq!(store.processes_since().unwrap(), Some(at(0)));
    // The same process as before under another name, which is no end.
    let changed = process(3, "editor");
    store.record(scan(at(1), at(2), vec![process(1, "old"), new, changed]));
    store.flush().unwrap();
    // Off for a while.
    let still = vec![process(1, "old"), process(3, "editor")];
    store.record(scan(at(10), at(11), still));
    store.flush().unwrap();

    assert_eq!(store.processes_since().unwrap(), Some(at(0)));
    let lived = store.lived(range(at(1), at(8)), 100).unwrap();
    assert_eq!(lived.len(), 1, "{lived:?}");
    assert_eq!((lived[0].name.as_str(), lived[0].started), ("new", at(1)));
    assert_eq!((lived[0].ended, lived[0].exact), (Some(at(2)), false));
    let gap = Gap {
        range: range(at(2), at(10)),
        scanned: at(2),
    };
    assert_eq!(store.gaps(range(at(0), at(11))).unwrap(), [gap]);
    let starts = store.starts(range(at(0), at(8))).unwrap();
    assert_eq!(starts[&("new".to_owned(), String::new())], 1);
}

/// Records two processes that run all the time, with a clock that is wrong by some time for a while
/// or from then on, and returns what is known about the first.
fn runs_with(name: &str, steps: &[(i64, i64)]) -> Vec<Run> {
    let directory = Directory::new(name);
    let mut store = directory.open(&short_limits(2));
    // Real time since the start, up to when the clock is ahead by how much.
    let mut real = 0;
    for (until, shift) in steps {
        while real < *until {
            let start = START + real + shift;
            let mut one = process(1, "server");
            one.started = ((START - HOUR + shift) / 1000) as u64;
            one.cpu_ms = 100;
            store.record(scan(
                start,
                start + 30 * SECOND,
                vec![one, process(9, "mail")],
            ));
            store.flush().unwrap();
            real += 30 * SECOND;
        }
    }
    store.runs(ALL, "server", 9).unwrap()
}

#[test]
fn a_run_stays_one_when_its_start_moves() {
    let (first, second, third) = (10 * MINUTE, 20 * MINUTE, 30 * MINUTE);
    for (index, shift) in [
        SECOND,
        -SECOND,
        10 * SECOND,
        -10 * SECOND,
        3 * MINUTE,
        -3 * MINUTE,
        30 * MINUTE,
        -30 * MINUTE,
        -5 * HOUR,
    ]
    .into_iter()
    .enumerate()
    {
        let runs = runs_with(&format!("moved-{index}"), &[(first, 0), (second, shift)]);
        assert_eq!(runs.len(), 1, "{shift}: {runs:?}");
        assert_eq!(
            (runs[0].started, runs[0].cpu_ms),
            (START - HOUR + shift, 4_000)
        );
        assert_eq!(runs[0].ended, None);
        // And back again.
        let steps = [(first, 0), (second, shift), (third, 0)];
        let runs = runs_with(&format!("back-{index}"), &steps);
        assert_eq!(runs.len(), 1, "{shift}: {runs:?}");
        assert_eq!((runs[0].started, runs[0].cpu_ms), (START - HOUR, 6_000));
    }
}

#[test]
fn another_process_with_the_same_pid_is_another_run() {
    let directory = Directory::new("again");
    let mut store = directory.open(&short_limits(2));
    let mut record = |start: i64, started: i64| {
        let server = ProcessUsage {
            started: (started / 1000) as u64,
            ..process(1, "server")
        };
        store.record(scan(start, start + 30 * SECOND, vec![server]));
        store.flush().unwrap();
        store.runs(ALL, "server", 9).unwrap().len()
    };
    // From before the first record.
    assert_eq!(record(START, START - HOUR), 1);
    assert_eq!(record(START + 30 * SECOND, START - HOUR), 1);
    // Restarted right away.
    assert_eq!(record(START + 60 * SECOND, START + 61 * SECOND), 2);
    // After a restart of the machine, with the agent a little later.
    let later = START + 10 * MINUTE;
    assert_eq!(record(later, later - 20 * SECOND), 3);
    // After one with a clock that goes back.
    let earlier = START + 9 * MINUTE;
    record(later + 30 * SECOND, later - 20 * SECOND);
    assert_eq!(record(earlier, earlier - 5 * SECOND), 4);
}

#[test]
fn many_runs_are_cut_to_the_newest() {
    let directory = Directory::new("many");
    let mut store = directory.open(&short_limits(2));
    for scans in 0..100 {
        let start = START + scans * 30 * SECOND;
        let processes = (0..10).map(|number| ProcessUsage {
            started: (start / 1000 + number) as u64,
            // Not in the order of time.
            ..process(((scans * 7_919 + number * 31) % 30_000) as u32 + 1, "tool")
        });
        store.record(scan(start, start + 30 * SECOND, processes.collect()));
        store.flush().unwrap();
    }
    let runs = store.runs(ALL, "tool", 500).unwrap();
    assert_eq!(runs.len(), 200);
    let starts: Vec<_> = runs.iter().map(|run| run.started).collect();
    assert!(starts.is_sorted_by(|a, b| a > b), "newest first");
    assert_eq!(starts[199], START + 80 * 30 * SECOND);
    assert_eq!(store.runs(ALL, "tool", 7).unwrap(), runs[..7]);
}

#[test]
fn memory_has_a_real_average_and_peak() {
    let directory = Directory::new("memory");
    let mut store = directory.open(&short_limits(2));
    // Two processes of one app that are large in turns, for half of the time.
    for turn in 0..120 {
        let start = START + turn * 30 * SECOND;
        let mut processes = vec![process(1, "app"), process(2, "app"), process(3, "rest")];
        if turn < 60 {
            processes[turn as usize % 2].memory = 1000 * MB;
        }
        store.record(scan(start, start + 30 * SECOND, processes));
    }
    store.flush().unwrap();
    let totals = store.usage(ALL, GroupBy::App, None).unwrap();
    let app = named(&totals, "app");
    assert_eq!(app.memory_average, 500 * MB);
    // Half an hour of quarter hours has the real peak, not the sum of both.
    assert_eq!(app.memory_peak, 1000 * MB);
}

/// Rows of processes that have ended fill the file. They go with the details that name them, so
/// that the averages stay.
#[test]
fn many_short_processes_do_not_cost_the_averages() {
    let directory = Directory::new("churn");
    let limits = History {
        max_size: Size(7 * MB),
        ..History::default()
    };
    let mut store = directory.open(&limits);
    let mut machine = Machine::new(200, 20, 0, 0);
    let end = START + 3 * HOUR;
    while machine.time < end {
        let next = machine.time + MINUTE;
        // Each process runs for a minute, long enough to get a row of its own.
        for process in &mut machine.processes {
            process.pid = machine.next_pid;
            process.started = machine.time as u64 / 1000;
            machine.next_pid += 1;
        }
        machine.run(&mut store, next);
        assert!(store.size() <= 7 * MB, "{}", store.size());
    }
    assert_eq!(count(&store, "scan_quarter"), 3 * 4 - 1);
    let totals = store.usage(ALL, GroupBy::App, None).unwrap();
    assert_eq!(amounts(&totals), machine.total(0, i64::MAX));
}

#[test]
fn the_size_limit_holds_and_every_tier_survives() {
    let directory = Directory::new("size");
    let limits = History {
        max_size: Size(7 * MB),
        ..History::default()
    };
    let mut store = directory.open(&limits);
    let mut machine = Machine::new(120, 100, 10, 60);
    let end = START + 7 * HOUR;
    while machine.time < end {
        let next = machine.time + MINUTE;
        machine.run(&mut store, next);
        assert!(store.size() <= 7 * MB, "{}", store.size());
    }
    let (raw, minute) = (count(&store, "scan_raw"), count(&store, "scan_minute"));
    let quarter = count(&store, "scan_quarter");
    assert!(raw < 750 && minute > 60, "{raw} {minute}");
    assert_eq!(quarter, 7 * 4 - 1, "details went first");
    let totals = store.usage(ALL, GroupBy::App, None).unwrap();
    assert_eq!(amounts(&totals), machine.total(0, i64::MAX));

    // A higher limit, then a lower one: the space is given back.
    store.set_limits(&History::default());
    machine.run(&mut store, end + 4 * HOUR);
    let before = store.size();
    assert!(before > 4 * MB, "{before}");
    store.set_limits(&limits);
    machine.run(&mut store, machine.time + 3 * MINUTE);
    assert!(store.size() < 4 * MB, "{}", store.size());

    // The same for a shorter time.
    let shorter = History {
        raw: Period::seconds(60),
        minute: Period::seconds(60),
        ..History::default()
    };
    store.set_limits(&shorter);
    machine.run(&mut store, machine.time + 40 * MINUTE);
    assert!(count(&store, "scan_minute") <= 15);
    assert!(count(&store, "scan_raw") <= 60);
    check_file(&store);
}

#[test]
fn secrets_never_reach_the_disk() {
    for (commands, expected) in [
        (Commands::Redacted, "/usr/bin/app --password=***"),
        (Commands::Name, "app"),
        (Commands::Full, "/usr/bin/app --password=hunter2"),
    ] {
        let directory = Directory::new(&format!("commands-{commands:?}"));
        let limits = History {
            commands,
            ..History::default()
        };
        let mut store = directory.open(&limits);
        let mut app = process(1, "app");
        app.command = "/usr/bin/app --password=hunter2".into();
        app.cpu_ms = 1;
        store.record(scan(START, START + 30 * SECOND, vec![app]));
        for _ in 0..2 {
            let found = store.processes_at(START).unwrap().unwrap();
            assert_eq!(found.processes[0].command, expected);
            store.flush().unwrap();
        }
        drop(store);
        let content = fs::read(directory.file()).unwrap();
        let leaked = content.windows(7).any(|part| part == b"hunter2");
        assert_eq!(leaked, commands == Commands::Full);
    }
}

#[test]
fn long_commands_lose_their_middle() {
    let command = format!("java {} Main", "ä".repeat(5000));
    let short = shorten(command.into());
    assert!(short.len() <= MAX_COMMAND, "{}", short.len());
    assert!(short.starts_with("java ä") && short.ends_with("ä Main"));
}

#[cfg(unix)]
#[test]
fn only_the_owner_can_read_the_files() {
    use std::os::unix::fs::PermissionsExt;
    let directory = Directory::new("mode");
    fs::write(directory.file(), "").unwrap();
    fs::set_permissions(directory.file(), fs::Permissions::from_mode(0o644)).unwrap();
    let mut store = directory.open(&History::default());
    store.record(reading(START, START + SECOND, 1.0));
    store.flush().unwrap();
    let mut files = 0;
    for file in fs::read_dir(&directory.0).unwrap() {
        let mode = file.unwrap().metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        files += 1;
    }
    assert_eq!(files, 2);
}

#[test]
fn a_damaged_file_is_set_aside() {
    let directory = Directory::new("damaged");
    fs::write(directory.file(), "this is no database".repeat(1000)).unwrap();
    let mut store = directory.open(&History::default());
    let mut machine = Machine::new(20, 6, 0, 0);
    machine.run(&mut store, START + HOUR);
    let events = store.events(ALL, &[EventKind::Agent], 10).unwrap();
    assert_eq!(events.len(), 1);
    assert!(events[0].message.contains("history.db.damaged"));
    let kept = fs::read(with_suffix(&directory.file(), ".damaged")).unwrap();
    assert!(kept.starts_with(b"this is no database"));

    // Damaged while it is closed, beyond the first page.
    drop(store);
    let mut content = fs::read(directory.file()).unwrap();
    content[4096..].fill(0xaa);
    fs::write(directory.file(), content).unwrap();
    let mut store = directory.open(&History::default());
    let recorded = machine.recorded.len();
    machine.run(&mut store, START + 2 * HOUR);
    let totals = store.usage(ALL, GroupBy::App, None).unwrap();
    let after = machine.recorded[recorded..].iter().map(|(_, sum)| sum[0]);
    assert_eq!(amounts(&totals)[0], after.sum::<u64>());
    assert_eq!(store.events(ALL, &[], 10).unwrap().len(), 1);
}

#[test]
fn a_file_of_a_newer_version_is_left_alone() {
    let directory = Directory::new("newer");
    let store = directory.open(&History::default());
    store.db.pragma_update(None, "user_version", 99).unwrap();
    drop(store);
    let error = Store::open(&directory.file(), &History::default()).err();
    assert!(error.unwrap().to_string().contains("newer version"));
    assert!(!with_suffix(&directory.file(), ".damaged").exists());
}

#[test]
fn a_second_agent_is_refused() {
    let directory = Directory::new("second");
    let mut store = directory.open(&History::default());
    let error = Store::open(&directory.file(), &History::default()).err();
    assert_eq!(
        error.unwrap().sqlite_error_code(),
        Some(ErrorCode::DatabaseBusy)
    );
    store.record(reading(START, START + SECOND, 1.0));
    store.flush().unwrap();
}

#[test]
fn a_full_or_locked_disk_costs_nothing_but_time() {
    let directory = Directory::new("full");
    let mut store = directory.open(&short_limits(2));
    let mut machine = Machine::new(100, 80, 5, 5);
    machine.run(&mut store, START + 40 * MINUTE);

    let limit = |store: &Store, pages: i64| {
        store
            .db
            .pragma_update_and_check(None, "max_page_count", pages, |_| Ok(()))
            .unwrap();
    };
    let record = |store: &mut Store, machine: &mut Machine| {
        let start = machine.time;
        machine.time += 30 * SECOND;
        let scan = machine.scan(start, machine.time);
        store.record(Sample {
            start,
            end: machine.time,
            readings: Vec::new(),
            scan: Some(scan),
        });
    };
    limit(&store, 1);
    for _ in 0..20 {
        record(&mut store, &mut machine);
        assert!(store.flush().is_err());
        // What waits is still in every answer.
        let totals = store.usage(ALL, GroupBy::App, None).unwrap();
        assert_eq!(amounts(&totals), machine.total(0, i64::MAX));
    }
    limit(&store, 1 << 30);
    store.db.pragma_update(None, "query_only", true).unwrap();
    assert!(store.flush().is_err());
    store.db.pragma_update(None, "query_only", false).unwrap();
    store.flush().unwrap();
    assert!(store.waiting.is_empty());
    let totals = store.usage(ALL, GroupBy::App, None).unwrap();
    assert_eq!(amounts(&totals), machine.total(0, i64::MAX));

    // For a long time: the oldest samples are dropped.
    limit(&store, 1);
    for _ in 0..200 {
        record(&mut store, &mut machine);
        assert!(store.waiting_bytes <= MAX_WAITING);
    }
    assert!(store.waiting.len() > 50);
    limit(&store, 1 << 30);
    let waiting = store.waiting.len();
    store.flush().unwrap();
    let from = machine.time - waiting as i64 * 30 * SECOND;
    let totals = store
        .usage(range(from, i64::MAX), GroupBy::App, None)
        .unwrap();
    assert_eq!(amounts(&totals), machine.total(from, i64::MAX));
}

#[test]
fn events_have_their_own_ages() {
    let directory = Directory::new("events");
    let limits = History {
        events: Period::days(1),
        alerts: Period::days(3),
        ..History::default()
    };
    let mut store = directory.open(&limits);
    for hour in 0..100 {
        store.record_event(event(START + hour * HOUR, EventKind::Service));
        store.record_event(event(START + hour * HOUR + 1, EventKind::AlertFiring));
        if hour < 98 {
            store.flush().unwrap();
        }
        // Expiry happens with the averages.
        store.record(reading(
            START + hour * HOUR,
            START + hour * HOUR + SECOND,
            1.0,
        ));
    }
    let count = |kinds: &[EventKind]| store.events(ALL, kinds, 1000).unwrap().len();
    assert!((24..=26).contains(&count(&[EventKind::Service])));
    assert!((73..=75).contains(&count(&[EventKind::AlertFiring])));
    assert_eq!(count(&[EventKind::Port]), 0);
    let all = store.events(ALL, &[], 1000).unwrap();
    assert!(all.is_sorted_by(|a, b| a.time > b.time), "newest first");
    let newest = store.events(ALL, &[], 5).unwrap();
    assert_eq!(newest, all[..5]);
    let one = store
        .events(range(START + 99 * HOUR, START + 99 * HOUR), &[], 5)
        .unwrap();
    assert_eq!(one, [event(START + 99 * HOUR, EventKind::Service)]);
}

#[test]
fn what_devices_did_stays_for_a_month() {
    let directory = Directory::new("trail");
    let limits = History {
        events: Period::days(0),
        ..History::default()
    };
    let mut store = directory.open(&limits);
    for day in 0..50 {
        let start = START + day * DAY;
        for kind in [EventKind::Action, EventKind::Device, EventKind::Port] {
            store.record_event(event(start, kind));
        }
        store.record(reading(start, start + SECOND, 1.0));
        store.flush().unwrap();
    }
    let count = |kind| store.events(ALL, &[kind], 1000).unwrap().len();
    for kind in [EventKind::Action, EventKind::Device] {
        assert!((30..=32).contains(&count(kind)), "{}", count(kind));
    }
    assert!(count(EventKind::Port) <= 1);
}

#[test]
fn an_older_file_keeps_its_records_and_gets_the_new_columns() {
    let directory = Directory::new("migration");
    let db = Connection::open(directory.file()).unwrap();
    db.execute_batch(MIGRATIONS[0]).unwrap();
    db.pragma_update(None, "user_version", 1).unwrap();
    let old = event(START, EventKind::AlertFiring);
    db.execute(
        "INSERT INTO event (time, kind, severity, subject, message) VALUES (?1, 4, 0, ?2, ?3)",
        rusqlite::params![old.time, old.subject, old.message],
    )
    .unwrap();
    db.execute(
        "INSERT INTO app VALUES ('server', 1, ?1)",
        rusqlite::params![START],
    )
    .unwrap();
    db.execute(
        "INSERT INTO session VALUES (1, 7, ?1, 1, 1, NULL, ?2, ?3)",
        rusqlite::params![START / 1000, START, START + MINUTE],
    )
    .unwrap();
    drop(db);

    let mut store = directory.open(&History::default());
    let run = &store.runs(ALL, "server", 9).unwrap()[0];
    assert_eq!((run.ended, run.exact), (Some(START + MINUTE), false));
    let new = Event {
        about: Some("/home".into()),
        ..event(START + 1, EventKind::AlertFiring)
    };
    store.record_event(new.clone());
    let both = [new, old];
    assert_eq!(store.events(ALL, &[], 9).unwrap(), both);
    store.flush().unwrap();
    drop(store);
    let store = directory.open(&History::default());
    assert_eq!(store.events(ALL, &[], 9).unwrap(), both);
}

/// Events straight into the table, because recording this many takes too long.
fn insert_events(store: &Store, kind: EventKind, count: u32) {
    let sql = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?3)
        INSERT INTO event (time, kind, severity, subject, message)
        SELECT ?1, ?2, 0, 'a-container-of-some-kind', 'a-container-of-some-kind restarted ' || i
        FROM n";
    let values = rusqlite::params![START, crate::kind_code(kind), count];
    store.db.execute(sql, values).unwrap();
}

fn events_of(store: &Store, kind: EventKind) -> i64 {
    let code = crate::kind_code(kind);
    count(store, &format!("event WHERE kind = {code}"))
}

/// Writes, and looks for what has to go.
fn expire(store: &mut Store, limits: &History) {
    store.set_limits(limits);
    store.record(reading(START, START + SECOND, 1.0));
    store.flush().unwrap();
}

#[test]
fn other_events_do_not_push_out_what_devices_did() {
    let directory = Directory::new("trail-limit");
    let limits = History::default();
    let mut store = directory.open(&limits);
    store.record_event(event(START, EventKind::Action));
    store.flush().unwrap();

    insert_events(&store, EventKind::Container, 100_005);
    expire(&mut store, &limits);
    assert_eq!(events_of(&store, EventKind::Action), 1);
    assert_eq!(events_of(&store, EventKind::Container), 100_000);

    // The trail has a limit too, and the other events do not feel it.
    insert_events(&store, EventKind::Device, 100_005);
    expire(&mut store, &limits);
    let trail = events_of(&store, EventKind::Device) + events_of(&store, EventKind::Action);
    assert_eq!(trail, 100_000);
    assert_eq!(events_of(&store, EventKind::Action), 0, "the oldest goes");
    assert_eq!(events_of(&store, EventKind::Container), 100_000);

    // Also in memory, while nothing can be written.
    store.record_event(event(START, EventKind::Action));
    for _ in 0..MAX_WAITING_EVENTS + 5 {
        store.record_event(event(START, EventKind::Container));
    }
    assert_eq!(store.waiting_events.len(), MAX_WAITING_EVENTS);
    assert_eq!(store.waiting_events[0].kind, EventKind::Action);
}

#[test]
fn only_a_flood_of_events_is_removed_for_the_size() {
    let directory = Directory::new("flood");
    let limits = History {
        max_size: Size(10 * MB),
        ..History::default()
    };
    let mut store = directory.open(&History::default());
    insert_events(&store, EventKind::Action, 100);
    insert_events(&store, EventKind::Container, 90_000);
    for _ in 0..3 {
        expire(&mut store, &limits);
    }
    assert!(store.size() <= 10 * MB, "{}", store.size());
    assert_eq!(events_of(&store, EventKind::Action), 100);
    let others = events_of(&store, EventKind::Container);
    assert!(others > 0 && others < 90_000, "{others}");

    // And when nothing but the trail is left to take, the limit still holds.
    insert_events(&store, EventKind::Action, 90_000);
    for _ in 0..3 {
        expire(&mut store, &limits);
    }
    assert!(store.size() <= 10 * MB, "{}", store.size());
    assert_eq!(events_of(&store, EventKind::Container), 0);
    let trail = events_of(&store, EventKind::Action);
    assert!((10_000..90_100).contains(&trail), "{trail}");

    // The newest of it stay even when the limit cannot be kept without them.
    let impossible = History {
        max_size: Size(0),
        ..limits
    };
    for _ in 0..3 {
        expire(&mut store, &impossible);
    }
    assert_eq!(events_of(&store, EventKind::Action), 10_000);
    check_file(&store);
}

#[test]
fn event_numbers_match_their_kinds() {
    for (code, kind) in EVENT_KINDS.into_iter().enumerate() {
        assert_eq!(usize::from(kind_code(kind)), code);
    }
    for (code, severity) in SEVERITIES.into_iter().enumerate() {
        assert_eq!(usize::from(severity_code(severity)), code);
    }
}

#[test]
fn strange_questions_get_an_answer() {
    let directory = Directory::new("strange");
    let mut store = directory.open(&History::default());
    let mut machine = Machine::new(10, 5, 0, 2);
    machine.run(&mut store, START + 20 * MINUTE);
    for (from, to) in [(i64::MIN, i64::MAX), (i64::MAX, i64::MIN), (0, 0), (-5, 1)] {
        for points in [0, 1, 2, u32::MAX] {
            let query = HistoryQuery {
                range: range(from, to),
                points,
                metrics: vec![Metric::Temperature; 3],
            };
            let series = store.history(&query).unwrap();
            assert!(series.iter().all(|series| series.points.len() <= 2000));
            for by in [GroupBy::App, GroupBy::Remote] {
                let query = UsageQuery {
                    range: range(from, to),
                    by,
                    names: (0..50).map(|name| format!("app-{name}")).collect(),
                    points,
                };
                let series = store.usage_over(&query).unwrap();
                assert!(series.len() <= 10);
                assert!(series.iter().all(|series| series.points.len() <= 2000));
            }
        }
        store.runs(range(from, to), "app-1", u32::MAX).unwrap();
        store.usage(range(from, to), GroupBy::Remote, None).unwrap();
        store.usage(range(from, to), GroupBy::User, None).unwrap();
        store.events(range(from, to), &[], u32::MAX).unwrap();
        store.processes_at(from).unwrap();
    }
}

/// Prints what recording costs. Run it with
/// `cargo test --release -p pocketop-store -- --ignored --nocapture --test-threads 1`.
#[cfg(target_os = "linux")]
mod measurements {
    use std::time::Instant;

    use super::*;

    /// Milliseconds of CPU time of this thread.
    fn cpu() -> f64 {
        let text = fs::read_to_string("/proc/thread-self/schedstat").unwrap();
        text.split(' ').next().unwrap().parse::<f64>().unwrap() / 1e6
    }

    fn resident() -> f64 {
        let text = fs::read_to_string("/proc/self/statm").unwrap();
        text.split(' ').nth(1).unwrap().parse::<f64>().unwrap() / 256.0
    }

    fn written() -> f64 {
        let text = fs::read_to_string("/proc/thread-self/io").unwrap();
        let line = text.lines().find_map(|line| line.strip_prefix("wchar: "));
        line.unwrap().parse::<f64>().unwrap() / 1e6
    }

    fn print_tables(store: &Store) {
        let sql = "SELECT name, sum(pgsize) FROM dbstat GROUP BY name ORDER BY 2 DESC LIMIT 8";
        let mut statement = store.db.prepare(sql).unwrap();
        let mut rows = statement.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let (name, bytes): (String, f64) = (row.get(0).unwrap(), row.get(1).unwrap());
            println!("    {name:16} {:8.2} MB", bytes / 1e6);
        }
    }

    fn print_times(store: &Store, days: i64, end: i64) {
        let span = range(end - days * DAY, end);
        let time = |name: &str, ask: &dyn Fn()| {
            let start = Instant::now();
            ask();
            println!("  {days} days, {name}: {:.1?}", start.elapsed());
        };
        time("one metric with 500 points", &|| {
            let query = HistoryQuery {
                range: span,
                points: 500,
                metrics: vec![Metric::CpuCoreUsed],
            };
            store.history(&query).unwrap();
        });
        time("usage by app", &|| {
            store.usage(span, GroupBy::App, None).unwrap();
        });
        time("ten apps with 500 points", &|| {
            let query = UsageQuery {
                range: span,
                by: GroupBy::App,
                names: (0..10).map(|name| format!("app-{name}")).collect(),
                points: 500,
            };
            store.usage_over(&query).unwrap();
        });
        time("runs of an app", &|| {
            store.runs(span, "app-1", 200).unwrap();
        });
        time("usage by address", &|| {
            store.usage(span, GroupBy::Remote, None).unwrap();
        });
        time("processes in the middle", &|| {
            store.processes_at(end - days * DAY / 2).unwrap();
        });
        println!("  memory of this test: {:.1} MB", resident());
    }

    fn record_days(name: &str, mut machine: Machine, days: i64) {
        let directory = Directory::new(name);
        let mut store = directory.open(&History::default());
        let before = resident();
        let (mut used, mut wrote, mut longest) = (0.0, 0.0, 0.0_f64);
        for _ in 0..days * 24 * 60 {
            let samples: Vec<_> = (0..6).map(|_| machine.sample()).collect();
            machine.recorded.clear();
            let (time, bytes, wall) = (cpu(), written(), Instant::now());
            for sample in samples {
                store.record(sample);
            }
            store.flush().unwrap();
            used += cpu() - time;
            wrote += written() - bytes;
            longest = longest.max(wall.elapsed().as_secs_f64() * 1e3);
        }
        let minutes = (days * 24 * 60) as f64;
        println!(
            "{name}, {days} days: {:.1} MB, {:.2} ms per minute or {:.4}% of a core, longest \
             flush {longest:.1} ms, {:.0} MB written per day, memory {before:.1} to {:.1} MB",
            store.size() as f64 / 1e6,
            used / minutes,
            used / minutes / 600.0,
            wrote / days as f64,
            resident()
        );
        print_tables(&store);
        let apps = store.usage(ALL, GroupBy::App, None).unwrap();
        let other = apps.iter().find(|total| total.name == "other");
        println!(
            "  CPU time in \"other\": {:.1}%",
            100.0 * other.map_or(0, |total| total.cpu_ms) as f64 / amounts(&apps)[0] as f64
        );
        print_times(&store, 1, machine.time);
        print_times(&store, days, machine.time);
    }

    #[test]
    #[ignore = "a measurement that takes minutes"]
    fn servers_with_many_processes() {
        for processes in [500, 5000] {
            let mut machine = Machine::new(processes, processes as usize / 2, 40, 200);
            machine.readings = 150;
            record_days(&format!("server-{processes}"), machine, 1);
        }
    }

    #[test]
    #[ignore = "a measurement that takes a minute"]
    fn two_weeks_of_a_desktop() {
        let mut machine = Machine::new(200, 60, 4, 20);
        machine.readings = 50;
        record_days("desktop", machine, 15);
    }

    #[test]
    #[ignore = "a measurement that takes a minute"]
    fn a_large_machine_under_load() {
        let mut machine = Machine::new(500, 250, 40, 200);
        machine.readings = 150;
        record_days("large", machine, 3);
    }

    /// One scan per quarter hour, in which everything is used. Without the finer tiers, which the
    /// other measurements have.
    #[test]
    #[ignore = "a measurement that takes a minute"]
    fn a_year_of_quarter_hours() {
        let directory = Directory::new("year");
        let mut store = directory.open(&short_limits(365));
        let mut machine = Machine::new(300, 300, 4, 80);
        machine.readings = 50;
        let mut record = |store: &mut Store, quarter: i64| {
            machine.time = START + quarter * 15 * MINUTE;
            for _ in 0..3 {
                store.record(machine.sample());
            }
            machine.recorded.clear();
        };
        let year = 365 * 96;
        for quarter in 0..year {
            record(&mut store, quarter);
            if quarter % 8 == 0 {
                store.flush().unwrap();
            }
        }
        println!("a year: {:.1} MB", store.size() as f64 / 1e6);
        print_tables(&store);
        print_times(&store, 30, START + year * 15 * MINUTE);
        print_times(&store, 365, START + year * 15 * MINUTE);

        let mut flush = |store: &mut Store, turn: i64| {
            record(store, year + turn);
            let time = Instant::now();
            store.flush().unwrap();
            time.elapsed()
        };
        let time: std::time::Duration = (0..20).map(|turn| flush(&mut store, turn)).sum();
        println!("  a flush that ends a quarter hour: {:.1?}", time / 20);
        store.set_limits(&History {
            max_size: Size(50 * MB),
            ..short_limits(365)
        });
        for turn in 20..30 {
            let time = flush(&mut store, turn);
            let size = store.size() as f64 / 1e6;
            println!("  smaller limit: {time:.1?}, {size:.1} MB left");
        }
        check_file(&store);
    }
}
