//! Services: systemd units on Linux, the service control manager on Windows.

/// What systemd, DrKonqi and Apport start for one crash of another program.
const CRASH_HANDLERS: [&str; 4] = [
    "systemd-coredump@",
    "drkonqi-coredump-processor@",
    "apport-coredump-hook@",
    "apport-forward@",
];

impl Service {
    /// Whether this only passes on the crash of another program. Each crash gets one of its own,
    /// with a name that never comes back, so when it fails, no service of this machine does.
    pub fn passes_on_a_crash(&self) -> bool {
        CRASH_HANDLERS
            .iter()
            .any(|handler| self.name.starts_with(handler))
    }
}

#[cfg(any(target_os = "linux", windows))]
use std::{collections::HashMap, time::Instant};

#[cfg(target_os = "linux")]
use crate::ServiceState;
use crate::{Process, Service};

#[cfg(windows)]
pub(crate) use control_manager::{Handle, by_process, shown_name};

/// How long something is remembered that can change without a sign of it, such as whether a
/// service starts with the system.
#[cfg(any(target_os = "linux", windows))]
const REMEMBERED_SECS: u64 = 600;

// shortcut: no services on macOS, read `launchctl list` when macOS moves past best effort.
#[cfg(not(any(target_os = "linux", windows)))]
#[derive(Default)]
pub(crate) struct Services {}

#[cfg(not(any(target_os = "linux", windows)))]
impl Services {
    pub(crate) fn read(&mut self, _: &[Process], _: bool) -> Vec<Service> {
        Vec::new()
    }
}

/// The list is only read again when systemd says that something has changed, and details only for the
/// units that have. All of it now and then, in case something was not said. `systemctl` costs systemd about a millisecond of CPU time per unit for them, so it
/// is only there for systems without a bus.
#[cfg(target_os = "linux")]
#[derive(Default)]
pub(crate) struct Services {
    bus: Option<crate::systemd::Bus>,
    known: Vec<Known>,
    all_read_at: Option<Instant>,
}

#[cfg(target_os = "linux")]
struct Known {
    name: String,
    description: String,
    /// As in the list, such as `active running`.
    state: (String, String),
    details: Details,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Details {
    pub pid: Option<u32>,
    pub group: Option<String>,
    pub enabled: Option<bool>,
    pub restarts: Option<u32>,
    pub since: Option<i64>,
}

#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq)]
pub(crate) struct Unit<'a> {
    pub name: &'a str,
    pub active: &'a str,
    pub sub: &'a str,
    pub description: &'a str,
}

#[cfg(target_os = "linux")]
impl Services {
    /// Without `with_memory` it costs less.
    pub(crate) fn read(&mut self, _: &[Process], with_memory: bool) -> Vec<Service> {
        // Only systems that were started by systemd have this.
        if !std::path::Path::new("/run/systemd/system").exists() {
            return Vec::new();
        }
        let has_news = match self.bus.as_mut().map(crate::systemd::Bus::has_news) {
            Some(Ok(has_news)) => has_news,
            // The bus was started again.
            Some(Err(_)) => {
                self.bus = None;
                true
            }
            None => true,
        };
        // systemd does not say everything, such as that a service has gone on with another process.
        let is_old = |time: Instant| time.elapsed().as_secs() > REMEMBERED_SECS;
        let read_all = self.all_read_at.is_none_or(is_old);
        if read_all || has_news || self.known.is_empty() {
            self.list(read_all);
        }
        let services = self.known.iter().map(|unit| {
            let details = &unit.details;
            let group = details.group.as_deref().filter(|_| with_memory);
            Service {
                name: unit.name.clone(),
                description: unit.description.clone(),
                state: state(&unit.state.0, &unit.state.1),
                pid: details.pid,
                enabled: details.enabled,
                memory: group.and_then(crate::cgroup::memory),
                restarts: details.restarts,
                since: details.since,
            }
        });
        services.collect()
    }

