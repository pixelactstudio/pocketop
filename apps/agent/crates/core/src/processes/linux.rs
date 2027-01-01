//! Asks the kernel for all processes in one go, see [`Tasks`]. Without the rights for that, reads /proc
//! directly, and leaves processes alone that have not run since the last reading.
//!
//! When a process ends and its parent waits for it, the kernel adds everything that it used, and
//! what it got from its own children, to counters of the parent. CPU time of children has its own
//! counter, but reads and writes go to the same one as those of the parent. What was counted
//! while the child ran is taken out again, see [`Processes::settle`]. The rest is work that nobody
//! saw, such as that of a compiler that ran between two readings, and counts for the parent.

use std::collections::HashMap;
use std::time::Instant;

use super::ends::{End, Ends};
use super::kernel::{Task, Tasks};
use super::{command, elapsed, rate};
use crate::cgroup::ContainerGroup;
use crate::procfs::Stat;
use crate::{ByNumber, Ended, Process, ProcessEnd, ProgramCrash, Text, procfs};
use pocketop_bpf::btf::Btf;

pub(crate) struct Processes {
    /// By PID. Only processes that existed at the last reading.
    known: ByNumber<u32, Box<Known>>,
    source: Source,
    /// Nothing without the rights for it.
    ends: Option<Ends>,
    /// Processes that ended while the last reading still found them. The next one says so.
    early: Vec<(u32, End)>,
    ended: Ended,
    debts: Vec<Debt>,
    users: Users,
    /// Unix seconds of the start of the system.
    boot_time: u64,
    page_size: u64,
    cores: u64,
    buffer: Vec<u8>,
    readings: u32,
    /// The last reading was `with_work`.
    had_work: bool,
    read_at: Option<Instant>,
}

/// Where the counters come from.
enum Source {
    /// The files in /proc, with the PIDs that there are.
    Files(procfs::Pids),
    /// Everything at once, with what it said last.
    Kernel(Tasks, Vec<Task>),
}

/// What the kernel does for this process: list all of them, and say how they end.
fn ask_kernel() -> Option<(Tasks, Option<Ends>)> {
    if !pocketop_bpf::is_allowed() {
        return None;
    }
    let description = std::fs::read("/sys/kernel/btf/vmlinux").ok()?;
    let btf = Btf::parse(&description)?;
    // It has checked that the kernel and the files use the same numbers.
    let tasks = Tasks::start(&btf)?;
    Some((tasks, Ends::start(&btf)))
}

impl Source {
    /// In ascending order. Everything else is about the processes that were there at this moment.
    fn pids(&mut self) -> Vec<u32> {
        if let Self::Kernel(tasks, last) = self {
            match tasks.read() {
                Ok(tasks) => {
                    *last = tasks;
                    return last.iter().map(|task| task.pid).collect();
                }
                Err(_) => *self = Self::Files(procfs::Pids::default()),
            }
        }
        match self {
            Self::Files(pids) => pids.read(),
            Self::Kernel(..) => Vec::new(),
        }
    }

    /// Nothing for a process that has ended.
    fn cpu_time(&self, pid: u32) -> Option<u64> {
        match self {
            Self::Files(_) => procfs::cpu_time(pid),
            Self::Kernel(_, tasks) => Some(find(tasks, pid)?.used.cpu),
        }
    }

    /// The names of workers of the kernel say what they do right now, but only `with_work`.
    fn stat(&self, pid: u32, with_work: bool, buffer: &mut [u8]) -> Option<Stat> {
        let Self::Kernel(_, tasks) = self else {
            return procfs::stat(pid, buffer);
        };
        let task = find(tasks, pid)?;
        let end = task.comm.iter().position(|byte| *byte == 0);
        let name = &task.comm[..end.unwrap_or(task.comm.len())];
        // Threads of the kernel can have longer names than fit there.
        let is_cut = task.kernel && name.len() == task.comm.len() - 1;
        if (is_cut || with_work && name.starts_with(b"kworker/"))
            && let Some(stat) = procfs::stat(pid, buffer)
        {
            return Some(stat);
        }
        Some(Stat {
            name: String::from_utf8_lossy(name).into_owned(),
            parent: task.parent,
            kernel: task.kernel,
            children_time: task.children_time,
            started: task.started / 1_000_000_000,
            pages: task.pages,
            // Only for a close look at one process.
            threads: 0,
        })
    }

    fn io(&self, pid: u32, buffer: &mut [u8]) -> Option<(u64, u64)> {
        match self {
            Self::Files(_) => io(pid, buffer),
            Self::Kernel(_, tasks) => {
                let used = find(tasks, pid)?.used;
                Some((used.read, used.written))
            }
        }
    }

