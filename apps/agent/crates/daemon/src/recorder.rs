//! What becomes of the readings: samples, events, and what the alert rules look at.

use std::time::{Duration, Instant};

use pocketop_config::Collectors;
use pocketop_core::{
    Ended, Event, EventKind, Metric, Needs, Process, ProcessEnd, Reading, Sample, Scan, Severity,
    Snapshot,
};
use pocketop_traffic::Traffic;

use crate::changes::{Changes, event};
use crate::history::gap;
use crate::schedule::Due;
use crate::totals::{Span, Totals};

/// A break that is longer than this is not just a busy machine.
const BREAK: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Recorder {
    totals: Totals,
    pub changes: Changes,
    /// Since the last recording.
    ended: Vec<ProcessEnd>,
    system: Clock,
    scans: Clock,
    /// Seconds the machine was up at the last recording.
    up: Option<(Instant, u64)>,
}

/// The time since the last recording of one kind.
#[derive(Default)]
struct Clock {
    at: Option<Instant>,
    asleep: Duration,
    span: Span,
}

impl Clock {
    /// Nothing the first time, because a first reading only gives later ones something to compare
    /// with.
    fn take(&mut self, now: i64, at: Instant) -> Option<(i64, i64)> {
        let asleep = std::mem::take(&mut self.asleep);
        let length = (at - self.at.replace(at)?).saturating_sub(asleep);
        Some(self.span.next(now, length))
    }
}

#[derive(Default)]
pub struct Recorded {
    pub sample: Option<Sample>,
    pub events: Vec<Event>,
    /// Everything that was read, also what is not recorded. For the alert rules.
    pub readings: Option<Vec<Reading>>,
}

impl Recorder {
    /// Takes in one reading, whoever asked for it, and fills in the network rates.
    pub fn add(
        &mut self,
        needs: Needs,
        snapshot: &mut Snapshot,
        traffic: Option<Vec<Traffic>>,
        at: Instant,
    ) {
        self.totals.add_readings(snapshot.readings(), at);
        if needs.processes {
            self.totals
                .add_processes(&mut snapshot.processes, traffic, at);
        }
    }

    /// Takes in how processes ended, and says what is worth an event.
    pub fn add_ended(&mut self, now: i64, ended: Ended) -> Vec<Event> {
        self.ended.extend(ended.processes);
        self.changes.crashes(now, ended.crashes)
    }

    /// Whether the rates of the processes cover less than the time since the last recording.
    pub fn has_partial_rates(&self) -> bool {
        self.totals.several_process_readings()
    }

    pub fn complete_rates(&self, processes: &mut [Process]) {
        self.totals.average(processes);
    }

    /// Call it after [`Recorder::add`]. `needs` is what was read this time.
    pub fn record(
        &mut self,
        due: Due,
        needs: Needs,
        collectors: &Collectors,
        every: Duration,
        snapshot: &Snapshot,
        at: Instant,
    ) -> Recorded {
        let now = snapshot.time;
        let mut recorded = Recorded::default();
        if let Some(asleep) = self.asleep(snapshot.uptime_secs, every, at) {
            let text = gap(
                asleep.as_millis() as i64,
                "the machine was asleep or did not respond",
            );
            recorded.events.push(event(
                now,
                EventKind::Agent,
                Severity::Info,
                String::new(),
                text,
            ));
        }

        let mut sample = None;
        if due.system {
            let readings = self.totals.take_readings();
            if let Some((start, end)) = self.system.take(now, at) {
                let wanted = |reading: &&Reading| is_recorded(reading.metric, collectors);
                sample = Some(Sample {
                    start,
                    end,
                    readings: readings.iter().filter(wanted).cloned().collect(),
                    scan: None,
                });
                recorded.readings = Some(readings);
            }
        }
        if due.processes {
            if needs.processes {
                let (processes, remotes) = self.totals.take_processes();
                let ended = std::mem::take(&mut self.ended);
                if let Some((start, end)) = self.scans.take(now, at)
                    && collectors.processes
                {
                    let sample = sample.get_or_insert_with(|| Sample {
                        start,
                        end,
                        ..Sample::default()
                    });
                    sample.scan = Some(Scan {
                        start,
                        end,
                        processes,
                        remotes,
                        ended,
                    });
                }
            }
            let changes = &mut self.changes;
            // Without any service the system did not answer.
            if collectors.services && !snapshot.services.is_empty() {
                recorded
                    .events
                    .extend(changes.services(now, &snapshot.services));
            }
            if collectors.containers {
                recorded
                    .events
                    .extend(changes.containers(now, &snapshot.containers));
            }
            if collectors.ports {
                recorded.events.extend(changes.ports(now, &snapshot.ports));
            }
        }
        recorded.sample = sample;
        recorded
    }

