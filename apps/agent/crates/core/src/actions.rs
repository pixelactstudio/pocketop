//! Things that change the machine. They run with the privileges of the caller.
//!
//! The privileged helper passes on what a process with fewer privileges asks for, so the
//! arguments can be hostile.

/// Asks a process to end, or ends it right away with `force`. Does nothing when the PID belongs
/// to another process by now, which the start time (Unix seconds) shows.
pub fn end_process(pid: u32, started: u64, force: bool) -> Result<(), String> {
    check(pid)?;
    end(pid, started, force)
}

/// A signal of Linux and macOS that a person can choose to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Hup,
    Int,
    Stop,
    Cont,
    Usr1,
    Usr2,
    Term,
    Kill,
}

impl Signal {
    pub const ALL: [Self; 8] = [
        Self::Hup,
        Self::Int,
        Self::Stop,
        Self::Cont,
        Self::Usr1,
        Self::Usr2,
        Self::Term,
        Self::Kill,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Hup => "HUP",
            Self::Int => "INT",
            Self::Stop => "STOP",
            Self::Cont => "CONT",
            Self::Usr1 => "USR1",
            Self::Usr2 => "USR2",
            Self::Term => "TERM",
            Self::Kill => "KILL",
        }
    }
}

/// Sends a chosen signal, with the same guards as [`end_process`]. The protocol and the helper
/// have no way to ask for it: only a program that the user runs does this, with their own rights.
pub fn send_signal(pid: u32, started: u64, signal: Signal) -> Result<(), String> {
    check(pid)?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let number = match signal {
            Signal::Hup => libc::SIGHUP,
            Signal::Int => libc::SIGINT,
            Signal::Stop => libc::SIGSTOP,
            Signal::Cont => libc::SIGCONT,
            Signal::Usr1 => libc::SIGUSR1,
            Signal::Usr2 => libc::SIGUSR2,
            Signal::Term => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
        };
        deliver(pid, started, number).map_err(|error| {
            if error == NOT_PERMITTED {
                "You do not have permission to send signals to this process.".into()
            } else {
                error
            }
        })
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (started, signal);
        Err("This system has no signals.".into())
    }
}

/// The steps of Windows from first to last, with the nice value that stands for each. Its highest one is left
/// out, because a process can stop the whole machine with it.
#[cfg(any(windows, test))]
const STEPS: [(i32, &str); 5] = [
    (-20, "High"),
    (-10, "Above normal"),
    (0, "Normal"),
    (10, "Below normal"),
    (19, "Low"),
];

/// What a person calls a nice value: `Nice 5`, or the name of the step in Task Manager.
pub fn priority_name(nice: i32) -> String {
    #[cfg(windows)]
    return STEPS[step(nice)].1.into();
    #[cfg(not(windows))]
    format!("Nice {nice}")
}

/// The next value that there is, `by` steps further. It stops at both ends.
pub fn next_priority(nice: i32, by: i32) -> i32 {
    #[cfg(windows)]
    return step_from(nice, by);
    #[cfg(not(windows))]
    (nice + by).clamp(-20, 19)
}

#[cfg(any(windows, test))]
fn step_from(nice: i32, by: i32) -> i32 {
    let last = STEPS.len() as i32 - 1;
    STEPS[(step(nice) as i32 + by).clamp(0, last) as usize].0
}

/// The place of the nearest step.
#[cfg(any(windows, test))]
fn step(nice: i32) -> usize {
    let places = 0..STEPS.len();
    let nearest = places.min_by_key(|place| STEPS[*place].0.abs_diff(nice));
    nearest.unwrap_or_default()
}

/// The nice value of a process: from -20 to 19, and the higher it is, the more the process lets others
/// go first. On Windows, the one that stands for its step. Nothing when it cannot be read.
pub fn priority(pid: u32) -> Option<i32> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        // 0 would mean Pocketop itself.
        if pid == 0 {
            return None;
        }
        // SAFETY: gives the place of the last error of this thread, which is always there.
        #[cfg(target_os = "linux")]
        let error = unsafe { libc::__errno_location() };
        #[cfg(target_os = "macos")]
        let error = unsafe { libc::__error() };
        // -1 is a priority as well as the sign of a failure, so clear the last error first.
        // SAFETY: the place is valid, and `getpriority` takes no pointers.
        let (nice, failed) = unsafe {
            *error = 0;
            let nice = libc::getpriority(libc::PRIO_PROCESS, pid);
            (nice, nice == -1 && *error != 0)
        };
        (!failed).then_some(nice)
    }
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{
            GetPriorityClass, HIGH_PRIORITY_CLASS, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            REALTIME_PRIORITY_CLASS,
        };
        use windows::core::Owned;

        // SAFETY: takes no pointers, and nothing else owns the new handle.
        let class = unsafe {
            let rights = PROCESS_QUERY_LIMITED_INFORMATION;
            GetPriorityClass(*Owned::new(OpenProcess(rights, false, pid).ok()?))
        };
        let highest = [HIGH_PRIORITY_CLASS.0, REALTIME_PRIORITY_CLASS.0];
        let place = match classes().iter().position(|one| one.0 == class) {
            Some(place) => place,
            None if highest.contains(&class) => 0,
            None => return None,
        };
        Some(STEPS[place].0)
    }
}

