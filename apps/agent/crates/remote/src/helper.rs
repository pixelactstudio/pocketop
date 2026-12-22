//! The only part that runs with full privileges. It does two things, and only for the agent: end
//! a process and restart a service. It is a separate process, and only installed on request.
//!
//! The agent talks to the network, so the helper does not trust it more than needed. It checks
//! every request on its own, and refuses what would take the system down.
#![cfg_attr(
    not(any(target_os = "linux", windows)),
    allow(dead_code, reason = "there is no helper for macOS")
)]

#[cfg(target_os = "linux")]
#[path = "helper/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "helper/windows.rs"]
mod system;
#[cfg(not(any(target_os = "linux", windows)))]
#[path = "helper/other.rs"]
mod system;

use std::time::Duration;
use std::{io, process, thread};

use pocketop_core::{Collector, Needs, Service, ServiceState, actions};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::oneshot;
use tokio::time::timeout;

/// Bytes per request or answer.
const MAX_LINE: u64 = 4 << 10;
/// For a request to arrive after someone connects.
const PATIENCE: Duration = Duration::from_secs(5);
/// For the whole action. systemd gives a service 90 seconds to stop.
const ANSWER: Duration = Duration::from_secs(120);

/// What the agent may ask for.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Kill { pid: u32, started: u64 },
    RestartService { name: String },
}

/// Asks the helper. The error says so when it is not installed.
pub async fn ask(action: Action) -> Result<(), String> {
    match timeout(ANSWER, ask_at(system::ADDRESS, &action)).await {
        Ok(Ok(result)) => result,
        Ok(Err(error)) if error.kind() == io::ErrorKind::NotFound => Err(
            "This needs the helper. Run `pocketop install --helper` on the machine to install it."
                .into(),
        ),
        Ok(Err(error)) => Err(format!("The helper cannot be reached: {error}")),
        Err(_) => Err("The helper takes too long to answer.".into()),
    }
}

async fn ask_at(address: &str, action: &Action) -> io::Result<Result<(), String>> {
    let mut stream = system::connect(address).await?;
    let mut request = serde_json::to_vec(action)?;
    request.push(b'\n');
    stream.write_all(&request).await?;
    Ok(serde_json::from_slice(&line(&mut stream).await?)?)
}

/// Runs the helper until it is stopped. On Linux it ends when there is nothing to do, and systemd
/// starts it again.
pub async fn run() -> io::Result<()> {
    system::run().await
}

type Perform = fn(&Action, u32) -> Result<(), String>;

/// Serves one request. `agent` is the process that asks.
async fn answer(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    agent: u32,
    perform: Perform,
) -> io::Result<()> {
    let request = timeout(PATIENCE, line(&mut stream)).await??;
    let result = match serde_json::from_slice::<Action>(&request) {
        Ok(action) => {
            let (done, result) = oneshot::channel();
            // Not `spawn_blocking`, which panics when the system has no thread to give.
            thread::Builder::new().spawn(move || {
                let result = perform(&action, agent);
                match &result {
                    Ok(()) => system::log(&format!("{action:?}: done")),
                    Err(error) => system::log(&format!("{action:?}: {error}")),
                }
                let _ = done.send(result);
            })?;
            result.await.map_err(io::Error::other)?
        }
        Err(error) => {
            system::log(&format!("a request that makes no sense: {error}"));
            Err("The helper does not understand the request.".into())
        }
    };
    let mut reply = serde_json::to_vec(&result)?;
    reply.push(b'\n');
    timeout(PATIENCE, stream.write_all(&reply)).await?
}

