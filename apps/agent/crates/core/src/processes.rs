//! All processes, with what each one used since the reading before.

#[cfg(not(target_os = "linux"))]
use std::collections::HashMap;
use std::time::Instant;

#[cfg(not(target_os = "linux"))]
use crate::Process;

#[cfg(windows)]
mod accounts;
#[cfg(target_os = "linux")]
mod ends;
#[cfg(target_os = "linux")]
mod kernel;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod private;
#[cfg(target_os = "linux")]
pub(crate) use linux::{Processes, name_of};

#[cfg(not(target_os = "linux"))]
pub(crate) struct Processes {
    system: sysinfo::System,
    users: Option<sysinfo::Users>,
    users_read_at: Option<Instant>,
    #[cfg(windows)]
    accounts: accounts::Accounts,
    /// Milliseconds of CPU time per process at the last reading. A PID can be used again, so the
    /// start time is part of the key.
    cpu_times: HashMap<(u32, u64), u64>,
    read_at: Option<Instant>,
}

#[cfg(not(target_os = "linux"))]
impl Processes {
    pub(crate) fn new() -> Result<Self, sysinfo::Error> {
        Ok(Self {
            system: sysinfo::System::new()?,
            users: None,
            users_read_at: None,
            #[cfg(windows)]
            accounts: accounts::Accounts::default(),
            cpu_times: HashMap::new(),
            read_at: None,
        })
    }

    pub(crate) fn read(&mut self) -> Vec<Process> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};

        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .without_tasks()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_user(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );
        let elapsed = elapsed(&mut self.read_at);
        // shortcut: reads the users every ten minutes, so a new one shows as a number until then.
        if self
            .users_read_at
            .is_none_or(|time| time.elapsed().as_secs() > 600)
        {
            self.users = sysinfo::Users::new_with_refreshed_list().ok();
            self.users_read_at = Some(Instant::now());
        }
        let user_name = |id: &sysinfo::Uid| {
            if let Some(name) = system_account(&id.to_string()) {
                return Some(name.to_owned());
            }
            Some(self.users.as_ref()?.get_user_by_id(id)?.name().to_owned())
        };
        #[cfg(windows)]
        let services = crate::services::by_process();
        #[cfg(windows)]
        let private = private::memory();
        #[cfg(windows)]
        self.accounts.refresh(&self.system);
        #[cfg(windows)]
        let by_environment =
            |process: &sysinfo::Process| self.accounts.name(process.pid(), process.start_time());
        #[cfg(not(windows))]
        let by_environment = |_: &sysinfo::Process| None;

        let mut cpu_times = HashMap::new();
        let processes = self
            .system
            .processes()
            .values()
            // On Windows, PID 0 is not a process. It stands for the time the CPU is idle.
            .filter(|process| !cfg!(windows) || process.pid().as_u32() != 0)
            .map(|process| {
                let name = process.name().to_string_lossy().into_owned();
                let parts: Vec<_> = process
                    .cmd()
                    .iter()
                    .map(|part| part.as_encoded_bytes())
                    .collect();
                let mut command = command(&parts);
                if command.is_empty() {
                    command.clone_from(&name);
                }
                let usage = process.disk_usage();
                // sysinfo's own CPU usage is wrong for the first two readings on Windows.
                let key = (process.pid().as_u32(), process.start_time());
                let cpu_time = process.accumulated_cpu_time();
                let before = self.cpu_times.get(&key).copied().unwrap_or(0);
                cpu_times.insert(key, cpu_time);
                Process {
                    pid: process.pid().as_u32(),
                    parent: process.parent().map(|pid| pid.as_u32()),
                    command: command.into(),
                    name: name.into(),
                    user: process
                        .user_id()
                        .map(|id| user_name(id).unwrap_or_else(|| id.to_string()))
                        .or_else(|| by_environment(process))
                        .unwrap_or_default()
                        .into(),
                    #[cfg(windows)]
                    service: services
                        .get(&process.pid().as_u32())
                        .map(|name| name.as_str().into()),
                    // Milliseconds per second, so a tenth of that is the percentage.
                    cpu: (rate(cpu_time.saturating_sub(before), elapsed) / 10.0) as f32,
                    #[cfg(windows)]
                    memory: match private.get(&process.pid().as_u32()) {
                        Some(bytes) if *bytes > 0 => *bytes,
                        _ => process.memory(),
                    },
                    #[cfg(not(windows))]
                    memory: process.memory(),
                    // Windows only counts everything together: disks, but also the network, pipes
                    // and devices. So these are higher than what reaches the disk.
                    read_rate: rate(usage.read_bytes, elapsed),
                    write_rate: rate(usage.written_bytes, elapsed),
                    started: process.start_time(),
                    ..Process::default()
                }
            })
            .collect();
        self.cpu_times = cpu_times;
        processes
    }
}

