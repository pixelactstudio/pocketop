//! All processes from the kernel in one go. A small program runs inside of it for each thread and
//! writes down the numbers, instead of texts in several files for each process that have to be opened,
//! written, read and closed. It needs rights that only the agent has.

use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsFd, OwnedFd};

use pocketop_bpf::asm::{
    Assembler, Helper, If, Instruction, Math,
    Register::{self, *},
    Size,
};
use pocketop_bpf::btf::Btf;
use pocketop_bpf::sys::{self, Place};

/// Counters since a process started.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Used {
    /// Nanoseconds of CPU time.
    pub cpu: u64,
    /// Bytes from and to disks.
    pub read: u64,
    pub written: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Task {
    pub pid: u32,
    pub parent: u32,
    pub used: Used,
    /// Nanoseconds of CPU time of children that have ended.
    pub children_time: u64,
    /// Nanoseconds after the system started.
    pub started: u64,
    /// Part of the kernel, not a program.
    pub kernel: bool,
    /// Pages in memory, as far as every processor has reported them. It changes when the exact number
    /// does, which costs more.
    pub pages: u64,
    /// The first 15 bytes of its name.
    pub comm: [u8; 16],
}

/// Runs as long as this exists, but only while somebody reads.
pub(crate) struct Tasks {
    program: OwnedFd,
    buffer: Vec<u8>,
}

impl Tasks {
    /// Nothing without the rights for it, and for a kernel that is too old or unknown.
    pub(crate) fn start(btf: &Btf) -> Option<Self> {
        let place = Place::Each(btf.function("bpf_iter_task")?.number);
        let code = code(&Layout::new(btf)?);
        let program = sys::load_program("processes", place, &code).ok()?;
        let program = sys::attach(program.as_fd(), place).ok()?;
        // SAFETY: only returns a number.
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        let mut tasks = Self {
            program,
            // As much as the kernel keeps before it hands something over.
            buffer: vec![0; 8 * usize::try_from(page).ok()?],
        };
        tasks.sees_this_process().then_some(tasks)
    }

    /// In a container with processes of its own, the numbers are those of the host.
    fn sees_this_process(&mut self) -> bool {
        let Some(stat) = crate::procfs::stat(std::process::id(), &mut [0; 4096]) else {
            return false;
        };
        let tasks = self.read().unwrap_or_default();
        let me = tasks
            .iter()
            .find(|task| task.pid == std::process::id())
            .filter(|task| task.started / 1_000_000_000 == stat.started);
        me.is_some_and(|task| task.parent == stat.parent)
    }

    /// In the order of their PIDs.
    pub(crate) fn read(&mut self) -> io::Result<Vec<Task>> {
        let mut list: File = sys::list(self.program.as_fd())?;
        let mut tasks: Vec<Task> = Vec::new();
        let mut early = Vec::new();
        loop {
            let length = list.read(&mut self.buffer)?;
            if length == 0 {
                break;
            }
            // An entry always comes in one piece, because there is room for all that the kernel keeps.
            let mut rest = &self.buffer[..length];
            while let Some(thread) = rest.get(..THREAD) {
                let (pid, process) = (word(thread, PID), word(thread, PROCESS));
                let used = Used {
                    cpu: double(thread, CPU),
                    read: double(thread, READ),
                    written: double(thread, WRITTEN),
                };
                if pid != process {
                    rest = &rest[THREAD..];
                    // Mostly a thread has a higher number than its process.
                    if !add(&mut tasks, process, used) {
                        early.push((process, used));
                    }
                    continue;
                }
                let Some(entry) = rest.get(..ENTRY) else {
                    return Err(io::ErrorKind::InvalidData.into());
                };
                rest = &rest[ENTRY..];
                let mut comm = [0; 16];
                comm.copy_from_slice(&entry[COMM..]);
                tasks.push(Task {
                    pid,
                    parent: word(entry, PARENT),
                    used,
                    children_time: double(entry, CHILDREN),
                    started: double(entry, STARTED),
                    kernel: word(entry, FLAGS) & KERNEL_THREAD != 0,
                    pages: double(entry, PAGES),
                    comm,
                });
            }
        }
        for (process, used) in early {
            add(&mut tasks, process, used);
        }
        Ok(tasks)
    }
}

/// Adds what a thread used to its process. False when that is not there.
fn add(tasks: &mut [Task], process: u32, used: Used) -> bool {
    // The threads of one process are mostly next to each other.
    let place = match tasks.last() {
        Some(last) if last.pid == process => tasks.len() - 1,
        _ => match tasks.binary_search_by_key(&process, |task| task.pid) {
            Ok(place) => place,
            Err(_) => return false,
        },
    };
    let sum = &mut tasks[place].used;
    sum.cpu += used.cpu;
    sum.read += used.read;
    sum.written += used.written;
    true
}

