//! The connection between the agent and programs on the same machine: a Unix socket, or a named
//! pipe on Windows. One JSON text per line in both directions.

mod lines;
#[cfg(unix)]
#[path = "unix.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::future::pending;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use pocketop_core::protocol::{Access, Call, Message, Reply, Request};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Semaphore, mpsc};
use tokio::time::{sleep, timeout};

use lines::Lines;
pub use system::{am_admin, is_raised};

const MAX_CLIENTS: usize = 32;
/// Messages that wait for a client that does not read.
const QUEUE: usize = 16;
/// How long one message may take to send.
const PATIENCE: Duration = Duration::from_secs(10);
/// Bytes per line. Requests are small, but a year of history is not.
const MAX_REQUEST: usize = 64 << 10;
const MAX_MESSAGE: usize = 64 << 20;

/// One client, local or remote, after it was let in. The agent treats all of them alike.
///
/// The client is gone when `calls` ends. Dropping the session ends the connection.
pub struct Session {
    pub access: Access,
    pub calls: mpsc::Receiver<Call>,
    /// Bounded, so a client that does not keep up cannot fill the memory of the agent.
    pub messages: mpsc::Sender<Message>,
}

/// `POCKETOP_SOCKET`, or the socket or pipe of the system.
pub fn address() -> PathBuf {
    if let Some(path) = std::env::var_os("POCKETOP_SOCKET") {
        return path.into();
    }
    if cfg!(windows) {
        r"\\.\pipe\pocketop".into()
    } else if cfg!(target_os = "macos") {
        // There is no /run. This is the state directory, which only the agent's user can enter.
        "/usr/local/var/pocketop/pocketop.sock".into()
    } else {
        "/run/pocketop/pocketop.sock".into()
    }
}

/// The address of the agent, taken but not serving yet.
pub struct Server(system::Listener);

impl Server {
    /// Uses the socket that systemd passed in, if there is one. The error is `AddrInUse` when
    /// another agent has the address.
    pub async fn open() -> io::Result<Self> {
        system::Listener::open(&address()).await.map(Self)
    }

    /// Accepts clients until the receiver of `sessions` is dropped.
    pub async fn run(self, sessions: mpsc::Sender<Session>) {
        accept(self.0, sessions).await;
    }
}

/// Tells the agent something that needs no answer, if there is one. Takes at most a second, on a
/// thread of its own, because the caller can be inside of a runtime or a panic.
pub fn tell(request: Request) {
    let work = move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let Ok(runtime) = runtime else { return };
        let _ = runtime.block_on(async {
            let told = async { Client::connect().await?.call(request).await };
            timeout(Duration::from_secs(1), told).await
        });
    };
    let _ = std::thread::Builder::new()
        .spawn(work)
        .map(|thread| thread.join());
}

/// Accepts clients until the receiver of `sessions` is dropped. Uses the socket that systemd
/// passed in, if there is one.
pub async fn serve(sessions: mpsc::Sender<Session>) -> io::Result<()> {
    Server::open().await?.run(sessions).await;
    Ok(())
}

async fn accept(mut listener: system::Listener, sessions: mpsc::Sender<Session>) {
    let places = Arc::new(Semaphore::new(MAX_CLIENTS));
    loop {
        let stream = tokio::select! {
            () = sessions.closed() => return,
            stream = listener.accept() => stream,
        };
        let Ok(stream) = stream else {
            // Such as too many open files. Trying again at once would keep the CPU busy.
            sleep(Duration::from_millis(100)).await;
            continue;
        };
        if let Ok(place) = places.clone().try_acquire_owned() {
            let sessions = sessions.clone();
            let access = Access::Local {
                admin: system::is_admin(&stream),
            };
            tokio::spawn(async move {
                connection(stream, access, sessions).await;
                drop(place);
            });
        }
    }
}

async fn connection(
    stream: impl AsyncRead + AsyncWrite,
    access: Access,
    sessions: mpsc::Sender<Session>,
) {
    let (calls, inbox) = mpsc::channel(4);
    let (outbox, mut messages) = mpsc::channel::<Message>(QUEUE);
    let session = Session {
        access,
        calls: inbox,
        messages: outbox,
    };
    if sessions.send(session).await.is_err() {
        return;
    }
    let (mut from, mut to) = tokio::io::split(stream);
    let read = async move {
        let mut lines = Lines::new(MAX_REQUEST);
        // Bad input ends the connection at once.
        while let Some(call) = lines.next(&mut from).await? {
            if calls.send(call).await.is_err() {
                break;
            }
        }
        // The client sends nothing more, but may still wait for replies.
        drop(calls);
        pending::<io::Result<()>>().await
    };
    let write = async move {
        while let Some(message) = messages.recv().await {
            timeout(PATIENCE, to.write_all(&lines::line(&message)?)).await??;
        }
        io::Result::Ok(())
    };
    let _ = tokio::select! {
        end = read => end,
        end = write => end,
    };
}

/// A message that this version does not know. Replies have an ID.
#[derive(serde::Deserialize)]
struct Unknown {
    id: Option<u32>,
}

/// The other end, for the TUI and the command line.
pub struct Client {
    stream: system::Client,
    lines: Lines,
    /// Arrived while waiting for a reply.
    waiting: VecDeque<Message>,
    last_id: u32,
}

impl Client {
    pub async fn connect() -> io::Result<Self> {
        Self::connect_to(&address()).await
    }

    async fn connect_to(address: &Path) -> io::Result<Self> {
        Ok(Self {
            stream: system::connect(address).await?,
            lines: Lines::new(MAX_MESSAGE),
            waiting: VecDeque::new(),
            last_id: 0,
        })
    }

    /// Sends a request and waits for its reply. Updates that arrive meanwhile are kept for
    /// [`Client::next`].
    pub async fn call(&mut self, request: Request) -> io::Result<Reply> {
        let call = self.send(request).await?;
        loop {
            match self.read().await? {
                Message::Reply { id, reply } if id == call => return Ok(reply),
                other => self.waiting.push_back(other),
            }
        }
    }

    /// Sends a request without waiting. The reply comes out of [`Client::next`].
    pub async fn send(&mut self, request: Request) -> io::Result<u32> {
        self.last_id = self.last_id.wrapping_add(1);
        let id = self.last_id;
        let line = lines::line(&Call { id, request })?;
        self.stream.write_all(&line).await?;
        Ok(id)
    }

    /// The next message. Can be cancelled without losing one.
    pub async fn next(&mut self) -> io::Result<Message> {
        match self.waiting.pop_front() {
            Some(message) => Ok(message),
            None => self.read().await,
        }
    }

    async fn read(&mut self) -> io::Result<Message> {
        read_message(&mut self.lines, &mut self.stream).await
    }
}

async fn read_message(
    lines: &mut Lines,
    from: &mut (impl AsyncRead + Unpin),
) -> io::Result<Message> {
    loop {
        let line = lines.next_line(from).await?;
        let line = line.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the agent closed the connection. It ended, or has another version than this program",
            )
        })?;
        if let Ok(message) = serde_json::from_slice(&line) {
            return Ok(message);
        }
        // An agent of another version can answer in another form. Only that answer is missing then,
        // and the connection still works.
        if let Unknown { id: Some(id) } = serde_json::from_slice(&line)? {
            let problem = "The agent has another version and answers in another form. \
                           Run `pocketop install` again to update it.";
            let reply = Reply::Failed(problem.into());
            return Ok(Message::Reply { id, reply });
        }
    }
}