async fn line(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<Vec<u8>> {
    let mut line = Vec::new();
    BufReader::new(stream.take(MAX_LINE))
        .read_until(b'\n', &mut line)
        .await?;
    if line.last() != Some(&b'\n') {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(line)
}

fn perform(action: &Action, agent: u32) -> Result<(), String> {
    match action {
        Action::Kill { pid, started } => {
            check_process(*pid, agent)?;
            // Without force, Windows asks a window to close, and services see no windows.
            actions::end_process(*pid, *started, cfg!(windows))
        }
        Action::RestartService { name } => {
            let mut collector = Collector::new()
                .map_err(|error| format!("The services cannot be listed: {error}"))?;
            let needs = Needs {
                services: true,
                ..Needs::default()
            };
            check_service(name, &collector.collect(needs).services)?;
            actions::restart_service(name)
        }
    }
}

fn check_process(pid: u32, agent: u32) -> Result<(), String> {
    if pid == agent || pid == process::id() {
        return Err("Pocketop does not end itself.".into());
    }
    // The first ones are the init system and the kernel. As a signed number, a large one means a
    // group of processes, or all of them.
    if pid <= 4 || i32::try_from(pid).is_err() || system::is_critical_process(pid)? {
        return Err(format!("The system needs process {pid}."));
    }
    Ok(())
}

/// Only takes names from the list of services, so nothing else ever gets to the system.
fn check_service(name: &str, services: &[Service]) -> Result<(), String> {
    let service = services
        .iter()
        .find(|service| service.name == name && !name.starts_with('-'))
        .ok_or_else(|| format!("There is no service {name}."))?;
    if system::is_critical_service(name) {
        return Err(format!("The system needs {name}."));
    }
    // To restart a service that is off would start it. Some must stay off, such as a root shell
    // for emergencies.
    if service.state == ServiceState::Stopped {
        return Err(format!("{name} is not running."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_itself_and_impossible_processes() {
        let agent = 4_000_000;
        for pid in [0, 1, 2, 4, process::id(), agent, u32::MAX, 1 << 31] {
            assert!(check_process(pid, agent).is_err(), "{pid}");
        }
    }

    #[test]
    #[cfg(any(target_os = "linux", windows))]
    fn only_restarts_known_services_that_run() {
        let service = |name: &str, state| Service {
            name: name.into(),
            description: String::new(),
            state,
            pid: None,
            enabled: None,
            memory: None,
            restarts: None,
            since: None,
        };
        let own = if cfg!(windows) {
            "Pocketop"
        } else {
            "pocketop.service"
        };
        let services = [
            service("nginx.service", ServiceState::Running),
            service("broken.service", ServiceState::Failed),
            service("debug-shell.service", ServiceState::Stopped),
            service("--force", ServiceState::Running),
            service(own, ServiceState::Running),
        ];
        assert_eq!(check_service("nginx.service", &services), Ok(()));
        assert_eq!(check_service("broken.service", &services), Ok(()));
        for name in [
            "debug-shell.service",
            "--force",
            own,
            "",
            "nginx",
            "nginx.service sshd.service",
        ] {
            assert!(check_service(name, &services).is_err(), "{name}");
        }
    }

    #[test]
    #[cfg(any(target_os = "linux", windows))]
    fn ends_the_process_that_was_meant() {
        let (program, arguments) = if cfg!(windows) {
            ("ping", ["-n", "120", "127.0.0.1"].as_slice())
        } else {
            ("sleep", ["120"].as_slice())
        };
        let mut child = process::Command::new(program)
            .args(arguments)
            .stdout(process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let needs = Needs {
            processes: true,
            ..Needs::default()
        };
        let processes = Collector::new().unwrap().collect(needs).processes;
        let started = processes
            .iter()
            .find(|process| process.pid == pid)
            .unwrap()
            .started;

        let earlier = Action::Kill {
            pid,
            started: started - 1000,
        };
        assert!(perform(&earlier, 4_000_000).is_err());
        assert!(perform(&Action::Kill { pid, started }, pid).is_err());
        assert!(child.try_wait().unwrap().is_none());
        perform(&Action::Kill { pid, started }, 4_000_000).unwrap();
        child.wait().unwrap();
    }

    #[tokio::test]
    async fn answers_one_request_and_refuses_nonsense() {
        async fn send(request: &[u8]) -> Option<Result<(), String>> {
            let (mut client, server) = tokio::io::duplex(64 << 10);
            let perform: Perform = |action, agent| {
                assert_eq!(agent, 7);
                match action {
                    Action::Kill {
                        pid: 10,
                        started: 5,
                    } => Ok(()),
                    _ => Err("no".into()),
                }
            };
            client.write_all(request).await.unwrap();
            client.shutdown().await.unwrap();
            let _ = answer(server, 7, perform).await;
            let line = line(&mut client).await.ok()?;
            Some(serde_json::from_slice(&line).unwrap())
        }
        let kill = br#"{"type":"kill","pid":10,"started":5}"#;
        let with_end = [&kill[..], b"\n"].concat();
        assert_eq!(send(&with_end).await, Some(Ok(())));
        assert_eq!(send(kill).await, None);
        assert_eq!(send(&vec![b' '; 5000]).await, None);
        for nonsense in [
            &br#"{"type":"kill","pid":10,"started":5,"signal":9}"#[..],
            br#"{"type":"kill","pid":-1,"started":5}"#,
            br#"{"type":"run","command":"sh"}"#,
            b"kill 10",
        ] {
            let result = send(&[nonsense, b"\n"].concat()).await.unwrap();
            assert!(result.unwrap_err().contains("understand"));
        }
        let restart = br#"{"type":"restartService","name":"a"}"#;
        let result = send(&[&restart[..], b"\n"].concat()).await;
        assert_eq!(result, Some(Err("no".into())));
    }
}