/// Those of [`STEPS`].
#[cfg(windows)]
fn classes() -> [windows::Win32::System::Threading::PROCESS_CREATION_FLAGS; STEPS.len()] {
    use windows::Win32::System::Threading::{
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS,
        IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
    };

    [
        HIGH_PRIORITY_CLASS,
        ABOVE_NORMAL_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS,
        BELOW_NORMAL_PRIORITY_CLASS,
        IDLE_PRIORITY_CLASS,
    ]
}

/// Gives a process another nice value. Like [`send_signal`], only a program that the user runs
/// does this, with their own rights.
pub fn set_priority(pid: u32, started: u64, nice: i32) -> Result<(), String> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        // 0 would mean Pocketop itself.
        if pid == 0 {
            return Err(ENDED.into());
        }
        running(pid, started)?;
        renice(pid, nice).map_err(|error| explain_priority(&error))?;
        // Linux gives every thread a priority of its own, and a new thread takes that of the one
        // that starts it. A thread that cannot follow was already set to go after the others.
        #[cfg(target_os = "linux")]
        for thread in std::fs::read_dir(format!("/proc/{pid}/task"))
            .into_iter()
            .flatten()
            .flatten()
        {
            if let Some(thread) = thread.file_name().to_str().and_then(|id| id.parse().ok()) {
                let _ = renice(thread, nice);
            }
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
        use windows::Win32::System::Threading::{PROCESS_SET_INFORMATION, SetPriorityClass};

        let explain = |error: windows::core::Error| {
            if error.code() == ERROR_ACCESS_DENIED.to_hresult() {
                "You do not have permission to change this process.".to_owned()
            } else {
                format!("The priority could not be changed: {}", error.message())
            }
        };
        let process = opened(pid, started, PROCESS_SET_INFORMATION, explain)?;
        // SAFETY: the handle is open.
        unsafe { SetPriorityClass(*process, classes()[step(nice)]) }.map_err(explain)
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn renice(id: u32, nice: i32) -> std::io::Result<()> {
    // SAFETY: takes no pointers.
    if unsafe { libc::setpriority(libc::PRIO_PROCESS, id, nice) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn explain_priority(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        Some(libc::ESRCH) => ENDED.into(),
        // The process of someone else.
        Some(libc::EPERM) => "You do not have permission to change this process.".into(),
        // Their own, but a lower number than it has.
        Some(libc::EACCES) => "You do not have permission to raise its priority.".into(),
        _ => format!("The priority could not be changed: {error}"),
    }
}

fn check(pid: u32) -> Result<(), String> {
    // 0 and 4 are the kernel on Windows, 1 starts everything else on the others.
    if pid <= 1 || (cfg!(windows) && pid == 4) {
        return Err("The system cannot run without this process.".into());
    }
    if pid == std::process::id() {
        return Err("Pocketop cannot end itself.".into());
    }
    Ok(())
}

/// Restarts a service that [`crate::Service::name`] names. Waits until it runs again.
pub fn restart_service(name: &str) -> Result<(), String> {
    if !is_service_name(name) {
        return Err("This is not the name of a service.".into());
    }
    restart(name)
}

/// Whether the name can be one, and cannot be taken for an option or a pattern.
pub(crate) fn is_service_name(name: &str) -> bool {
    if cfg!(target_os = "linux") {
        // The characters that systemd allows. Its limit is 255 with the zero at the end.
        let allowed = |byte: u8| byte.is_ascii_alphanumeric() || b":-_.\\@".contains(&byte);
        name.strip_suffix(".service")
            .is_some_and(|start| !start.is_empty())
            && name.len() < 255
            && !name.starts_with(['-', '.'])
            && name.bytes().all(allowed)
    } else {
        // Windows allows anything but slashes, up to 256 characters.
        !name.is_empty()
            && name.chars().count() <= 256
            && !name.contains(|letter: char| letter.is_control() || "/\\\"'<>&".contains(letter))
    }
}

pub const ENDED: &str = "This process has already ended.";
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
const NOT_PERMITTED: &str = "You do not have permission to end this process.";

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn end(pid: u32, started: u64, force: bool) -> Result<(), String> {
    let signal = if force { libc::SIGKILL } else { libc::SIGTERM };
    deliver(pid, started, signal)
}

#[cfg(target_os = "linux")]
fn deliver(pid: u32, started: u64, signal: libc::c_int) -> Result<(), String> {
    use std::io::Error;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    let id = libc::pid_t::try_from(pid).map_err(|_| ENDED)?;
    // The descriptor stays with this process, even when it ends and its PID is used again. So
    // open it first, and then check that it is the right one.
    // SAFETY: takes no pointers.
    let result = unsafe { libc::syscall(libc::SYS_pidfd_open, id, 0) };
    let process = if result >= 0 {
        // SAFETY: the descriptor was just opened, and nothing else owns it.
        Some(unsafe { OwnedFd::from_raw_fd(result as i32) })
    } else {
        let error = Error::last_os_error();
        // Linux before 5.3. A PID that is used again in the next microseconds is missed.
        if error.raw_os_error() != Some(libc::ENOSYS) {
            return Err(explain(&error));
        }
        None
    };
    if running(pid, started)?.kernel {
        return Err("This is a part of the kernel, which cannot be ended.".into());
    }
    // SAFETY: a missing signal description is allowed.
    let result = unsafe {
        match &process {
            Some(process) => libc::syscall(
                libc::SYS_pidfd_send_signal,
                process.as_raw_fd(),
                signal,
                std::ptr::null::<libc::siginfo_t>(),
                0,
            ),
            None => libc::kill(id, signal).into(),
        }
    };
    if result == 0 {
        Ok(())
    } else {
        Err(explain(&Error::last_os_error()))
    }
}

/// Fails unless the PID still belongs to the process that started at `started`.
#[cfg(target_os = "linux")]
fn running(pid: u32, started: u64) -> Result<crate::procfs::Stat, String> {
    let mut buffer = [0; 4096];
    let stat = crate::procfs::stat(pid, &mut buffer).ok_or(ENDED)?;
    // The program that read the start time can have rounded it the other way.
    if (crate::procfs::boot_time() + stat.started).abs_diff(started) > 1 {
        return Err(ENDED.into());
    }
    Ok(stat)
}

/// Fails unless the PID still belongs to the process that started at `started`.
#[cfg(target_os = "macos")]
fn running(pid: u32, started: u64) -> Result<(), String> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

    let mut system = System::new().map_err(|error| error.to_string())?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[Pid::from_u32(pid)]),
        true,
        ProcessRefreshKind::nothing(),
    );
    system
        .process(Pid::from_u32(pid))
        .filter(|process| process.start_time() == started)
        .ok_or(ENDED)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn deliver(pid: u32, started: u64, signal: libc::c_int) -> Result<(), String> {
    let id = libc::pid_t::try_from(pid).map_err(|_| ENDED)?;
    // macOS has no way to hold on to a process, so a PID that is used again right now is missed.
    running(pid, started)?;
    // SAFETY: takes no pointers.
    if unsafe { libc::kill(id, signal) } == 0 {
        Ok(())
    } else {
        Err(explain(&std::io::Error::last_os_error()))
    }
}