    fn list(&mut self, read_all: bool) {
        let was_connected = self.bus.is_some();
        if !was_connected {
            self.bus = crate::systemd::Bus::connect().ok();
        }
        // Before the list, so that what changes meanwhile counts for the next one.
        let news = self.bus.as_mut().and_then(crate::systemd::Bus::take_news);
        let answer = self.bus.as_mut().and_then(|bus| bus.list_services().ok());
        if answer.is_none() {
            self.bus = None;
        }
        // Something can have changed while nobody listened. Not without an answer: then this is so
        // every time, and `systemctl` is slow.
        let is_unsure = |news: &crate::systemd::News| news.files || !was_connected;
        let read_all = read_all || answer.is_some() && news.as_ref().is_some_and(is_unsure);
        let list;
        // `systemctl` also works without the system bus, when it runs as root.
        let units = match crate::systemd::units(&answer.unwrap_or_default()) {
            Some(units) => units.into_iter().map(Known::from).collect(),
            None => {
                list = systemctl(&LIST);
                parse_units(&list).into_iter().map(Known::from).collect()
            }
        };
        let mut before: HashMap<_, _> = std::mem::replace(&mut self.known, units)
            .into_iter()
            .map(|known| (known.name, (known.state, known.details)))
            .collect();
        if read_all {
            before.clear();
            self.all_read_at = Some(Instant::now());
        }
        // A service that was restarted between two readings has another main process. The list of
        // processes can be from before that.
        let runs = |pid: u32| std::path::Path::new(&format!("/proc/{pid}")).exists();
        let mut changed = Vec::new();
        for unit in &mut self.known {
            match before.remove(&unit.name) {
                Some((state, details))
                    if state == unit.state
                        && details.pid.is_none_or(runs)
                        && !news
                            .as_ref()
                            .is_some_and(|new| new.services.contains(&unit.name)) =>
                {
                    unit.details = details;
                }
                _ => changed.push(unit),
            }
        }
        if changed.is_empty() {
            return;
        }
        if let Some(bus) = &mut self.bus {
            let wanted = changed.iter().map(|unit| (&*unit.name, &*unit.state.0));
            if let Ok(details) = bus.details(&wanted.collect::<Vec<_>>()) {
                for (unit, details) in changed.into_iter().zip(details) {
                    unit.details = details;
                }
                return;
            }
            self.bus = None;
        }
        let mut arguments = SHOW.to_vec();
        arguments.extend(changed.iter().map(|unit| unit.name.as_str()));
        let shown = systemctl(&arguments);
        let mut details: HashMap<_, _> = shown.split("\n\n").filter_map(parse_details).collect();
        for unit in changed {
            unit.details = details.remove(unit.name.as_str()).unwrap_or_default();
        }
    }
}

#[cfg(target_os = "linux")]
impl From<Unit<'_>> for Known {
    fn from(unit: Unit) -> Self {
        Self {
            name: unit.name.to_owned(),
            description: unit.description.to_owned(),
            state: (unit.active.to_owned(), unit.sub.to_owned()),
            details: Details::default(),
        }
    }
}

/// Not `list-unit-files`, which would add services that are not loaded: it costs systemd more than
/// a second of CPU time.
#[cfg(target_os = "linux")]
const LIST: [&str; 6] = [
    "list-units",
    "--type=service",
    "--all",
    "--full",
    "--plain",
    "--no-legend",
];

/// Before the names of services.
#[cfg(target_os = "linux")]
const SHOW: [&str; 3] = [
    "show",
    "--property=Id,MainPID,ControlGroup,UnitFileState,NRestarts,StateChangeTimestamp",
    "--",
];

/// What it prints, or nothing when it fails.
#[cfg(target_os = "linux")]
fn systemctl(arguments: &[&str]) -> String {
    let output = std::process::Command::new("systemctl")
        .args(arguments)
        .env("LC_ALL", "C")
        // For `parse_time`.
        .env("TZ", "UTC")
        .stdin(std::process::Stdio::null())
        .output();
    output
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default()
}

