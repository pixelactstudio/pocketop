//! Windows services.
//!
//! The agent runs as the virtual account `NT SERVICE\pocketop`, which exists only for this
//! service, has no password and cannot log on. It gets three rights on top:
//!
//! - Membership in Performance Log Users, which Windows requires for the event tracing that
//!   counts traffic per process, and which also covers the performance counters of the GPU.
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
    ERROR_ACCESS_DENIED, ERROR_MEMBER_IN_ALIAS, ERROR_MEMBER_NOT_IN_ALIAS,
    ERROR_SERVICE_DOES_NOT_EXIST, ERROR_SERVICE_NOT_ACTIVE, HLOCAL, LocalFree, NTSTATUS,
    WIN32_ERROR,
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
    LookupAccountSidW, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_DEBUG_NAME,
    SECURITY_ATTRIBUTES, SID_NAME_USE,
};
use windows::Win32::Storage::FileSystem::{
    CreateDirectoryW, FILE_ATTRIBUTE_REPARSE_POINT, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramData, FOLDERID_ProgramFiles, FOLDERID_System, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR};
use windows_service::service::{
    Service, ServiceAccess, ServiceAction, ServiceActionType, ServiceErrorControl,
    ServiceFailureActions, ServiceFailureResetPeriod, ServiceInfo, ServiceStartType, ServiceState,
    ServiceType,
};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

use super::{advice, confirm_purge};
use crate::{Result, client};

pub const AGENT: &str = "pocketop";
pub const HELPER: &str = "pocketop-helper";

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

pub fn install(helper: bool) -> Result {
    let manager = manager(if helper {
        "install --helper"
    } else {
        "install"
    })?;
    let places = Places::find()?;
    // Whoever upgrades must not take the access away from the owner.
    let owner = match current_owner(&places) {
        Some(owner) => owner,
        None => invoking_user(&places)?,
    };
    // Without --helper, an upgrade keeps the helper that is there.
    let helper = helper || has_helper();

    for name in [HELPER, AGENT] {
        stop_service(&manager, name)?;
    }
    println!("copy this program to {}", places.program.display());
    copy_program(&places)?;

    println!("create {}, if it is missing", places.config_dir.display());
    let read = format!("{ONLY_ADMINISTRATORS}(A;OICI;{READ};;;{AGENT_SID})");
    create_directory(&places.config_dir, &read)?;
    let modify = format!("{ONLY_ADMINISTRATORS}(A;OICI;{MODIFY};;;{AGENT_SID})");
    create_directory(&places.state_dir, &modify)?;
    create_config(&places.config_dir)?;

    println!("create the service {AGENT}");
    create_service(
        &manager,
        &places,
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
    grant_debug_privilege(&agent)?;
    start_service(&manager, AGENT)?;

    if helper {
        println!("create the service {HELPER}");
        // It ends any process and restarts any service, which takes LocalSystem. It only
        // listens to the account of the agent.
        create_service(
            &manager,
            &places,
            HELPER,
            "Pocketop helper",
            "Ends processes and restarts services for devices that are permitted to.",
            "LocalSystem",
        )?;
        start_service(&manager, HELPER)?;
    }
    client::run(client::wait_for_agent())?;
    println!(
        "\nThe agent is running. Your user and administrators can use it.\n\
         {} opens the interface.",
        places.program.display()
    );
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
    for name in [HELPER, AGENT] {
        stop_service(&manager, name)?;
        if let Some(service) = open(&manager, name, ServiceAccess::DELETE)? {
            println!("remove the service {name}");
            service.delete()?;
        }
    }
    let agent = Sid::parse(AGENT_SID)?;
    leave_performance_log_users(&agent)?;
    revoke_rights(&agent)?;

    println!("remove {}", places.program_dir.display());
    if let Err(error) = remove(&places.program_dir) {
        // Windows does not delete a program that runs, such as this one.
        for path in [&places.program, &places.program_dir] {
            // SAFETY: the texts outlive the call.
            unsafe {
                MoveFileExW(
                    &HSTRING::from(path.as_path()),
                    PCWSTR::null(),
                    MOVEFILE_DELAY_UNTIL_REBOOT,
                )
            }
            .map_err(|_| format!("cannot remove {}: {error}", places.program_dir.display()))?;
        }
        println!("It is in use, so it goes away when Windows restarts.");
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
    while service.query_status()?.current_state != state {
        if start.elapsed() > Duration::from_secs(30) {
            return Err(format!("the service {name} does not react. See {}", log()).into());
        }
        sleep(Duration::from_millis(100));
    }
    Ok(())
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
    let running = std::env::current_exe()?;
    if fs::canonicalize(&running)? == fs::canonicalize(&places.program).unwrap_or_default() {
        return Ok(());
    }
    let program = fs::read(running)?;
    fs::create_dir_all(&places.program_dir)?;
    let (new, old) = (
        places.program_dir.join("pocketop.new"),
        places.program_dir.join("pocketop.old"),
    );
    fs::write(&new, program)?;
    // A program that runs cannot be replaced, but it can be renamed.
    remove(&old)?;
    if places.program.exists() {
        fs::rename(&places.program, &old)?;
    }
    fs::rename(&new, &places.program)?;
    // Fails while someone still has the old interface open. The next upgrade removes it.
    let _ = remove(&old);
    Ok(())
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
    let Err(error) = created.map_err(io::Error::from) else {
        return Ok(());
    };
    if error.kind() != ErrorKind::AlreadyExists {
        return Err(format!("cannot create {}: {error}", path.display()).into());
    }
    let found = fs::symlink_metadata(path)?;
    let is_plain = found.is_dir() && found.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0;
    if is_plain && [SYSTEM, ADMINISTRATORS].contains(&owner(path)?.as_str()) {
        Ok(())
    } else {
        Err(format!(
            "{} exists, but an administrator did not create it. Look at what is in it, remove \
             it, and try again",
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
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(owner, &mut text)?;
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

fn known_folder(id: &GUID) -> Result<PathBuf> {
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
        ERROR_MEMBER_NOT_IN_ALIAS => Ok(()),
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
    fn the_account_belongs_to_the_service_name() {
        let places = Places::find().unwrap();
        let text = places.run("sc.exe", &["showsid", AGENT]).unwrap();
        assert!(text.contains(AGENT_SID), "{text}");
    }

    #[test]
    fn finds_users_and_groups() {
        let places = Places::find().unwrap();
        assert!(Sid::parse(&invoking_user(&places).unwrap()).is_ok());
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

    /// Runs without administrator rights as well: then the directory belongs to the user.
    #[test]
    fn a_directory_that_a_user_prepared_is_refused() {
        let directory = std::env::temp_dir().join(format!("pocketop-{}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let expected = [SYSTEM, ADMINISTRATORS].contains(&owner(&directory).unwrap().as_str());
        let result = create_directory(&directory, ONLY_ADMINISTRATORS);
        fs::remove_dir(&directory).unwrap();
        assert_eq!(result.is_ok(), expected);
    }
}
