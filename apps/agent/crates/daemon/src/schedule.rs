//! When to read what.

use std::time::{Duration, Instant};

use pocketop_config::Sampling;
use pocketop_core::Needs;

/// Readings that are this close together become one.
const TOGETHER: Duration = Duration::from_millis(100);
/// CPU usage over less time than this is noise.
const SHORTEST: Duration = Duration::from_millis(200);

pub struct Schedule {
    system: Timer,
    processes: Timer,
    live: Timer,
    watched: Needs,
    last: Option<Instant>,
}

struct Timer {
    next: Instant,
    every: Duration,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Due {
    pub system: bool,
    pub processes: bool,
    pub live: bool,
}

impl Timer {
    fn due(&self, now: Instant) -> bool {
        self.next <= now + TOGETHER
    }

    /// Stays in step, also after a break.
    fn advance(&mut self, now: Instant) {
        let late = now.saturating_duration_since(self.next);
        let steps = late.as_millis() / self.every.as_millis().max(1) + 1;
        self.next += self.every * steps as u32;
    }
}

impl Schedule {
    /// The first reading is due at once.
    pub fn new(sampling: &Sampling, now: Instant) -> Self {
        let timer = |every: pocketop_config::Period| Timer {
            next: now,
            every: every.0,
        };
        Self {
            system: timer(sampling.system),
            processes: timer(sampling.processes),
            live: timer(sampling.live),
            watched: Needs::default(),
            last: None,
        }
    }

    pub fn set_sampling(&mut self, sampling: &Sampling, now: Instant) {
        *self = Self {
            watched: self.watched,
            last: self.last,
            ..Self::new(sampling, now)
        };
    }

    pub fn watched(&self) -> Needs {
        self.watched
    }

    /// A new screen gets its first reading at once.
    pub fn watch(&mut self, needs: Needs, now: Instant) {
        if !covers(self.watched, needs) {
            self.live.next = self.last.map_or(now, |last| now.max(last + SHORTEST));
        }
        self.watched = needs;
    }

    /// How long to wait before a reading that nobody planned.
    pub fn rest(&self, now: Instant) -> Duration {
        self.last.map_or(Duration::ZERO, |last| {
            (last + SHORTEST).saturating_duration_since(now)
        })
    }

    pub fn next(&self) -> Instant {
        let next = self.system.next.min(self.processes.next);
        if self.is_live() {
            next.min(self.live.next)
        } else {
            next
        }
    }

    fn is_live(&self) -> bool {
        self.watched != Needs::default()
    }

