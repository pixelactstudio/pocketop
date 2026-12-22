//! All processes, with what each one used since the reading before.

use std::collections::HashMap;
use std::time::Instant;

use crate::Process;
#[cfg(target_os = "linux")]
use crate::{cgroup::ContainerGroup, procfs};

/// Reads /proc directly, and leaves processes alone that have not run since the last reading.
#[cfg(target_os = "linux")]
pub(crate) struct Processes {
    /// By PID. Only processes that existed at the last reading.
    known: HashMap<u32, Known>,
    users: Users,
    /// Unix seconds of the start of the system.
    boot_time: u64,
    page_size: u64,
    buffer: Vec<u8>,
    readings: u32,
    read_at: Option<Instant>,
}

#[cfg(target_os = "linux")]
struct Known {
    /// As it was at the last reading. The container is its full ID.
    process: Process,
    /// Seconds after boot, which a changed clock does not affect.
    started: u64,
    kernel: bool,
    /// Its name, user and groups were read when it was old enough for them to be final.
    settled: bool,
    /// Nanoseconds.
    cpu_time: u64,
    /// Bytes read and written. Nothing when this user may not see them.
    io: Option<(u64, u64)>,
    container: Option<ContainerGroup>,
}

#[cfg(target_os = "linux")]
impl Processes {
    pub(crate) fn new() -> Self {
        // SAFETY: only returns a number.
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        Self {
            known: HashMap::new(),
            users: Users::default(),
            boot_time: procfs::boot_time(),
            page_size: page_size.try_into().unwrap_or(4096),
            buffer: vec![0; 4096],
            readings: 0,
            read_at: None,
        }
    }

    /// `container` is the full ID here.
    pub(crate) fn read(&mut self) -> Vec<Process> {
        let elapsed = elapsed(&mut self.read_at);
        self.readings = self.readings.wrapping_add(1);
        // Someone set the clock. Rounding alone can make a difference of one second.
        let boot_time = procfs::boot_time();
        if boot_time.abs_diff(self.boot_time) > 1 {
            self.boot_time = boot_time;
        }
        let pids = procfs::pids();
        self.known.retain(|pid, _| pids.binary_search(pid).is_ok());
        pids.iter()
            .filter_map(|pid| self.read_one(*pid, &pids, elapsed))
            .collect()
    }

    fn read_one(&mut self, pid: u32, pids: &[u32], elapsed: Option<f64>) -> Option<Process> {
        let cpu_time = procfs::cpu_time(pid)?;
        if let Some(known) = self.known.get_mut(&pid)
            && known.settled
            && known.cpu_time == cpu_time
            && known
                .process
                .parent
                .is_none_or(|parent| pids.binary_search(&parent).is_ok())
        {
            known.process.cpu = 0.0;
            known.process.read_rate = 0.0;
            known.process.write_rate = 0.0;
            known.process.started = self.boot_time + known.started;
            // The system can still move its memory to swap, so look every fourth time.
            if !known.kernel && pid.wrapping_add(self.readings).is_multiple_of(4) {
                known.process.memory = memory(pid, self.page_size, &mut self.buffer);
            }
            return Some(known.process.clone());
        }

        let stat = procfs::stat(pid, &mut self.buffer)?;
        let before = self
            .known
            .remove(&pid)
            .filter(|known| known.started == stat.started);
        let kernel = stat.kernel;
        let started = stat.started;
        let name = stat.name.into_owned();
        let parent = Some(stat.parent).filter(|parent| *parent != 0);
        let unix_started = self.boot_time + started;

        // A process that started during the interval did everything in it.
        let (cpu_before, io_before) = before
            .as_ref()
            .map_or((0, Some((0, 0))), |known| (known.cpu_time, known.io));
        let mut known = match before {
            Some(known) if known.kernel || (known.settled && known.process.name == name) => known,
            // It is new or started another program. Launchers move an app to its own group just
            // after it has started, and servers change their user then, so look again later.
            _ => {
                let settled = kernel || (crate::now() / 1000) as u64 >= unix_started + 10;
                self.identify(pid, &name, kernel, settled)?
            }
        };
        known.started = started;
        known.cpu_time = cpu_time;
        // What another user reads and writes is private. Trying again each time costs too much.
        known.io = (!kernel && (io_before.is_some() || !known.settled))
            .then(|| io(pid, &mut self.buffer))
            .flatten();
        let (read, written) = match (io_before, known.io) {
            (Some(before), Some(now)) => (
                now.0.saturating_sub(before.0),
                now.1.saturating_sub(before.1),
            ),
            _ => (0, 0),
        };
        let process = &mut known.process;
        if kernel {
            // Workers of the kernel are named after what they do right now.
            process.command.clone_from(&name);
        } else {
            process.memory = memory(pid, self.page_size, &mut self.buffer);
        }
        process.name = name;
        process.parent = parent;
        process.started = unix_started;
        process.cpu = (rate(cpu_time.saturating_sub(cpu_before), elapsed) / 1e7) as f32;
        process.read_rate = rate(read, elapsed);
        process.write_rate = rate(written, elapsed);
        let process = process.clone();
        self.known.insert(pid, known);
        Some(process)
    }

