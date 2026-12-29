//! Runs the agent and the helper: in the foreground, or as a Windows service.

use std::future::{Future, pending};
use std::io;

pub fn agent() -> io::Result<()> {
    #[cfg(windows)]
    if windows::dispatch(windows::AGENT)? {
        return Ok(());
    }
    block_on(pocketop_daemon::run(stopped()))
}

pub fn helper() -> io::Result<()> {
    #[cfg(windows)]
    if windows::dispatch(windows::HELPER)? {
        return Ok(());
    }
    block_on(pocketop_remote::helper::run())
}

fn block_on(work: impl Future<Output = io::Result<()>>) -> io::Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(work)
}

/// Done when someone asks the program to stop.
async fn stopped() {
    let ctrl_c = async {
        // Without a handler there is nothing to wait for: the system ends the program itself.
        if tokio::signal::ctrl_c().await.is_err() {
            pending::<()>().await;
        }
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => tokio::select! {
                () = ctrl_c => {}
                _ = terminate.recv() => {}
            },
            Err(_) => ctrl_c.await,
        }
    }
    #[cfg(not(unix))]
    ctrl_c.await;
}

#[cfg(windows)]
mod windows {
    use std::ffi::OsString;
    use std::fs::{self, OpenOptions};
    use std::io;
    use std::os::windows::io::IntoRawHandle;
    use std::time::Duration;

    use tokio::sync::oneshot;
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_FAILED_SERVICE_CONTROLLER_CONNECT, HANDLE,
    };
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_DEBUG_NAME,
        SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
    };
    use windows::Win32::System::Console::{STD_ERROR_HANDLE, SetStdHandle};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_service::service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    };
    use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
    use windows_service::{define_windows_service, service_dispatcher};

    use pocketop_core::log;

    use super::block_on;
    pub use crate::install::{AGENT, HELPER};

    define_windows_service!(agent_entry, agent_main);
    define_windows_service!(helper_entry, helper_main);

    /// Runs the service until it is stopped. False when the system did not start this program as
    /// a service.
    pub fn dispatch(name: &str) -> io::Result<bool> {
        let entry = if name == AGENT {
            agent_entry
        } else {
            helper_entry
        };
        match service_dispatcher::start(name, entry) {
            Ok(()) => Ok(true),
            Err(windows_service::Error::Winapi(error))
                if error.raw_os_error()
                    == Some(ERROR_FAILED_SERVICE_CONTROLLER_CONNECT.0 as i32) =>
            {
                Ok(false)
            }
            Err(error) => Err(io::Error::other(error)),
        }
    }

    fn agent_main(_: Vec<OsString>) {
        log_to_file();
        if let Err(error) = enable_debug_privilege() {
            log(&format!(
                "processes of other users will lack details: {error}"
            ));
        }
        serve(AGENT, |stopped| {
            block_on(pocketop_daemon::run(async {
                let _ = stopped.await;
            }))
        });
    }

    /// Its errors go to the agent that asks. It must not write a log where the agent keeps its
    /// files: a link there would let the agent overwrite any file of the system.
    fn helper_main(_: Vec<OsString>) {
        serve(HELPER, |stopped| {
            block_on(async {
                tokio::select! {
                    result = pocketop_remote::helper::run() => result,
                    _ = stopped => Ok(()),
                }
            })
        });
    }

    fn serve(name: &str, work: impl FnOnce(oneshot::Receiver<()>) -> io::Result<()>) {
        let (stop, stopped) = oneshot::channel();
        let mut stop = Some(stop);
        let handler = move |control| match control {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                // The agent records at its next start how the machine ended.
                if control == ServiceControl::Shutdown {
                    pocketop_daemon::shutting_down();
                }
                if let Some(stop) = stop.take() {
                    let _ = stop.send(());
                }
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        };
        let status = match service_control_handler::register(name, handler) {
            Ok(status) => status,
            Err(error) => return log(&error.to_string()),
        };
        let report = |state, controls, exit_code| {
            let result = status.set_service_status(ServiceStatus {
                service_type: ServiceType::OWN_PROCESS,
                current_state: state,
                controls_accepted: controls,
                exit_code,
                checkpoint: 0,
                wait_hint: Duration::ZERO,
                process_id: None,
            });
            if let Err(error) = result {
                log(&error.to_string());
            }
        };
        report(
            ServiceState::Running,
            ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
            ServiceExitCode::NO_ERROR,
        );
        let exit_code = match work(stopped) {
            Ok(()) => ServiceExitCode::NO_ERROR,
            Err(error) => {
                log(&error.to_string());
                ServiceExitCode::ServiceSpecific(1)
            }
        };
        report(
            ServiceState::Stopped,
            ServiceControlAccept::empty(),
            exit_code,
        );
    }

    /// A service has no terminal, so what it prints would be lost. The file goes on after a restart,
    /// because Windows restarts the agent seconds after a crash, and the reason is in there.
    ///
    /// shortcut: the size only counts when the agent starts. Look at it more often when the agent
    /// begins to write more than a few lines a day.
    fn log_to_file() {
        const MOST: u64 = 1024 * 1024;
        let path = pocketop_config::state_dir().join("agent.log");
        if fs::metadata(&path).is_ok_and(|file| file.len() > MOST) {
            let _ = fs::rename(&path, path.with_extension("log.old"));
        }
        if let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) {
            // SAFETY: the handle is open, and stays open because nobody owns it any more.
            let _ = unsafe { SetStdHandle(STD_ERROR_HANDLE, HANDLE(file.into_raw_handle())) };
        }
    }

    /// The account of the agent has this privilege, but Windows leaves it switched off.
    fn enable_debug_privilege() -> windows::core::Result<()> {
        // SAFETY: all pointers are to local values that outlive the calls.
        unsafe {
            let mut privileges = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Attributes: SE_PRIVILEGE_ENABLED,
                    ..Default::default()
                }],
            };
            LookupPrivilegeValueW(None, SE_DEBUG_NAME, &mut privileges.Privileges[0].Luid)?;
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token)?;
            let result = AdjustTokenPrivileges(token, false, Some(&privileges), 0, None, None);
            // Success with this error means that the account does not have the privilege.
            let missing = windows::Win32::Foundation::GetLastError();
            let _ = CloseHandle(token);
            result.and(missing.ok())
        }
    }
}