fn word(entry: &[u8], at: usize) -> u32 {
    u32::from_ne_bytes(entry[at..at + 4].try_into().unwrap_or_default())
}

fn double(entry: &[u8], at: usize) -> u64 {
    u64::from_ne_bytes(entry[at..at + 8].try_into().unwrap_or_default())
}

const KERNEL_THREAD: u32 = 0x0020_0000;

/// Places in an entry. Of a thread that is not the first of its process, only the first ones.
const PID: usize = 0;
const PROCESS: usize = 4;
const CPU: usize = 8;
const READ: usize = 16;
const WRITTEN: usize = 24;
const THREAD: usize = 32;
const CHILDREN: usize = 32;
const STARTED: usize = 40;
const PARENT: usize = 48;
const FLAGS: usize = 52;
const PAGES: usize = 56;
const COMM: usize = 64;
const ENTRY: usize = 80;

/// Where the running kernel keeps the fields that the program reads.
struct Layout {
    pid: i16,
    process: i16,
    cpu: i16,
    read: i16,
    written: i16,
    signal: i16,
    ended_cpu: i16,
    ended_read: i16,
    ended_written: i16,
    children: [i16; 2],
    started: i16,
    parent: i16,
    flags: i16,
    comm: i32,
    memory: i16,
    pages: Vec<i16>,
}

impl Layout {
    fn new(btf: &Btf) -> Option<Self> {
        let field = |structure, name| btf.field(structure, name)?.try_into().ok();
        let inside = |structure, name, inner, field| {
            let start = btf.field(structure, name)? + btf.field(inner, field)?;
            i16::try_from(start).ok()
        };
        let io = |structure, name| inside(structure, "ioac", "task_io_accounting", name);
        // Memory from files, of its own, and shared. Number 2 is what was moved to swap.
        let pages = [0, 1, 3].into_iter().map(|kind| {
            let start = btf.field("mm_struct", "rss_stat")?;
            let place = match btf.size("mm_rss_stat") {
                Some(_) => kind * 8,
                // Since Linux 6.2.
                None => {
                    kind * btf.size("percpu_counter")? + btf.field("percpu_counter", "count")?
                }
            };
            i16::try_from(start + place).ok()
        });
        Some(Self {
            pid: field("task_struct", "pid")?,
            process: field("task_struct", "tgid")?,
            cpu: inside("task_struct", "se", "sched_entity", "sum_exec_runtime")?,
            read: io("task_struct", "read_bytes")?,
            written: io("task_struct", "write_bytes")?,
            signal: field("task_struct", "signal")?,
            ended_cpu: field("signal_struct", "sum_sched_runtime")?,
            ended_read: io("signal_struct", "read_bytes")?,
            ended_written: io("signal_struct", "write_bytes")?,
            children: [
                field("signal_struct", "cutime")?,
                field("signal_struct", "cstime")?,
            ],
            started: field("task_struct", "start_boottime")?,
            parent: field("task_struct", "real_parent")?,
            flags: field("task_struct", "flags")?,
            comm: btf.field("task_struct", "comm")?,
            memory: field("task_struct", "mm")?,
            pages: pages.collect::<Option<_>>()?,
        })
    }
}

/// Runs for each thread, and once more at the end without one.
fn code(layout: &Layout) -> Vec<Instruction> {
    const TASK: Register = R7;
    const LIST: Register = R8;

    /// Places on the stack are counted from its end.
    fn place(at: usize) -> i16 {
        at as i16 - ENTRY as i16
    }

    let mut a = Assembler::default();
    let (end, thread) = (a.label(), a.label());
    a.load(Size::Double, TASK, R1, 8);
    a.load(Size::Double, LIST, R1, 0);
    a.jump_if(TASK, If::Equal, 0, end);
    a.load(Size::Double, LIST, LIST, 0);
    a.load(Size::Word, R2, TASK, layout.pid);
    a.load(Size::Word, R3, TASK, layout.process);
    a.store(Size::Word, Stack, place(PID), R2);
    a.store(Size::Word, Stack, place(PROCESS), R3);
    for (from, to) in [
        (layout.cpu, CPU),
        (layout.read, READ),
        (layout.written, WRITTEN),
    ] {
        a.load(Size::Double, R1, TASK, from);
        a.store(Size::Double, Stack, place(to), R1);
    }
    a.jump_if_different(R2, R3, thread);

    // The first thread also counts for those that have ended.
    a.load(Size::Double, R9, TASK, layout.signal);
    for (from, to) in [
        (layout.ended_cpu, CPU),
        (layout.ended_read, READ),
        (layout.ended_written, WRITTEN),
    ] {
        a.load(Size::Double, R1, R9, from);
        a.load(Size::Double, R2, Stack, place(to));
        a.add(R1, R2);
        a.store(Size::Double, Stack, place(to), R1);
    }
    a.load(Size::Double, R1, R9, layout.children[0]);
    a.load(Size::Double, R2, R9, layout.children[1]);
    a.add(R1, R2);
    a.store(Size::Double, Stack, place(CHILDREN), R1);
    a.load(Size::Double, R1, TASK, layout.started);
    a.store(Size::Double, Stack, place(STARTED), R1);
    a.load(Size::Double, R1, TASK, layout.parent);
    a.load(Size::Word, R1, R1, layout.process);
    a.store(Size::Word, Stack, place(PARENT), R1);
    a.load(Size::Word, R1, TASK, layout.flags);
    a.store(Size::Word, Stack, place(FLAGS), R1);
    // What belongs to the kernel has no memory of its own. Then all of these are zero.
    a.load(Size::Double, R9, TASK, layout.memory);
    a.set(R6, 0);
    let without_memory = a.label();
    a.jump_if(R9, If::Equal, 0, without_memory);
    for pages in &layout.pages {
        a.load(Size::Double, R1, R9, *pages);
        a.add(R6, R1);
    }
    a.place(without_memory);
    a.store(Size::Double, Stack, place(PAGES), R6);
    a.read_kernel(place(COMM), 16, TASK, layout.comm);
    write(&mut a, LIST, ENTRY);
    a.jump(end);

    a.place(thread);
    write(&mut a, LIST, THREAD);
    a.place(end);
    a.exit();
    a.finish()
}