    /// Reads what stays the same for as long as a process runs one program.
    fn identify(&mut self, pid: u32, name: &str, kernel: bool, settled: bool) -> Option<Known> {
        use std::os::unix::fs::MetadataExt;

        let mut process = Process {
            pid,
            ..Process::default()
        };
        let mut container = None;
        if kernel {
            process.user = self.users.name(0);
        } else {
            let folder = std::fs::metadata(format!("/proc/{pid}")).ok()?;
            process.user = self.users.name(folder.uid());
            // shortcut: cuts a command line after 4 KB, process details have all of it.
            if let Ok(text) = procfs::read(&format!("/proc/{pid}/cmdline"), &mut self.buffer) {
                process.command = command(&text.split(|byte| *byte == 0).collect::<Vec<_>>());
            }
            if process.command.is_empty() {
                process.command = name.to_owned();
            }
            if let Ok(text) = procfs::read(&format!("/proc/{pid}/cgroup"), &mut self.buffer) {
                let group = crate::cgroup::parse(&String::from_utf8_lossy(text));
                process.service = group.service;
                container = group.container;
                process.container = container.as_ref().map(|(id, _)| id.clone());
            }
        }
        Some(Known {
            process,
            started: 0,
            kernel,
            settled,
            cpu_time: 0,
            io: None,
            container,
        })
    }

    /// Full ID and cgroup of every container with a process in it.
    pub(crate) fn containers(&self) -> HashMap<&str, &str> {
        self.known
            .values()
            .filter_map(|known| known.container.as_ref())
            .map(|(id, group)| (id.as_str(), group.as_str()))
            .collect()
    }
}

/// Bytes in RAM. Zero for a process that has just ended.
#[cfg(target_os = "linux")]
fn memory(pid: u32, page_size: u64, buffer: &mut [u8]) -> u64 {
    procfs::read(&format!("/proc/{pid}/statm"), buffer)
        .ok()
        .and_then(|text| str::from_utf8(text).ok()?.split(' ').nth(1)?.parse().ok())
        .map_or(0, |pages: u64| pages * page_size)
}

#[cfg(target_os = "linux")]
fn io(pid: u32, buffer: &mut [u8]) -> Option<(u64, u64)> {
    parse_io(str::from_utf8(procfs::read(&format!("/proc/{pid}/io"), buffer).ok()?).ok()?)
}

#[cfg(target_os = "linux")]
fn parse_io(text: &str) -> Option<(u64, u64)> {
    let number = |name: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(name))?
            .parse()
            .ok()
    };
    Some((number("read_bytes: ")?, number("write_bytes: ")?))
}

/// Names of users by their ID.
#[cfg(target_os = "linux")]
#[derive(Default)]
struct Users {
    names: HashMap<u32, String>,
    /// When the list last changed, so that users created later are found.
    changed: Option<std::time::SystemTime>,
}