    /// See [`Stat::pages`]. Nothing when only a file says it.
    fn pages(&self, pid: u32) -> Option<u64> {
        match self {
            Self::Files(_) => None,
            Self::Kernel(_, tasks) => Some(find(tasks, pid)?.pages),
        }
    }
}

fn find(tasks: &[Task], pid: u32) -> Option<&Task> {
    let place = tasks.binary_search_by_key(&pid, |task| task.pid).ok()?;
    tasks.get(place)
}

#[derive(Default)]
struct Known {
    /// As it was at the last reading. The container is its full ID.
    process: Process,
    /// The name that the kernel has for it, which is not always a good one.
    comm: String,
    /// Seconds after boot, which a changed clock does not affect.
    started: u64,
    kernel: bool,
    /// Its name, user and groups were read when it was old enough for them to be final.
    settled: bool,
    /// Nanoseconds of its own.
    cpu_time: u64,
    /// See [`Stat::pages`], from when its memory was read.
    pages: Option<u64>,
    /// Nanoseconds of children that have ended, with everything they got from theirs.
    children_time: u64,
    /// Bytes read and written that are counted, including those of children that have ended.
    io: (u64, u64),
    /// Whether this user may see `io`. If not, it only has what children were counted for.
    sees_io: bool,
    container: Option<ContainerGroup>,
    /// It has not run since the reading before, so its counters were not read.
    is_asleep: bool,
    /// It was still there when the PIDs were listed.
    just_ended: bool,
    used: Used,
}

/// Since the reading before.
#[derive(Debug, Default, PartialEq)]
struct Used {
    /// Nanoseconds.
    cpu: u64,
    /// Nanoseconds of children that nobody saw.
    children: u64,
    read: u64,
    written: u64,
}

/// What was counted for a process that has ended, and comes again with its parent.
#[derive(Debug, PartialEq)]
struct Debt {
    parent: Option<u32>,
    cpu: u64,
    read: u64,
    written: u64,
    /// The counters of the parent were read after the child had ended. Otherwise, wait for the
    /// next reading.
    has_arrived: bool,
    /// It has waited once.
    is_late: bool,
}

impl Processes {
    pub(crate) fn new() -> Self {
        // SAFETY: only returns numbers.
        let (page_size, cores) = unsafe {
            (
                libc::sysconf(libc::_SC_PAGESIZE),
                libc::sysconf(libc::_SC_NPROCESSORS_CONF),
            )
        };
        let (source, ends) = match ask_kernel() {
            Some((tasks, ends)) => (Source::Kernel(tasks, Vec::new()), ends),
            None => (Source::Files(procfs::Pids::default()), None),
        };
        Self {
            known: ByNumber::default(),
            source,
            ends,
            early: Vec::new(),
            ended: Ended::default(),
            debts: Vec::new(),
            users: Users::default(),
            boot_time: procfs::boot_time(),
            page_size: page_size.try_into().unwrap_or(4096),
            cores: cores.try_into().unwrap_or(1),
            buffer: vec![0; 4096],
            readings: 0,
            had_work: false,
            read_at: None,
        }
    }

    /// `container` is the full ID here. `with_work` is for a screen: workers of the kernel then have
    /// the names of what they do.
    pub(crate) fn read(&mut self, with_work: bool) -> Vec<Process> {
        let elapsed = elapsed(&mut self.read_at);
        self.readings = self.readings.wrapping_add(1);
        // Someone set the clock. Rounding alone can make a difference of one second.
        let boot_time = procfs::boot_time();
        if boot_time.abs_diff(self.boot_time) > 1 {
            self.boot_time = boot_time;
        }
        let pids = self.source.pids();
        let mut ended: ByNumber<_, _> = self
            .known
            .extract_if(|pid, _| pids.binary_search(pid).is_err())
            .collect();
        // The oldest first. Whoever waits for a process is older than it, so its counters are read
        // while the child is still there, or the child is found to have ended.
        let mut by_age = pids.clone();
        by_age.sort_by_cached_key(|pid| {
            let known = self.known.get(pid);
            known.map_or(u64::MAX, |known| known.started)
        });
        for pid in by_age {
            if let Some(mut gone) = self.read_one(pid, with_work) {
                gone.just_ended = true;
                ended.insert(pid, gone);
            }
        }
        self.had_work = with_work;
        self.settle(&ended);
        self.read_ends(&ended);

        // Children that nobody saw have run since the last reading, on the cores that there are.
        // More can only come from a process that is hidden from this user.
        let most = elapsed.map_or(0, |seconds| (seconds * 1e9) as u64 * self.cores);
        let mut processes: Vec<_> = self
            .known
            .values_mut()
            .map(|known| {
                let (process, used) = (&mut known.process, &known.used);
                let cpu = used.cpu + used.children.min(most);
                process.cpu = (rate(cpu, elapsed) / 1e7) as f32;
                process.read_rate = rate(used.read, elapsed);
                process.write_rate = rate(used.written, elapsed);
                process.started = self.boot_time + known.started;
                process.clone()
            })
            .collect();
        processes.sort_unstable_by_key(|process| process.pid);
        processes
    }

