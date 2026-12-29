//! What happened to the machine since the agent last ran. The agent writes down the start of the
//! machine that it runs in, and how it was stopped, and reads that at its next start.
//!
//! shortcut: an agent that was killed and not started again before the machine restarted looks like
//! a machine that went down. The service manager starts it again within seconds, so look at the
//! journal of the boot before when that turns out to happen.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use pocketop_core::{boot_id, log};

const FILE: &str = "last-run";
/// How the agent was left, as the first word of the file.
const RUNNING: &str = "running";
const STOPPED: &str = "stopped";
const SHUT_DOWN: &str = "shut-down";

static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

/// For the service manager of Windows, which says why it stops a service.
pub fn shutting_down() {
    SHUTTING_DOWN.store(true, Ordering::Relaxed);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Since {
    /// The first start, or nothing can be read.
    Unknown,
    /// The machine kept running, and the agent was stopped as it should, such as for an update.
    Stopped,
    /// The machine kept running, and nobody stopped the agent.
    Killed,
    /// The machine started again, and the agent never heard that it was shut down.
    Down,
    /// The machine shut down, and told the agent.
    ShutDown,
    /// The machine started again, but the agent was stopped before, so how is not known.
    Restarted,
}

pub struct LastRun {
    path: PathBuf,
    /// Empty when the system does not tell.
    boot: String,
}

impl LastRun {
    /// Reads what was left, and writes down that the agent runs. `uptime` is that of the machine in
    /// seconds.
    pub fn open(state_dir: &Path, uptime: u64) -> (Self, Since) {
        let path = state_dir.join(FILE);
        let last_run = Self {
            path,
            boot: boot_id().unwrap_or_default(),
        };
        let since = last_run.since(uptime);
        last_run.write(RUNNING);
        (last_run, since)
    }

    /// The agent was asked to stop. Call it at once, as Windows does not wait long.
    pub fn stopped(&self) {
        if SHUTTING_DOWN.load(Ordering::Relaxed) {
            return self.write(SHUT_DOWN);
        }
        // First, in case systemd does not answer before the agent is killed.
        self.write(STOPPED);
        if systemd_is_stopping() {
            self.write(SHUT_DOWN);
        }
    }

    fn since(&self, uptime: u64) -> Since {
        let Ok(text) = fs::read_to_string(&self.path) else {
            return Since::Unknown;
        };
        let (how, boot) = text.split_once(' ').unwrap_or((&text, ""));
        let restarted = if boot.is_empty() || self.boot.is_empty() {
            // The file is older than this start of the machine. A clock that was changed can
            // mislead this, so it is only for a system without a number for its starts.
            let written = fs::metadata(&self.path).and_then(|file| file.modified());
            let ago = written.ok().and_then(|at| at.elapsed().ok());
            ago.is_some_and(|ago| ago.as_secs() > uptime)
        } else {
            boot != self.boot
        };
        match (how, restarted) {
            (RUNNING, false) => Since::Killed,
            (RUNNING, true) => Since::Down,
            (STOPPED | SHUT_DOWN, false) => Since::Stopped,
            (STOPPED, true) => Since::Restarted,
            (SHUT_DOWN, true) => Since::ShutDown,
            _ => Since::Unknown,
        }
    }

    /// On the disk when this returns, because what follows may be a power cut.
    fn write(&self, how: &str) {
        let text = format!("{how} {}", self.boot);
        let written = pocketop_alerts::write(&self.path, &text);
        // The new name has to survive a power cut as well.
        #[cfg(unix)]
        let written = written.and_then(|()| match self.path.parent() {
            Some(parent) => fs::File::open(parent)?.sync_all(),
            None => Ok(()),
        });
        if let Err(error) = written {
            log(&format!("Cannot write {}: {error}", self.path.display()));
            // What an earlier time left would be taken for true. Nothing is better, and removing it
            // works also on a full disk.
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn systemd_is_stopping() -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let state = std::process::Command::new("systemctl")
        .arg("is-system-running")
        .env("SYSTEMD_BUS_TIMEOUT", "3")
        .stdin(std::process::Stdio::null())
        .output();
    state.is_ok_and(|state| state.stdout.trim_ascii() == b"stopping")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_start_knows_what_happened() {
        let dir = std::env::temp_dir().join(format!("pocketop-last-run-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        let _ = fs::remove_file(&path);
        let open = || LastRun::open(&dir, 1_000_000).1;

        assert_eq!(open(), Since::Unknown, "the very first start");
        assert_eq!(open(), Since::Killed);
        let (last_run, _) = LastRun::open(&dir, 60);
        last_run.write(STOPPED);
        assert_eq!(open(), Since::Stopped);

        let reboots = [
            (RUNNING, Since::Down),
            (STOPPED, Since::Restarted),
            (SHUT_DOWN, Since::ShutDown),
        ];
        // macOS gives no number to tell another start apart.
        for (how, since) in reboots.into_iter().filter(|_| boot_id().is_some()) {
            fs::write(&path, format!("{how} another-boot")).unwrap();
            assert_eq!(open(), since, "{how}");
        }

        fs::write(&path, "").unwrap();
        assert_eq!(open(), Since::Unknown, "a file that says nothing");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn linux_and_windows_number_their_starts() {
        let first = boot_id().expect("no number for this start of the machine");
        assert_eq!(boot_id(), Some(first));
    }
}