    /// What to read now. Expects the reading to follow.
    pub fn take(&mut self, now: Instant) -> Due {
        if self.next() > now {
            return Due::default();
        }
        let due = Due {
            system: self.system.due(now),
            processes: self.processes.due(now),
            live: self.is_live() && self.live.due(now),
        };
        if due.system {
            self.system.advance(now);
        }
        if due.processes {
            self.processes.advance(now);
        }
        if due.live {
            // In step with the recordings, so that one reading serves both.
            let every = self.live.every.as_millis().max(1) as u64;
            let until = (self.system.next - now).as_millis() as u64;
            let rest = Duration::from_millis(until % every);
            self.live.next = now
                + if rest < SHORTEST {
                    rest + self.live.every
                } else {
                    rest
                };
        }
        self.last = Some(now);
        due
    }
}

/// Everything that at least one of them needs. Does not compile when a field is missing.
pub fn union(a: Needs, b: Needs) -> Needs {
    Needs {
        cpu: a.cpu || b.cpu,
        memory: a.memory || b.memory,
        disks: a.disks || b.disks,
        networks: a.networks || b.networks,
        temperatures: a.temperatures || b.temperatures,
        batteries: a.batteries || b.batteries,
        gpus: a.gpus || b.gpus,
        processes: a.processes || b.processes,
        services: a.services || b.services,
        containers: a.containers || b.containers,
        ports: a.ports || b.ports,
        fans: a.fans || b.fans,
        busiest: a.busiest || b.busiest,
    }
}

pub fn covers(have: Needs, want: Needs) -> bool {
    union(have, want) == have
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketop_config::Period;

    fn sampling() -> Sampling {
        Sampling::default()
    }

    fn cpu() -> Needs {
        Needs {
            cpu: true,
            ..Needs::default()
        }
    }

    /// Follows the schedule for a while, always a bit late, and returns what was due when.
    fn follow(schedule: &mut Schedule, start: Instant, until: u64) -> Vec<(u64, Due)> {
        let mut readings = Vec::new();
        loop {
            let now = schedule.next().max(start) + Duration::from_millis(1);
            let second = (now - start).as_secs_f64().round() as u64;
            if second > until {
                return readings;
            }
            readings.push((second, schedule.take(now)));
        }
    }

    #[test]
    fn idle_reads_only_when_something_is_recorded() {
        let start = Instant::now();
        let mut schedule = Schedule::new(&sampling(), start);
        let readings = follow(&mut schedule, start, 60);
        let seconds: Vec<_> = readings.iter().map(|reading| reading.0).collect();
        assert_eq!(seconds, [0, 10, 20, 30, 40, 50, 60]);
        let scans: Vec<_> = readings
            .iter()
            .filter(|reading| reading.1.processes)
            .collect();
        assert_eq!(scans.len(), 3, "0, 30 and 60");
        assert!(readings.iter().all(|(_, due)| due.system && !due.live));
    }

    #[test]
    fn live_readings_fall_together_with_recordings() {
        let start = Instant::now();
        let mut schedule = Schedule::new(&sampling(), start);
        assert!(schedule.take(start).system);
        // Somebody comes at an odd moment and sees something at once.
        let come = start + Duration::from_millis(3_700);
        schedule.watch(cpu(), come);
        assert_eq!(schedule.next(), come);
        let live = Due {
            live: true,
            ..Due::default()
        };
        assert_eq!(schedule.take(come), live);

        let readings = follow(&mut schedule, start, 40);
        assert_eq!(readings.len(), 37, "seconds 4 to 40, nothing extra");
        assert!(readings.iter().all(|(_, due)| due.live));
        let recorded = readings.iter().filter(|(_, due)| due.system).count();
        assert_eq!(recorded, 4);

        schedule.watch(Needs::default(), start + Duration::from_secs(41));
        assert_eq!(follow(&mut schedule, start, 60).len(), 2, "idle again");
    }

    #[test]
    fn switching_screens_quickly_keeps_a_distance() {
        let start = Instant::now();
        let mut schedule = Schedule::new(&sampling(), start);
        schedule.take(start);
        schedule.watch(cpu(), start + Duration::from_millis(10));
        assert_eq!(schedule.next(), start + SHORTEST);
        assert_eq!(
            schedule.take(start + Duration::from_millis(150)),
            Due::default()
        );
    }

    #[test]
    fn a_break_does_not_cause_a_burst() {
        let start = Instant::now();
        let mut schedule = Schedule::new(&sampling(), start);
        schedule.take(start);
        let later = start + Duration::from_secs(1_003);
        assert!(schedule.take(later).processes);
        assert_eq!(schedule.next(), start + Duration::from_secs(1_010));
        assert_eq!(schedule.take(later), Due::default());
    }

    #[test]
    fn periods_that_do_not_fit_together_work_too() {
        let start = Instant::now();
        let odd = Sampling {
            system: Period::seconds(7),
            processes: Period::seconds(3),
            live: Period::seconds(5),
            ..sampling()
        };
        let mut schedule = Schedule::new(&odd, start);
        schedule.watch(cpu(), start);
        let readings = follow(&mut schedule, start, 42);
        let count = |of: fn(&Due) -> bool| readings.iter().filter(|(_, due)| of(due)).count();
        assert_eq!(count(|due| due.system), 7);
        assert_eq!(count(|due| due.processes), 15);
        assert!((7..=14).contains(&count(|due| due.live)));
    }
}
