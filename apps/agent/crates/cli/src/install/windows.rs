//! Windows services.
//!
//! The agent runs as the virtual account `NT SERVICE\pocketop`, which exists only for this
//! service, has no password and cannot log on. It gets four rights on top:
//!
//! - Membership in Performance Log Users, which Windows requires for event tracing and for the
//!   performance counters of the GPU.
//! - Turning on the events that count traffic per process. Windows has a separate access list for
//!   them, which leaves out that group.
//! - `SeDebugPrivilege`. Without it, Windows does not tell the command line, the disk use or the
//!   start time of processes that belong to other accounts. There is no weaker right for that.
//! - Writing in its own state directory, and reading in the config directory.
//!
//! The list of services needs nothing: every service account may read it.
//!
//! `SeDebugPrivilege` is powerful: malicious code inside the agent could take over other
//! processes with it. The account is still better than LocalSystem. A mistake in the agent
//! cannot overwrite files, services or the registry, and the privileges that services usually
//! have, such as acting as other users, are taken away.

use std::ffi::{OsString, c_void};
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_MEMBER_IN_ALIAS,
    ERROR_MEMBER_NOT_IN_ALIAS, ERROR_NO_SUCH_MEMBER, ERROR_SERVICE_DOES_NOT_EXIST,
    ERROR_SERVICE_NOT_ACTIVE, HLOCAL, LPARAM, LocalFree, NTSTATUS, WIN32_ERROR, WPARAM,
};
use windows::Win32::NetworkManagement::NetManagement::{
    LOCALGROUP_MEMBERS_INFO_0, NetLocalGroupAddMembers, NetLocalGroupDelMembers,
};
use windows::Win32::Security::Authentication::Identity::{
    LSA_HANDLE, LSA_OBJECT_ATTRIBUTES, LSA_UNICODE_STRING, LsaAddAccountRights, LsaClose,
    LsaNtStatusToWinError, LsaOpenPolicy, LsaRemoveAccountRights, POLICY_CREATE_ACCOUNT,
    POLICY_LOOKUP_NAMES,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    ConvertStringSidToSidW, GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, GetAce, GetSecurityDescriptorDacl, LookupAccountSidW,
    OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_DEBUG_NAME, SECURITY_ATTRIBUTES,
    SID_NAME_USE,
};
use windows::Win32::Storage::FileSystem::{
    CreateDirectoryW, FILE_ATTRIBUTE_REPARSE_POINT, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Diagnostics::Etw::{
    EventAccessControl, EventAccessQuery, EventSecurityAddDACL, EventSecuritySetDACL,
    TRACELOG_GUID_ENABLE,
};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{
    DeleteProfileW, FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_System, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows::core::{BOOL, GUID, HSTRING, PCWSTR, PWSTR, w};
use windows_service::service::{
    Service, ServiceAccess, ServiceAction, ServiceActionType, ServiceErrorControl,
    ServiceFailureActions, ServiceFailureResetPeriod, ServiceInfo, ServiceStartType, ServiceState,
    ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

use super::{Docker, advice, confirm_purge, search_path, shortcut};
use crate::{Result, client, update};

pub const AGENT: &str = "pocketop";
pub const HELPER: &str = "pocketop-helper";
/// The scheduled task of `pocketop update --automatic on`.
const UPDATES: &str = "Pocketop update";

/// `NT SERVICE\pocketop`. Windows derives it from the name of the service, so it is the same
/// everywhere: `sc showsid pocketop` prints it.
const AGENT_SID: &str = "S-1-5-80-2683255370-1989808290-2654734664-2334716359-3184620356";
const AGENT_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\pocketop";
const PERFORMANCE_LOG_USERS: &str = "S-1-5-32-559";
const SYSTEM: &str = "S-1-5-18";
const ADMINISTRATORS: &str = "S-1-5-32-544";

/// The system and administrators can do everything here. Nobody else has access by default,
/// because the config can hold passwords and the history shows what everyone does.
const ONLY_ADMINISTRATORS: &str = "O:BAG:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";
/// File rights in the form that access lists use.
const READ: &str = "0x1200a9";
const MODIFY: &str = "0x1301bf";

/// What Windows moves or deletes at the next restart.
const PENDING: &str = "PendingFileRenameOperations";

struct Places {
    program_dir: PathBuf,
    program: PathBuf,
    config_dir: PathBuf,
    state_dir: PathBuf,
    system: PathBuf,
}

impl Places {
    /// Asks Windows instead of the environment, which users can change for themselves.
    fn find() -> Result<Self> {
        let program_dir = known_folder(&FOLDERID_ProgramFiles)?.join("pocketop");
        let config_dir = known_folder(&FOLDERID_ProgramData)?.join("pocketop");
        Ok(Self {
            program: program_dir.join("pocketop.exe"),
            program_dir,
            state_dir: config_dir.join("state"),
            config_dir,
            system: known_folder(&FOLDERID_System)?,
        })
    }

    /// Whether this program is the installed one.
    fn is_running(&self) -> io::Result<bool> {
        let running = fs::canonicalize(std::env::current_exe()?)?;
        Ok(fs::canonicalize(&self.program).is_ok_and(|program| program == running))
    }

    /// Whether the next restart deletes the program. Up to 0.1.0, `uninstall` asked for that by the
    /// name that a new installation has as well.
    fn is_to_be_deleted(&self) -> bool {
        let key = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager";
        // Fails when there is no such value, as on most systems.
        self.run("reg.exe", &["query", key, "/v", PENDING])
            .is_ok_and(|list| is_listed(&list, &self.program))
    }

    /// Runs a program of the system, and returns what it prints.
    fn run(&self, program: &str, arguments: &[&str]) -> Result<String> {
        let output = Command::new(self.system.join(program))
            .args(arguments)
            .output()
            .map_err(|error| format!("{program}: {error}"))?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if output.status.success() {
            Ok(text)
        } else {
            let error = String::from_utf8_lossy(&output.stderr);
            Err(format!("{program}: {text} {}", error.trim()).into())
        }
    }
}

pub fn install(helper: bool, owner: Option<&str>) -> Result {
    if owner.is_some() {
        return Err(
            "--owner is not used on Windows: whoever runs `install` can use the agent".into(),
        );
    }
    let manager = manager(if helper {
        "install --helper"
    } else {
        "install"
    })?;
    let places = Places::find()?;
    if places.is_to_be_deleted() {
        return Err(format!(
            "restart Windows first: it still has to finish removing an older Pocketop, and would \
             delete {} with it",
            places.program.display()
        )
        .into());
    }
    // Whoever upgrades must not take the access away from the owner.
    let owner = match current_owner(&places) {
        Some(owner) => owner,
        None => invoking_user(&places)?,
    };
    // Without --helper, an upgrade keeps the helper that is there.
    let helper = helper || has_helper();

    // First, so that a full disk stops nothing.
    println!("copy this program to {}", places.program.display());
    copy_program(&places)?;
    for name in [HELPER, AGENT] {
        stop_service(&manager, name)?;
    }
    // Now nothing holds on to the program from before, except an interface that is open.
    update::remove_old(&places.program);
    set_up(&manager, &places, &owner, helper).inspect_err(|_| {
        // Better the agent as it was than none.
        if installed() {
            let _ = start_service(&manager, AGENT);
        }
    })?;
    client::run(client::wait_for_agent())?;
    println!(
        "\nThe agent is running. Your user and administrators can use it.\n\
         Open a new terminal and run `pocketop` for the interface.\n\
         It first asks what you want to set up."
    );
    // `uninstall` removes it with the folder.
    shortcut::add(&places.program_dir.join("pkt.exe"), &places.program);
    Ok(())
}

fn set_up(manager: &ServiceManager, places: &Places, owner: &str, helper: bool) -> Result {
    println!("create {}, if it is missing", places.config_dir.display());
    let read = format!("{ONLY_ADMINISTRATORS}(A;OICI;{READ};;;{AGENT_SID})");
    create_directory(&places.config_dir, &read)?;
    let modify = format!("{ONLY_ADMINISTRATORS}(A;OICI;{MODIFY};;;{AGENT_SID})");
    create_directory(&places.state_dir, &modify)?;
    create_config(&places.config_dir)?;

    println!("create the service {AGENT}");
    create_service(
        manager,
        places,
        AGENT,
        "Pocketop agent",
        "Records what this machine does, sends alerts and serves the Pocketop interface.",
        r"NT SERVICE\pocketop",
    )?;
    // Lets this user open the pipe of the agent.
    let environment = format!("POCKETOP_PIPE_SID={owner}");
    #[rustfmt::skip]
    places.run("reg.exe", &[
        "add", AGENT_KEY, "/v", "Environment", "/t", "REG_MULTI_SZ", "/d", &environment, "/f",
    ])?;
    let agent = Sid::parse(AGENT_SID)?;
    join_performance_log_users(&agent)?;
    // First, so that an upgrade does not add a second entry.
    forbid_network_events(AGENT_SID)?;
    allow_network_events(AGENT_SID)?;
    grant_debug_privilege(&agent)?;
    start_service(manager, AGENT)?;

    println!("add {} to the search path", places.program_dir.display());
    change_search_path(search_path::with, places)?;

    if helper {
        println!("create the service {HELPER}");
        // It ends any process and restarts any service, which takes LocalSystem. It only
        // listens to the account of the agent.
        create_service(
            manager,
            places,
            HELPER,
            "Pocketop helper",
            "Ends processes and restarts services for devices that are permitted to.",
            "LocalSystem",
        )?;
        start_service(manager, HELPER)?;
    }
    Ok(())
}

pub fn uninstall(purge: bool) -> Result {
    let manager = manager(if purge {
        "uninstall --purge"
    } else {
        "uninstall"
    })?;
    let places = Places::find()?;
    if purge {
        confirm_purge(&[&places.config_dir.display().to_string()])?;
    }
    remove_updates(&places)?;
    // Of this account only. It runs the program too, which could then not be removed.
    if let Err(error) = pocketop_web::turn_off(true) {
        println!("Could not turn off the page that starts with your login: {error}");
    }
    for name in [HELPER, AGENT] {
        stop_service(&manager, name)?;
    }
    // First, because Windows knows the account only as long as the service exists.
    let agent = Sid::parse(AGENT_SID)?;
    leave_performance_log_users(&agent)?;
    forbid_network_events(AGENT_SID)?;
    revoke_rights(&agent)?;
    let profile = delete_profile();
    for name in [HELPER, AGENT] {
        if let Some(service) = open(&manager, name, ServiceAccess::DELETE)? {
            println!("remove the service {name}");
            service.delete()?;
        }
    }

    println!("remove {}", places.program_dir.display());
    change_search_path(search_path::without, &places)?;
    // Windows does not delete a program that runs, such as this one or an open interface.
    if places.is_running()? || !patiently(|| remove(&places.program_dir)) {
        remove_with_restart(&places.program_dir)?;
        println!("It is in use, so it goes away when Windows restarts.");
    }
    // Windows holds the profile of an account from its first use until the next restart.
    if profile.is_err() {
        println!(
            "\nWindows keeps an empty profile of the account {AGENT} until it restarts. To delete it \
             after that, run this in PowerShell as administrator:\n  Get-CimInstance \
             Win32_UserProfile -Filter \"SID='{AGENT_SID}'\" | Remove-CimInstance"
        );
    }
    if purge {
        println!("remove {}", places.config_dir.display());
        remove(&places.config_dir)?;
    } else {
        println!(
            "\nConfig and history stay. To delete them too, remove {} as administrator.",
            places.config_dir.display()
        );
    }
    Ok(())
}

pub fn start() -> Result {
    let manager = manager("start")?;
    if !installed() {
        return Err(format!("the agent is not installed. {}", advice("install")).into());
    }
    start_service(&manager, AGENT)
}

pub fn stop() -> Result {
    let manager = manager("stop")?;
    stop_service(&manager, AGENT)
}

pub fn installed() -> bool {
    exists(AGENT)
}

/// Whether this program is the one that `install` put there, with the agent.
pub fn is_installed_one() -> Result<bool> {
    Ok(installed() && Places::find()?.is_running()?)
}

/// The program that the agent runs.
pub fn program_of_agent() -> Result<String> {
    Ok(Places::find()?.program.display().to_string())
}

/// Whether somebody stopped the agent.
pub fn is_switched_off() -> bool {
    ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .ok()
        .and_then(|manager| open(&manager, AGENT, ServiceAccess::QUERY_STATUS).ok()?)
        .and_then(|service| service.query_status().ok())
        .is_some_and(|status| status.current_state == ServiceState::Stopped)
}

pub fn package_manager(_: &Path) -> Option<&'static str> {
    None
}

pub fn set_automatic_updates(on: bool) -> Result {
    manager(if on {
        "update --automatic on"
    } else {
        "update --automatic off"
    })?;
    let places = Places::find()?;
    if !on {
        return remove_updates(&places);
    }
    println!("create the scheduled task {UPDATES}");
    let program = places.program.display().to_string();
    let task = include_str!("update-task.xml").replace("{program}", &program);
    // The only encoding that schtasks.exe reads for sure.
    let bytes: Vec<u8> = format!("\u{feff}{task}")
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let file = places.program_dir.join("update-task.xml");
    fs::write(&file, bytes)?;
    let path = file.display().to_string();
    let created = places.run(
        "schtasks.exe",
        &["/Create", "/TN", UPDATES, "/XML", &path, "/F"],
    );
    let _ = remove(&file);
    created.map(drop)
}

fn remove_updates(places: &Places) -> Result {
    if places
        .run("schtasks.exe", &["/Query", "/TN", UPDATES])
        .is_ok()
    {
        println!("remove the scheduled task {UPDATES}");
        places.run("schtasks.exe", &["/Delete", "/TN", UPDATES, "/F"])?;
    }
    Ok(())
}

/// Only administrators and the group `docker-users` can use the pipe of Docker, and the account of a
/// service is in neither.
pub fn docker() -> Docker {
    Docker::Absent
}

pub fn allow_docker() -> Result {
    Ok(())
}

pub fn has_helper() -> bool {
    exists(HELPER)
}

pub fn log() -> &'static str {
    r"C:\ProgramData\pocketop\state\agent.log, as administrator"
}

/// `command` is what the user typed, for the advice when it takes an administrator.
fn manager(command: &str) -> Result<ServiceManager> {
    // Asking for the second right is the check: Windows gives it to administrators only.
    let access = ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE;
    ServiceManager::local_computer(None::<&str>, access).map_err(|error| {
        if has_code(&error, ERROR_ACCESS_DENIED) {
            format!("this needs administrator rights. {}", advice(command)).into()
        } else {
            error.into()
        }
    })
}

fn has_code(error: &windows_service::Error, code: WIN32_ERROR) -> bool {
    matches!(error, windows_service::Error::Winapi(error)
        if error.raw_os_error() == Some(code.0 as i32))
}

fn exists(name: &str) -> bool {
    ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
        .ok()
        .and_then(|manager| open(&manager, name, ServiceAccess::QUERY_STATUS).ok()?)
        .is_some()
}

fn open(manager: &ServiceManager, name: &str, access: ServiceAccess) -> Result<Option<Service>> {
    match manager.open_service(name, access) {
        Ok(service) => Ok(Some(service)),
        Err(error) if has_code(&error, ERROR_SERVICE_DOES_NOT_EXIST) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn start_service(manager: &ServiceManager, name: &str) -> Result {
    println!("start the service {name}");
    let access = ServiceAccess::START | ServiceAccess::QUERY_STATUS;
    let service = manager.open_service(name, access)?;
    if service.query_status()?.current_state == ServiceState::Stopped {
        service.start::<&str>(&[])?;
    }
    wait_for(&service, name, ServiceState::Running)
}

/// Does nothing when there is no such service.
fn stop_service(manager: &ServiceManager, name: &str) -> Result {
    let access = ServiceAccess::STOP | ServiceAccess::QUERY_STATUS;
    let Some(service) = open(manager, name, access)? else {
        return Ok(());
    };
    println!("stop the service {name}");
    match service.stop() {
        Err(error) if !has_code(&error, ERROR_SERVICE_NOT_ACTIVE) => return Err(error.into()),
        _ => {}
    }
    wait_for(&service, name, ServiceState::Stopped)
}

fn wait_for(service: &Service, name: &str, state: ServiceState) -> Result {
    let start = Instant::now();
    loop {
        let status = service.query_status()?;
        if status.current_state == state {
            return Ok(());
        }
        let has_failed = status.current_state == ServiceState::Stopped;
        // The first start also makes a profile for the account, which takes a while.
        if has_failed || start.elapsed() > Duration::from_secs(60) {
            return Err(format!(
                "the service {name} should be {state:?}, but is {:?} ({:?}). Its log: {}",
                status.current_state,
                status.exit_code,
                log()
            )
            .into());
        }
        sleep(Duration::from_millis(100));
    }
}

/// Windows needs a moment after the end of a program to let go of its files.
fn patiently<E>(mut attempt: impl FnMut() -> std::result::Result<(), E>) -> bool {
    let start = Instant::now();
    loop {
        match attempt() {
            Ok(()) => return true,
            Err(_) if start.elapsed() > Duration::from_secs(10) => return false,
            Err(_) => sleep(Duration::from_millis(200)),
        }
    }
}

/// Creates the service, or brings an existing one up to date.
fn create_service(
    manager: &ServiceManager,
    places: &Places,
    name: &str,
    title: &str,
    description: &str,
    account: &str,
) -> Result {
    let info = ServiceInfo {
        name: name.into(),
        display_name: title.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: places.program.clone(),
        launch_arguments: vec![if name == AGENT { "agent" } else { "helper" }.into()],
        dependencies: Vec::new(),
        account_name: Some(account.into()),
        account_password: None,
    };
    // Windows wants START for a service that restarts after a failure.
    let access = ServiceAccess::CHANGE_CONFIG | ServiceAccess::START;
    let service = match open(manager, name, access)? {
        Some(service) => {
            service.change_config(&info)?;
            service
        }
        None => manager.create_service(&info, access)?,
    };
    service.set_description(description)?;
    let restart = |seconds| ServiceAction {
        action_type: ServiceActionType::Restart,
        delay: Duration::from_secs(seconds),
    };
    // The last one repeats.
    service.update_failure_actions(ServiceFailureActions {
        reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(3600)),
        reboot_msg: None,
        command: None,
        actions: Some(vec![restart(5), restart(30), restart(300)]),
    })?;
    service.set_failure_actions_on_non_crash_failures(true)?;
    // Everything that is not in this list is taken away from the process.
    let privileges = "SeChangeNotifyPrivilege/SeDebugPrivilege";
    places.run("sc.exe", &["privs", name, privileges]).map(drop)
}

/// Changes the search path of the whole system. Programs that start later see it.
fn change_search_path(change: fn(&[u16], &str) -> Option<Vec<u16>>, places: &Places) -> Result {
    const KEY: PCWSTR = w!(r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment");
    const NAME: PCWSTR = w!("Path");
    // Without RRF_NOEXPAND, entries such as %SystemRoot% would be replaced for good.
    let flags = RRF_NOEXPAND | RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
    let mut kind = REG_VALUE_TYPE::default();
    let mut bytes = 0;
    // SAFETY: asks only for the size.
    let size = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            KEY,
            NAME,
            flags,
            None,
            None,
            Some(&mut bytes),
        )
    };
    size.ok()?;
    let mut path = vec![0u16; (bytes as usize).div_ceil(2)];
    // SAFETY: the buffer has as many bytes as `bytes` says.
    let read = unsafe {
        let buffer = path.as_mut_ptr().cast();
        let (kind, bytes) = (Some(&raw mut kind), Some(&raw mut bytes));
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            KEY,
            NAME,
            flags,
            kind,
            Some(buffer),
            bytes,
        )
    };
    read.ok()?;
    path.truncate(bytes as usize / 2);
    while path.last() == Some(&0) {
        path.pop();
    }

    let directory = places.program_dir.to_string_lossy();
    // Every system has a search path. An empty one means that something is wrong.
    let Some(mut path) = change(&path, &directory).filter(|_| !path.is_empty()) else {
        return Ok(());
    };
    path.push(0);
    // SAFETY: the data is as long as said, and ends with a zero.
    let written = unsafe {
        let size = (path.len() * 2) as u32;
        RegSetKeyValueW(
            HKEY_LOCAL_MACHINE,
            KEY,
            NAME,
            kind.0,
            Some(path.as_ptr().cast()),
            size,
        )
    };
    written.ok()?;
    // Tells the desktop, so that new terminals know it without logging in again.
    // SAFETY: the text is constant, and nobody keeps the pointer.
    unsafe {
        let text = LPARAM(w!("Environment").as_ptr() as isize);
        let (all, patience) = (HWND_BROADCAST, SMTO_ABORTIFHUNG);
        SendMessageTimeoutW(all, WM_SETTINGCHANGE, WPARAM(0), text, patience, 1000, None);
    }
    Ok(())
}

