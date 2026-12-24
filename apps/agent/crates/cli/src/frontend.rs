//! Frontends: programs that take the place of the terminal interface.

use std::env::{self, consts::EXE_SUFFIX};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use pocketop_config::{Frontend, Ui};
use pocketop_core::protocol::VERSION;

use crate::{Result, client};

/// What `pocketop frontend new` writes.
const STARTER: [(&str, &str, &str); 3] = [
    (
        Frontend::FILE,
        include_str!("../starter/frontend.toml"),
        "how to start it",
    ),
    (
        "main.ts",
        include_str!("../starter/main.ts"),
        "the frontend. Change anything",
    ),
    (
        "protocol.d.ts",
        include_str!("../starter/protocol.d.ts"),
        "all data and requests, for your editor",
    ),
];

/// The one to open: the one asked for, or the one in the config file.
pub fn open(asked: Option<String>) -> Result {
    if let Some(name) = asked {
        return if name == Frontend::DEFAULT {
            Ok(pocketop_tui::run(None)?)
        } else {
            start(&name)
        };
    }
    // The interface shows a mistake in the config file itself.
    let name = Ui::load().map_or_else(|_| Frontend::DEFAULT.into(), |ui| ui.frontend);
    let problem = if name == Frontend::DEFAULT {
        None
    } else {
        match start(&name) {
            Ok(()) => return Ok(()),
            // A broken frontend is no reason to show nothing.
            Err(error) => Some(error.to_string()),
        }
    };
    Ok(pocketop_tui::run(problem)?)
}

/// Becomes the frontend. Only returns when that fails.
fn start(name: &str) -> Result {
    let frontend = Frontend::load(name)?;
    let api = frontend.manifest.api;
    if api != VERSION {
        let old = if api > VERSION {
            "Pocketop"
        } else {
            "the frontend"
        };
        return Err(format!(
            "`{name}` is made for version {api} of the data, but this Pocketop has version \
             {VERSION}. Update {old}"
        )
        .into());
    }
    #[cfg(unix)]
    refuse_foreign_code(&frontend)?;

    let (program, arguments) = frontend
        .manifest
        .run
        .split_first()
        .ok_or("run needs a program")?;
    let own = [program.clone(), format!("{program}{EXE_SUFFIX}")]
        .map(|file| frontend.directory.join(file))
        .into_iter()
        .find(|file| file.is_file());
    let mut command = Command::new(own.unwrap_or_else(|| PathBuf::from(program)));
    command
        .args(arguments)
        .current_dir(&frontend.directory)
        .env("POCKETOP", env::current_exe()?);
    let failed = |error| format!("cannot start `{program}` for the frontend `{name}`: {error}");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(failed(command.exec()).into())
    }
    #[cfg(not(unix))]
    {
        let status = command.status().map_err(failed)?;
        std::process::exit(status.code().unwrap_or(1))
    }
}

/// `sudo` can keep the home directory of the user. Then anything that can write there would get to
/// run as root.
#[cfg(unix)]
fn refuse_foreign_code(frontend: &Frontend) -> Result {
    use std::os::unix::fs::MetadataExt;

    // SAFETY: geteuid cannot fail and touches no memory.
    if unsafe { libc::geteuid() } != 0 {
        return Ok(());
    }
    for path in [
        frontend.directory.clone(),
        frontend.directory.join(Frontend::FILE),
    ] {
        if fs::metadata(&path)?.uid() != 0 {
            return Err(format!(
                "{} belongs to another user, so root does not run it",
                path.display()
            )
            .into());
        }
    }
    Ok(())
}

pub fn list() -> Result {
    let used = Ui::load().map_or_else(|_| Frontend::DEFAULT.into(), |ui| ui.frontend);
    let row = |name: &str, about: String| {
        let mark = if name == used { "*" } else { "" };
        [mark.to_owned(), name.to_owned(), about]
    };
    let mut rows = vec![row(Frontend::DEFAULT, "The one that is built in".into())];
    rows.extend(Frontend::list().into_iter().map(|(name, frontend)| {
        let about = match frontend {
            Ok(frontend) => client::clean(&frontend.manifest.description),
            Err(error) => format!("Cannot be used: {}", error.to_string().replace('\n', " ")),
        };
        row(&name, about)
    }));
    print!("{}", client::table(&rows));
    if let Some(home) = Frontend::home() {
        println!("\nThey are in {}.", home.display());
    }
    Ok(())
}

pub fn new(name: &str) -> Result {
    if !Frontend::is_name(name) || name == Frontend::DEFAULT {
        return Err(format!(
            "`{name}` cannot be the name. Use letters, digits, - and _, but not `{}`",
            Frontend::DEFAULT
        )
        .into());
    }
    let home = Frontend::home().ok_or("this user has no home directory")?;
    let directory = home.join(name);
    fs::create_dir_all(&home)?;
    // Fails when it exists, so nothing is ever overwritten.
    fs::create_dir(&directory)
        .map_err(|error| format!("cannot make {}: {error}", directory.display()))?;
    println!("Made {}:\n", directory.display());
    for (file, text, about) in STARTER {
        fs::write(directory.join(file), text)?;
        println!("  {file:<14} {about}");
    }
    println!("\nOpen it with `pocketop --frontend {name}`. It needs Node.js 22.18 or newer.");
    if let Some(config) = Ui::user_file() {
        println!(
            "To always open it, put this into {}:\n\n  [ui]\n  frontend = \"{name}\"",
            config.display()
        );
    }
    println!("\nHow it works: https://pocketop.damnlabs.com/docs/frontends");
    Ok(())
}
