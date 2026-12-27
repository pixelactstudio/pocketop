//! Makes the agent a service of the system, and removes it again. All of it runs with full
//! privileges, so paths are fixed and never come from the environment.

#[cfg(any(windows, test))]
mod search_path;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod system;

use std::env;
use std::io::{self, Write};

pub use system::*;

use crate::Result;

/// How to run a command of this program with the rights it needs.
pub fn advice(command: &str) -> String {
    if cfg!(windows) {
        // Works before it is installed too, and in terminals that do not know the new search path.
        let program = env::current_exe().unwrap_or_else(|_| "pocketop.exe".into());
        format!(
            "Open PowerShell as administrator and run `& \"{}\" {command}`.",
            program.display()
        )
    } else {
        // As it was typed, which can be a path.
        let program = env::args().next().filter(|program| program.contains('/'));
        format!(
            "Run `sudo {} {command}`.",
            program.as_deref().unwrap_or("pocketop")
        )
    }
}

fn confirm_purge(directories: &[&str]) -> Result {
    println!("This deletes the config, the history, the certificate and all paired devices:");
    for directory in directories {
        println!("  {directory}");
    }
    confirm()
}

pub fn confirm() -> Result {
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