/// Windows calls two of these by the name of the computer. Other systems have no such numbers.
#[cfg(not(target_os = "linux"))]
fn system_account(id: &str) -> Option<&'static str> {
    match id {
        "S-1-5-18" => Some("SYSTEM"),
        "S-1-5-19" => Some("LOCAL SERVICE"),
        "S-1-5-20" => Some("NETWORK SERVICE"),
        _ => None,
    }
}

/// Seconds since the last call, or nothing on the first one.
pub(crate) fn elapsed(last: &mut Option<Instant>) -> Option<f64> {
    last.replace(Instant::now())
        .map(|last| last.elapsed().as_secs_f64())
}

/// Amount per second. The first reading has nothing to compare with, so its rate is zero.
pub(crate) fn rate(amount: u64, elapsed: Option<f64>) -> f64 {
    match elapsed {
        Some(seconds) if seconds > 0.0 => amount as f64 / seconds,
        _ => 0.0,
    }
}

/// The program without its directory, and its arguments.
fn command(parts: &[&[u8]]) -> String {
    join(parts, without_directory)
}

/// The program with its directory, and its arguments.
pub(crate) fn whole_command(parts: &[&[u8]]) -> String {
    join(parts, |program| program)
}

fn join(parts: &[&[u8]], program: fn(&str) -> &str) -> String {
    let mut command = String::new();
    for (index, part) in parts.iter().enumerate() {
        let part = String::from_utf8_lossy(part);
        if index == 0 {
            command.push_str(program(&part));
        } else if part.contains(char::is_whitespace) {
            // Otherwise nobody can tell where it ends, such as whoever hides a password.
            command.push_str(&format!(" \"{}\"", part.replace('"', "\\\"")));
        } else {
            command.push(' ');
            command.push_str(&part);
        }
    }
    command.truncate(command.trim_end().len());
    command
}

/// `/opt/app/tool` becomes `tool`. The path would fill the space where the arguments go.
fn without_directory(program: &str) -> &str {
    let is_path = program.starts_with('/') || program.get(1..3) == Some(":\\");
    if !is_path {
        // Such as `sshd: user@pts/0`, a title the program chose itself.
        return program;
    }
    // Chromium and others put all arguments into the first one, and those can hold paths too.
    let path = program.split(" -").next().unwrap_or(program);
    let start = path.rfind(['/', '\\']).map_or(0, |slash| slash + 1);
    if start == program.len() {
        program
    } else {
        &program[start..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_needs_two_readings() {
        assert_eq!(rate(5_000, None), 0.0);
        assert_eq!(rate(5_000, Some(0.0)), 0.0);
        assert_eq!(rate(5_000, Some(2.0)), 2_500.0);
    }

    #[test]
    fn directories_are_left_out_of_programs_only() {
        for (program, short) in [
            ("/usr/bin/bash", "bash"),
            (r"C:\Program Files\App\app.exe", "app.exe"),
            ("/opt/My App/app --dir=/tmp/x", "app --dir=/tmp/x"),
            ("sshd: dev@pts/0", "sshd: dev@pts/0"),
            ("./tool", "./tool"),
            ("/", "/"),
            ("é", "é"),
            ("", ""),
        ] {
            assert_eq!(without_directory(program), short);
        }
        // The kernel ends each argument with a zero.
        assert_eq!(command(&[b"/bin/ls", b"/tmp", b""]), "ls /tmp");
        assert_eq!(
            command(&[b"x", b"--password", b"my \"big\" secret"]),
            r#"x --password "my \"big\" secret""#
        );
        assert_eq!(
            whole_command(&[b"/bin/ls", b"/a b", b""]),
            r#"/bin/ls "/a b""#
        );
    }
}
