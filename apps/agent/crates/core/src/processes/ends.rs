//! How and when processes end. A small program in the kernel runs at each end, because nobody can ask a
//! process about it afterwards. It needs rights that only the agent has.

use std::io;
use std::os::fd::{AsFd, OwnedFd};

use pocketop_bpf::asm::{
    Assembler, Helper, If, Instruction, Math,
    Register::{self, *},
    Size,
};
use pocketop_bpf::btf::Btf;
use pocketop_bpf::sys::{self, ARRAY, HASH, LRU_HASH, PER_CPU_ARRAY, Place, Plain};

/// Between two readings, of processes that were there at the first one.
const MOST_ENDS: u32 = 2048;
/// Between two readings, of programs that crash differently or in different places. One program that
/// crashes all the time takes one of them.
/// shortcut: with more than these, the rest is not seen, raise it when that happens anywhere.
const MOST_CRASHES: u32 = 128;
/// Many more than can crash while two threads of one process end at the same moment.
const MOST_COUNTED: u32 = 1024;

/// Of a control group and of those around it, the inner one first. A container in a container of
/// Kubernetes has about six.
const GROUPS: usize = 8;
/// Long enough for `cri-containerd-<64 letters>.scope`.
const GROUP: usize = 96;

/// The kernel cuts longer names of programs.
const LONGEST: usize = 15;

/// Signals that the kernel sends for a mistake of the program, or that it sends to itself for one, and
/// what the program did.
const CRASHES: [(i32, &str); 7] = [
    (
        libc::SIGSEGV,
        "it used memory that is not its own (SIGSEGV)",
    ),
    (libc::SIGABRT, "it gave up after an error (SIGABRT)"),
    (libc::SIGBUS, "it used memory that is not there (SIGBUS)"),
    (libc::SIGILL, "it ran an invalid instruction (SIGILL)"),
    (libc::SIGFPE, "it made an impossible calculation (SIGFPE)"),
    (libc::SIGSYS, "it made a forbidden system call (SIGSYS)"),
    (
        libc::SIGTRAP,
        "it stopped at a trap, often after an error (SIGTRAP)",
    ),
];

/// Nothing for what the kernel killed because memory ran out.
pub(crate) fn reason(signal: i32) -> Option<&'static str> {
    let found = CRASHES.iter().find(|(crash, _)| *crash == signal);
    found.map(|(_, reason)| *reason)
}

/// Times are in nanoseconds since the system started.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[repr(C)]
pub(crate) struct End {
    pub started: u64,
    pub ended: u64,
}

/// What is counted together.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[repr(C)]
struct Key {
    comm: [u8; 16],
    /// The control group, by its address.
    group: u64,
    signal: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
struct Value {
    count: u64,
    /// The last one.
    end: End,
    pid: u64,
    /// The file of the program. The kernel cuts the name after 15 bytes. Empty before Linux 6.16.
    file: [u8; FILE],
    groups: [[u8; GROUP]; GROUPS],
}
const FILE: usize = 64;

impl Default for Value {
    fn default() -> Self {
        Self {
            count: 0,
            end: End::default(),
            pid: 0,
            file: [0; FILE],
            groups: [[0; GROUP]; GROUPS],
        }
    }
}

// SAFETY: all are only numbers, without gaps between them.
unsafe impl Plain for End {}
unsafe impl Plain for Key {}
unsafe impl Plain for Value {}

/// Crashes of one program in the same way.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Crash {
    /// The first 15 bytes of its name, or all of it when the kernel still had it.
    pub name: String,
    /// `SIGKILL` when the kernel killed it because memory ran out.
    pub signal: i32,
    pub count: u64,
    /// The last one.
    pub pid: u32,
    pub end: End,
    /// Path of the control group, like in `/proc/<pid>/cgroup`.
    pub group: String,
}

/// Runs as long as this exists.
pub(crate) struct Ends {
    _running: OwnedFd,
    maps: Maps,
}

struct Maps {
    /// From the PID to its `End`.
    ends: OwnedFd,
    /// From `Key` to `Value`.
    crashes: OwnedFd,
    /// The processes that crashed last, so that each one counts once.
    counted: OwnedFd,
    /// The time of the last reading.
    read_at: OwnedFd,
    /// A `Value` for each processor, which is too large for the stack.
    scratch: OwnedFd,
}

