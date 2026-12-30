//! How busy the processor was since the last reading. sysinfo goes by the order of the cores, so
//! when Linux switches one off, all after it get the values of others.

use std::time::{Duration, Instant};

use crate::Cpu;
use crate::kept::Kept;

/// Time since the system started, of one core or of all together.
#[derive(Clone, Copy)]
struct Times {
    busy: u64,
    idle: u64,
    /// Part of `idle`.
    io_wait: u64,
    /// Part of `busy`.
    steal: u64,
}

pub(crate) struct Usage {
    file: Kept,
    /// The clock of each core.
    clocks: Vec<Kept>,
    all: Option<Times>,
    /// By the number of the core. Nothing for one that is switched off.
    cores: Vec<Option<Times>>,
    /// The last result, and when it was worked out.
    last: Option<(Instant, Cpu)>,
}

impl Default for Usage {
    fn default() -> Self {
        Self {
            file: Kept::new("/proc/stat"),
            clocks: Vec::new(),
            all: None,
            cores: Vec::new(),
            last: None,
        }
    }
}

/// The kernel counts in hundredths of a second, so less time says nothing.
const SHORTEST: Duration = Duration::from_millis(200);

impl Usage {
    /// How busy all cores together and each one were, the wait and the steal. Without a reading
    /// before, usage is zero, and wait and steal are unknown.
    pub(crate) fn read(&mut self, buffer: &mut Vec<u8>) -> Cpu {
        if let Some((at, last)) = &self.last
            && at.elapsed() < SHORTEST
        {
            return last.clone();
        }
        let at = Instant::now();
        let text = self.file.read(buffer).unwrap_or_default();
        let used = self.update(text);
        self.last = Some((at, used.clone()));
        used
    }

    /// Mean clock in MHz of the cores that were switched on at the last reading.
    pub(crate) fn clock(&mut self, buffer: &mut Vec<u8>) -> Option<u32> {
        for core in self.clocks.len()..self.cores.len() {
            let path = format!("/sys/devices/system/cpu/cpu{core}/cpufreq/scaling_cur_freq");
            self.clocks.push(Kept::new(path));
        }
        let online = self.clocks.iter_mut().zip(&self.cores);
        let online = online.filter(|(_, on)| on.is_some());
        let khz = online.filter_map(|(clock, _)| clock.number::<f64>(buffer));
        // Virtual machines mostly have no cpufreq.
        mean(khz.map(|khz| khz / 1000.0)).or_else(|| {
            let text = std::fs::read_to_string("/proc/cpuinfo").ok()?;
            mean(cpuinfo_mhz(&text))
        })
    }

    fn update(&mut self, text: &str) -> Cpu {
        let (mut all, mut cores) = (None, Vec::new());
        for line in text.lines() {
            let Some((name, times)) = line
                .strip_prefix("cpu")
                .and_then(|line| line.split_once(' '))
            else {
                break;
            };
            if name.is_empty() {
                all = parse(times);
            } else if let Ok(number) = name.parse::<u16>() {
                let length = cores.len().max(usize::from(number) + 1);
                cores.resize(length, None);
                cores[usize::from(number)] = parse(times);
            }
        }
        // Those with the highest numbers can be switched off, too.
        let length = cores.len().max(self.cores.len());
        cores.resize(length, None);
        let before = self.cores.iter().copied().chain(std::iter::repeat(None));
        let cpu = Cpu {
            usage: percent(self.all, all),
            cores: before
                .zip(&cores)
                .map(|(old, new)| percent(old, *new))
                .collect(),
            io_wait: share(self.all, all, |times| times.io_wait),
            steal: share(self.all, all, |times| times.steal),
            ..Cpu::default()
        };
        (self.all, self.cores) = (all, cores);
        cpu
    }
}

/// user, nice, system, idle, iowait, irq, softirq, steal. The rest is for guests, which `user` and
/// `nice` already include.
fn parse(times: &str) -> Option<Times> {
    let mut fields = [0; 8];
    let mut times = times.split_ascii_whitespace();
    for field in &mut fields {
        *field = times.next()?.parse().ok()?;
    }
    let idle = fields[3] + fields[4];
    Some(Times {
        busy: fields.iter().sum::<u64>() - idle,
        idle,
        io_wait: fields[4],
        steal: fields[7],
    })
}