    /// Returns the process that had this PID before, when it has ended.
    fn read_one(&mut self, pid: u32, with_work: bool) -> Option<Box<Known>> {
        let Some(cpu_time) = self.source.cpu_time(pid) else {
            return self.known.remove(&pid);
        };
        if let Some(known) = self.known.get(&pid)
            && known.settled
            && known.cpu_time == cpu_time
            && (self.had_work || !with_work || !known.comm.starts_with("kworker/"))
            && known.process.parent.is_none_or(|parent| {
                // A younger one uses the PID of the parent again.
                let parent = self.known.get(&parent);
                parent.is_some_and(|parent| parent.started <= known.started)
            })
        {
            let known = self.known.get_mut(&pid)?;
            known.used = Used::default();
            known.is_asleep = true;
            if !known.kernel {
                self.memory(pid, self.source.pages(pid), with_work);
            }
            return None;
        }

        let Some(stat) = self.source.stat(pid, with_work, &mut self.buffer) else {
            return self.known.remove(&pid);
        };
        // The list of PIDs misses a process that starts while it is read, but can have its child.
        // `settle` needs both. The parent comes first, for the same reason as in `read`.
        if stat.parent != 0 && !self.known.contains_key(&stat.parent) {
            self.read_one(stat.parent, with_work);
            if self.known.contains_key(&stat.parent) {
                return self.read_one(pid, with_work);
            }
        }
        let before = self.known.remove(&pid);
        let (before, gone) = match before {
            Some(known) if known.started != stat.started => (None, Some(known)),
            same => (same, None),
        };
        let is_new = before.is_none();
        // A process that started during the interval did everything in it.
        let mut known = before.unwrap_or_default();
        let comm = stat.name;
        let parent = Some(stat.parent).filter(|parent| *parent != 0);
        let children_time = stat.children_time;
        known.is_asleep = false;
        known.started = stat.started;
        known.kernel = stat.kernel;
        // It is new or started another program. Launchers move an app to its own group just after
        // it has started, and servers change their user then, so look again later.
        let identify = is_new || !known.settled || known.comm != comm;
        if identify && !self.identify(pid, &comm, &mut known) {
            // It ended a moment ago.
            return if is_new { gone } else { Some(known) };
        }
        // The kernel program can miss a thread that ends while it looks at the others. The next reading
        // has it again, and must not count it twice.
        let cpu_time = cpu_time.max(known.cpu_time);
        known.used = Used {
            cpu: cpu_time - known.cpu_time,
            children: children_time.saturating_sub(known.children_time),
            ..Used::default()
        };
        known.cpu_time = cpu_time;
        known.children_time = children_time;
        // What another user reads and writes is private. Trying again each time costs too much.
        if !known.kernel && (known.sees_io || identify) {
            let now = self.source.io(pid, &mut self.buffer);
            if let Some(mut now) = now {
                if known.sees_io || is_new {
                    now = (now.0.max(known.io.0), now.1.max(known.io.1));
                    known.used.read = now.0 - known.io.0;
                    known.used.written = now.1 - known.io.1;
                }
                known.io = now;
            }
            known.sees_io = now.is_some();
        }
        known.process.parent = parent;
        known.comm = comm;
        let has_memory = !known.kernel;
        self.known.insert(pid, known);
        if has_memory {
            self.memory(pid, Some(stat.pages), with_work);
        }
        gone
    }

    /// Reads how much memory a process uses, if that can have changed. For the history, half a percent
    /// is no change.
    fn memory(&mut self, pid: u32, pages: Option<u64>, exactly: bool) {
        let Some(known) = self.known.get_mut(&pid) else {
            return;
        };
        let can_differ = match (pages, known.pages) {
            (Some(now), Some(before)) if !exactly => now.abs_diff(before) > before / 200,
            _ => pages.is_some() && pages != known.pages,
        };
        // The system can move the memory of one that sleeps to swap, and what the kernel says can be
        // a little behind, so look every fourth time without a reason.
        if can_differ || pid.wrapping_add(self.readings).is_multiple_of(4) {
            known.process.memory = memory(pid, self.page_size, &mut self.buffer);
            known.pages = pages;
        }
    }

