//! Access from paired devices. The format is described in docs/protocol.md.
#![allow(unused_variables)] // Until it is written.

pub mod helper;

use std::path::Path;

use pocketop_core::protocol::{Device, Pairing, Permissions, Route};
use pocketop_ipc::Session;
use tokio::sync::mpsc;

/// The server for paired devices. Dropping it closes all connections.
pub struct Remote {}

impl Remote {
    /// Listens on the configured interface. Creates the certificate on first use.
    pub async fn start(
        config: &pocketop_config::Remote,
        host_name: &str,
        state_dir: &Path,
        sessions: mpsc::Sender<Session>,
    ) -> Result<Self, String> {
        todo!()
    }

    /// Address and port.
    pub fn address(&self) -> String {
        todo!()
    }

    /// Lets one device pair during the next five minutes. Replaces an earlier pairing that was
    /// not used.
    pub fn pair(&self, route: Option<Route>, permissions: Permissions) -> Result<Pairing, String> {
        todo!()
    }

    pub fn devices(&self) -> Vec<Device> {
        todo!()
    }

    /// Applies to open connections as well.
    pub fn set_permissions(&self, device: &str, permissions: Permissions) -> Result<(), String> {
        todo!()
    }

    /// Forgets the device and closes its connection.
    pub fn revoke(&self, device: &str) -> Result<(), String> {
        todo!()
    }
}