impl Maps {
    fn new() -> io::Result<Self> {
        let map = |kind, key: usize, value: usize, entries| {
            sys::create_map(kind, key as u32, value as u32, entries, None)
        };
        Ok(Self {
            ends: map(HASH, 4, size_of::<End>(), MOST_ENDS)?,
            crashes: map(HASH, size_of::<Key>(), size_of::<Value>(), MOST_CRASHES)?,
            counted: map(LRU_HASH, COUNTED, 4, MOST_COUNTED)?,
            read_at: map(ARRAY, 4, 8, 1)?,
            scratch: map(PER_CPU_ARRAY, 4, size_of::<Value>(), 1)?,
        })
    }
}

impl Ends {
    /// Nothing for a kernel that is too old or unknown.
    pub(crate) fn start(btf: &Btf) -> Option<Self> {
        let maps = Maps::new().ok()?;
        let place = Place::Tracepoint(c"sched_process_exit");
        let code = code(&Layout::new(btf)?, &maps);
        let program = sys::load_program("process_ends", place, &code).ok()?;
        let running = sys::attach(program.as_fd(), place).ok()?;
        Some(Self {
            _running: running,
            maps,
        })
    }

    /// Everything since the last call. Call it after the processes were read.
    pub(crate) fn read(&mut self) -> (Vec<(u32, End)>, Vec<Crash>) {
        // The program ignores the end of whoever starts from now on until the next call.
        let _ = sys::set_number(self.maps.read_at.as_fd(), time_since_boot());
        let mut ends = Vec::new();
        // The kernel takes them out one bucket at a time, while no program uses it.
        let mut found = |pid, end| ends.push((pid, end));
        sys::empty_map(self.maps.ends.as_fd(), MOST_ENDS as usize, &mut found);
        let mut crashes = Vec::new();
        // Mostly there are none, and room for all that could come is a lot of memory.
        if sys::is_empty::<Key>(self.maps.crashes.as_fd()) {
            return (ends, crashes);
        }
        let mut found = |key: Key, value: Value| crashes.push(crash(&key, &value));
        sys::empty_map(self.maps.crashes.as_fd(), MOST_CRASHES as usize, &mut found);
        (ends, crashes)
    }
}

impl Crash {
    /// Whether this can be a program with this name, which the kernel has cut if it was long.
    pub(crate) fn is_called(&self, comm: &str) -> bool {
        self.name == comm || (comm.len() == LONGEST && self.name.starts_with(comm))
    }
}

fn crash(key: &Key, value: &Value) -> Crash {
    let (comm, file) = (text(&key.comm), text(&value.file));
    let is_cut = comm.len() == LONGEST;
    let name = if is_cut && file.starts_with(&comm) {
        file
    } else {
        comm
    };
    let groups = value.groups.iter().rev().map(|name| text(name));
    let groups: Vec<_> = groups.filter(|name| !name.is_empty()).collect();
    Crash {
        name,
        signal: key.signal as i32,
        count: value.count,
        pid: value.pid as u32,
        end: value.end,
        group: format!("/{}", groups.join("/")),
    }
}

fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|byte| *byte == 0);
    String::from_utf8_lossy(&bytes[..end.unwrap_or(bytes.len())]).into_owned()
}

pub(crate) fn time_since_boot() -> u64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: writes to the given place.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut time) };
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

/// Where the running kernel keeps the fields that the program reads.
struct Layout {
    signal: i32,
    live: i32,
    exit_code: i32,
    leader: i32,
    process: i32,
    started: i32,
    comm: i32,
    victim: i32,
    /// From the thread to its innermost control group.
    group: [i32; 3],
    group_name: i32,
    group_parent: i32,
    /// From the thread to the name of its file.
    file: [i32; 4],
}

