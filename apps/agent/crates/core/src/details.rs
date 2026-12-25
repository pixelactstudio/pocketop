//! A close look at one process.

#[cfg(target_os = "linux")]
use std::collections::HashSet;

use crate::types::wire;
use crate::{Port, PortProtocol, ports};

/// Files, ports and connections in one answer. Nobody reads more, and a process can have a million.
const MOST: usize = 1_000;
#[cfg(target_os = "linux")]
const MOST_PATH_BYTES: usize = 256 << 10;
/// File descriptors to look at.
#[cfg(target_os = "linux")]
const MOST_OPEN: usize = 100_000;
/// In bytes.
#[cfg(target_os = "linux")]
const LONGEST_COMMAND: usize = 64 << 10;

wire! {
    /// Everything the current user may see. What is missing was not permitted or does not exist.
    #[derive(Default)]
    pub struct ProcessDetails {
        /// Full path of the program.
        pub program: Option<String>,
        pub directory: Option<String>,
        /// The full command line.
        pub command: String,
        pub threads: Option<u32>,
        /// PID and name, from the direct parent up to the first process.
        pub parents: Vec<(u32, String)>,
        /// Paths of open files, without sockets and pipes. At most 1000.
        pub files: Option<Vec<String>>,
        /// How many there are, which can be more than `files` has.
        pub file_count: Option<u32>,
        /// Path of its control group. Only on Linux.
        pub group: Option<String>,
        /// At most 1000, as with the connections.
        pub ports: Vec<Port>,
        pub connections: Vec<Connection>,
        /// How many there are, which can be more than `connections` has.
        pub connection_count: u32,
    }

    #[derive(Eq)]
    pub struct Connection {
        pub protocol: PortProtocol,
        pub local: String,
        pub remote: String,
        /// As the system calls it, such as `ESTABLISHED`.
        pub state: String,
    }
}

/// Nothing when the process does not exist.
pub fn process_details(pid: u32) -> Option<ProcessDetails> {
    look(pid, |_, command| command.to_owned(), &|| true)
}

/// For someone else than the user who asks. Nothing as well when the PID belongs to another process
/// by now, which the start time (Unix seconds) shows. `show` gets the name and the command line,
/// and says what may be seen of it. Nothing as well once `is_wanted` says that nobody waits for it.
pub fn process_details_as(
    pid: u32,
    started: u64,
    show: impl Fn(&str, &str) -> String,
    is_wanted: &(dyn Fn() -> bool + Sync),
) -> Option<ProcessDetails> {
    let is_same = || started_at(pid).is_some_and(|now| now.abs_diff(started) <= 1);
    // Before and after, so all of it belongs to the same process.
    let details = is_same().then(|| look(pid, show, is_wanted))??;
    is_same().then_some(details)
}

/// Unix seconds.
#[cfg(target_os = "linux")]
fn started_at(pid: u32) -> Option<u64> {
    let process = crate::procfs::stat(pid, &mut [0; 4096])?;
    Some(crate::procfs::boot_time() + process.started)
}

#[cfg(not(target_os = "linux"))]
fn started_at(pid: u32) -> Option<u64> {
    let id = sysinfo::Pid::from_u32(pid);
    let mut system = sysinfo::System::new().ok()?;
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[id]),
        true,
        sysinfo::ProcessRefreshKind::nothing(),
    );
    Some(system.process(id)?.start_time())
}

/// What the file descriptors of a process link to.
#[cfg(target_os = "linux")]
#[derive(Default)]
struct Open {
    paths: Vec<String>,
    bytes: usize,
    /// Hashes of all paths, because the paths themselves could take a lot of memory.
    seen: HashSet<u64>,
    hasher: std::hash::RandomState,
    sockets: HashSet<u64>,
}

#[cfg(target_os = "linux")]
impl Open {
    fn add(&mut self, target: String) {
        use std::hash::BuildHasher;

        if let Some(socket) = ports::socket_number(&target) {
            self.sockets.insert(socket);
            return;
        }
        // `/memfd:` is memory that only looks like a file.
        let is_file = target.starts_with('/') && !target.starts_with("/memfd:");
        if !is_file || !self.seen.insert(self.hasher.hash_one(&target)) {
            return;
        }
        if self.paths.len() < MOST && self.bytes + target.len() <= MOST_PATH_BYTES {
            self.bytes += target.len();
            self.paths.push(target);
        }
    }
}