    /// Reads what stays the same for as long as a process runs one program. False when it does not
    /// exist.
    fn identify(&mut self, pid: u32, comm: &str, known: &mut Known) -> bool {
        use std::os::unix::fs::MetadataExt;

        known.settled =
            known.kernel || (crate::now() / 1000) as u64 >= self.boot_time + known.started + 10;
        let process = &mut known.process;
        process.pid = pid;
        if known.kernel {
            // Workers of the kernel are named after what they do right now.
            process.name = comm.into();
            process.command = process.name.clone();
            process.user = self.users.name(0);
            return true;
        }
        let Ok(folder) = std::fs::metadata(format!("/proc/{pid}")) else {
            return false;
        };
        process.user = self.users.name(folder.uid());
        // shortcut: cuts a command line after 4 KB, process details have all of it.
        let text = procfs::read(&format!("/proc/{pid}/cmdline"), &mut self.buffer);
        let arguments: Vec<_> = text.unwrap_or_default().split(|byte| *byte == 0).collect();
        process.name = program_name(comm, &arguments).into();
        process.command = command(&arguments).into();
        if process.command.is_empty() {
            process.command.clone_from(&process.name);
        }
        if let Ok(text) = procfs::read(&format!("/proc/{pid}/cgroup"), &mut self.buffer) {
            let group = crate::cgroup::parse(&String::from_utf8_lossy(text));
            process.service = group.service.map(Text::from);
            process.container = group.container.as_ref().map(|(id, _)| id.as_str().into());
            known.container = group.container;
        }
        true
    }

    /// Takes out of each parent what was already counted for its children that have ended.
    fn settle(&mut self, ended: &ByNumber<u32, Box<Known>>) {
        let late = std::mem::take(&mut self.debts).into_iter();
        let new = ended.values().filter(|known| !known.kernel);
        let new = new.map(|known| Debt {
            parent: known.process.parent,
            cpu: known.cpu_time + known.children_time,
            read: known.io.0,
            written: known.io.1,
            has_arrived: !known.just_ended,
            is_late: false,
        });
        for mut debt in late.chain(new) {
            // A parent that has ended too has handed everything on. The limit is for PIDs that
            // are used again, which could make a loop.
            for _ in 0..ended.len() {
                match debt.parent.and_then(|pid| ended.get(&pid)) {
                    Some(parent) => debt.parent = parent.process.parent,
                    None => break,
                }
            }
            let Some(parent) = debt.parent.and_then(|pid| self.known.get_mut(&pid)) else {
                continue;
            };
            parent.pay(&mut debt);
            if debt.is_paid() {
                continue;
            }
            if !debt.has_arrived || (parent.is_asleep && !debt.is_late) {
                debt.has_arrived = true;
                debt.is_late = true;
                self.debts.push(debt);
                continue;
            }
            // The parent has it all, unless it ended before its child. Then the child went to
            // someone further up. What is left after that never comes, because the parent does
            // not wait for its children.
            let mut next = parent.process.parent;
            while !debt.is_paid()
                && let Some(parent) = next.and_then(|pid| self.known.get_mut(&pid))
            {
                parent.pay(&mut debt);
                next = parent.process.parent;
            }
        }
    }

    /// `gone` are the processes that the reading before had, and this one has not.
    fn read_ends(&mut self, gone: &ByNumber<u32, Box<Known>>) {
        let Some(ends) = &mut self.ends else { return };
        let (new, crashes) = ends.read();
        let (now, up) = (crate::now(), super::ends::time_since_boot());
        let time = |end: &End| now - (up.saturating_sub(end.ended) / 1_000_000) as i64;
        let is_one = |known: &Known, end: &End| known.started == end.started / 1_000_000_000;
        let mut processes = Vec::new();
        for (pid, end) in std::mem::take(&mut self.early).into_iter().chain(new) {
            if let Some(known) = gone.get(&pid).filter(|known| is_one(known, &end)) {
                processes.push(ProcessEnd {
                    pid,
                    started: known.process.started,
                    time: time(&end),
                });
            } else if self
                .known
                .get(&pid)
                .is_some_and(|known| is_one(known, &end))
            {
                self.early.push((pid, end));
            }
        }
        let crashes = crashes.into_iter().map(|crash| {
            let known = gone.get(&crash.pid).or_else(|| self.known.get(&crash.pid));
            // It can have started another program since.
            let known =
                known.filter(|known| is_one(known, &crash.end) && crash.is_called(&known.comm));
            let group = crate::cgroup::parse(&format!("0::{}", crash.group));
            ProgramCrash {
                name: known.map_or(crash.name.into(), |known| known.process.name.clone()),
                service: group.service.map(Text::from),
                container: group.container.map(|(id, _)| id.into()),
                pid: crash.pid,
                time: time(&crash.end),
                count: crash.count,
                reason: crate::crash_reasons::reason(crash.signal),
            }
        });
        self.ended = Ended {
            crashes: crashes.collect(),
            processes,
        };
    }

