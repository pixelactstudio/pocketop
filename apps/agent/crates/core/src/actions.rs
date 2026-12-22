//! Things that change the machine. They run with the privileges of the caller.
#![allow(unused_variables)] // Until it is written.

/// Asks a process to end, or ends it right away with `force`. Does nothing when the PID belongs
/// to another process by now, which the start time (Unix seconds) shows.
pub fn end_process(pid: u32, started: u64, force: bool) -> Result<(), String> {
    todo!()
}

/// Restarts a service that [`crate::Service::name`] names.
pub fn restart_service(name: &str) -> Result<(), String> {
    todo!()
}
