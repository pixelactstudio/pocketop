//! What the agent itself uses.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

const EVERY: Duration = Duration::from_secs(30);
/// Five minutes.
const KEEP: usize = 10;
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

pub struct Own {
    /// When the machine was last read for the history, and how often that should be.
    read_at: (Instant, Duration),
    system: Option<System>,
    /// Time and milliseconds of CPU time, oldest first.
    samples: VecDeque<(Instant, u64)>,
}

impl Own {
    pub fn new() -> Self {
        let mut own = Self {
            read_at: (Instant::now(), EVERY),
            system: System::new().ok(),
            samples: VecDeque::with_capacity(KEEP + 1),
        };
        own.sample();
        own
    }

    /// Call it after each reading for the history. They should be this far apart.
    pub fn read(&mut self, every: Duration) {
        self.read_at = (Instant::now(), every);
        self.sample();
    }

    /// How long nothing was read, when that is too long. A disk or a driver that hangs can stop
    /// the readings, and nothing else would show it.
    pub fn silence(&self) -> Option<Duration> {
        let (at, every) = self.read_at;
        Some(at.elapsed()).filter(|silence| *silence > (every * 3).max(LONGEST_PAUSE))
    }

    fn sample(&mut self) {
        let recent = |(at, _): &(Instant, u64)| at.elapsed() < EVERY;
        if self.samples.back().is_some_and(recent) {
            return;
        }
        if let Some((cpu, _)) = self.measure() {
            self.samples.push_back((Instant::now(), cpu));
            if self.samples.len() > KEEP {
                self.samples.pop_front();
            }
        }
    }

    /// Percent of one core over the last minutes, and bytes of memory.
    pub fn usage(&mut self) -> (f32, u64) {
        let Some((cpu, memory)) = self.measure() else {
            return (0.0, 0);
        };
        let percent = self.samples.front().map_or(0.0, |(at, before)| {
            let millis = at.elapsed().as_secs_f64().max(0.001) * 1_000.0;
            cpu.saturating_sub(*before) as f64 / millis * 100.0
        });
        (percent as f32, memory)
    }

    fn measure(&mut self) -> Option<(u64, u64)> {
        if let Some(usage) = pocketop_core::own_usage() {
            return Some(usage);
        }
        let process = look_at(self.system.as_mut()?, std::process::id())?;
        Some((process.accumulated_cpu_time(), process.memory()))
    }
}

fn look_at(system: &mut System, pid: u32) -> Option<&sysinfo::Process> {
    let pid = Pid::from_u32(pid);
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing()
            .without_tasks()
            .with_cpu()
            .with_memory(),
    );
    system.process(pid)
}

/// The name of another process, if it still is the one that started at that time.
pub fn process_name(pid: u32, started: u64) -> Option<String> {
    let mut system = System::new().ok()?;
    let process = look_at(&mut system, pid)?;
    // Both are rounded to seconds, maybe not the same way.
    (process.start_time().abs_diff(started) <= 1)
        .then(|| process.name().to_string_lossy().into_owned())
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

        let pid = std::process::id();
        let started = look_at(&mut System::new().unwrap(), pid)
            .unwrap()
            .start_time();
        assert!(process_name(pid, started).is_some());
        assert_eq!(process_name(pid, started + 60), None, "another process");
    }

    #[test]
    fn readings_that_stop_are_noticed() {
        let ago = |seconds| Instant::now().checked_sub(Duration::from_secs(seconds));
        let mut own = Own::new();
        let mut silence = |ago: Option<Instant>, every| {
            // Windows counts from the start of the machine, which can be a moment ago.
            own.read_at = (ago?, Duration::from_secs(every));
            Some(own.silence().is_some())
        };
        assert_eq!(silence(ago(0), 10), Some(false));
        assert!(silence(ago(50), 10).is_none_or(|silent| !silent));
        assert!(silence(ago(70), 10).is_none_or(|silent| silent));
        assert!(silence(ago(70), 30).is_none_or(|silent| !silent));
    }
}
