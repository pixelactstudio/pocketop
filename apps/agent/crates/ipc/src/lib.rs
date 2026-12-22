//! The connection between the agent and programs on the same machine: a Unix socket, or a named
//! pipe on Windows. One JSON text per line in both directions.
#![allow(unused_variables)] // Until it is written.

use std::io;
use std::path::PathBuf;

use pocketop_core::protocol::{Access, Call, Message, Reply, Request};
use tokio::sync::mpsc;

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
    } else {
        "/run/pocketop/pocketop.sock".into()
    }
}

/// Accepts clients until the receiver of `sessions` is dropped. Uses the socket that systemd
/// passed in, if there is one.
pub async fn serve(sessions: mpsc::Sender<Session>) -> io::Result<()> {
    todo!()
}

/// The other end, for the TUI and the command line.
pub struct Client {}

impl Client {
    pub async fn connect() -> io::Result<Self> {
        todo!()
    }

    /// Sends a request and waits for its reply. Updates that arrive meanwhile are kept for
    /// [`Client::next`].
    pub async fn call(&mut self, request: Request) -> io::Result<Reply> {
        todo!()
    }

    /// Sends a request without waiting. The reply comes out of [`Client::next`].
    pub async fn send(&mut self, request: Request) -> io::Result<u32> {
        todo!()
    }

    /// The next message. Can be cancelled without losing one.
    pub async fn next(&mut self) -> io::Result<Message> {
        todo!()
    }
}