/// Lines of `<name> <load> <active> <sub> <description>`.
#[cfg(target_os = "linux")]
fn parse_units(list: &str) -> Vec<Unit<'_>> {
    list.lines()
        .filter_map(|line| {
            let mut rest = line;
            let mut word = || {
                let (word, after) = rest.trim_start().split_once(' ')?;
                rest = after;
                Some(word)
            };
            let (name, load, active, sub) = (word()?, word()?, word()?, word()?);
            // Others mention this unit, but it is not installed.
            (load != "not-found").then_some(Unit {
                name,
                active,
                sub,
                description: rest.trim(),
            })
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn state(active: &str, sub: &str) -> ServiceState {
    match (active, sub) {
        ("failed", _) => ServiceState::Failed,
        // It ran once, and has done what it was there for.
        ("active", "exited") | ("inactive", _) => ServiceState::Stopped,
        ("active", _) => ServiceState::Running,
        _ => ServiceState::Changing,
    }
}

/// Lines of `<property>=<value>` about one unit.
#[cfg(target_os = "linux")]
fn parse_details(block: &str) -> Option<(&str, Details)> {
    let mut id = None;
    let mut details = Details::default();
    for (property, value) in block.lines().filter_map(|line| line.split_once('=')) {
        match property {
            "Id" => id = Some(value),
            "MainPID" => details.pid = value.parse().ok().filter(|pid| *pid != 0),
            "ControlGroup" => {
                details.group = Some(value.to_owned()).filter(|group| !group.is_empty());
            }
            "UnitFileState" => details.enabled = is_enabled(value),
            "NRestarts" => details.restarts = value.parse().ok(),
            "StateChangeTimestamp" => details.since = parse_time(value),
            _ => {}
        }
    }
    Some((id?, details))
}

/// Whether a service with this file starts with the system.
#[cfg(target_os = "linux")]
pub(crate) fn is_enabled(state: &str) -> Option<bool> {
    match state {
        "enabled" | "enabled-runtime" => Some(true),
        "disabled" | "masked" | "masked-runtime" => Some(false),
        // Such as `static`: other services start it when they need it.
        _ => None,
    }
}

/// Unix milliseconds of a time like `Sat 2026-12-19 06:52:40 UTC`. Older versions of systemd
/// cannot print a number.
#[cfg(target_os = "linux")]
fn parse_time(text: &str) -> Option<i64> {
    let mut words = text.split(' ').skip(1);
    let mut date = words
        .next()?
        .split('-')
        .map(|part| part.parse::<i64>().ok());
    let mut time = words
        .next()?
        .split(':')
        .map(|part| part.parse::<i64>().ok());
    if words.next()? != "UTC" {
        return None;
    }
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let (hours, minutes, seconds) = (time.next()??, time.next()??, time.next()??);
    // Years start in March here, so that the leap day is the last one.
    let year = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = 365 * year + year / 4 - year / 100 + year / 400 + day_of_year - 719_468;
    Some((((days * 24 + hours) * 60 + minutes) * 60 + seconds) * 1000)
}

#[cfg(windows)]
#[derive(Default)]
pub(crate) struct Services {
    /// Whether each service starts with the system.
    enabled: HashMap<String, Option<bool>>,
    enabled_read_at: Option<Instant>,
}

#[cfg(windows)]
impl Services {
    /// Takes memory and start times from `processes`.
    pub(crate) fn read(&mut self, processes: &[Process], _: bool) -> Vec<Service> {
        let Ok(manager) = control_manager::connect() else {
            return Vec::new();
        };
        if self
            .enabled_read_at
            .is_none_or(|time| time.elapsed().as_secs() > REMEMBERED_SECS)
        {
            self.enabled.clear();
            self.enabled_read_at = Some(Instant::now());
        }
        let entries = control_manager::list(&manager);
        self.enabled
            .retain(|name, _| entries.iter().any(|entry| entry.name == *name));
        let mut services: Vec<_> = entries
            .iter()
            .map(|entry| {
                let process = entry
                    .pid
                    .and_then(|pid| processes.iter().find(|process| process.pid == pid));
                let shared = entries
                    .iter()
                    .filter(|other| entry.pid.is_some() && other.pid == entry.pid)
                    .count()
                    > 1;
                let enabled = *self
                    .enabled
                    .entry(entry.name.clone())
                    .or_insert_with(|| control_manager::starts_with_system(&manager, &entry.name));
                Service {
                    name: entry.name.clone(),
                    description: entry.description.clone(),
                    state: entry.state,
                    pid: entry.pid,
                    enabled,
                    // Nobody can tell how much of a shared process is for which service.
                    memory: process.filter(|_| !shared).map(|process| process.memory),
                    restarts: None,
                    since: process
                        .filter(|_| !shared)
                        .map(|process| process.started as i64 * 1000),
                }
            })
            .collect();
        services.sort_by_cached_key(|service| service.name.to_lowercase());
        services
    }
}

#[cfg(windows)]
mod control_manager {
    use std::collections::HashMap;

    use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SERVICE_NEVER_STARTED, NO_ERROR};
    use windows::Win32::System::Services::{
        CloseServiceHandle, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW,
        OpenServiceW, QUERY_SERVICE_CONFIGW, QueryServiceConfigW, SC_ENUM_PROCESS_INFO, SC_HANDLE,
        SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_AUTO_START, SERVICE_BOOT_START,
        SERVICE_QUERY_CONFIG, SERVICE_RUNNING, SERVICE_STATE_ALL, SERVICE_STOPPED,
        SERVICE_SYSTEM_START, SERVICE_WIN32,
    };
    use windows::core::{HSTRING, PCWSTR};

    use crate::ServiceState;

    pub(crate) struct Handle(pub SC_HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle is open, and nothing uses it after this.
            let _ = unsafe { CloseServiceHandle(self.0) };
        }
    }

    pub(super) struct Entry {
        pub name: String,
        pub description: String,
        pub state: ServiceState,
        pub pid: Option<u32>,
    }

    pub(super) fn connect() -> windows::core::Result<Handle> {
        let access = SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE;
        // SAFETY: takes no pointers.
        unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), access) }.map(Handle)
    }

    pub(super) fn list(manager: &Handle) -> Vec<Entry> {
        // Numbers of 64 bits, because the entries hold pointers and must be aligned for them.
        let mut buffer: Vec<u64> = vec![0; 8 << 10];
        // The list can grow between two calls.
        for _ in 0..8 {
            let (mut missing, mut count, mut resume) = (0, 0, 0);
            // SAFETY: a `u64` can be seen as eight bytes, and nothing else uses the buffer.
            let bytes = unsafe {
                std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), buffer.len() * 8)
            };
            // SAFETY: all pointers are valid for the whole call.
            let result = unsafe {
                EnumServicesStatusExW(
                    manager.0,
                    SC_ENUM_PROCESS_INFO,
                    SERVICE_WIN32,
                    SERVICE_STATE_ALL,
                    Some(bytes),
                    &mut missing,
                    &mut count,
                    Some(&mut resume),
                    PCWSTR::null(),
                )
            };
            match result {
                Ok(()) => {
                    // SAFETY: the system has written this many entries. Their texts are in the
                    // buffer too, which lives until the end of the function.
                    let entries = unsafe {
                        std::slice::from_raw_parts(
                            buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                            count as usize,
                        )
                    };
                    return entries.iter().map(read_entry).collect();
                }
                Err(error) if error.code() == ERROR_MORE_DATA.to_hresult() => {
                    let length = buffer.len() + missing as usize / 8 + 512;
                    buffer = vec![0; length];
                }
                Err(_) => break,
            }
        }
        Vec::new()
    }

    fn read_entry(entry: &ENUM_SERVICE_STATUS_PROCESSW) -> Entry {
        // SAFETY: both point to texts that end with a zero, as long as the buffer lives.
        let (name, description) = unsafe {
            (
                entry.lpServiceName.to_string(),
                entry.lpDisplayName.to_string(),
            )
        };
        let status = &entry.ServiceStatusProcess;
        let ended_well =
            [NO_ERROR.0, ERROR_SERVICE_NEVER_STARTED.0].contains(&status.dwWin32ExitCode);
        Entry {
            name: name.unwrap_or_default(),
            description: description.unwrap_or_default(),
            state: match status.dwCurrentState {
                SERVICE_RUNNING => ServiceState::Running,
                SERVICE_STOPPED if ended_well => ServiceState::Stopped,
                SERVICE_STOPPED => ServiceState::Failed,
                _ => ServiceState::Changing,
            },
            pid: Some(status.dwProcessId).filter(|pid| *pid != 0),
        }
    }

    pub(super) fn starts_with_system(manager: &Handle, name: &str) -> Option<bool> {
        // The largest that the system allows is 8 KB.
        let mut buffer = [0_u64; 1 << 10];
        let config = buffer.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
        // SAFETY: the buffer is large enough and aligned, and only read after a success.
        let start = unsafe {
            let service = OpenServiceW(manager.0, &HSTRING::from(name), SERVICE_QUERY_CONFIG);
            let service = Handle(service.ok()?);
            let size = size_of_val(&buffer) as u32;
            QueryServiceConfigW(service.0, Some(config), size, &mut 0).ok()?;
            (*config).dwStartType
        };
        Some([SERVICE_AUTO_START, SERVICE_BOOT_START, SERVICE_SYSTEM_START].contains(&start))
    }

    /// Such as `Print Spooler` for `Spooler`.
    pub(crate) fn shown_name(service: &str) -> Option<String> {
        let entries = list(&connect().ok()?);
        let entry = entries.into_iter().find(|entry| entry.name == service)?;
        Some(entry.description)
    }

    /// The services in each process, by PID. One process can host several.
    pub(crate) fn by_process() -> HashMap<u32, String> {
        let mut entries = connect().map(|manager| list(&manager)).unwrap_or_default();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let mut services: HashMap<u32, String> = HashMap::new();
        for entry in entries {
            if let Some(pid) = entry.pid {
                let names = services.entry(pid).or_default();
                if !names.is_empty() {
                    names.push_str(", ");
                }
                names.push_str(&entry.name);
            }
        }
        services
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn parses_the_list_of_units() {
        let list = "\
accounts-daemon.service                                         loaded    inactive   dead    Accounts Service
docker.service                                                  loaded    active     running Docker Application Container Engine
display-manager.service                                         not-found inactive   dead    display-manager.service
nginx.service                                                   loaded    failed     failed  A high performance web server
systemd-fsck@dev-disk-by\\x2duuid-CB2E.service                    loaded    active     exited  File System Check
sshd.service                                                    loaded    activating auto-restart OpenSSH Daemon

";
        let units = parse_units(list);
        let states: Vec<_> = units
            .iter()
            .map(|unit| (unit.name, state(unit.active, unit.sub)))
            .collect();
        assert_eq!(
            states,
            [
                ("accounts-daemon.service", ServiceState::Stopped),
                ("docker.service", ServiceState::Running),
                ("nginx.service", ServiceState::Failed),
                (
                    r"systemd-fsck@dev-disk-by\x2duuid-CB2E.service",
                    ServiceState::Stopped
                ),
                ("sshd.service", ServiceState::Changing),
            ]
        );
        assert_eq!(units[1].description, "Docker Application Container Engine");
    }

    #[test]
    fn the_bus_says_what_systemctl_says() {
        if !std::path::Path::new("/run/systemd/system").exists() {
            return;
        }
        let same = |bus: &[Unit], command: &[Unit]| {
            bus.len() == command.len()
                && bus.iter().zip(command).all(|(bus, command)| {
                    (bus.name, bus.active, bus.sub) == (command.name, command.active, command.sub)
                        // With a job that waits, `systemctl` has a column for it in front.
                        && command.description.ends_with(bus.description)
                })
        };
        // A unit can come, go or change between the two questions.
        let mut tries = 0;
        loop {
            let mut connection = crate::systemd::Bus::connect().expect("the system bus answers");
            let answer = connection.list_services().unwrap();
            let bus = crate::systemd::units(&answer).expect("an answer that it can read");
            let list = systemctl(&LIST);
            let command = parse_units(&list);
            assert!(!bus.is_empty());
            let names: Vec<_> = bus.iter().map(|unit| (unit.name, unit.active)).collect();
            let details = connection.details(&names).unwrap();
            let mut arguments = SHOW.to_vec();
            arguments.extend(names.iter().map(|(name, _)| *name));
            let shown = systemctl(&arguments);
            let mut shown: HashMap<_, _> = shown.split("\n\n").filter_map(parse_details).collect();
            let shown: Vec<_> = names.iter().map(|(name, _)| shown.remove(name)).collect();
            let differs = names.iter().zip(details).zip(shown);
            let differs = differs.filter(|((_, bus), command)| Some(bus) != command.as_ref());
            let differs: Vec<_> = differs.collect();
            if same(&bus, &command) && differs.is_empty() {
                println!("Both know the same about {} services.", bus.len());
                return;
            }
            tries += 1;
            assert!(tries < 5, "{bus:#?}\n{command:#?}\n{differs:#?}");
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }

    #[test]
    fn parses_details() {
        let docker = "Id=docker.service\nUnitFileState=disabled\n\
            StateChangeTimestamp=Sat 2026-12-19 06:52:40 UTC\nMainPID=1234\nNRestarts=2\n\
            ControlGroup=/system.slice/docker.service";
        assert_eq!(
            parse_details(docker),
            Some((
                "docker.service",
                Details {
                    pid: Some(1234),
                    group: Some("/system.slice/docker.service".into()),
                    enabled: Some(false),
                    restarts: Some(2),
                    since: Some(1_797_663_160_000),
                }
            ))
        );
        let never = "MainPID=0\nControlGroup=\nUnitFileState=static\nStateChangeTimestamp=\nId=a";
        assert_eq!(parse_details(never), Some(("a", Details::default())));
        assert_eq!(parse_details(""), None);
    }

    #[test]
    fn parses_times() {
        for (text, seconds) in [
            ("Thu 1970-01-01 00:00:00 UTC", 0),
            ("Thu 2024-02-29 23:59:59 UTC", 1_709_251_199),
            ("Fri 2024-03-01 00:00:00 UTC", 1_709_251_200),
            ("Fri 2100-01-01 00:00:00 UTC", 4_102_444_800),
        ] {
            assert_eq!(parse_time(text), Some(seconds * 1000), "{text}");
        }
        for text in [
            "",
            "n/a",
            "Thu 1970-01-01 00:00:00 CET",
            "a b c UTC",
            "a 1-1 1:1 UTC",
        ] {
            assert_eq!(parse_time(text), None, "{text}");
        }
    }
}
