//! Adds up what was read between two recordings.
//!
//! The collector reports use since its previous reading, whoever asked for that one. While
//! somebody watches, there are many readings between two recordings, so each one counts for the
//! time it covers.

use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr};
use std::time::{Duration, Instant};

use pocketop_core::{ByNumber, Metric, Process, ProcessUsage, Reading, RemoteUsage};
use pocketop_traffic::Traffic;

/// The name for traffic of a process that came and went between two readings.
const UNKNOWN: &str = "unknown";

#[derive(Default)]
pub struct Totals {
    readings: BTreeMap<(Metric, String), Average>,
    processes: ByNumber<(u32, u64), Entry>,
    processes_read_at: Option<Instant>,
    /// Since the last recording.
    process_readings: u32,
    process_seconds: f64,
    remotes: HashMap<(String, IpAddr), (u64, u64)>,
}

struct Average {
    /// Value times seconds.
    sum: f64,
    seconds: f64,
    last: f64,
    read_at: Instant,
    /// Read since the last recording.
    fresh: bool,
}

struct Entry {
    usage: ProcessUsage,
    running: bool,
}

impl Totals {
    pub fn add_readings(&mut self, readings: Vec<Reading>, at: Instant) {
        for reading in readings {
            let value = reading.value;
            let average = self
                .readings
                .entry((reading.metric, reading.label))
                .or_insert(Average {
                    sum: 0.0,
                    seconds: 0.0,
                    last: value,
                    read_at: at,
                    fresh: true,
                });
            let seconds = (at - average.read_at).as_secs_f64();
            average.sum += value * seconds;
            average.seconds += seconds;
            average.last = value;
            average.read_at = at;
            average.fresh = true;
        }
    }

    /// The averages since the last call.
    pub fn take_readings(&mut self) -> Vec<Reading> {
        self.readings.retain(|_, average| average.fresh);
        self.readings
            .iter_mut()
            .map(|((metric, label), average)| {
                let value = if average.seconds > 0.0 {
                    average.sum / average.seconds
                } else {
                    average.last
                };
                average.sum = 0.0;
                average.seconds = 0.0;
                average.fresh = false;
                Reading {
                    metric: *metric,
                    label: label.clone(),
                    value,
                }
            })
            .collect()
    }