/// Who may use the agent now, if it is installed.
fn current_owner(places: &Places) -> Option<String> {
    let text = places
        .run("reg.exe", &["query", AGENT_KEY, "/v", "Environment"])
        .ok()?;
    sid_after(&text, "POCKETOP_PIPE_SID=")
}

fn invoking_user(places: &Places) -> Result<String> {
    let text = places.run("whoami.exe", &["/user", "/fo", "csv", "/nh"])?;
    sid_after(&text, "\",\"").ok_or_else(|| format!("whoami.exe printed {text}").into())
}

fn sid_after(text: &str, before: &str) -> Option<String> {
    let (_, rest) = text.rsplit_once(before)?;
    let end = rest
        .find(|c: char| c != 'S' && c != '-' && !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let sid = &rest[..end];
    sid.starts_with("S-1-").then(|| sid.to_owned())
}

/// Program Files is only writable for administrators, unlike the place where a download or a
/// package manager for users puts the program.
fn copy_program(places: &Places) -> Result {
    if places.is_running()? {
        return Ok(());
    }
    fs::create_dir_all(&places.program_dir)?;
    update::replace(&places.program, &fs::read(std::env::current_exe()?)?)
}

/// Creates a directory that never exists with other rights than these. An existing one is only
/// accepted from administrators: every user may create directories in ProgramData, and could
/// have prepared one with a config of their own.
fn create_directory(path: &Path, rights: &str) -> Result {
    let descriptor = Descriptor::parse(rights)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: the path and the descriptor outlive the call.
    let created = unsafe { CreateDirectoryW(&HSTRING::from(path), Some(&attributes)) };
    let Err(error) = created else {
        return Ok(());
    };
    // Not `io::Error::kind`, which does not know the codes of the `windows` crate.
    if error.code() != ERROR_ALREADY_EXISTS.to_hresult() {
        return Err(format!("cannot create {}: {error}", path.display()).into());
    }
    let found = fs::symlink_metadata(path)?;
    let is_plain = found.is_dir() && found.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0;
    let owner = owner(path)?;
    if is_plain && [SYSTEM, ADMINISTRATORS].contains(&owner.as_str()) {
        Ok(())
    } else {
        Err(format!(
            "{} exists, but an administrator did not create it (it belongs to {owner}). Look at \
             what is in it, remove it, and try again",
            path.display()
        )
        .into())
    }
}

fn owner(path: &Path) -> Result<String> {
    let mut owner = PSID::default();
    let mut descriptor = Descriptor(PSECURITY_DESCRIPTOR::default());
    // SAFETY: the owner points into the descriptor, which lives until the end of the function.
    unsafe {
        GetNamedSecurityInfoW(
            &HSTRING::from(path),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            &mut descriptor.0,
        )
        .ok()?;
        sid_text(owner)
    }
}

/// # Safety
///
/// The SID must be valid.
unsafe fn sid_text(sid: PSID) -> Result<String> {
    let mut text = PWSTR::null();
    // SAFETY: Windows makes the text, and it is freed after the copy.
    unsafe {
        ConvertSidToStringSidW(sid, &mut text)?;
        let copy = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        Ok(copy?)
    }
}

/// Writes the documented defaults. An existing file is left alone.
fn create_config(directory: &Path) -> io::Result<()> {
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join("config.toml"));
    match file {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
        file => file?.write_all(pocketop_config::TEMPLATE.as_bytes()),
    }
}