impl Layout {
    fn new(btf: &Btf) -> Option<Self> {
        let path = btf.field("file", "f_path")?;
        Some(Self {
            signal: btf.field("task_struct", "signal")?,
            live: btf.field("signal_struct", "live")?,
            exit_code: btf.field("task_struct", "exit_code")?,
            leader: btf.field("task_struct", "group_leader")?,
            process: btf.field("task_struct", "tgid")?,
            started: btf.field("task_struct", "start_boottime")?,
            comm: btf.field("task_struct", "comm")?,
            victim: btf.field("signal_struct", "oom_mm")?,
            group: [
                btf.field("task_struct", "cgroups")?,
                btf.field("css_set", "dfl_cgrp")?,
                btf.field("cgroup", "kn")?,
            ],
            group_name: btf.field("kernfs_node", "name")?,
            // Its new name is from Linux 6.15.
            group_parent: btf
                .field("kernfs_node", "parent")
                .or_else(|| btf.field("kernfs_node", "__parent"))?,
            file: [
                btf.field("task_struct", "mm")?,
                btf.field("mm_struct", "exe_file")?,
                path + btf.field("path", "dentry")?,
                btf.field("dentry", "d_name")? + btf.field("qstr", "name")?,
            ],
        })
    }
}

/// Places on the stack.
const SCRATCH: i16 = -8;
const END: i16 = SCRATCH - size_of::<End>() as i16;
const PID: i16 = END - 8;
const INDEX: i16 = PID - 8;
/// The PID and the start after it, which no other process has.
const COUNTED: usize = 16;
const KEY: i16 = INDEX - size_of::<Key>() as i16;

const ONLY_NEW: i32 = 1;