    /// `traffic` is what was counted since the previous call, or nothing when it is not measured.
    /// Its rates are filled into `processes`.
    pub fn add_processes(
        &mut self,
        processes: &mut [Process],
        traffic: Option<Vec<Traffic>>,
        at: Instant,
    ) {
        let seconds = self
            .processes_read_at
            .replace(at)
            .map_or(0.0, |before| (at - before).as_secs_f64());
        self.process_readings += 1;
        self.process_seconds += seconds;

        let measured = traffic.is_some();
        let traffic = traffic.unwrap_or_default();
        let mut by_pid: ByNumber<u32, (u64, u64)> = ByNumber::default();
        for part in &traffic {
            add(by_pid.entry(part.pid).or_default(), part.down, part.up);
        }

        for entry in self.processes.values_mut() {
            entry.running = false;
        }
        let mut names: ByNumber<u32, &str> = ByNumber::default();
        for process in processes {
            let bytes = by_pid.remove(&process.pid).unwrap_or_default();
            if measured {
                process.down_rate = Some(per_second(bytes.0, seconds));
                process.up_rate = Some(per_second(bytes.1, seconds));
            }
            let mut usage = ProcessUsage::over(process, seconds);
            (usage.down_bytes, usage.up_bytes) = bytes;
            if !traffic.is_empty() {
                names.insert(process.pid, &process.name);
            }
            let entry = self
                .processes
                .entry((process.pid, process.started))
                .or_insert_with(|| Entry {
                    usage: ProcessUsage::default(),
                    running: true,
                });
            usage.cpu_ms += entry.usage.cpu_ms;
            usage.read_bytes += entry.usage.read_bytes;
            usage.written_bytes += entry.usage.written_bytes;
            usage.down_bytes += entry.usage.down_bytes;
            usage.up_bytes += entry.usage.up_bytes;
            *entry = Entry {
                usage,
                running: true,
            };
        }

        // What is left belongs to processes that ended meanwhile.
        for (pid, bytes) in by_pid {
            let ended = self
                .processes
                .values_mut()
                .filter(|entry| entry.usage.pid == pid)
                .max_by_key(|entry| entry.usage.started);
            let usage = match ended {
                Some(entry) => &mut entry.usage,
                None => {
                    let unknown = Entry {
                        usage: ProcessUsage {
                            pid,
                            name: UNKNOWN.into(),
                            command: UNKNOWN.into(),
                            ..ProcessUsage::default()
                        },
                        running: false,
                    };
                    &mut self.processes.entry((pid, 0)).or_insert(unknown).usage
                }
            };
            usage.down_bytes += bytes.0;
            usage.up_bytes += bytes.1;
        }

        for part in traffic {
            let name = names.get(&part.pid).copied().or_else(|| {
                let entries = self.processes.values().map(|entry| &entry.usage);
                let ended = entries.filter(|usage| usage.pid == part.pid);
                Some(&*ended.max_by_key(|usage| usage.started)?.name)
            });
            // The meter has a limited table of addresses. What did not fit still has to add up,
            // so it counts for the address that means "any".
            let address = part.remote.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
            let key = (name.unwrap_or(UNKNOWN).to_owned(), address);
            add(self.remotes.entry(key).or_default(), part.down, part.up);
        }
    }

    /// Everything that ran since the last call, with what it used.
    pub fn take_processes(&mut self) -> (Vec<ProcessUsage>, Vec<RemoteUsage>) {
        self.process_readings = 0;
        self.process_seconds = 0.0;
        let used = |usage: &ProcessUsage| {
            [
                usage.cpu_ms,
                usage.read_bytes,
                usage.written_bytes,
                usage.down_bytes,
                usage.up_bytes,
            ]
            .iter()
            .any(|amount| *amount > 0)
        };
        let processes = self
            .processes
            .values()
            .filter(|entry| entry.running || used(&entry.usage))
            .map(|entry| entry.usage.clone())
            .collect();
        // Those that run stay, to have a name for traffic when they end before the next reading.
        self.processes.retain(|_, entry| entry.running);
        for entry in self.processes.values_mut() {
            let usage = &mut entry.usage;
            usage.cpu_ms = 0;
            usage.read_bytes = 0;
            usage.written_bytes = 0;
            usage.down_bytes = 0;
            usage.up_bytes = 0;
        }
        let remotes = self
            .remotes
            .drain()
            .map(|((name, address), (down_bytes, up_bytes))| RemoteUsage {
                name,
                address,
                down_bytes,
                up_bytes,
            })
            .collect();
        (processes, remotes)
    }

    /// Whether [`Totals::average`] would change anything.
    pub fn several_process_readings(&self) -> bool {
        self.process_readings > 1
    }

    /// Replaces rates since the previous reading with rates since the last recording, so alerts
    /// decide the same whether somebody watches or not.
    pub fn average(&self, processes: &mut [Process]) {
        let seconds = self.process_seconds;
        for process in processes {
            let Some(entry) = self.processes.get(&(process.pid, process.started)) else {
                continue;
            };
            let usage = &entry.usage;
            // A hundred percent is 1000 ms per second.
            process.cpu = (per_second(usage.cpu_ms, seconds) / 10.0) as f32;
            process.read_rate = per_second(usage.read_bytes, seconds);
            process.write_rate = per_second(usage.written_bytes, seconds);
            if process.down_rate.is_some() {
                process.down_rate = Some(per_second(usage.down_bytes, seconds));
                process.up_rate = Some(per_second(usage.up_bytes, seconds));
            }
        }
    }
}