fn remove(path: &Path) -> io::Result<()> {
    let result = match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match result {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// `list` is what reg.exe prints: `*1\??\C:\a.exe\0*1\??\C:\b.exe`.
fn is_listed(list: &str, program: &Path) -> bool {
    let program = format!(r"\??\{}", program.display()).to_lowercase();
    let list = list.trim_end().to_lowercase();
    list.split(r"\0").any(|entry| entry.ends_with(&program))
}

fn remove_with_restart(directory: &Path) -> Result {
    let mut paths = rename_all(directory)?;
    // It has to be empty when its turn comes.
    paths.push(directory.to_owned());
    for path in paths {
        let name = HSTRING::from(path.as_path());
        // SAFETY: the name outlives the call.
        unsafe { MoveFileExW(&name, PCWSTR::null(), MOVEFILE_DELAY_UNTIL_REBOOT) }
            .map_err(|error| format!("cannot remove {}: {error}", path.display()))?;
    }
    Ok(())
}

/// Gives all files names that no installation uses, or the restart would also delete a Pocketop that
/// is installed until then. A program that runs can be renamed.
fn rename_all(directory: &Path) -> Result<Vec<PathBuf>> {
    let mut renamed = Vec::new();
    for (index, entry) in fs::read_dir(directory)?
        .collect::<io::Result<Vec<_>>>()?
        .iter()
        .enumerate()
    {
        let new = directory.join(format!("removed-{}-{index}.tmp", std::process::id()));
        if !patiently(|| fs::rename(entry.path(), &new)) {
            return Err(format!("cannot rename {}", entry.path().display()).into());
        }
        renamed.push(new);
    }
    Ok(renamed)
}

/// Windows makes one when the service starts for the first time.
fn delete_profile() -> windows::core::Result<()> {
    // SAFETY: the text outlives the call.
    let result = unsafe { DeleteProfileW(&HSTRING::from(AGENT_SID), None, None) };
    match result {
        Err(error) if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
        result => result,
    }
}

/// Where Windows has its own folders, whatever the environment says.
pub fn known_folder(id: &GUID) -> Result<PathBuf> {
    // SAFETY: Windows returns a text that ends with zero, and it is copied before it is freed.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let copy = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(copy.into())
    }
}

struct Sid(PSID);

impl Sid {
    fn parse(text: &str) -> Result<Self> {
        let mut sid = PSID::default();
        // SAFETY: the text outlives the call, which fills in the pointer.
        unsafe { ConvertStringSidToSidW(&HSTRING::from(text), &mut sid)? };
        Ok(Self(sid))
    }
}

impl Drop for Sid {
    fn drop(&mut self) {
        free(self.0.0);
    }
}

struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn parse(text: &str) -> Result<Self> {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the text outlives the call, which fills in the pointer.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(text),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )?;
        }
        Ok(Self(descriptor))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        free(self.0.0);
    }
}

