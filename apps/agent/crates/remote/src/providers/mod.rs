//! Products that connect machines, and what each of them can say. Everything else is the same for all
//! networks, so to add one, write a file here, put it into [`ALL`] and into `PROVIDERS` of the config.
//!
//! A provider says *whose* a device is. It never replaces the key of the device or the certificate of
//! the machine, and it gives no rights: those are in the config file of each machine.

pub mod tailscale;

use std::net::SocketAddr;

use crate::interface::Interface;

pub const ALL: [Provider; 1] = [tailscale::PROVIDER];

#[derive(Clone, Copy)]
pub struct Provider {
    /// In front of the ID in `is` of the config file.
    pub name: &'static str,
    /// It is only believed about connections that come in here.
    pub interface: fn() -> Option<Interface>,
    /// The ID of the person whose device is at the other end, as in the config file. Nothing when it
    /// is the device of nobody, or when the answer is odd in any way. It can take seconds.
    pub person: fn(SocketAddr) -> Option<String>,
}

/// A machine that a provider knows. This is a hint for a list, and no reason to trust it.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub name: String,
    /// Without a port.
    pub address: std::net::IpAddr,
}
