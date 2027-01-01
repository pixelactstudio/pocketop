//! How busy the processor was since the last reading. The performance counters that sysinfo reads
//! compare with the clock. It goes on while the machine sleeps, so after each sleep all cores looked
//! completely busy. The times in here all stand still together.

use std::time::{Duration, Instant};

use windows::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessorPerformanceInformation,
};
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION as Core;
use windows::core::w;

use crate::Cpu;
use crate::counter::Counters;

/// Windows counts in steps of 16 ms, so less time says nothing.
const SHORTEST: Duration = Duration::from_millis(200);
/// Windows puts more than 64 in several groups.
/// shortcut: only the group that the agent runs in is seen, as before. Ask with
/// `NtQuerySystemInformationEx` for each group when somebody has such a machine.
const MOST: usize = 64;

/// Time since the system started, in units of 100 ns.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Times {
    busy: i64,
    all: i64,
}

#[derive(Default)]
pub(crate) struct Usage {
    cores: Vec<Times>,
    /// The last result, and when it was worked out.
    last: Option<(Instant, Cpu)>,
    /// The base clock, and how fast the processor was compared to it.
    clock: Option<Counters<2>>,
}

impl Usage {
    /// How busy all cores together and each one were. Zero without a reading before.
    pub(crate) fn read(&mut self) -> Cpu {
        if let Some((at, last)) = &self.last
            && at.elapsed() < SHORTEST
        {
            return last.clone();
        }
        let now = times();
        let cpu = used(&self.cores, &now);
        self.cores = now;
        self.last = Some((Instant::now(), cpu.clone()));
        cpu
    }

    /// Mean of all cores in megahertz since the last call, as in Task Manager. Nothing at the first one.
    pub(crate) fn clock(&mut self) -> Option<u32> {
        if self.clock.is_none() {
            self.clock = Counters::open([
                w!(r"\Processor Information(_Total)\Processor Frequency"),
                w!(r"\Processor Information(_Total)\% Processor Performance"),
            ]);
        }
        let [base, percent] = self.clock.as_ref()?.read();
        let clock = base.first()?.1 * percent.first()?.1 / 100.0;
        (clock >= 1.0).then_some(clock as u32)
    }
}

fn times() -> Vec<Times> {
    let mut cores = [Core::default(); MOST];
    let mut filled = 0;
    // SAFETY: the buffer is as large as said, and both outlive the call.
    let status = unsafe {
        let (start, size) = (cores.as_mut_ptr().cast(), size_of_val(&cores) as u32);
        NtQuerySystemInformation(
            SystemProcessorPerformanceInformation,
            start,
            size,
            &mut filled,
        )
    };
    if status.is_err() {
        return Vec::new();
    }
    let cores = cores.iter().take(filled as usize / size_of::<Core>());
    // The time of the kernel includes the idle time.
    let times = cores.map(|core| Times {
        busy: core.KernelTime + core.UserTime - core.IdleTime,
        all: core.KernelTime + core.UserTime,
    });
    times.collect()
}

fn used(before: &[Times], now: &[Times]) -> Cpu {
    let (mut busy, mut all) = (0, 0);
    let mut cores = vec![0.0; now.len()];
    for ((percent, before), now) in cores.iter_mut().zip(before).zip(now) {
        let part = (now.busy - before.busy).max(0);
        let whole = (now.all - before.all).max(part);
        *percent = share(part, whole);
        busy += part;
        all += whole;
    }
    Cpu {
        usage: share(busy, all),
        cores,
        ..Cpu::default()
    }
}

fn share(part: i64, whole: i64) -> f32 {
    (part as f64 * 100.0 / whole.max(1) as f64) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn works_out_the_usage_of_the_cores() {
        let times = |busy, all| Times { busy, all };
        let before = [times(100, 1000), times(50, 1000)];
        let now = [times(600, 2000), times(50, 2000)];
        let cpu = used(&before, &now);
        assert_eq!((cpu.usage, cpu.cores), (25.0, vec![50.0, 0.0]));
        assert_eq!(used(&[], &now).cores, [0.0, 0.0], "nothing to compare with");
        assert_eq!(used(&now, &now).usage, 0.0);
    }

    #[test]
    fn sees_a_busy_core() {
        let mut usage = Usage::default();
        assert_eq!(usage.read().usage, 0.0);
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(500) {}
        let cpu = usage.read();
        let cores = std::thread::available_parallelism().unwrap().get();
        assert_eq!(cpu.cores.len(), cores.min(MOST));
        // Half of what it takes, because other programs and tests want the core as well.
        assert!(cpu.usage > 50.0 / cores as f32, "{cpu:?}");
    }
}