fn write(a: &mut Assembler, list: Register, length: usize) {
    a.copy(R1, list);
    a.copy(R2, Stack);
    a.math(Math::Add, R2, -(ENTRY as i32));
    a.set(R3, length as i32);
    a.call(Helper::Write);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads_count_for_their_process() {
        let task = |pid| Task {
            pid,
            ..Task::default()
        };
        let used = Used {
            cpu: 5,
            read: 3,
            written: 1,
        };
        let mut tasks = vec![task(1), task(20), task(30)];
        assert!(add(&mut tasks, 20, used));
        assert!(add(&mut tasks, 30, used));
        assert!(add(&mut tasks, 20, used));
        assert!(!add(&mut tasks, 21, used));
        let cpu: Vec<_> = tasks.iter().map(|task| task.used.cpu).collect();
        assert_eq!(cpu, [0, 10, 5]);
    }

    #[test]
    #[ignore = "needs root"]
    fn says_what_the_files_say() {
        let description = std::fs::read("/sys/kernel/btf/vmlinux").unwrap();
        let btf = Btf::parse(&description).unwrap();
        let mut tasks = Tasks::start(&btf).expect("the kernel takes the program");
        // Something to count, on several threads that have ended.
        for _ in 0..3 {
            std::thread::spawn(|| (0..20_000_000_u64).fold(0, |a, b| std::hint::black_box(a ^ b)))
                .join()
                .unwrap();
        }
        let mut buffer = [0; 4096];
        let before: std::collections::HashMap<u32, _> = std::fs::read_dir("/proc")
            .unwrap()
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
            .filter_map(|pid| Some((pid, crate::procfs::stat(pid, &mut buffer)?)))
            .collect();
        let tasks = tasks.read().unwrap();
        assert!(tasks.is_sorted_by_key(|task| task.pid));
        let mut compared = 0;
        for task in &tasks {
            let Some(cpu) = crate::procfs::cpu_time(task.pid) else {
                continue;
            };
            let Some(stat) = crate::procfs::stat(task.pid, &mut buffer) else {
                continue;
            };
            // It became another program or got another parent in the meantime.
            if !before.get(&task.pid).is_some_and(|before| {
                (&before.name, before.parent, before.started)
                    == (&stat.name, stat.parent, stat.started)
            }) {
                continue;
            }
            compared += 1;
            let pid = task.pid;
            assert!(cpu >= task.used.cpu, "{pid}: {cpu} {task:?}");
            assert!(cpu - task.used.cpu < 1_000_000_000, "{pid}: {cpu} {task:?}");
            assert_eq!(
                (task.parent, task.kernel),
                (stat.parent, stat.kernel),
                "{pid}"
            );
            assert_eq!(task.started / 1_000_000_000, stat.started, "{pid}");
            let end = task.comm.iter().position(|byte| *byte == 0).unwrap_or(16);
            let comm = String::from_utf8_lossy(&task.comm[..end]);
            assert!(stat.name.starts_with(&*comm), "{pid}: {comm} {}", stat.name);
            assert!(
                stat.children_time.abs_diff(task.children_time) < 1_000_000_000,
                "{pid}"
            );
            if let Some((read, written)) = super::super::linux::io(pid, &mut buffer) {
                assert!(read >= task.used.read && read - task.used.read < 50 << 20);
                assert!(written >= task.used.written && written - task.used.written < 50 << 20);
            }
        }
        assert!(compared > 10, "{compared} of {}", tasks.len());
        println!("{compared} of {} processes are the same", tasks.len());
    }
}
