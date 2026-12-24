//! A close look at one process.

use crate::types::wire;
use crate::{Port, PortProtocol, ports};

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
        /// Paths of open files, without sockets and pipes.
        pub files: Option<Vec<String>>,
        pub ports: Vec<Port>,
        pub connections: Vec<Connection>,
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
#[cfg(target_os = "linux")]
pub fn process_details(pid: u32) -> Option<ProcessDetails> {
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
    let arguments = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let command = String::from_utf8_lossy(&arguments).replace('\0', " ");
    let targets: Option<Vec<String>> = ports::open_files(pid).map(|files| {
        files
            .iter()
            .filter_map(|file| link(&format!("fd/{file}")))
            .collect()
    });
    let own: Vec<u64> = targets
        .iter()
        .flatten()
        .filter_map(|target| ports::socket_number(target))
        .collect();
    let sockets = if own.is_empty() {
        Vec::new()
    } else {
        ports::sockets_around(pid)
    };
    let (ports, connections) = split(
        sockets
            .into_iter()
            .filter(|socket| own.contains(&socket.owner)),
        pid,
        &name,
    );
    let files = targets.map(|mut files| {
        // `/memfd:` is memory that only looks like a file.
        files.retain(|file| file.starts_with('/') && !file.starts_with("/memfd:"));
        files.sort_unstable();
        files.dedup();
        files
    });
    Some(ProcessDetails {
        program: link("exe"),
        directory: link("cwd"),
        command: if command.trim().is_empty() {
            name
        } else {
            command.trim_end().to_owned()
        },
        threads: Some(threads),
        parents,
        files,
        ports,
        connections,
    })
}

/// Nothing when the process does not exist.
#[cfg(not(target_os = "linux"))]
pub fn process_details(pid: u32) -> Option<ProcessDetails> {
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
        .map(|part| part.to_string_lossy())
        .collect();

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
    let sockets = ports::sockets();
    #[cfg(not(windows))]
    let sockets: Vec<ports::Socket> = Vec::new();
    let own = sockets
        .into_iter()
        .filter(|socket| socket.owner == u64::from(pid));
    let (ports, connections) = split(own, pid, &name);
    Some(ProcessDetails {
        program: path(process.exe()),
        directory: path(process.cwd()),
        command: if arguments.is_empty() {
            name
        } else {
            arguments.join(" ")
        },
        threads: threads(pid),
        parents,
        // shortcut: Windows can only list open files with an internal function that hangs on some
        // pipes, look at the restart manager when someone needs them.
        files: None,
        ports,
        connections,
    })
}

fn split(
    sockets: impl Iterator<Item = ports::Socket>,
    pid: u32,
    name: &str,
) -> (Vec<Port>, Vec<Connection>) {
    let (mut listening, mut connections) = (Vec::new(), Vec::new());
    for socket in sockets {
        if socket.listens {
            listening.push(socket.port(Some(pid), Some(name.to_owned())));
        } else if socket.remote.port() != 0 {
            connections.push(Connection {
                protocol: socket.protocol,
                local: socket.local.to_string(),
                remote: socket.remote.to_string(),
                state: socket.state.to_owned(),
            });
        }
    }
    ports::sort(&mut listening);
    (listening, connections)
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