#[cfg(target_os = "linux")]
impl Users {
    /// The number when it has no name. That is normal for users inside containers.
    fn name(&mut self, id: u32) -> String {
        if !self.names.contains_key(&id) {
            let changed = std::fs::metadata("/etc/passwd").and_then(|file| file.modified());
            if self.changed != changed.as_ref().ok().copied() {
                self.changed = changed.ok();
                self.names = parse_users(&std::fs::read("/etc/passwd").unwrap_or_default());
            }
        }
        self.names
            .get(&id)
            .cloned()
            .unwrap_or_else(|| id.to_string())
    }
}

/// Lines look like `dev:x:1000:1000:Dev:/home/dev:/bin/bash`.
#[cfg(target_os = "linux")]
fn parse_users(text: &[u8]) -> HashMap<u32, String> {
    let mut names = HashMap::new();
    for line in String::from_utf8_lossy(text).lines() {
        let mut fields = line.split(':');
        if let (Some(name), Some(Ok(id))) = (fields.next(), fields.nth(1).map(str::parse)) {
            // The system uses the first name when there are several, too.
            names.entry(id).or_insert_with(|| name.to_owned());
        }
    }
    names
}

#[cfg(not(target_os = "linux"))]
pub(crate) struct Processes {
    system: sysinfo::System,
    users: Option<sysinfo::Users>,
    users_read_at: Option<Instant>,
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
            // Windows calls it by the name of the computer.
            if cfg!(windows) && id.to_string() == "S-1-5-18" {
                return Some("SYSTEM".to_owned());
            }
            Some(self.users.as_ref()?.get_user_by_id(id)?.name().to_owned())
        };
        #[cfg(windows)]
        let services = crate::services::by_process();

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
                    command,
                    name,
                    user: process
                        .user_id()
                        .map(|id| user_name(id).unwrap_or_else(|| id.to_string()))
                        .unwrap_or_default(),
                    #[cfg(windows)]
                    service: services.get(&process.pid().as_u32()).cloned(),
                    // Milliseconds per second, so a tenth of that is the percentage.
                    cpu: (rate(cpu_time.saturating_sub(before), elapsed) / 10.0) as f32,
                    memory: process.memory(),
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
    let mut command = String::new();
    for (index, part) in parts.iter().enumerate() {
        let part = String::from_utf8_lossy(part);
        if index == 0 {
            command.push_str(without_directory(&part));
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
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn parses_io_and_users() {
        let io = "rchar: 323934931\nwchar: 323929600\nsyscr: 632687\nsyscw: 632675\n\
            read_bytes: 4096\nwrite_bytes: 323932160\ncancelled_write_bytes: 0\n";
        assert_eq!(parse_io(io), Some((4096, 323_932_160)));
        assert_eq!(parse_io("rchar: 1\n"), None);

        let users = parse_users(b"root:x:0:0::/root:/bin/bash\ntoor:x:0:0::/:/bin/sh\n\nbroken\n");
        assert_eq!(users.len(), 1);
        assert_eq!(users[&0], "root");
    }

    /// Runs `read` until a child process shows what is expected, because a new process needs a
    /// moment to become the program that it starts.
    #[cfg(target_os = "linux")]
    #[test]
    fn follows_a_process_until_it_ends() {
        let mut processes = Processes::new();
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let pid = child.id();
        let find = |list: Vec<Process>| list.into_iter().find(|process| process.pid == pid);
        let deadline = Instant::now() + std::time::Duration::from_secs(10);
        let process = loop {
            let found = find(processes.read());
            if let Some(process) = found.filter(|process| process.command == "sleep 60") {
                break process;
            }
            assert!(Instant::now() < deadline);
        };
        assert_eq!(process.parent, Some(std::process::id()));
        assert!(process.memory > 0);
        // It sleeps, so this one comes from memory instead of files.
        let again = find(processes.read()).unwrap();
        assert_eq!(again.command, process.command);
        assert_eq!(again.started, process.started);
        assert_eq!(again.user, process.user);

        child.kill().unwrap();
        child.wait().unwrap();
        assert!(find(processes.read()).is_none());
        assert!(!processes.known.contains_key(&pid));
    }
}