/// Runs for each thread that ends.
fn code(layout: &Layout, maps: &Maps) -> Vec<Instruction> {
    const TASK: Register = R6;
    const SIGNAL: Register = R7;
    const LEADER: Register = R8;
    const ENTRY: Register = R9;
    const COUNT: i16 = std::mem::offset_of!(Value, count) as i16;
    const LAST: i16 = std::mem::offset_of!(Value, end) as i16;
    const LAST_PID: i16 = std::mem::offset_of!(Value, pid) as i16;
    const STARTED: i16 = std::mem::offset_of!(End, started) as i16;
    const ENDED: i16 = std::mem::offset_of!(End, ended) as i16;

    // Both take a moment, and for most processes nobody needs them.
    let now = |a: &mut Assembler| {
        a.call(Helper::TimeSinceBoot);
        a.store(Size::Double, Stack, END + ENDED, R0);
        a.store_value(Size::Double, Stack, PID, 0);
        a.read_kernel(PID, 4, TASK, layout.process);
    };

    let mut a = Assembler::default();
    let (end, no_end, crashed) = (a.label(), a.label(), a.label());
    a.load(Size::Double, TASK, R1, 0);
    a.read_kernel(SCRATCH, 8, TASK, layout.signal);
    a.load(Size::Double, SIGNAL, Stack, SCRATCH);
    // Other threads go on.
    a.read_kernel(SCRATCH, 4, SIGNAL, layout.live);
    a.load(Size::Word, R1, Stack, SCRATCH);
    a.jump_if(R1, If::NotEqual, 0, end);

    // The first thread stays until all have ended.
    a.read_kernel(SCRATCH, 8, TASK, layout.leader);
    a.load(Size::Double, LEADER, Stack, SCRATCH);
    a.read_kernel(END + STARTED, 8, LEADER, layout.started);

    // Only of those that were there at the last reading. Nobody asks for the others, and a compiler
    // starts thousands.
    a.store_value(Size::Double, Stack, INDEX, 0);
    look_up(&mut a, &maps.read_at, INDEX);
    a.jump_if(R0, If::Equal, 0, end);
    a.load(Size::Double, R1, R0, 0);
    a.load(Size::Double, R2, Stack, END + STARTED);
    a.subtract(R1, R2);
    a.jump_if(R1, If::SignedLessOrEqual, 0, no_end);
    now(&mut a);
    a.load_map(R1, maps.ends.as_fd());
    a.stack_address(R2, PID);
    a.stack_address(R3, END);
    a.set(R4, 0);
    a.call(Helper::MapUpdate);
    a.place(no_end);

    a.read_kernel(SCRATCH, 4, TASK, layout.exit_code);
    a.load(Size::Word, R1, Stack, SCRATCH);
    // The upper bits are for a program that ended by itself.
    a.math(Math::ShiftLeft, R1, 57);
    a.math(Math::ShiftRight, R1, 57);
    a.jump_if(R1, If::Equal, 0, end);
    a.store(Size::Double, Stack, KEY + 24, R1);
    for (signal, _) in CRASHES {
        a.jump_if(R1, If::Equal, signal, crashed);
    }
    a.jump_if(R1, If::NotEqual, libc::SIGKILL, end);
    // The kernel notes this when it chooses which program to kill.
    a.read_kernel(SCRATCH, 8, SIGNAL, layout.victim);
    a.load(Size::Double, R1, Stack, SCRATCH);
    a.jump_if(R1, If::Equal, 0, end);

    a.place(crashed);
    now(&mut a);
    // Two threads that end at the same moment can both be the last one.
    a.load_map(R1, maps.counted.as_fd());
    a.stack_address(R2, PID);
    a.stack_address(R3, PID);
    a.set(R4, ONLY_NEW);
    a.call(Helper::MapUpdate);
    a.jump_if(R0, If::NotEqual, 0, end);
    a.read_kernel(KEY, 16, LEADER, layout.comm);
    follow(&mut a, TASK, &layout.group);
    a.store(Size::Double, Stack, KEY + 16, SIGNAL);
    let known = a.label();
    look_up(&mut a, &maps.crashes, KEY);
    a.jump_if(R0, If::NotEqual, 0, known);

    look_up(&mut a, &maps.scratch, INDEX);
    a.jump_if(R0, If::Equal, 0, end);
    a.copy(ENTRY, R0);
    a.store_value(Size::Double, ENTRY, COUNT, 1);
    let last = [
        (END + STARTED, LAST + STARTED),
        (END + ENDED, LAST + ENDED),
        (PID, LAST_PID),
    ];
    for (from, to) in last {
        a.load(Size::Double, R1, Stack, from);
        a.store(Size::Double, ENTRY, to, R1);
    }
    // What cannot be read becomes empty, also behind the outermost group.
    for index in 0..GROUPS {
        a.read_kernel(SCRATCH, 8, SIGNAL, layout.group_name);
        read_text(
            &mut a,
            ENTRY,
            std::mem::offset_of!(Value, groups) + index * GROUP,
            GROUP,
        );
        a.read_kernel(SCRATCH, 8, SIGNAL, layout.group_parent);
        a.load(Size::Double, SIGNAL, Stack, SCRATCH);
    }
    follow(&mut a, TASK, &layout.file[..3]);
    a.read_kernel(SCRATCH, 8, SIGNAL, layout.file[3]);
    read_text(&mut a, ENTRY, std::mem::offset_of!(Value, file), FILE);
    a.load_map(R1, maps.crashes.as_fd());
    a.stack_address(R2, KEY);
    a.copy(R3, ENTRY);
    a.set(R4, ONLY_NEW);
    a.call(Helper::MapUpdate);
    a.jump_if(R0, If::Equal, 0, end);
    // Another processor was faster.
    look_up(&mut a, &maps.crashes, KEY);
    a.jump_if(R0, If::Equal, 0, end);

    a.place(known);
    for (from, to) in last {
        a.load(Size::Double, R1, Stack, from);
        a.store(Size::Double, R0, to, R1);
    }
    a.set(R1, 1);
    a.add_atomic(R0, COUNT, R1);
    a.place(end);
    a.exit();
    a.finish()
}

fn look_up(a: &mut Assembler, map: &OwnedFd, key: i16) {
    a.load_map(R1, map.as_fd());
    a.stack_address(R2, key);
    a.call(Helper::MapLookup);
}

/// Goes from one pointer to the next. The last one is in `R7` then.
fn follow(a: &mut Assembler, from: Register, fields: &[i32]) {
    a.copy(R7, from);
    for field in fields {
        a.read_kernel(SCRATCH, 8, R7, *field);
        a.load(Size::Double, R7, Stack, SCRATCH);
    }
}

