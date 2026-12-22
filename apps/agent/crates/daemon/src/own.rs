//! What the agent itself uses.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

const EVERY: Duration = Duration::from_secs(30);
/// Five minutes.
const KEEP: usize = 10;

pub struct Own {
    system: Option<System>,
    /// Time and milliseconds of CPU time, oldest first.
    samples: VecDeque<(Instant, u64)>,
}

impl Own {
    pub fn new() -> Self {
        let mut own = Self {
            system: System::new().ok(),
            samples: VecDeque::with_capacity(KEEP + 1),
        };
        own.sample();
        own
    }

    /// Call it now and then.
    pub fn sample(&mut self) {
        let recent = |(at, _): &(Instant, u64)| at.elapsed() < EVERY;
        if self.samples.back().is_some_and(recent) {
            return;
        }
        if let Some((cpu, _)) = self.read() {
            self.samples.push_back((Instant::now(), cpu));
            if self.samples.len() > KEEP {
                self.samples.pop_front();
            }
        }
    }

    /// Percent of one core over the last minutes, and bytes of memory.
    pub fn usage(&mut self) -> (f32, u64) {
        let Some((cpu, memory)) = self.read() else {
            return (0.0, 0);
        };
        let percent = self.samples.front().map_or(0.0, |(at, before)| {
            let millis = at.elapsed().as_secs_f64().max(0.001) * 1_000.0;
            cpu.saturating_sub(*before) as f64 / millis * 100.0
        });
        (percent as f32, memory)
    }

    fn read(&mut self) -> Option<(u64, u64)> {
        let system = self.system.as_mut()?;
        let pid = Pid::from_u32(std::process::id());
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing()
                .without_tasks()
                .with_cpu()
                .with_memory(),
        );
        let process = system.process(pid)?;
        Some((process.accumulated_cpu_time(), process.memory()))
    }
}

/// Seconds since the machine started.
pub fn uptime() -> u64 {
    System::uptime().unwrap_or(0)
}

/// Such as `Arch Linux`, `Ubuntu 26.04` or `Windows 11 Pro`.
pub fn system_name() -> String {
    if cfg!(windows) {
        System::long_os_version().unwrap_or_else(|_| "Windows".into())
    } else {
        let name = System::name().unwrap_or_else(|_| std::env::consts::OS.into());
        match System::os_version() {
            // Some have a word there, such as `rolling`.
            Ok(version) if version.starts_with(|c: char| c.is_ascii_digit()) => {
                format!("{name} {version}")
            }
            _ => name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_sees_itself() {
        let mut own = Own::new();
        let (cpu, memory) = own.usage();
        assert!(cpu >= 0.0 && cpu.is_finite());
        assert!(memory > 1 << 20, "{memory}");
        assert!(!system_name().is_empty());
    }
}
