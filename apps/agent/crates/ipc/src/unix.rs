//! A Unix socket that only its owner can open.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::{env, process};

use tokio::net::{UnixListener, UnixStream};

pub type Client = UnixStream;

static UMASK: Mutex<()> = Mutex::new(());

pub async fn connect(address: &Path) -> io::Result<Client> {
    UnixStream::connect(address).await
}

/// Whether the client is root.
pub fn is_admin(client: &UnixStream) -> bool {
    client.peer_cred().is_ok_and(|peer| peer.uid() == 0)
}

/// Only Windows raises a process of a user like this. `sudo` starts with an environment of its own.
pub fn is_raised() -> bool {
    false
}

pub struct Listener {
    listener: UnixListener,
    /// Nothing when systemd made the socket.
    _own: Option<Own>,
}

/// A socket this process made. The lock is held as long as it exists, so two agents that start
/// at the same time cannot take it from each other.
struct Own {
    path: PathBuf,
    _lock: File,
}

impl Drop for Own {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

impl Listener {
    pub async fn open(address: &Path) -> io::Result<Self> {
        match from_systemd() {
            Some(listener) => Ok(Self {
                listener: listener?,
                _own: None,
            }),
            None => Self::bind(address).await,
        }
    }

    pub async fn bind(address: &Path) -> io::Result<Self> {
        if let Some(parent) = address.parent() {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)?;
        }
        let mut lock_path = address.as_os_str().to_owned();
        lock_path.push(".lock");
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(lock_path)?;
        lock.try_lock().map_err(|_| in_use(address))?;
        remove_dead(address).await?;

        // Set before the socket exists, because a change afterwards leaves a moment in which
        // others can connect. It counts for the whole process, but only takes rights away. One at a
        // time, or another call puts the old one back too early.
        let turn = UMASK.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: umask cannot fail and touches no memory.
        let before = unsafe { libc::umask(0o077) };
        let listener = UnixListener::bind(address);
        // SAFETY: as above.
        unsafe { libc::umask(before) };
        drop(turn);
        Ok(Self {
            listener: listener?,
            _own: Some(Own {
                path: address.to_owned(),
                _lock: lock,
            }),
        })
    }

    pub async fn accept(&mut self) -> io::Result<UnixStream> {
        Ok(self.listener.accept().await?.0)
    }
}

fn in_use(address: &Path) -> io::Error {
    io::Error::new(
        ErrorKind::AddrInUse,
        format!("another agent already uses {}", address.display()),
    )
}

/// Removes a socket that an agent of this user left behind, and nothing else. For root it can be
/// one of any user, such as the one the agent ran as before.
async fn remove_dead(address: &Path) -> io::Result<()> {
    let found = match fs::symlink_metadata(address) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        found => found?,
    };
    // SAFETY: geteuid cannot fail and touches no memory.
    let user = unsafe { libc::geteuid() };
    if !found.file_type().is_socket() || (found.uid() != user && user != 0) {
        return Err(io::Error::new(
            ErrorKind::AlreadyExists,
            format!("{} is in the way: remove it yourself", address.display()),
        ));
    }
    match UnixStream::connect(address).await {
        Err(error) if error.kind() == ErrorKind::ConnectionRefused => fs::remove_file(address),
        _ => Err(in_use(address)),
    }
}

/// The first socket that systemd passed in. See sd_listen_fds(3).
fn from_systemd() -> Option<io::Result<UnixListener>> {
    let number = |name| env::var(name).ok()?.parse::<u32>().ok();
    if number("LISTEN_PID") != Some(process::id()) || number("LISTEN_FDS").unwrap_or(0) == 0 {
        return None;
    }
    // SAFETY: systemd says that number 3 is open and meant for this process, which uses it only
    // here, because the agent listens once.
    let listener = unsafe { std::os::unix::net::UnixListener::from_raw_fd(3) };
    // Programs that the agent starts must not get it.
    // SAFETY: changes a flag of a descriptor that is open.
    unsafe { libc::fcntl(listener.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
    Some(
        listener
            .set_nonblocking(true)
            .and_then(|()| UnixListener::from_std(listener)),
    )
}

/// Whether [`is_admin`] is true for this process.
#[cfg(test)]
pub fn am_admin() -> bool {
    // SAFETY: geteuid cannot fail and touches no memory.
    unsafe { libc::geteuid() == 0 }
}
