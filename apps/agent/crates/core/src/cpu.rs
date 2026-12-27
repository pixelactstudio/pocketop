//! How busy the processor was since the last reading. sysinfo goes by the order of the cores, so
//! when Linux switches one off, all after it get the values of others.

use std::time::{Duration, Instant};

/// Time since the system started, of one core or of all together.
#[derive(Clone, Copy)]
struct Times {
    busy: u64,
    idle: u64,
}

#[derive(Default)]
pub(crate) struct Usage {
    all: Option<Times>,
    /// By the number of the core. Nothing for one that is switched off.
    cores: Vec<Option<Times>>,
    /// The last result, and when it was worked out.
    last: Option<(Instant, (f32, Vec<f32>))>,
}

/// The kernel counts in hundredths of a second, so less time says nothing.
const SHORTEST: Duration = Duration::from_millis(200);

impl Usage {
    /// Percent for all cores together, and for each one. Zero without a reading before.
    pub(crate) fn read(&mut self) -> (f32, Vec<f32>) {
        if let Some((at, last)) = &self.last
            && at.elapsed() < SHORTEST
        {
            return last.clone();
        }
        let at = Instant::now();
        let used = self.update(&std::fs::read_to_string("/proc/stat").unwrap_or_default());
        self.last = Some((at, used.clone()));
        used
    }

    fn update(&mut self, text: &str) -> (f32, Vec<f32>) {
        let mut now = Self::default();
        for line in text.lines() {
            let Some((name, times)) = line
                .strip_prefix("cpu")
                .and_then(|line| line.split_once(' '))
            else {
                break;
            };
            if name.is_empty() {
                now.all = parse(times);
            } else if let Ok(number) = name.parse::<u16>() {
                let length = now.cores.len().max(usize::from(number) + 1);
                now.cores.resize(length, None);
                now.cores[usize::from(number)] = parse(times);
            }
        }
        // Those with the highest numbers can be switched off, too.
        let length = now.cores.len().max(self.cores.len());
        now.cores.resize(length, None);
        let used = percent(self.all, now.all);
        let before = self.cores.iter().copied().chain(std::iter::repeat(None));
        let cores = before.zip(&now.cores);
        let cores = cores.map(|(old, new)| percent(old, *new)).collect();
        *self = now;
        (used, cores)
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
        assert_eq!(usage.update(first), (0.0, vec![0.0; 3]));

        let second = "cpu  130 10 110 830 10 5 5 0 20 0\n\
            cpu0 80 0 50 420 0 0 0 0 0 0\n\
            cpu2 40 10 60 200 10 5 5 10 20 0\nintr 5\n";
        let (all, cores) = usage.update(second);
        assert_eq!(all, 60.0);
        assert_eq!(cores, [60.0, 0.0, 5000.0 / 60.0]);

        // It is back, and the kernel took back a little.
        let third = "cpu  140 10 110 870 5 5 5 0 0 0\n\
            cpu0 80 0 50 420 0 0 0 0 0 0\n\
            cpu1 90 0 90 900 0 0 0 0 0 0\n\
            cpu2 50 10 60 230 5 5 5 10 0 0\nintr 5\n";
        let (all, cores) = usage.update(third);
        assert!((all - 1000.0 / 45.0).abs() < 0.01, "{all}");
        assert_eq!(cores[..2], [0.0, 0.0]);
        assert!((cores[2] - 1000.0 / 35.0).abs() < 0.01, "{cores:?}");

        let last = "cpu  140 10 110 870 5 5 5 0 0 0\ncpu0 80 0 50 420 0 0 0 0 0 0\nintr 5\n";
        assert_eq!(usage.update(last).1, [0.0; 3], "the last ones are off");
    }
}