#[cfg(unix)]
fn explain(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        Some(libc::ESRCH) => ENDED.into(),
        Some(libc::EPERM) => NOT_PERMITTED.into(),
        _ => format!("The process could not be ended: {error}"),
    }
}

#[cfg(target_os = "linux")]
fn restart(name: &str) -> Result<(), String> {
    // Without a shell, and with a checked name after `--`.
    let output = std::process::Command::new("systemctl")
        // Asking for a password would draw over the terminal.
        .args(["restart", "--no-ask-password", "--", name])
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|_| "This system does not use systemd.")?;
    if output.status.success() {
        return Ok(());
    }
    Err(explain_systemctl(
        name,
        &String::from_utf8_lossy(&output.stderr),
    ))
}

#[cfg(target_os = "linux")]
fn explain_systemctl(name: &str, error: &str) -> String {
    let says = |text| error.contains(text);
    if says("authentication required") || says("Access denied") || says("Permission denied") {
        format!(
            "You do not have permission to restart {name}. Run `sudo systemctl restart {name}`."
        )
    } else if says("not found") {
        format!("There is no service {name}.")
    } else if says("masked") {
        format!("{name} is masked, so it cannot be started.")
    } else if says("not been booted with systemd") {
        "This system does not use systemd.".into()
    } else {
        // Such as "Job for nginx.service failed because the control process exited with ...".
        let reason = error.lines().next().unwrap_or("systemctl gave no reason");
        format!("{name} did not restart: {reason}")
    }
}

