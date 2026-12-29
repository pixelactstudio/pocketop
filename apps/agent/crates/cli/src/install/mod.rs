//! Makes the agent a service of the system, and removes it again. All of it runs with full
//! privileges, so paths are fixed and never come from the environment.

#[cfg(any(windows, test))]
mod search_path;
mod shortcut;
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod system;

use std::env;
use std::io::{self, Write};
use std::path::PathBuf;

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

/// Runs a command of this program again through sudo, which asks for the password, and does not
/// return then. Otherwise, such as in a script, it returns `reason` and how to do it.
pub fn elevate(reason: &str, command: &[String]) -> Box<dyn std::error::Error> {
    #[cfg(unix)]
    // SAFETY: geteuid cannot fail and touches no memory.
    if pocketop_tui::prompt::can_ask() && unsafe { libc::geteuid() } != 0 {
        use std::os::unix::process::CommandExt;

        if let Ok(program) = env::current_exe() {
            println!("This needs sudo, because {reason}.");
            // Only returns when there is no sudo.
            let _ = std::process::Command::new("sudo")
                .arg(program)
                .args(command)
                .exec();
        }
    }
    format!("{reason}. {}", advice(&command.join(" "))).into()
}

/// The command that updates this program, when it came from a package manager, and the one for the
/// agent when the first one leaves that out.
pub fn package_manager() -> Result<Option<(&'static str, Option<&'static str>)>> {
    let program = env::current_exe()?.canonicalize()?;
    let is_in = |place: &str| program.to_string_lossy().to_lowercase().contains(place);
    Ok(if cfg!(windows) {
        // The agent has a copy of its own, which the search path finds first.
        let is_from_scoop = is_in(r"\scoop\apps\") || (is_installed_one()? && has_scoop_app());
        is_from_scoop.then_some((
            "scoop update pocketop",
            Some(r#"& "$(scoop prefix pocketop)\pocketop.exe" install"#),
        ))
    } else if is_in("/cellar/") {
        Some((
            "brew upgrade pocketop",
            Some(r#"sudo "$(brew --prefix)/bin/pocketop" install"#),
        ))
    } else {
        system::package_manager(&program).map(|command| (command, None))
    })
}

fn has_scoop_app() -> bool {
    [
        ("SCOOP", ""),
        ("USERPROFILE", "scoop"),
        ("SCOOP_GLOBAL", ""),
        ("ProgramData", "scoop"),
    ]
    .into_iter()
    .filter_map(|(name, folder)| Some(PathBuf::from(env::var_os(name)?).join(folder)))
    .any(|scoop| scoop.join("apps").join("pocketop").exists())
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