/// Copies the text that the pointer in `SCRATCH` leads to.
fn read_text(a: &mut Assembler, to: Register, at: usize, size: usize) {
    a.copy(R1, to);
    a.math(Math::Add, R1, at as i32);
    a.set(R2, size as i32);
    a.load(Size::Double, R3, Stack, SCRATCH);
    a.call(Helper::ReadKernelText);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::process::ExitStatusExt;
    use std::process::Command;
    use std::time::Duration;

    /// This test again, but only to crash with many threads that all end at once.
    fn crash_with_threads() -> Option<i32> {
        let mut again = Command::new(std::env::current_exe().unwrap());
        again.args(["--ignored", "sees_how_and_when"]);
        again
            .env("POCKETOP_CRASH", "1")
            .output()
            .unwrap()
            .status
            .signal()
    }

    /// Ends itself with a signal.
    fn end_with(signal: i32) -> u32 {
        let script = format!("kill -{signal} $$; echo $$");
        let mut child = Command::new("bash").args(["-c", &script]).spawn().unwrap();
        assert_eq!(child.wait().unwrap().signal(), Some(signal));
        child.id()
    }

    #[test]
    #[ignore = "needs root"]
    fn sees_how_and_when_a_process_ends() {
        if std::env::var_os("POCKETOP_CRASH").is_some() {
            for _ in 0..32 {
                std::thread::spawn(|| std::thread::sleep(Duration::from_secs(60)));
            }
            std::process::abort();
        }
        let description = fs::read("/sys/kernel/btf/vmlinux").unwrap();
        let btf = Btf::parse(&description).unwrap();
        let mut ends = Ends::start(&btf).expect("the kernel takes the program");
        ends.read();
        let mut slow = Command::new("sleep").arg("0.5").spawn().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        ends.read();
        for signal in [libc::SIGTERM, libc::SIGKILL, libc::SIGHUP] {
            end_with(signal);
        }
        Command::new("false").status().unwrap();
        slow.wait().unwrap();
        let now = time_since_boot();
        let (found, crashes) = ends.read();
        let is_own = |crash: &Crash| {
            ["bash", "pocketop_core"]
                .iter()
                .any(|own| crash.name.starts_with(own))
        };
        assert!(!crashes.iter().any(is_own), "{crashes:?}");
        let (_, end) = found.iter().find(|(pid, _)| *pid == slow.id()).unwrap();
        assert!(now - end.ended < 100_000_000, "{end:?} {now}");

        let ended: Vec<_> = (0..20).map(|_| end_with(libc::SIGSEGV)).collect();
        for _ in 0..20 {
            assert_eq!(crash_with_threads(), Some(libc::SIGABRT));
        }
        let (_, crashes) = ends.read();
        println!("{crashes:#?}");
        let mut own: Vec<_> = crashes.into_iter().filter(is_own).collect();
        own.sort_by_key(|crash| crash.signal);
        let [threads, shell] = &own[..] else {
            panic!("one for each program")
        };
        assert_eq!((threads.signal, threads.count), (libc::SIGABRT, 20));
        assert_eq!(
            (shell.signal, shell.count, shell.pid),
            (libc::SIGSEGV, 20, ended[19])
        );
        assert_eq!(shell.name, "bash");
        let group = fs::read_to_string("/proc/self/cgroup").unwrap();
        assert_eq!(group.trim().strip_prefix("0::"), Some(&*shell.group));
    }

    #[test]
    fn a_name_that_the_kernel_cut_comes_from_the_file() {
        let bytes = |text: &str, to: &mut [u8]| to[..text.len()].copy_from_slice(text.as_bytes());
        let name = |comm: &str, file: &str| {
            let (mut key, mut value) = (Key::default(), Value::default());
            bytes(comm, &mut key.comm);
            bytes(file, &mut value.file);
            bytes("app.scope", &mut value.groups[0]);
            bytes("user.slice", &mut value.groups[1]);
            let crash = crash(&key, &value);
            assert_eq!(crash.group, "/user.slice/app.scope");
            assert!(crash.is_called(comm));
            assert!(!crash.is_called(&comm[..2]));
            crash.name
        };
        let whole = "plasma-browser-integration-host";
        assert_eq!(name("plasma-browser-", whole), whole);
        assert_eq!(name("plasma-browser-", ""), "plasma-browser-");
        assert_eq!(name("backup-every-da", "python3.14"), "backup-every-da");
        assert_eq!(name("bash", "bash-static"), "bash");
    }
}
