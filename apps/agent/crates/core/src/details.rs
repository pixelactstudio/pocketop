//! A close look at one process.
#![allow(unused_variables)] // Until it is written.

use crate::{Port, PortProtocol};

/// Everything the current user may see. What is missing was not permitted or does not exist.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcessDetails {
    /// Full path of the program.
    pub program: Option<String>,
    pub directory: Option<String>,
    /// The full command line.
    pub command: String,
    pub threads: Option<u32>,
    /// PID and name, from the direct parent up to the first process.
    pub parents: Vec<(u32, String)>,
    /// Paths of open files, without sockets and pipes.
    pub files: Option<Vec<String>>,
    pub ports: Vec<Port>,
    pub connections: Vec<Connection>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub protocol: PortProtocol,
    pub local: String,
    pub remote: String,
    /// As the system calls it, such as `ESTABLISHED`.
    pub state: String,
}

/// Nothing when the process does not exist.
pub fn process_details(pid: u32) -> Option<ProcessDetails> {
    todo!()
}