#[cfg(target_os = "macos")]
fn restart(_: &str) -> Result<(), String> {
    Err("Restarting services does not work on macOS yet.".into())
}

/// The process that started at `started`, unless its PID belongs to another one by now.
#[cfg(windows)]
fn opened(
    pid: u32,
    started: u64,
    rights: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS,
    explain: impl Fn(windows::core::Error) -> String,
) -> Result<windows::core::Owned<windows::Win32::Foundation::HANDLE>, String> {
    use windows::Win32::Foundation::{ERROR_INVALID_PARAMETER, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::core::{Error, Owned};

    /// Seconds from 1601, where Windows starts to count, to 1970.
    const UNIX_EPOCH: u64 = 11_644_473_600;

    let explain = |error: Error| {
        if error.code() == ERROR_INVALID_PARAMETER.to_hresult() {
            ENDED.to_owned()
        } else {
            explain(error)
        }
    };
    let rights = PROCESS_QUERY_LIMITED_INFORMATION | rights;
    // Windows does not use a PID again as long as someone has a handle of its process.
    // SAFETY: takes no pointers, and nothing else owns the new handle.
    let process = unsafe { OpenProcess(rights, false, pid).map(|handle| Owned::new(handle)) }
        .map_err(explain)?;

    let mut created = FILETIME::default();
    let (mut exited, mut kernel, mut user) = Default::default();
    // SAFETY: the handle is open and all pointers are valid for the whole call.
    unsafe {
        GetProcessTimes(*process, &mut created, &mut exited, &mut kernel, &mut user)
            .map_err(explain)?;
    }
    let created = u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime);
    if (created / 10_000_000).checked_sub(UNIX_EPOCH) != Some(started) {
        return Err(ENDED.into());
    }
    Ok(process)
}

#[cfg(windows)]
fn end(pid: u32, started: u64, force: bool) -> Result<(), String> {
    use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows::Win32::System::Threading::{
        IsProcessCritical, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
    };
    use windows::core::{BOOL, Error};

    let explain = |error: Error| {
        if error.code() == ERROR_ACCESS_DENIED.to_hresult() {
            NOT_PERMITTED.to_owned()
        } else {
            format!("The process could not be ended: {}", error.message())
        }
    };
    let rights = if force {
        PROCESS_TERMINATE
    } else {
        PROCESS_QUERY_LIMITED_INFORMATION
    };
    let process = opened(pid, started, rights, explain)?;
    let mut critical = BOOL(0);
    // SAFETY: the handle is open and the pointer is valid for the whole call.
    unsafe { IsProcessCritical(*process, &mut critical) }.map_err(explain)?;
    if critical.as_bool() {
        return Err("Windows cannot run without this process.".into());
    }
    if force {
        // SAFETY: the handle is open.
        unsafe { TerminateProcess(*process, 1) }.map_err(explain)
    } else if close_windows(pid) {
        Ok(())
    } else {
        Err("This program has no window that could be asked to close. End it by force.".into())
    }
}

/// What a click on the X does. False when there is no window that this user may close.
#[cfg(windows)]
fn close_windows(pid: u32) -> bool {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
    };
    use windows::core::BOOL;

    struct Search {
        pid: u32,
        closed: bool,
    }

    unsafe extern "system" fn visit(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `close_windows` passes this pointer, and waits until the last visit is over.
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let mut owner = 0;
        // SAFETY: the pointer is valid, and a window that is gone by now only gives an error.
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut owner));
            if owner == search.pid && IsWindowVisible(window).as_bool() {
                search.closed |= PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok();
            }
        }
        BOOL(1)
    }

    let mut search = Search { pid, closed: false };
    // SAFETY: `visit` only runs during this call, and gets the pointer that it expects.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut search as isize)) };
    search.closed
}