fn add(total: &mut (u64, u64), down: u64, up: u64) {
    total.0 += down;
    total.1 += up;
}

fn per_second(amount: u64, seconds: f64) -> f64 {
    if seconds > 0.0 {
        amount as f64 / seconds
    } else {
        0.0
    }
}

/// Start and end of what gets recorded, on the clock of the wall. That clock can jump, so the
/// length comes from elsewhere.
#[derive(Default)]
pub struct Span {
    end: Option<i64>,
}

impl Span {
    pub fn next(&mut self, now: i64, length: Duration) -> (i64, i64) {
        let start = now - length.as_millis() as i64;
        let start = match self.end.replace(now) {
            // No tiny gaps and overlaps between recordings.
            Some(end) if (end - start).abs() < 1_000 && end <= now => end,
            _ => start,
        };
        (start, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, cpu: f32, read_rate: f64) -> Process {
        Process {
            pid,
            started: 7,
            name: format!("app{pid}").into(),
            cpu,
            read_rate,
            ..Process::default()
        }
    }

    fn traffic(pid: u32, address: [u8; 4], down: u64, up: u64) -> Traffic {
        Traffic {
            pid,
            remote: Some(address.into()),
            down,
            up,
        }
    }

    fn take(totals: &mut Totals) -> Vec<ProcessUsage> {
        let mut processes = totals.take_processes().0;
        processes.sort_by_key(|usage| usage.pid);
        processes
    }

    #[test]
    fn readings_count_for_the_time_they_cover() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let cpu = |value| {
            vec![Reading {
                metric: Metric::CpuUsed,
                label: String::new(),
                value,
            }]
        };
        let mut totals = Totals::default();
        totals.add_readings(cpu(0.0), at(0));
        assert_eq!(totals.take_readings(), cpu(0.0));

        // One second at 100 and nine at 0.
        totals.add_readings(cpu(100.0), at(1));
        totals.add_readings(cpu(0.0), at(10));
        assert_eq!(totals.take_readings(), cpu(10.0));

        // Alone, a reading counts as it is.
        totals.add_readings(cpu(42.0), at(20));
        assert_eq!(totals.take_readings(), cpu(42.0));
        assert_eq!(totals.take_readings(), [], "a disk that is gone");
    }

    #[test]
    fn amounts_do_not_depend_on_how_often_somebody_looks() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut totals = Totals::default();
        totals.add_processes(
            &mut [process(1, 0.0, 0.0), process(2, 0.0, 0.0)],
            None,
            at(0),
        );
        take(&mut totals);

