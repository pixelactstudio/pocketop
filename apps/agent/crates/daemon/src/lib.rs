//! The background service: records, watches, and serves clients.
#![allow(unused_variables)] // Until it is written.

use std::future::Future;
use std::io;

/// Runs until `stop` is done, then writes everything that is still in memory.
///
/// Paths come from `pocketop_config::{path, state_dir}` and `pocketop_ipc::address`.
pub async fn run(stop: impl Future<Output = ()>) -> io::Result<()> {
    todo!()
}