fn free(memory: *mut c_void) {
    // SAFETY: callers pass memory that Windows allocated for them, once.
    unsafe { LocalFree(Some(HLOCAL(memory))) };
}

fn join_performance_log_users(account: &Sid) -> Result {
    let group = performance_log_users()?;
    let member = LOCALGROUP_MEMBERS_INFO_0 {
        lgrmi0_sid: account.0,
    };
    // SAFETY: one member is passed, and it outlives the call.
    let code = unsafe {
        NetLocalGroupAddMembers(PCWSTR::null(), &group, 0, (&raw const member).cast(), 1)
    };
    match WIN32_ERROR(code) {
        ERROR_MEMBER_IN_ALIAS => Ok(()),
        code => Ok(code.ok()?),
    }
}

fn leave_performance_log_users(account: &Sid) -> Result {
    let group = performance_log_users()?;
    let member = LOCALGROUP_MEMBERS_INFO_0 {
        lgrmi0_sid: account.0,
    };
    // SAFETY: one member is passed, and it outlives the call.
    let code = unsafe {
        NetLocalGroupDelMembers(PCWSTR::null(), &group, 0, (&raw const member).cast(), 1)
    };
    match WIN32_ERROR(code) {
        ERROR_MEMBER_NOT_IN_ALIAS | ERROR_NO_SUCH_MEMBER => Ok(()),
        code => Ok(code.ok()?),
    }
}

