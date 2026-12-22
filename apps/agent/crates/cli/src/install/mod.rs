//! Makes the agent a service of the system, and removes it again. All of it runs with full
//! privileges, so paths are fixed and never come from the environment.

#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod system;

use std::io::{self, Write};

pub use system::*;

use crate::Result;

/// How to run a command of this program with the rights it needs.
pub fn advice(command: &str) -> String {
    if cfg!(windows) {
        format!("Open a terminal as administrator and run `pocketop {command}`.")
    } else {
        format!("Run `sudo pocketop {command}`.")
    }
}

fn confirm_purge(directories: &[&str]) -> Result {
    println!("This deletes the config, the history, the certificate and all paired devices:");
    for directory in directories {
        println!("  {directory}");
    }
    print!("Type yes to go on: ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    if answer.trim() == "yes" {
        Ok(())
    } else {
        Err("nothing was removed".into())
    }
}