    /// How long the machine was asleep since the last recording, if it was.
    fn asleep(&mut self, up: u64, every: Duration, at: Instant) -> Option<Duration> {
        let (before, up_before) = self.up.replace((at, up))?;
        let passed = at - before;
        // On Windows this clock goes on while the machine sleeps, elsewhere it stops.
        let asleep = if cfg!(windows) {
            passed.saturating_sub(every)
        } else {
            Duration::from_secs(up.saturating_sub(up_before)).saturating_sub(passed)
        };
        if asleep <= BREAK {
            return None;
        }
        if cfg!(windows) {
            self.system.asleep += asleep;
            self.scans.asleep += asleep;
        }
        Some(asleep)
    }
}

/// Rules and screens can ask for more than what gets recorded.
fn is_recorded(metric: Metric, collectors: &Collectors) -> bool {
    match metric {
        Metric::Temperature | Metric::FanSpeed => collectors.temperatures,
        Metric::GpuUsed | Metric::GpuMemoryUsed | Metric::GpuTemperature | Metric::GpuPower => {
            collectors.gpus
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketop_core::{Cpu, Service, ServiceState, Temperature};

    const ALL: Due = Due {
        system: true,
        processes: true,
        live: false,
    };
    const EVERY: Duration = Duration::from_secs(10);

    fn needs() -> Needs {
        Needs {
            cpu: true,
            processes: true,
            temperatures: true,
            services: true,
            ..Needs::default()
        }
    }

    fn snapshot(second: i64, cpu: f32) -> Snapshot {
        Snapshot {
            time: 1_000_000 + second * 1_000,
            uptime_secs: 500 + second as u64,
            cpu: Some(Cpu {
                usage: cpu,
                ..Cpu::default()
            }),
            temperatures: vec![Temperature::default()],
            processes: vec![Process {
                pid: 1,
                cpu,
                ..Process::default()
            }],
            services: vec![Service {
                name: "a".into(),
                state: ServiceState::Running,
                ..Service::default()
            }],
            ..Snapshot::default()
        }
    }

    #[test]
    fn the_first_reading_is_only_a_start() {
        let start = Instant::now();
        let mut recorder = Recorder::default();
        let mut read = |second: u64, cpu, due| {
            let mut snapshot = snapshot(second as i64, cpu);
            let at = start + Duration::from_secs(second);
            recorder.add(needs(), &mut snapshot, None, at);
            recorder.record(due, needs(), &Collectors::default(), EVERY, &snapshot, at)
        };
        let first = read(0, 0.0, ALL);
        assert_eq!((first.sample, first.readings), (None, None));

        let system = Due {
            processes: false,
            ..ALL
        };
        let second = read(10, 20.0, system).sample.unwrap();
        assert_eq!((second.start, second.end), (1_000_000, 1_010_000));
        assert_eq!(second.scan, None);
        assert_eq!(second.readings[0].value, 20.0);

        let third = read(20, 40.0, ALL).sample.unwrap();
        assert_eq!((third.start, third.end), (1_010_000, 1_020_000));
        let scan = third.scan.unwrap();
        assert_eq!((scan.start, scan.end), (1_000_000, 1_020_000));
        assert_eq!(scan.processes[0].cpu_ms, 2_000 + 4_000);
    }

    #[test]
    fn what_is_turned_off_reaches_the_rules_but_not_the_history() {
        let start = Instant::now();
        let off = Collectors {
            temperatures: false,
            processes: false,
            services: false,
            ..Collectors::default()
        };
        let mut recorder = Recorder::default();
        let mut last = Recorded::default();
        for second in [0, 10] {
            let mut snapshot = snapshot(second as i64, 0.0);
            let at = start + Duration::from_secs(second);
            if second > 0 {
                snapshot.services[0].state = ServiceState::Failed;
            }
            recorder.add(needs(), &mut snapshot, None, at);
            last = recorder.record(ALL, needs(), &off, EVERY, &snapshot, at);
        }
        let sample = last.sample.unwrap();
        assert_eq!(sample.scan, None);
        assert_eq!(last.events, []);
        let temperature = |readings: &[Reading]| {
            let mut metrics = readings.iter().map(|reading| reading.metric);
            metrics.any(|metric| metric == Metric::Temperature)
        };
        assert!(!temperature(&sample.readings));
        assert!(temperature(&last.readings.unwrap()));
    }

    #[test]
    fn sleep_is_a_gap_and_does_not_stretch_the_recording() {
        let start = Instant::now();
        let hour = 3_600;
        let mut recorder = Recorder::default();
        let mut read = |second: i64, at: u64| {
            let mut snapshot = snapshot(second, 10.0);
            let at = start + Duration::from_secs(at);
            recorder.add(needs(), &mut snapshot, None, at);
            recorder.record(ALL, needs(), &Collectors::default(), EVERY, &snapshot, at)
        };
        read(0, 0);
        assert_eq!(read(10, 10).events, []);
        // Only Windows counts the hour.
        let clock = if cfg!(windows) { hour as u64 } else { 0 };
        let after = read(20 + hour, 20 + clock);
        assert_eq!(after.events.len(), 1);
        assert!(after.events[0].message.contains("1 h 0 min"));
        let sample = after.sample.unwrap();
        assert_eq!(sample.end - sample.start, 10_000);
        assert_eq!(read(30 + hour, 30 + clock).events, []);
    }
}
