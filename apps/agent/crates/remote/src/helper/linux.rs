//! systemd owns the socket and starts the helper when the agent connects. The unit gives the
//! socket to the user of the agent, with mode 0600.

use std::os::fd::FromRawFd;
use std::os::unix::fs::MetadataExt;
use std::time::Duration;
use std::{env, fs, io, process};

use tokio::net::{UnixListener, UnixStream};
use tokio::task::JoinSet;
use tokio::time::sleep;

use super::{Perform, answer, perform};

/// Fixed on purpose: nothing from outside decides where a process with full rights listens.
pub const ADDRESS: &str = "/run/pocketop-helper/helper.sock";
const IDLE: Duration = Duration::from_secs(30);

pub async fn connect(address: &str) -> io::Result<UnixStream> {
    UnixStream::connect(address).await
}

pub fn log(text: &str) {
    eprintln!("{text}");
}

pub async fn run() -> io::Result<()> {
    let listener = from_systemd()?;
    let owner = owner(&listener)?;
    if owner == 0 {
        return Err(io::Error::other(
            "the socket has to belong to the user of the agent. Run `pocketop install --helper` \
             again",
        ));
    }
    serve(listener, owner, IDLE, perform).await
}

/// The user that the socket belongs to.
fn owner(listener: &UnixListener) -> io::Result<u32> {
    let address = listener.local_addr()?;
    let path = address
        .as_pathname()
        .ok_or_else(|| io::Error::other("the socket has no path"))?;
    Ok(fs::symlink_metadata(path)?.uid())
}

async fn serve(
    listener: UnixListener,
    owner: u32,
    idle: Duration,
    perform: Perform,
) -> io::Result<()> {
    let mut requests = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, _) = accepted?;
                let peer = stream.peer_cred()?;
                // Already the mode of the socket keeps others out, unless someone changed it.
                match peer.pid() {
                    Some(agent) if peer.uid() == owner => {
                        requests.spawn(answer(stream, agent as u32, perform));
                    }
                    _ => log(&format!("refused a request from user {}", peer.uid())),
                }
            }
            Some(_) = requests.join_next() => {}
            // Someone who connects right now is not lost: systemd starts the helper again.
            () = sleep(idle), if requests.is_empty() => return Ok(()),
        }
    }
}

/// See sd_listen_fds(3).
fn from_systemd() -> io::Result<UnixListener> {
    let is = |name, expected: u32| env::var(name).is_ok_and(|text| text == expected.to_string());
    if !is("LISTEN_PID", process::id()) || !is("LISTEN_FDS", 1) {
        return Err(io::Error::other(
            "only systemd starts the helper. Run `pocketop install --helper` to set it up",
        ));
    }
    // SAFETY: systemd says that number 3 is open and meant for this process, which takes it only
    // here.
    let listener = unsafe { std::os::unix::net::UnixListener::from_raw_fd(3) };
    // The copy closes itself in programs that the helper starts. The original does not.
    let listener = listener.try_clone()?;
    listener.set_nonblocking(true)?;
    UnixListener::from_std(listener)
}

pub fn is_critical_process(pid: u32) -> Result<bool, String> {
    let groups = fs::read_to_string(format!("/proc/{pid}/cgroup"))
        .map_err(|_| "This process has already ended.".to_owned())?;
    Ok(units(&groups).any(is_critical_service))
}

/// The unit that a process belongs to, for each hierarchy of control groups.
fn units(groups: &str) -> impl Iterator<Item = &str> {
    groups.lines().filter_map(|line| {
        line.rsplit('/')
            .find(|part| part.ends_with(".service") || part.ends_with(".scope"))
    })
}

/// What belongs to systemd, and what the whole system talks through.
pub fn is_critical_service(name: &str) -> bool {
    // systemd itself, and the part of it that runs for each user.
    name == "init.scope"
        || ["systemd-", "user@", "dbus", "messagebus", "pocketop"]
            .iter()
            .any(|start| name.starts_with(start))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helper::{Action, ask_at};
    use crate::tests::Directory;

    #[test]
    fn knows_the_unit_of_a_process() {
        for (groups, is_critical) in [
            ("0::/init.scope", true),
            ("0::/system.slice/systemd-udevd.service/udev", true),
            ("0::/system.slice/dbus-broker.service", true),
            ("0::/system.slice/pocketop.service", true),
            (
                "12:pids:/x\n1:name=systemd:/system.slice/systemd-logind.service",
                true,
            ),
            (
                "0::/user.slice/user-1000.slice/user@1000.service/init.scope",
                true,
            ),
            (
                "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-firefox.scope",
                false,
            ),
            ("0::/system.slice/nginx.service", false),
            ("0::/", false),
        ] {
            assert_eq!(
                units(groups).any(is_critical_service),
                is_critical,
                "{groups}"
            );
        }
        assert!(is_critical_process(1).unwrap());
        assert!(!is_critical_process(process::id()).unwrap());
    }

    #[tokio::test]
    async fn serves_its_user_only_and_stops_when_idle() {
        let dir = Directory::new();
        let path = dir.0.join("helper.sock");
        let address = path.to_str().unwrap();
        let action = Action::Kill { pid: 9, started: 1 };
        let perform: Perform = |_, agent| match agent == process::id() {
            true => Err("asked by the right process".into()),
            false => Ok(()),
        };

        let listener = UnixListener::bind(&path).unwrap();
        let user = owner(&listener).unwrap();
        let idle = Duration::from_millis(100);
        let helper = tokio::spawn(serve(listener, user, idle, perform));
        let result = ask_at(address, &action).await.unwrap();
        assert_eq!(result.unwrap_err(), "asked by the right process");
        helper.await.unwrap().unwrap();

        fs::remove_file(&path).unwrap();
        let listener = UnixListener::bind(&path).unwrap();
        let helper = tokio::spawn(serve(listener, user + 1, IDLE, perform));
        assert!(ask_at(address, &action).await.is_err());
        helper.abort();
    }
}
