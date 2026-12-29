//! The processes as the lists show them. The numbers of a process jump around from second to second,
//! and nobody can read a list that is sorted by them. So it changes only every few seconds, and shows
//! the average of that time.

use std::collections::HashMap;

use pocketop_core::Process;

use crate::table::Entry;

/// Readings come about once a second, and not exactly.
const EARLY: i64 = 300;
/// After a longer break, what was added up before is worth nothing.
const BREAK: i64 = 2_500;

pub struct Steady {
    pub processes: Vec<Process>,
    /// Seconds between two changes.
    pub pace: i64,
    /// Those that can be chosen, from short to long.
    pub paces: Vec<i64>,
    sums: HashMap<u64, Sum>,
    /// Unix milliseconds of the next change, and of the last reading.
    next: i64,
    last: i64,
    /// Readings since the start or the last break.
    readings: u32,
}

#[derive(Default)]
struct Sum {
    count: u32,
    cpu: f64,
    /// Read, written, down and up.
    rates: [f64; 4],
}

impl Steady {
    /// Begins with the pace from the config file, which can also be one of its own.
    pub fn new(pace: i64) -> Self {
        let mut paces = vec![1, 2, 3, 5, 10, pace];
        paces.sort_unstable();
        paces.dedup();
        Self {
            processes: Vec::new(),
            pace,
            paces,
            sums: HashMap::new(),
            next: 0,
            last: 0,
            readings: 0,
        }
    }

    /// Takes a new reading, and shows it only when it is time for that. Returns whether it did.
    pub fn add(&mut self, now: i64, processes: &[Process]) -> bool {
        if !(0..BREAK).contains(&(now - self.last)) {
            self.sums.clear();
            self.readings = 0;
        }
        self.last = now;
        self.readings += 1;
        for process in processes {
            let sum = self.sums.entry(process.key()).or_default();
            sum.count += 1;
            sum.cpu += f64::from(process.cpu);
            let rates = [
                process.read_rate,
                process.write_rate,
                process.down_rate.unwrap_or(0.0),
                process.up_rate.unwrap_or(0.0),
            ];
            for (sum, rate) in sum.rates.iter_mut().zip(rates) {
                *sum += rate;
            }
        }
        // Without an agent, the first reading has no rates yet, so the second one is shown too.
        if self.readings > 2 && now < self.next - EARLY {
            return false;
        }
        self.next = now + self.pace * 1000;
        let average = |process| self.average(process);
        self.processes = processes.iter().map(average).collect();
        self.sums.clear();
        true
    }

    fn average(&self, process: &Process) -> Process {
        let mut process = process.clone();
        if let Some(sum) = self.sums.get(&process.key()) {
            let count = f64::from(sum.count);
            let [read, written, down, up] = sum.rates.map(|rate| rate / count);
            process.cpu = (sum.cpu / count) as f32;
            process.read_rate = read;
            process.write_rate = written;
            process.down_rate = process.down_rate.map(|_| down);
            process.up_rate = process.up_rate.map(|_| up);
        }
        process
    }

    /// Shows the next reading at once, such as after something was ended.
    pub fn hurry(&mut self) {
        self.next = 0;
    }

    /// The next longer or shorter time.
    pub fn change_pace(&mut self, by: isize) {
        let now = self.paces.iter().position(|pace| *pace >= self.pace);
        let next = now.unwrap_or(0).saturating_add_signed(by);
        self.set_pace(self.paces[next.min(self.paces.len() - 1)]);
    }

    pub fn set_pace(&mut self, seconds: i64) {
        self.pace = seconds;
        self.hurry();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, cpu: f32) -> Process {
        Process {
            pid,
            cpu,
            read_rate: f64::from(cpu),
            ..Process::default()
        }
    }

    #[test]
    fn shows_the_average_of_a_few_seconds() {
        let mut steady = Steady::new(3);
        let shown = |steady: &Steady| -> Vec<f32> {
            steady.processes.iter().map(|process| process.cpu).collect()
        };
        let mut now = 1_000_000;
        let mut seen = Vec::new();
        for cpu in [0.0, 10.0, 90.0, 0.0, 30.0, 70.0] {
            steady.add(now, &[process(1, cpu)]);
            seen.push(shown(&steady)[0]);
            now += 990;
        }
        assert_eq!(seen, [0.0, 10.0, 10.0, 10.0, 40.0, 40.0]);
        assert_eq!(steady.processes[0].read_rate, 40.0);

        steady.hurry();
        assert!(steady.add(now, &[process(2, 5.0)]));
        assert_eq!(shown(&steady), [5.0], "the other one is gone");
        // After a break, everything before it is old.
        steady.add(now + 60_000, &[process(2, 50.0)]);
        assert_eq!(shown(&steady), [50.0]);
    }

    #[test]
    fn the_pace_has_limits() {
        let mut steady = Steady::new(4);
        steady.change_pace(1);
        assert_eq!(steady.pace, 5);
        steady.change_pace(9);
        assert_eq!(steady.pace, 10);
        steady.change_pace(-9);
        assert_eq!(steady.pace, 1);
    }
}