    /// How processes ended before the last reading. `container` is the full ID here.
    pub(crate) fn take_ended(&mut self) -> Ended {
        std::mem::take(&mut self.ended)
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

impl Known {
    fn pay(&mut self, debt: &mut Debt) {
        take(&mut self.used.children, &mut debt.cpu);
        if self.sees_io {
            take(&mut self.used.read, &mut debt.read);
            take(&mut self.used.written, &mut debt.written);
        } else {
            // Its own parent gets this one day, and can be one that this user may see.
            self.io.0 += std::mem::take(&mut debt.read);
            self.io.1 += std::mem::take(&mut debt.written);
        }
    }
}

impl Debt {
    fn is_paid(&self) -> bool {
        (self.cpu, self.read, self.written) == (0, 0, 0)
    }
}

fn take(from: &mut u64, debt: &mut u64) {
    let paid = (*from).min(*debt);
    *from -= paid;
    *debt -= paid;
}

/// The name of a program as people know it. See [`program_name`].
pub(crate) fn name_of(pid: u32, comm: &str) -> String {
    let arguments = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let arguments: Vec<_> = arguments.split(|byte| *byte == 0).collect();
    program_name(comm, &arguments)
}

/// The kernel's own name for a process (`comm`) stops after 15 bytes, and is that of the main
/// thread. Many programs use it to describe the thread, such as `MainThread` in Node.
fn program_name(comm: &str, arguments: &[&[u8]]) -> String {
    /// The kernel cuts names after this many bytes.
    const LONGEST: usize = 15;

    // A script has its interpreter in front, and maybe an option for it.
    let files: Vec<_> = arguments
        .iter()
        .take(3)
        .map(|argument| String::from_utf8_lossy(argument))
        .collect();
    let mut names = files.iter().map(|file| file_name(file));
    let first = names.next().flatten();
    let same = |name: &&str| {
        *name == comm || (comm.len() >= LONGEST && name.starts_with(comm) && !name.contains(' '))
    };
    first
        .filter(same)
        .or_else(|| names.flatten().find(same))
        .or(first.filter(|name| !name.contains(char::is_whitespace)))
        .unwrap_or(comm)
        .to_owned()
}

/// Nothing for a title that the program chose itself, such as `postgres: writer`.
fn file_name(argument: &str) -> Option<&str> {
    let is_plain = |letter: char| letter.is_alphanumeric() || "/._+-@".contains(letter);
    let name = if argument.starts_with('/') || argument.get(1..3) == Some(":\\") {
        super::without_directory(argument).split(" -").next()?
    } else if argument.chars().all(is_plain) {
        // Login shells start with a `-`.
        let name = argument.trim_start_matches('-');
        name.rsplit('/').next()?
    } else {
        return None;
    };
    // The first process of the system, and a program that starts itself again. Neither says which.
    let says_nothing = ["", "/", "init", "exe"].contains(&name);
    (!says_nothing).then_some(name)
}

/// Bytes in RAM. Zero for a process that has just ended.
fn memory(pid: u32, page_size: u64, buffer: &mut [u8]) -> u64 {
    procfs::read(&format!("/proc/{pid}/statm"), buffer)
        .ok()
        .and_then(|text| str::from_utf8(text).ok()?.split(' ').nth(1)?.parse().ok())
        .map_or(0, |pages: u64| pages * page_size)
}

pub(super) fn io(pid: u32, buffer: &mut [u8]) -> Option<(u64, u64)> {
    parse_io(str::from_utf8(procfs::read(&format!("/proc/{pid}/io"), buffer).ok()?).ok()?)
}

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
#[derive(Default)]
struct Users {
    names: HashMap<u32, Text>,
    /// When the list last changed, so that users created later are found.
    changed: Option<std::time::SystemTime>,
}

impl Users {
    /// The number when it has no name. That is normal for users inside containers.
    fn name(&mut self, id: u32) -> Text {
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
            .unwrap_or_else(|| id.to_string().into())
    }
}

/// Lines look like `dev:x:1000:1000:Dev:/home/dev:/bin/bash`.
fn parse_users(text: &[u8]) -> HashMap<u32, Text> {
    let mut names = HashMap::new();
    for line in String::from_utf8_lossy(text).lines() {
        let mut fields = line.split(':');
        if let (Some(name), Some(Ok(id))) = (fields.next(), fields.nth(1).map(str::parse)) {
            // The system uses the first name when there are several, too.
            names.entry(id).or_insert_with(|| name.into());
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use super::*;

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

    #[test]
    fn names_are_those_of_programs() {
        for (comm, arguments, name) in [
            // Threads with a name of their own.
            ("MainThread", "node|/x/.bin/playwright-mcp", "node"),
            ("node-MainThread", "/opt/node/bin/node|app.mjs", "node"),
            (
                "Isolated Web Co",
                "/usr/lib/firefox/firefox|-contentproc|3",
                "firefox",
            ),
            (
                "Web Content",
                "/opt/zen/zen-bin -contentproc -prefsHandle 0:5",
                "zen-bin",
            ),
            // Names that the kernel has cut.
            (
                "systemd-journal",
                "/usr/lib/systemd/systemd-journald",
                "systemd-journald",
            ),
            (
                "qemu-system-x86",
                "qemu-system-x86_64|-m|4G",
                "qemu-system-x86_64",
            ),
            (
                "chrome_crashpad",
                "/opt/c/chrome_crashpad_handler|--monitor-self",
                "chrome_crashpad_handler",
            ),
            // Scripts.
            ("foo", "python3|/usr/bin/foo", "foo"),
            ("foo", "/usr/bin/python3|-u|/usr/bin/foo", "foo"),
            (
                "a-rather-long-s",
                "/bin/bash|./a-rather-long-script.sh",
                "a-rather-long-script.sh",
            ),
            ("python3", "python3|/usr/bin/foo", "python3"),
            ("sh", "sh|shutdown-everything", "sh"),
            // Several names for one program.
            ("python3", "/usr/bin/python3.12|x.py", "python3.12"),
            ("bash", "-bash", "bash"),
            (
                "services.exe",
                r"C:\windows\system32\services.exe",
                "services.exe",
            ),
            ("app", "/opt/My App/app --dir=/tmp/x", "app"),
            ("server", "./server", "server"),
            // Titles, and names that say less than the kernel's.
            ("postgres", "postgres: writer", "postgres"),
            ("sshd", "sshd: x [priv]", "sshd"),
            ("(sd-pam)", "(sd-pam)", "(sd-pam)"),
            (
                "npm exec @playw",
                "npm exec @playwright/mcp@latest",
                "npm exec @playw",
            ),
            ("npm run dev", "npm run dev", "npm run dev"),
            ("systemd", "/sbin/init|splash", "systemd"),
            ("runc:[2:INIT]", "/proc/self/exe|init", "runc:[2:INIT]"),
            ("perl", "/usr/bin/perl /usr/bin/x y", "perl"),
            ("odd", "", "odd"),
            ("odd", "/", "odd"),
            ("odd", "--", "odd"),
        ] {
            let arguments: Vec<_> = arguments.split('|').map(str::as_bytes).collect();
            assert_eq!(program_name(comm, &arguments), name, "{comm} {arguments:?}");
        }
    }

    /// Runs `read` until a child process shows what is expected, because a new process needs a
    /// moment to become the program that it starts.
    #[test]
    fn follows_a_process_until_it_ends() {
        let mut processes = Processes::new();
        let mut child = Command::new("sleep").arg("60").spawn().unwrap();
        let pid = child.id();
        let find = |list: Vec<Process>| list.into_iter().find(|process| process.pid == pid);
        let deadline = Instant::now() + Duration::from_secs(10);
        let process = loop {
            let found = find(processes.read(true));
            if let Some(process) = found.filter(|process| process.command == "sleep 60") {
                break process;
            }
            assert!(Instant::now() < deadline);
        };
        assert_eq!(process.name, "sleep");
        assert_eq!(process.parent, Some(std::process::id()));
        assert!(process.memory > 0);
        // It sleeps, so this one comes from memory instead of files.
        let again = find(processes.read(true)).unwrap();
        assert_eq!(again.command, process.command);
        assert_eq!(again.started, process.started);
        assert_eq!(again.user, process.user);

        child.kill().unwrap();
        child.wait().unwrap();
        assert!(find(processes.read(true)).is_none());
        assert!(!processes.known.contains_key(&pid));
    }

    /// PID, parent, and what it has used since the last reading.
    fn running(list: &[(u32, u32, Used)]) -> Processes {
        let mut processes = Processes::new();
        for (pid, parent, used) in list {
            let mut known = known(*parent, 0, (0, 0));
            known.used = Used { ..*used };
            processes.known.insert(*pid, known);
        }
        processes
    }

    /// Parent, and what was counted for it until the last reading.
    fn known(parent: u32, cpu: u64, io: (u64, u64)) -> Box<Known> {
        Box::new(Known {
            process: Process {
                parent: Some(parent).filter(|parent| *parent != 0),
                ..Process::default()
            },
            cpu_time: cpu,
            io,
            sees_io: true,
            ..Known::default()
        })
    }

    fn used(cpu: u64, children: u64, read: u64, written: u64) -> Used {
        Used {
            cpu,
            children,
            read,
            written,
        }
    }

    #[test]
    fn work_that_nobody_saw_counts_for_the_parent() {
        let shell = used(5, 300, 40, 70);
        let mut processes = running(&[(1, 0, Used::default()), (10, 1, shell)]);
        // Of the 300, 100 were counted while the child ran, and 40 of what it wrote.
        let ended = ByNumber::from_iter([(20, known(10, 100, (0, 40)))]);
        processes.settle(&ended);
        assert_eq!(processes.known[&10].used, used(5, 200, 40, 30));
        assert_eq!(processes.debts, []);
    }

    #[test]
    fn what_ended_together_is_taken_out_where_it_arrives() {
        // 20 is the child of 10, and 30 that of 20. Both have ended.
        let ended = || {
            ByNumber::from_iter([
                (20, known(10, 100, (50, 0))),
                (30, known(20, 1000, (500, 0))),
            ])
        };
        // 20 waited for 30, so 10 has everything.
        let shell = used(0, 1130, 560, 0);
        let mut processes = running(&[(1, 0, Used::default()), (10, 1, shell)]);
        processes.settle(&ended());
        assert_eq!(processes.known[&10].used, used(0, 30, 10, 0));

        // 20 ended first, so 30 went to the first process of the system.
        let first = used(0, 1020, 505, 0);
        let mut processes = running(&[(1, 0, first), (10, 1, used(0, 110, 55, 0))]);
        processes.settle(&ended());
        let left = |pid| {
            let used = &processes.known[&pid].used;
            (used.children, used.read)
        };
        // Nobody can tell the two cases apart, but the sum is right.
        assert_eq!((left(1).0 + left(10).0, left(1).1 + left(10).1), (30, 10));
        assert_eq!(processes.debts, []);
    }

    #[test]
    fn a_child_that_ends_while_its_parent_is_read_is_settled_next_time() {
        // 1 must not lose anything, although it had time from other children.
        let first = used(0, 500, 0, 50);
        let mut processes = running(&[(1, 0, first), (10, 1, used(7, 0, 0, 0))]);
        let mut child = known(10, 100, (0, 8));
        child.just_ended = true;
        processes.settle(&ByNumber::from_iter([(20, child)]));
        assert_eq!(processes.known[&1].used, used(0, 500, 0, 50));
        assert_eq!(processes.known[&10].used, used(7, 0, 0, 0));
        assert_eq!(processes.debts.len(), 1);

        processes.known.get_mut(&10).unwrap().used = used(7, 130, 0, 9);
        processes.settle(&ByNumber::default());
        assert_eq!(processes.known[&10].used, used(7, 30, 0, 1));

        // The same when the parent has run for so short that its clock does not show it yet.
        processes.known.get_mut(&10).unwrap().is_asleep = true;
        processes.settle(&ByNumber::from_iter([(21, known(10, 100, (0, 0)))]));
        assert_eq!(processes.known[&1].used, used(0, 500, 0, 50));
        assert_eq!(processes.debts.len(), 1);
        // A parent that ignores its children never gets anything, and nothing piles up.
        processes.settle(&ByNumber::default());
        assert_eq!(processes.debts, []);
    }

    #[test]
    fn a_parent_with_private_numbers_keeps_them_for_its_own_parent() {
        // Such as `sudo` in a shell, when it starts a program as this user again.
        let mut processes = running(&[(10, 0, Used::default()), (20, 10, Used::default())]);
        processes.known.get_mut(&20).unwrap().sees_io = false;
        processes.settle(&ByNumber::from_iter([(30, known(20, 0, (0, 800)))]));
        assert_eq!(processes.debts, []);

        let sudo = processes.known.remove(&20).unwrap();
        // 5 of these are its own.
        processes.known.get_mut(&10).unwrap().used = used(0, 0, 0, 805);
        processes.settle(&ByNumber::from_iter([(20, sudo)]));
        assert_eq!(processes.known[&10].used, used(0, 0, 0, 5));
    }

    #[test]
    fn a_reused_pid_gets_nothing() {
        // 20 ended, and an unrelated process has its PID now. Its old parent was 10.
        let other = used(3, 60, 0, 0);
        let mut processes = running(&[(10, 0, used(0, 150, 0, 0)), (20, 10, other)]);
        let ended =
            ByNumber::from_iter([(20, known(10, 100, (0, 0))), (30, known(20, 40, (0, 0)))]);
        processes.settle(&ended);
        assert_eq!(processes.known[&20].used, used(3, 60, 0, 0));
        assert_eq!(processes.known[&10].used, used(0, 10, 0, 0));
    }

    /// Runs real children, of which a reading sees some and misses others. In the end, everything
    /// that the kernel has counted must have been counted here, exactly once.
    #[test]
    fn counts_short_lived_children_once() {
        let file = std::env::temp_dir().join(format!("pocketop-children-{}", std::process::id()));
        let script = r#"
            work() { i=0; while [ $i -lt "$1" ]; do i=$((i+1)); done; }
            read start
            for turn in 1 2 3 4; do
                (work 30000)
                (work 60000; (work 60000); dd if=/dev/zero of="$0" bs=64k count=20 conv=fsync 2>/dev/null; work 60000)
            done
            echo done
            read end
        "#;
        let mut parent = Command::new("sh")
            .arg("-c")
            .arg(script)
            .arg(&file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = parent.id();
        let mut processes = Processes::new();
        processes.read(true);
        let mut family = vec![pid];
        let start = processes
            .known
            .get(&pid)
            .map(|known| (known.cpu_time + known.children_time, known.io));
        let (cpu_start, io_start) = start.unwrap();

        parent.stdin.as_mut().unwrap().write_all(b"\n").unwrap();
        let output = BufReader::new(parent.stdout.take().unwrap());
        let finished = std::thread::spawn(move || output.lines().next());
        let (mut cpu, mut io) = (0, (0, 0));
        let mut last = false;
        loop {
            processes.read(true);
            // Parents are older, so they come before their children.
            let mut list: Vec<_> = processes.known.iter().collect();
            list.sort_by_key(|(pid, known)| (known.started, **pid));
            for (child, known) in list {
                let is_child = known
                    .process
                    .parent
                    .is_some_and(|pid| family.contains(&pid));
                if is_child && !family.contains(child) {
                    family.push(*child);
                }
                if *child == pid || is_child {
                    cpu += known.used.cpu + known.used.children;
                    io.0 += known.used.read;
                    io.1 += known.used.written;
                }
            }
            if last && processes.debts.is_empty() {
                break;
            }
            last = finished.is_finished();
            std::thread::sleep(Duration::from_millis(40));
        }
        let end = &processes.known[&pid];
        let real = end.cpu_time + end.children_time - cpu_start;
        let real_io = (end.io.0 - io_start.0, end.io.1 - io_start.1);
        parent.kill().unwrap();
        parent.wait().unwrap();
        let _ = std::fs::remove_file(&file);

        println!("counted {cpu} of {real} ns, {io:?} of {real_io:?} bytes");
        // The kernel shows the time of children in hundredths of a second.
        assert!(
            cpu.abs_diff(real) < real / 10 + 200_000_000,
            "{cpu} of {real}"
        );
        assert_eq!(io, real_io);
    }

    #[test]
    #[ignore = "needs root"]
    fn threads_that_end_while_the_kernel_lists_them_count_once() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static STOP: AtomicBool = AtomicBool::new(false);

        let me = std::process::id();
        let mut processes = Processes::new();
        assert!(matches!(processes.source, Source::Kernel(..)));
        let busy = || {
            while !STOP.load(Ordering::Relaxed) {
                let thread = std::thread::spawn(|| {
                    let start = Instant::now();
                    while start.elapsed() < Duration::from_millis(20) {}
                });
                thread.join().unwrap();
            }
        };
        let threads = [(); 3].map(|()| std::thread::spawn(busy));
        processes.read(false);
        let start = processes.known[&me].cpu_time;
        let mut counted = 0;
        let until = Instant::now() + Duration::from_secs(4);
        while Instant::now() < until {
            processes.read(false);
            counted += processes.known[&me].used.cpu;
        }
        // Each time that the total goes back, the difference is counted again.
        assert_eq!(counted, processes.known[&me].cpu_time - start);
        STOP.store(true, Ordering::Relaxed);
        for thread in threads {
            thread.join().unwrap();
        }
        let real = procfs::cpu_time(me).unwrap() - start;
        println!("counted {counted} of {real} ns");
        assert!(counted <= real && real - counted < 100_000_000);
    }

    #[test]
    #[ignore = "needs root"]
    fn threads_of_the_kernel_have_their_whole_name() {
        let mut processes = Processes::new();
        assert!(matches!(processes.source, Source::Kernel(..)));
        // For the history first, and then for a screen.
        processes.read(false);
        let mut all = processes.read(true);
        all.retain(|process| processes.known[&process.pid].kernel);
        assert!(!all.is_empty());
        let mut buffer = [0; 4096];
        // A worker can go on with something else in between.
        let mut is_other = |process: &&Process| {
            procfs::stat(process.pid, &mut buffer).is_some_and(|stat| process.name != stat.name)
        };
        let others: Vec<_> = all
            .iter()
            .filter(&mut is_other)
            .map(|one| &one.name)
            .collect();
        println!("{} of {} differ: {others:?}", others.len(), all.len());
        assert!(others.iter().all(|name| name.starts_with("kworker/")));
        assert!(others.len() < all.len() / 10);
    }
}