fn percent(old: Option<Times>, new: Option<Times>) -> f32 {
    let (Some(old), Some(new)) = (old, new) else {
        return 0.0;
    };
    // The kernel sometimes takes back a little of the time that it waited for disks.
    let busy = new.busy.saturating_sub(old.busy);
    let idle = new.idle.saturating_sub(old.idle);
    (busy * 100) as f32 / (busy + idle).max(1) as f32
}

/// One part of all the time between two readings, in percent.
fn share(old: Option<Times>, new: Option<Times>, part: fn(Times) -> u64) -> Option<f32> {
    let (old, new) = (old?, new?);
    let all = (new.busy + new.idle).saturating_sub(old.busy + old.idle);
    let part = part(new).saturating_sub(part(old));
    (all > 0).then(|| (part * 100) as f32 / all as f32)
}

/// The "cpu MHz" lines of /proc/cpuinfo. Many ARM processors have none.
fn cpuinfo_mhz(text: &str) -> impl Iterator<Item = f64> {
    text.lines().filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        (name.trim() == "cpu MHz").then(|| value.trim().parse().ok())?
    })
}

/// `None` without values, and for a machine that says zero.
fn mean(values: impl Iterator<Item = f64>) -> Option<u32> {
    let (count, sum) = values.fold((0, 0.0), |(count, sum), value| (count + 1, sum + value));
    (sum > 0.0).then(|| (sum / f64::from(count)).round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cores_keep_their_numbers_when_one_is_switched_off() {
        let mut usage = Usage::default();
        let first = "cpu  100 0 100 800 0 0 0 0 0 0\n\
            cpu0 50 0 50 400 0 0 0 0 0 0\n\
            cpu1 10 0 10 200 0 0 0 0 0 0\n\
            cpu2 40 0 40 200 0 0 0 0 0 0\nintr 5\ncpu9 1 1\n";
        let cpu = usage.update(first);
        assert_eq!((cpu.usage, cpu.cores), (0.0, vec![0.0; 3]));
        assert_eq!(
            (cpu.io_wait, cpu.steal),
            (None, None),
            "nothing to compare with"
        );

        let second = "cpu  130 10 110 830 10 5 5 0 20 0\n\
            cpu0 80 0 50 420 0 0 0 0 0 0\n\
            cpu2 40 10 60 200 10 5 5 10 20 0\nintr 5\n";
        let cpu = usage.update(second);
        assert_eq!(cpu.usage, 60.0);
        assert_eq!(cpu.cores, [60.0, 0.0, 5000.0 / 60.0]);
        // 10 of the 100 that passed.
        assert_eq!((cpu.io_wait, cpu.steal), (Some(10.0), Some(0.0)));

        // It is back, and the kernel took back a little.
        let third = "cpu  140 10 110 870 5 5 5 0 0 0\n\
            cpu0 80 0 50 420 0 0 0 0 0 0\n\
            cpu1 90 0 90 900 0 0 0 0 0 0\n\
            cpu2 50 10 60 230 5 5 5 10 0 0\nintr 5\n";
        let Cpu {
            usage: all, cores, ..
        } = usage.update(third);
        assert!((all - 1000.0 / 45.0).abs() < 0.01, "{all}");
        assert_eq!(cores[..2], [0.0, 0.0]);
        assert!((cores[2] - 1000.0 / 35.0).abs() < 0.01, "{cores:?}");

        let last = "cpu  140 10 110 870 5 5 5 0 0 0\ncpu0 80 0 50 420 0 0 0 0 0 0\nintr 5\n";
        assert_eq!(usage.update(last).cores, [0.0; 3], "the last ones are off");
    }

    #[test]
    fn time_taken_by_the_host_is_busy_and_told_apart() {
        let mut usage = Usage::default();
        usage.update("cpu  0 0 0 0 0 0 0 0\n");
        let cpu = usage.update("cpu  60 0 0 20 0 0 0 20\n");
        assert_eq!((cpu.usage, cpu.steal), (80.0, Some(20.0)));
    }

    #[test]
    fn averages_the_clock_that_cpuinfo_says() {
        let text = "processor\t: 0\ncpu MHz\t\t: 1000.000\ncpu MHz\t\t: 3001.000\n";
        assert_eq!(mean(cpuinfo_mhz(text)), Some(2001));
        assert_eq!(mean(cpuinfo_mhz("BogoMIPS\t: 108.00\n")), None);
    }
}