/// The name of the group, which depends on the language of Windows.
fn performance_log_users() -> Result<HSTRING> {
    let sid = Sid::parse(PERFORMANCE_LOG_USERS)?;
    let (mut name, mut domain) = ([0; 256], [0; 256]);
    let (mut name_length, mut domain_length) = (256, 256);
    let mut kind = SID_NAME_USE::default();
    // SAFETY: the buffers are as long as said.
    unsafe {
        LookupAccountSidW(
            PCWSTR::null(),
            sid.0,
            Some(PWSTR(name.as_mut_ptr())),
            &mut name_length,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut domain_length,
            &mut kind,
        )?;
    }
    Ok(HSTRING::from_wide(&name[..name_length as usize]))
}

/// One line of the access list that says who may turn on the events of the network.
#[derive(Debug, PartialEq)]
struct Entry {
    allows: bool,
    rights: u32,
    account: String,
}

impl Entry {
    /// Writes it behind the others, or in place of them all.
    fn write(&self, replace: bool) -> Result {
        let operation = if replace {
            EventSecuritySetDACL
        } else {
            EventSecurityAddDACL
        };
        let account = Sid::parse(&self.account)?;
        let (operation, provider) = (operation.0 as u32, &pocketop_traffic::PROVIDER);
        // SAFETY: the account outlives the call.
        let code =
            unsafe { EventAccessControl(provider, operation, account.0, self.rights, self.allows) };
        Ok(WIN32_ERROR(code).ok()?)
    }
}