        // Half a core for 30 seconds. Then the same with a reading every second.
        totals.add_processes(&mut [process(1, 50.0, 100.0)], None, at(30));
        let alone = take(&mut totals);
        for second in 31..=60 {
            totals.add_processes(&mut [process(1, 50.0, 100.0)], None, at(second));
        }
        let watched = take(&mut totals);
        assert_eq!(alone, watched);
        assert_eq!((alone[0].cpu_ms, alone[0].read_bytes), (15_000, 3_000));
        assert_eq!(alone.len(), 1, "2 ended without using anything");
    }

    #[test]
    fn processes_that_end_between_recordings_are_kept_once() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut totals = Totals::default();
        totals.add_processes(&mut [process(1, 0.0, 0.0)], None, at(0));
        take(&mut totals);

        totals.add_processes(
            &mut [process(1, 0.0, 0.0), process(2, 100.0, 5.0)],
            None,
            at(1),
        );
        // The PID goes to another program.
        let mut reused = process(2, 10.0, 0.0);
        reused.started = 8;
        totals.add_processes(&mut [process(1, 0.0, 0.0), reused.clone()], None, at(2));
        let mut both = take(&mut totals);
        both.sort_by_key(|usage| (usage.pid, usage.started));
        let amounts: Vec<_> = both.iter().map(|usage| (usage.pid, usage.cpu_ms)).collect();
        assert_eq!(amounts, [(1, 0), (2, 1_000), (2, 100)]);

        totals.add_processes(&mut [process(1, 0.0, 0.0), reused], None, at(3));
        let amounts: Vec<_> = take(&mut totals).iter().map(|usage| usage.cpu_ms).collect();
        assert_eq!(amounts, [0, 100]);
    }

    #[test]
    fn traffic_is_named_even_when_the_process_is_gone() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut totals = Totals::default();
        let mut first = [process(1, 0.0, 0.0), process(2, 0.0, 0.0)];
        totals.add_processes(&mut first, Some(Vec::new()), at(0));
        assert_eq!(first[0].down_rate, Some(0.0));
        take(&mut totals);

        let mut second = [process(1, 0.0, 0.0)];
        let parts = vec![
            traffic(1, [1, 1, 1, 1], 1_000, 10),
            traffic(1, [2, 2, 2, 2], 3_000, 0),
            traffic(2, [1, 1, 1, 1], 500, 0),
            traffic(3, [1, 1, 1, 1], 70, 0),
            Traffic {
                remote: None,
                ..traffic(1, [0; 4], 5, 0)
            },
        ];
        totals.add_processes(&mut second, Some(parts), at(10));
        assert_eq!(second[0].down_rate, Some(400.5));
        assert_eq!(second[0].up_rate, Some(1.0));
        totals.add_processes(
            &mut second,
            Some(vec![traffic(2, [1, 1, 1, 1], 1, 0)]),
            at(11),
        );

        let (mut processes, mut remotes) = totals.take_processes();
        processes.sort_by_key(|usage| usage.pid);
        let down: Vec<_> = processes
            .iter()
            .map(|usage| (&*usage.name, usage.down_bytes))
            .collect();
        assert_eq!(down, [("app1", 4_005), ("app2", 501), ("unknown", 70)]);
        remotes.sort_by_key(|remote| (remote.name.clone(), remote.address));
        let down: Vec<_> = remotes
            .iter()
            .map(|remote| (&*remote.name, remote.address.to_string(), remote.down_bytes))
            .collect();
        assert_eq!(
            down,
            [
                ("app1", "0.0.0.0".into(), 5),
                ("app1", "1.1.1.1".into(), 1_000),
                ("app1", "2.2.2.2".into(), 3_000),
                ("app2", "1.1.1.1".into(), 501),
                ("unknown", "1.1.1.1".into(), 70),
            ]
        );
    }

    #[test]
    fn alerts_see_the_average_since_the_last_recording() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut totals = Totals::default();
        totals.add_processes(&mut [process(1, 0.0, 0.0)], None, at(0));
        totals.take_processes();
        totals.add_processes(&mut [process(1, 0.0, 0.0)], None, at(9));
        assert!(!totals.several_process_readings());
        let mut last = [process(1, 100.0, 0.0)];
        totals.add_processes(&mut last, None, at(10));
        assert!(totals.several_process_readings());
        totals.average(&mut last);
        assert_eq!(last[0].cpu, 10.0);
        assert_eq!(last[0].down_rate, None, "not measured");
    }

    #[test]
    fn recordings_follow_each_other_unless_there_was_a_gap() {
        let ten = Duration::from_secs(10);
        let mut span = Span::default();
        assert_eq!(span.next(20_000, ten), (10_000, 20_000));
        assert_eq!(span.next(30_007, ten), (20_000, 30_007));
        // Asleep for an hour.
        assert_eq!(span.next(3_640_000, ten), (3_630_000, 3_640_000));
        // The clock was set back.
        assert_eq!(span.next(50_000, ten), (40_000, 50_000));
        assert_eq!(
            span.next(49_990, Duration::from_millis(5)),
            (49_985, 49_990)
        );
    }
}
