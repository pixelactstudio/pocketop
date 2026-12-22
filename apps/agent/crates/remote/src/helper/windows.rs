//! A named pipe that only the service of the agent can open. The helper is a service too, and
//! runs as the system.

use std::io;
use std::os::windows::io::AsRawHandle;
use std::time::Duration;

use ring::digest;
use tokio::io::AsyncReadExt;
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use tokio::time::{sleep, timeout};
use windows::Win32::Foundation::{ERROR_PIPE_BUSY, HANDLE};
use windows::Win32::System::EventLog::{
    DeregisterEventSource, EVENTLOG_INFORMATION_TYPE, RegisterEventSourceW, ReportEventW,
};
use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId};
use windows::core::{HSTRING, PCWSTR, w};
use windows_service::service::ServiceAccess;
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

use super::{PATIENCE, Perform, answer, perform};
use crate::windows::Security;

/// Fixed on purpose: nothing from outside decides where a process with full rights listens.
pub const ADDRESS: &str = r"\\.\pipe\pocketop-helper";
/// The names of the services.
const AGENT: &str = "pocketop";
const HELPER: &str = "pocketop-helper";

/// Services that Windows does not survive a restart of.
const CRITICAL: [&str; 10] = [
    "brokerinfrastructure",
    "dcomlaunch",
    "eventlog",
    "lsm",
    "plugplay",
    "power",
    "rpceptmapper",
    "rpcss",
    "samss",
    "systemeventsbroker",
];

pub async fn connect(address: &str) -> io::Result<NamedPipeClient> {
    let pipe = loop {
        match ClientOptions::new().open(address) {
            // The helper serves one request after the other.
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
                sleep(Duration::from_millis(50)).await;
            }
            pipe => break pipe?,
        }
    };
    // Any program can create a pipe with this name while the helper does not run.
    let mut helper = 0;
    // SAFETY: the pipe is open, and the number is a local variable.
    unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut helper)? };
    if address == ADDRESS && !is_service(helper, HELPER) {
        return Err(io::Error::other("another program poses as the helper"));
    }
    Ok(pipe)
}

pub async fn run() -> io::Result<()> {
    let access = format!("D:P(A;;GRGW;;;{})", service_sid(AGENT));
    let is_agent = |process| is_service(process, AGENT);
    serve(create(ADDRESS, &access)?, is_agent, perform).await
}

/// Only ends when something is wrong with the pipe.
async fn serve(
    mut pipe: NamedPipeServer,
    is_agent: fn(u32) -> bool,
    perform: Perform,
) -> io::Result<()> {
    // shortcut: one request at a time, so that no list of instances is needed. More when
    // restarting a slow service while ending a process becomes common.
    loop {
        if pipe.connect().await.is_err() {
            // Such as a client that already left.
            pipe.disconnect()?;
            continue;
        }
        let mut agent = 0;
        // It stays 0 when this fails, which is no service.
        // SAFETY: the pipe is open, and the number is a local variable.
        let _ = unsafe { GetNamedPipeClientProcessId(HANDLE(pipe.as_raw_handle()), &mut agent) };
        // Already the access list keeps others out.
        if is_agent(agent) {
            if answer(&mut pipe, agent, perform).await.is_ok() {
                // To disconnect destroys what the other end has not read, so let it go first.
                let _ = timeout(PATIENCE, pipe.read(&mut [0])).await;
            }
        } else {
            log(&format!("refused a request from process {agent}"));
        }
        pipe.disconnect()?;
    }
}

fn create(address: &str, access: &str) -> io::Result<NamedPipeServer> {
    let security = Security::new(access)?;
    let mut attributes = security.attributes();
    let mut options = ServerOptions::new();
    options
        // Fails if someone else has taken the name.
        .first_pipe_instance(true)
        .max_instances(1)
        .reject_remote_clients(true);
    // SAFETY: the attributes and what they point to are valid until the call returns.
    unsafe { options.create_with_security_attributes_raw(address, (&raw mut attributes).cast()) }
}

/// Whether this is the process of a service that runs now.
fn is_service(process: u32, name: &str) -> bool {
    let running = || {
        ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)?
            .open_service(name, ServiceAccess::QUERY_STATUS)?
            .query_status()
    };
    running().is_ok_and(|status| status.process_id == Some(process))
}

/// Every service has an account of its own. Windows derives its number from the name.
fn service_sid(name: &str) -> String {
    let name: Vec<u8> = name
        .to_uppercase()
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let hash = digest::digest(&digest::SHA1_FOR_LEGACY_USE_ONLY, &name);
    let mut sid = "S-1-5-80".to_owned();
    for part in hash.as_ref().as_chunks().0 {
        sid.push_str(&format!("-{}", u32::from_le_bytes(*part)));
    }
    sid
}

/// A service has no output, so this goes to the event log of Windows.
pub fn log(text: &str) {
    // SAFETY: the texts live until the calls return, and the handle is closed once.
    unsafe {
        let Ok(log) = RegisterEventSourceW(None, w!("Pocketop")) else {
            return;
        };
        let text = HSTRING::from(text);
        let texts = [PCWSTR(text.as_ptr())];
        let _ = ReportEventW(
            log,
            EVENTLOG_INFORMATION_TYPE,
            0,
            0,
            None,
            0,
            Some(&texts),
            None,
        );
        let _ = DeregisterEventSource(log);
    }
}

/// Windows marks the ones it needs, and [`pocketop_core::actions::end_process`] looks at that.
pub fn is_critical_process(_: u32) -> Result<bool, String> {
    Ok(false)
}

pub fn is_critical_service(name: &str) -> bool {
    let name = name.to_lowercase();
    CRITICAL.contains(&name.as_str()) || name.starts_with(AGENT)
}

#[cfg(test)]
mod tests {
    use std::process;

    use super::*;
    use crate::helper::{Action, ask_at};

    #[test]
    fn knows_the_account_of_a_service() {
        assert_eq!(
            service_sid("TrustedInstaller"),
            "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"
        );
        // The access list is valid.
        Security::new(&format!("D:P(A;;GRGW;;;{})", service_sid(AGENT))).unwrap();
    }

    #[tokio::test]
    async fn serves_the_agent_only() {
        let action = Action::Kill { pid: 9, started: 1 };
        let perform: Perform = |_, _| Err("asked".into());
        // This user, whoever that is.
        let access = "D:P(A;;GRGW;;;OW)(A;;GRGW;;;IU)(A;;GRGW;;;BA)";

        let address = format!(r"\\.\pipe\pocketop-test-{}", process::id());
        let pipe = create(&address, access).unwrap();
        assert!(create(&address, access).is_err(), "the name is taken");
        let helper = tokio::spawn(serve(pipe, |asks| asks == process::id(), perform));
        for _ in 0..3 {
            let result = ask_at(&address, &action).await.unwrap();
            assert_eq!(result, Err("asked".into()));
        }
        helper.abort();

        let address = format!("{address}-other");
        let pipe = create(&address, access).unwrap();
        let helper = tokio::spawn(serve(pipe, |_| false, perform));
        assert!(ask_at(&address, &action).await.is_err());
        helper.abort();
    }
}