fn allow_network_events(account: &str) -> Result {
    let entry = Entry {
        allows: true,
        rights: TRACELOG_GUID_ENABLE,
        account: account.into(),
    };
    entry.write(false)
}

/// Windows can only add an entry or clear the list, so this writes the entries of others again.
fn forbid_network_events(account: &str) -> Result {
    let mut entries = network_event_entries()?;
    let before = entries.len();
    entries.retain(|entry| entry.account != account);
    if entries.len() < before {
        for (index, entry) in entries.iter().enumerate() {
            entry.write(index == 0)?;
        }
    }
    Ok(())
}

fn network_event_entries() -> Result<Vec<Entry>> {
    // An access list has at most 64 KB. The numbers align it.
    let mut buffer = vec![0_u64; 9 * 1024];
    let mut size = size_of_val(&buffer[..]) as u32;
    let descriptor = PSECURITY_DESCRIPTOR(buffer.as_mut_ptr().cast());
    let (mut exists, mut is_default) = (BOOL(0), BOOL(0));
    let mut list = std::ptr::null_mut();
    let mut entries = Vec::new();
    // SAFETY: the size is the one of the buffer. The list and its entries point into the buffer.
    // Entries that allow and entries that deny look the same.
    unsafe {
        let provider = &pocketop_traffic::PROVIDER;
        WIN32_ERROR(EventAccessQuery(provider, Some(descriptor), &mut size)).ok()?;
        GetSecurityDescriptorDacl(descriptor, &mut exists, &mut list, &mut is_default)?;
        let count = if list.is_null() { 0 } else { (*list).AceCount };
        for index in 0..count {
            let mut entry = std::ptr::null_mut();
            GetAce(list, index.into(), &mut entry)?;
            let entry = entry.cast::<ACCESS_ALLOWED_ACE>();
            entries.push(Entry {
                allows: (*entry).Header.AceType == 0,
                rights: (*entry).Mask,
                account: sid_text(PSID((&raw mut (*entry).SidStart).cast()))?,
            });
        }
    }
    Ok(entries)
}