/// The arguments, each with a zero at its end. A command line can have megabytes.
#[cfg(target_os = "linux")]
fn arguments(pid: u32) -> Vec<u8> {
    use std::io::Read;

    let mut text = Vec::new();
    if let Ok(file) = std::fs::File::open(format!("/proc/{pid}/cmdline")) {
        let _ = file.take(LONGEST_COMMAND as u64 + 1).read_to_end(&mut text);
    }
    if text.len() > LONGEST_COMMAND {
        // Half a password may not look like one.
        let end = text.iter().rposition(|byte| [0, b' '].contains(byte));
        text.truncate(end.unwrap_or(0));
        text.extend("\0…".bytes());
    }
    text
}

#[cfg(target_os = "linux")]
fn look(
    pid: u32,
    show: impl Fn(&str, &str) -> String,
    is_wanted: &(dyn Fn() -> bool + Sync),
) -> Option<ProcessDetails> {
    use crate::processes::name_of;
    use crate::procfs::stat;

    let mut buffer = [0; 4096];
    let process = stat(pid, &mut buffer)?;
    let name = name_of(pid, &process.name);
    let (threads, mut parent) = (process.threads, process.parent);
    let mut parents = Vec::new();
    // The limit is for PIDs that are used again while this looks at them, which could make a loop.
    while parent != 0 && parents.len() < 64 {
        let Some(process) = stat(parent, &mut buffer) else {
            break;
        };
        parents.push((parent, name_of(parent, &process.name)));
        parent = process.parent;
    }

    let link = |name: &str| {
        let target = std::fs::read_link(format!("/proc/{pid}/{name}")).ok()?;
        let target = target.to_string_lossy();
        // After an update, a program still runs from its old file.
        Some(
            target
                .strip_suffix(" (deleted)")
                .unwrap_or(&target)
                .to_owned(),
        )
    };
    let arguments = arguments(pid);
    let arguments: Vec<_> = arguments.split(|byte| *byte == 0).collect();
    let command = crate::processes::whole_command(&arguments);
    let command = if command.is_empty() { &name } else { &command };
    let mut open = None;
    if let Some(files) = ports::open_files(pid) {
        let open = open.insert(Open::default());
        for file in files.take(MOST_OPEN) {
            if !is_wanted() {
                return None;
            }
            if let Some(target) = link(&format!("fd/{file}")) {
                open.add(target);
            }
        }
        open.paths.sort_unstable();
    }
    let mut sockets = Sockets::default();
    if let Some(open) = open.as_ref().filter(|open| !open.sockets.is_empty()) {
        ports::sockets_around(pid, |socket| {
            if open.sockets.contains(&socket.owner) {
                sockets.add(&socket, pid, &name);
            }
            is_wanted()
        });
    }
    if !is_wanted() {
        return None;
    }
    let (file_count, files) = open
        .map(|open| (open.seen.len() as u32, open.paths))
        .unzip();
    ports::sort(&mut sockets.ports);
    Some(ProcessDetails {
        program: link("exe"),
        directory: link("cwd"),
        command: show(&name, command),
        threads: Some(threads),
        parents,
        files,
        file_count,
        group: std::fs::read_to_string(format!("/proc/{pid}/cgroup"))
            .ok()
            .and_then(|text| crate::cgroup::path(&text)),
        ports: sockets.ports,
        connections: sockets.connections,
        connection_count: sockets.connection_count,
    })
}

#[cfg(not(target_os = "linux"))]
fn look(
    pid: u32,
    show: impl Fn(&str, &str) -> String,
    is_wanted: &(dyn Fn() -> bool + Sync),
) -> Option<ProcessDetails> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    let id = Pid::from_u32(pid);
    let mut system = System::new().ok()?;
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[id]),
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cwd(UpdateKind::Always)
            .with_cmd(UpdateKind::Always),
    );
    let process = system.process(id)?;
    let name = process.name().to_string_lossy().into_owned();
    let path = |path: Option<&std::path::Path>| Some(path?.to_string_lossy().into_owned());
    let arguments: Vec<_> = process
        .cmd()
        .iter()
        .map(|part| part.as_encoded_bytes())
        .collect();
    let command = crate::processes::whole_command(&arguments);
    let command = if command.is_empty() { &name } else { &command };

    let mut parents = Vec::new();
    let mut child = process;
    // On Windows a parent can have ended, and its PID can belong to a younger process by now.
    while let Some(parent) = child.parent().and_then(|parent| system.process(parent))
        && parent.start_time() <= child.start_time()
        && parents.len() < 64
    {
        let name = parent.name().to_string_lossy().into_owned();
        parents.push((parent.pid().as_u32(), name));
        child = parent;
    }

    #[cfg(windows)]
    let all = ports::sockets();
    #[cfg(not(windows))]
    let all: Vec<ports::Socket> = Vec::new();
    let mut sockets = Sockets::default();
    for socket in all.iter().filter(|one| one.owner == u64::from(pid)) {
        sockets.add(socket, pid, &name);
    }
    if !is_wanted() {
        return None;
    }
    ports::sort(&mut sockets.ports);
    Some(ProcessDetails {
        program: path(process.exe()),
        directory: path(process.cwd()),
        command: show(&name, command),
        threads: threads(pid),
        parents,
        // shortcut: Windows can only list open files with an internal function that hangs on some
        // pipes, look at the restart manager when someone needs them.
        files: None,
        file_count: None,
        group: None,
        ports: sockets.ports,
        connections: sockets.connections,
        connection_count: sockets.connection_count,
    })
}