#[cfg(windows)]
fn restart(name: &str) -> Result<(), String> {
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_DEPENDENT_SERVICES_RUNNING, ERROR_SERVICE_DISABLED,
        ERROR_SERVICE_DOES_NOT_EXIST, ERROR_SERVICE_NOT_ACTIVE,
    };
    use windows::Win32::System::Services::{
        ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT,
        SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS,
        SERVICE_STATUS_CURRENT_STATE, SERVICE_STOP, SERVICE_STOPPED, StartServiceW,
    };
    use windows::core::{Error, HSTRING, PCWSTR};

    use crate::services::Handle;

    let explain = |error: Error| {
        let is =
            |other: windows::Win32::Foundation::WIN32_ERROR| error.code() == other.to_hresult();
        if is(ERROR_ACCESS_DENIED) {
            format!(
                "You do not have permission to restart {name}. Start Pocketop as administrator."
            )
        } else if is(ERROR_SERVICE_DOES_NOT_EXIST) {
            format!("There is no service {name}.")
        } else if is(ERROR_SERVICE_DISABLED) {
            format!("{name} is disabled, so it cannot be started.")
        } else if is(ERROR_DEPENDENT_SERVICES_RUNNING) {
            format!("{name} cannot stop, because other running services need it.")
        } else {
            format!("{name} did not restart: {}", error.message())
        }
    };
    let rights = SERVICE_STOP | SERVICE_START | SERVICE_QUERY_STATUS;
    // SAFETY: the texts live during the calls, and nothing else owns the new handles.
    let service = unsafe {
        let manager = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)
            .map(Handle)
            .map_err(explain)?;
        OpenServiceW(manager.0, &HSTRING::from(name), rights)
            .map(Handle)
            .map_err(explain)?
    };
    let wait_for = |wanted: SERVICE_STATUS_CURRENT_STATE| {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let mut status = SERVICE_STATUS::default();
            // SAFETY: the handle is open, and the pointer is valid for the whole call.
            unsafe { QueryServiceStatus(service.0, &mut status) }.map_err(explain)?;
            if status.dwCurrentState == wanted {
                return Ok(());
            }
            if wanted == SERVICE_RUNNING && status.dwCurrentState == SERVICE_STOPPED {
                return Err(format!("{name} stopped again right after it was started."));
            }
            if Instant::now() > deadline {
                return Err(format!("{name} did not answer within 30 seconds."));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let mut status = SERVICE_STATUS::default();
    // SAFETY: the handle is open, and the pointer is valid for the whole call.
    match unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) } {
        Ok(()) => {}
        Err(error) if error.code() == ERROR_SERVICE_NOT_ACTIVE.to_hresult() => {}
        Err(error) => return Err(explain(error)),
    }
    wait_for(SERVICE_STOPPED)?;
    // SAFETY: the handle is open.
    unsafe { StartServiceW(service.0, None) }.map_err(explain)?;
    wait_for(SERVICE_RUNNING)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_what_must_not_end() {
        for pid in [0, 1, std::process::id()] {
            assert!(end_process(pid, 0, true).is_err(), "{pid}");
        }
        // Not a PID, and negative for the kernel, where it would mean a group of processes.
        assert_eq!(end_process(u32::MAX, 0, true), Err(ENDED.into()));
    }

    #[test]
    fn windows_has_five_steps_of_priority() {
        let walk = [(0, -1, -10), (-10, -1, -20), (-20, -1, -20), (10, 1, 19)];
        for (from, by, to) in walk {
            assert_eq!(step_from(from, by), to);
        }
        assert_eq!(STEPS[step(-4)].1, "Normal");
        assert_eq!(STEPS[step(15)].1, "Low");
    }

    #[cfg(windows)]
    #[test]
    fn changes_the_priority_of_a_process() {
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let started = {
            use sysinfo::{Pid, ProcessesToUpdate, System};
            let mut system = System::new().unwrap();
            system.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
            system.process(Pid::from_u32(pid)).unwrap().start_time()
        };
        // It begins with that of the tests, which can already be a lower one.
        let set = |nice| (set_priority(pid, started, nice), priority(pid));
        let (lowest, higher) = (set(19), set(10));
        let other = set_priority(pid, started - 100, 0);
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(lowest, (Ok(()), Some(19)));
        assert_eq!(higher, (Ok(()), Some(10)));
        assert_eq!(other, Err(ENDED.into()));
    }

    #[test]
    fn service_names_cannot_be_options_or_patterns() {
        let long = format!("{}.service", "a".repeat(260));
        for name in ["", "a/b", "a\nb", "\0", long.as_str()] {
            assert!(!is_service_name(name), "{name:?}");
            assert!(restart_service(name).is_err());
        }
        if cfg!(target_os = "linux") {
            for name in [
                "nginx.service",
                "getty@tty1.service",
                r"a\x2db.service",
                "dbus-:1.2-org.a@0.service",
            ] {
                assert!(is_service_name(name), "{name:?}");
            }
            for name in [
                "nginx",
                ".service",
                "--now.service",
                "-H.service",
                "*.service",
                "a b.service",
                "a;b.service",
                "é.service",
                "reboot.target",
                "nginx.service --now",
            ] {
                assert!(!is_service_name(name), "{name:?}");
            }
        } else {
            assert!(is_service_name("Print Spooler"));
            assert!(is_service_name("MSSQL$EXPRESS"));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn explains_why_a_service_did_not_restart() {
        let explain = |error| explain_systemctl("a.service", error);
        for (error, answer) in [
            (
                "Failed to restart a.service: Interactive authentication required.\n",
                "You do not have permission",
            ),
            (
                "Failed to restart a.service: Unit a.service not found.\n",
                "There is no service",
            ),
            (
                "Failed to restart a.service: Unit a.service is masked.",
                "a.service is masked",
            ),
            ("", "a.service did not restart"),
        ] {
            assert!(explain(error).starts_with(answer), "{error}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ends_the_right_process_only() {
        use std::os::unix::process::ExitStatusExt;

        for (force, signal) in [(false, libc::SIGTERM), (true, libc::SIGKILL)] {
            let mut child = std::process::Command::new("sleep")
                .arg("60")
                .spawn()
                .unwrap();
            let mut buffer = [0; 4096];
            let stat = crate::procfs::stat(child.id(), &mut buffer).unwrap();
            let started = crate::procfs::boot_time() + stat.started;

            // Another process had this PID before.
            assert_eq!(
                end_process(child.id(), started - 100, force),
                Err(ENDED.into())
            );
            assert!(child.try_wait().unwrap().is_none());

            end_process(child.id(), started, force).unwrap();
            assert_eq!(child.wait().unwrap().signal(), Some(signal));
            assert_eq!(end_process(child.id(), started, force), Err(ENDED.into()));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sends_a_chosen_signal_to_the_right_process_only() {
        use std::os::unix::process::ExitStatusExt;

        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let id = child.id();
        let mut buffer = [0; 4096];
        let stat = crate::procfs::stat(id, &mut buffer).unwrap();
        let started = crate::procfs::boot_time() + stat.started;
        // The letter after the name. T means stopped.
        let is_stopped = |wanted: bool| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                let stat = std::fs::read_to_string(format!("/proc/{id}/stat")).unwrap();
                if stat.contains(") T ") == wanted {
                    break;
                }
                assert!(std::time::Instant::now() < deadline, "{stat}");
                std::thread::yield_now();
            }
        };

        assert_eq!(
            send_signal(id, started - 100, Signal::Stop),
            Err(ENDED.into())
        );
        is_stopped(false);
        send_signal(id, started, Signal::Stop).unwrap();
        is_stopped(true);
        send_signal(id, started, Signal::Cont).unwrap();
        is_stopped(false);
        send_signal(id, started, Signal::Usr1).unwrap();
        assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGUSR1));
        assert!(send_signal(1, 0, Signal::Usr1).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn changes_the_priority_of_the_right_process_only() {
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let id = child.id();
        let mut buffer = [0; 4096];
        let stat = crate::procfs::stat(id, &mut buffer).unwrap();
        let started = crate::procfs::boot_time() + stat.started;
        let before = priority(id).unwrap();

        assert_eq!(set_priority(id, started - 100, 19), Err(ENDED.into()));
        assert_eq!(priority(id), Some(before));
        set_priority(id, started, 19).unwrap();
        assert_eq!(priority(id), Some(19));
        // Going back takes rights that the one who runs the tests may or may not have.
        match set_priority(id, started, before) {
            Ok(()) => assert_eq!(priority(id), Some(before)),
            Err(error) => assert!(error.starts_with("You do not have permission"), "{error}"),
        }

        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(set_priority(id, started, 19), Err(ENDED.into()));
        assert_eq!(set_priority(0, started, 19), Err(ENDED.into()));
    }
}