fn grant_debug_privilege(account: &Sid) -> Result {
    // SAFETY: the name is a constant of Windows.
    let name = unsafe { SE_DEBUG_NAME.as_wide() };
    let privilege = LSA_UNICODE_STRING {
        Length: size_of_val(name) as u16,
        MaximumLength: size_of_val(name) as u16,
        Buffer: PWSTR(name.as_ptr().cast_mut()),
    };
    // SAFETY: Windows only reads the name, and everything outlives the call.
    with_policy(|policy| unsafe { LsaAddAccountRights(policy, account.0, &[privilege]) })
}

fn revoke_rights(account: &Sid) -> Result {
    const NOT_FOUND: NTSTATUS = NTSTATUS(0xC000_0034_u32 as i32);
    with_policy(|policy| {
        // SAFETY: the account outlives the call.
        match unsafe { LsaRemoveAccountRights(policy, account.0, true, None) } {
            // It had none.
            NOT_FOUND => NTSTATUS(0),
            status => status,
        }
    })
}

fn with_policy(change: impl FnOnce(LSA_HANDLE) -> NTSTATUS) -> Result {
    let attributes = LSA_OBJECT_ATTRIBUTES::default();
    let mut policy = LSA_HANDLE::default();
    let access = (POLICY_CREATE_ACCOUNT | POLICY_LOOKUP_NAMES) as u32;
    // SAFETY: the pointers are to local values, and the handle is closed once, after its use.
    let status = unsafe {
        let mut status = LsaOpenPolicy(None, &attributes, access, &mut policy);
        if status.is_ok() {
            status = change(policy);
            let _ = LsaClose(policy);
        }
        LsaNtStatusToWinError(status)
    };
    Ok(WIN32_ERROR(status).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_lists_are_valid() {
        for right in [READ, MODIFY] {
            let text = format!("{ONLY_ADMINISTRATORS}(A;OICI;{right};;;{AGENT_SID})");
            assert!(Descriptor::parse(&text).is_ok(), "{text}");
        }
    }

    #[test]
    fn a_restart_does_not_delete_a_new_installation() {
        let directory =
            std::env::temp_dir().join(format!("pocketop-rename-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let program = directory.join("pocketop.exe");
        fs::write(&program, "").unwrap();
        let renamed = rename_all(&directory).unwrap();
        assert!(!program.exists() && renamed[0].exists());
        remove(&directory).unwrap();
    }

    #[test]
    fn finds_what_a_restart_deletes() {
        let program = Path::new(r"C:\Program Files\pocketop\pocketop.exe");
        let list = |name| {
            format!(r"    {PENDING}    REG_MULTI_SZ    *1\??\C:\a.tmp\0*1\??\C:\{name}\0*1\??\C:\b")
        };
        let last = r"*1\??\C:\a.tmp\0*1\??\C:\Program Files\pocketop\pocketop.exe";
        assert!(is_listed(last, program));
        assert!(is_listed(
            &list(r"Program Files\Pocketop\pocketop.exe"),
            program
        ));
        assert!(!is_listed(
            &list(r"Program Files\pocketop\removed-7-0.tmp"),
            program
        ));
        assert!(!is_listed(
            &list(r"Program Files\pocketop\pocketop.exe.old"),
            program
        ));
    }

    #[test]
    fn the_account_belongs_to_the_service_name() {
        let places = Places::find().unwrap();
        let text = places.run("sc.exe", &["showsid", AGENT]).unwrap();
        assert!(text.contains(AGENT_SID), "{text}");
    }

    #[test]
    fn finds_users_and_groups() {
        let places = Places::find().unwrap();
        let user = invoking_user(&places).unwrap();
        assert!(Sid::parse(&user).is_ok(), "{user}");
        assert!(!performance_log_users().unwrap().is_empty());
        assert_eq!(
            sid_after(
                "  Environment  REG_MULTI_SZ  POCKETOP_PIPE_SID=S-1-5-21-7\r\n",
                "POCKETOP_PIPE_SID="
            )
            .as_deref(),
            Some("S-1-5-21-7")
        );
        assert_eq!(sid_after("ERROR: not found", "POCKETOP_PIPE_SID="), None);
    }

    #[test]
    #[ignore = "needs administrator rights"]
    fn the_access_to_network_events_is_undone() {
        // Not the account of the agent, which may be installed.
        let account = "S-1-5-80-1-2-3-4-5";
        let before = network_event_entries().unwrap();
        assert!(!before.is_empty());

        allow_network_events(account).unwrap();
        let allowed = network_event_entries().unwrap();
        assert_eq!(allowed[..before.len()], before);
        assert_eq!(allowed.last().unwrap().account, account);

        for _ in 0..2 {
            forbid_network_events(account).unwrap();
            assert_eq!(network_event_entries().unwrap(), before);
        }
    }

    /// Runs without administrator rights as well. Then the directory belongs to the user.
    #[test]
    fn a_directory_that_a_user_prepared_is_refused() {
        let directory = std::env::temp_dir().join(format!("pocketop-{}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let owner = owner(&directory).unwrap();
        let result = create_directory(&directory, ONLY_ADMINISTRATORS);
        fs::remove_dir(&directory).unwrap();
        let is_administrator = [SYSTEM, ADMINISTRATORS].contains(&owner.as_str());
        assert_eq!(result.is_ok(), is_administrator, "{owner}: {result:?}");

        if is_administrator {
            // As when installing, and then upgrading.
            for _ in 0..2 {
                create_directory(&directory, ONLY_ADMINISTRATORS).unwrap();
            }
            create_config(&directory).unwrap();
            create_config(&directory).unwrap();
            assert!(patiently(|| remove(&directory)));
        }
    }
}