#[derive(Default)]
struct Sockets {
    ports: Vec<Port>,
    connections: Vec<Connection>,
    connection_count: u32,
}

impl Sockets {
    fn add(&mut self, socket: &ports::Socket, pid: u32, name: &str) {
        if socket.listens {
            if self.ports.len() < MOST {
                let port = socket.port(Some(pid), Some(name.to_owned()));
                self.ports.push(port);
            }
        } else if socket.remote.port() != 0 {
            self.connection_count += 1;
            if self.connections.len() < MOST {
                self.connections.push(Connection {
                    protocol: socket.protocol,
                    local: socket.local.to_string(),
                    remote: socket.remote.to_string(),
                    state: socket.state.to_owned(),
                });
            }
        }
    }
}

#[cfg(windows)]
fn threads(pid: u32) -> Option<u32> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::core::Owned;

    // SAFETY: nothing else owns the new handle, and the pointer is valid during each call.
    unsafe {
        let list = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        Process32FirstW(*list, &mut entry).ok()?;
        while entry.th32ProcessID != pid {
            Process32NextW(*list, &mut entry).ok()?;
        }
        Some(entry.cntThreads)
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn threads(_: u32) -> Option<u32> {
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn many_files_and_sockets_are_cut_but_counted() {
        let mut open = Open::default();
        for file in 0..3_000 {
            // Many descriptors for the same file.
            for _ in 0..3 {
                open.add(format!("/data/{file}"));
            }
            open.add(format!("socket:[{file}]"));
            open.add(format!("pipe:[{file}]"));
            open.add(format!("/memfd:{file}"));
        }
        assert_eq!((open.paths.len(), open.seen.len()), (MOST, 3_000));
        assert_eq!(open.sockets.len(), 3_000);
        let mut long = Open::default();
        for file in 0..500 {
            long.add(format!("/{}/{file}", "x".repeat(4_000)));
        }
        assert_eq!(long.seen.len(), 500);
        assert!(long.paths.iter().map(String::len).sum::<usize>() <= MOST_PATH_BYTES);

        let mut sockets = Sockets::default();
        for listens in [false, true] {
            let remote = if listens { "1.1.1.1:0" } else { "1.1.1.1:443" };
            let socket = ports::Socket {
                protocol: PortProtocol::Tcp,
                local: "127.0.0.1:80".parse().unwrap(),
                remote: remote.parse().unwrap(),
                state: "",
                listens,
                owner: 1,
            };
            (0..40_000).for_each(|_| sockets.add(&socket, 1, "a"));
        }
        assert_eq!(
            (sockets.ports.len(), sockets.connections.len()),
            (MOST, MOST)
        );
        assert_eq!(sockets.connection_count, 40_000);
    }

    #[test]
    fn a_long_command_line_ends_between_two_words() {
        // The kernel takes at most 128 KB in one argument.
        let words = "word ".repeat(20_000);
        let mut child = std::process::Command::new("sh")
            .args(["-c", "read _", "name", &words])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let details = process_details(child.id()).unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(details.command.len() <= LONGEST_COMMAND + 100);
        assert!(details.command.contains("word word"));
        assert!(
            details.command.ends_with("word\" …"),
            "{:?}",
            &details.command[60_000..]
        );
    }

    #[test]
    fn stops_when_nobody_waits() {
        use std::sync::atomic::{AtomicU32, Ordering};

        let me = std::process::id();
        let files: Vec<_> = (0..50)
            .map(|_| std::net::UdpSocket::bind("127.0.0.1:0"))
            .collect();
        let asked = AtomicU32::new(0);
        let is_wanted = || asked.fetch_add(1, Ordering::Relaxed) < 10;
        assert_eq!(look(me, |_, _| String::new(), &is_wanted), None);
        assert_eq!(asked.into_inner(), 11, "it goes on");
        drop(files);
    }
}
