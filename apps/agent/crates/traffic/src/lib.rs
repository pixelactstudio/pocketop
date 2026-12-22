//! Network use per process.
#![allow(unused_variables)] // Until it is written.

use std::fmt;
use std::net::IpAddr;

/// What one process exchanged with one address since the last reading. Loopback is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Traffic {
    pub pid: u32,
    /// Nothing for what did not fit into the table of addresses.
    pub remote: Option<IpAddr>,
    /// Bytes.
    pub down: u64,
    pub up: u64,
}

/// Why it cannot be measured, in words for the person who runs it.
#[derive(Debug, Clone)]
pub struct Unavailable(pub String);

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Counts from the moment it starts until it is dropped.
pub struct Meter {}

impl Meter {
    pub fn start() -> Result<Self, Unavailable> {
        Err(Unavailable("not written yet".into()))
    }

    pub fn read(&mut self) -> Vec<Traffic> {
        Vec::new()
    }
}
