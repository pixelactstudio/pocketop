//! `pocketop update`.

use std::env::{self, consts::EXE_SUFFIX};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use pocketop_daemon::updates;

use crate::release::{self, NIGHTLY, Release};
use crate::{Result, install};

const OWN: &str = env!("CARGO_PKG_VERSION");

pub fn update(only_check: bool) -> Result {
    let package = install::package_manager()?;
    let is_of_agent = install::is_installed_one()?;
    // There can be a copy for one user, and another one that the agent runs.
    let mention_agent = || {
        if package.is_none() && !is_of_agent && install::installed() {
            println!(
                "The agent runs another copy. This updates that one: {} update",
                install::program_of_agent()?
            );
        }
        Ok(())
    };
    let tag = if NIGHTLY {
        println!("This is the nightly build {OWN}. A new one comes every night.");
        "nightly".to_owned()
    } else if let Some(newer) = updates::newer()? {
        println!("{newer} is out. This is {OWN}.");
        format!("v{newer}")
    } else {
        println!("This is {OWN}, the newest release.");
        return mention_agent();
    };
    if let Some((command, for_agent)) = package {
        // The repositories only have releases.
        if NIGHTLY {
            println!("Get its package from {}/tag/nightly", updates::RELEASES);
        } else {
            println!("It is installed as a package. This updates it:\n\n  {command}\n");
            println!(
                "If that finds nothing, add the repository first: \
                 https://pocketop.damnlabs.com/docs/install"
            );
            if let Some(command) = for_agent.filter(|_| install::installed()) {
                println!("\nThen update the agent, as administrator:\n\n  {command}");
            }
        }
        return Ok(());
    }
    if only_check {
        println!("Get it with `pocketop update`.");
        return Ok(());
    }

    if is_of_agent && install::is_switched_off() {
        println!(
            "The agent is stopped, and an update would start it. So nothing was changed. {}",
            install::advice("start")
        );
        return Ok(());
    }
    let program = env::current_exe()?;
    let program = if cfg!(windows) {
        // `tar` does not know the form that Windows gives to resolved paths.
        program
    } else {
        program.canonicalize()?
    };
    let work = Work::new(&program)?;
    let name = format!("pocketop-{}", release::target());
    let archive = Release::of(&tag)?.download(&format!("{name}.{}", release::ARCHIVE))?;
    release::unpack(&archive, &work.0)?;
    let new = work.0.join(name).join(format!("pocketop{EXE_SUFFIX}"));
    if NIGHTLY {
        let version = Command::new(&new).arg("--version").output()?;
        if String::from_utf8_lossy(&version.stdout).trim_end() == format!("pocketop {OWN}") {
            println!("There is no newer one yet.");
            return Ok(());
        }
    }
    if is_of_agent {
        run_install(&new)
    } else {
        replace(&program, &fs::read(&new)?)?;
        println!("Updated {}.", program.display());
        mention_agent()
    }
}

/// The new version knows best what it needs. It keeps config, history, devices and the helper.
fn run_install(new: &Path) -> Result {
    #[cfg(unix)]
    // SAFETY: geteuid cannot fail and touches no memory.
    let mut command = if unsafe { libc::geteuid() } != 0 {
        println!("Installing it needs root, so sudo may ask for your password.");
        let mut command = Command::new("sudo");
        command.arg(new);
        command
    } else {
        Command::new(new)
    };
    #[cfg(not(unix))]
    let mut command = Command::new(new);
    let status = command.arg("install").status().map_err(|error| {
        let program = command.get_program().display();
        format!(
            "cannot start {program}: {error}. {}",
            install::advice("update")
        )
    })?;
    if status.success() {
        Ok(())
    } else {
        Err("the new version could not be installed. See above".into())
    }
}

/// In one step, so that a full disk leaves the old one.
pub fn replace(program: &Path, content: &[u8]) -> Result {
    let failed = |error| format!("cannot replace {}: {error}", program.display());
    let new = program.with_extension("new");
    let _ = fs::remove_file(&new);
    let written = (|| {
        // Never through a link that somebody else put there.
        let mut file = fs::File::create_new(&new)?;
        file.write_all(content)?;
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        file.sync_all()?;
        drop(file);
        if cfg!(windows) && program.exists() {
            remove_old(program);
            // A program that runs cannot be replaced, but it can be renamed. An older one can still
            // run too, so each gets a name of its own.
            let old = program.with_extension(format!("{}.old", std::process::id()));
            fs::rename(program, &old)?;
            return fs::rename(&new, program).inspect_err(|_| {
                let _ = fs::rename(&old, program);
            });
        }
        fs::rename(&new, program)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&new);
    }
    Ok(written.map_err(failed)?)
}

/// What [`replace`] left on Windows. One that still runs stays until the next time.
pub fn remove_old(program: &Path) {
    let (Some(directory), Some(name)) = (program.parent(), program.file_stem()) else {
        return;
    };
    let start = format!("{}.", name.display());
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&start) && name.ends_with(".old") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// A folder for the download, that nobody else can write to. What is in it may run as root.
struct Work(PathBuf);

impl Work {
    fn new(program: &Path) -> Result<Self> {
        // On Windows everybody may add files to folders in the temporary one of the system, but not
        // to the one of the program.
        let parent = if cfg!(windows) {
            program
                .parent()
                .ok_or("this program is in no folder")?
                .into()
        } else {
            env::temp_dir()
        };
        let path = parent.join(format!("pocketop-update-{}", std::process::id()));
        #[cfg_attr(not(unix), expect(unused_mut))]
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path).map_err(|error| {
            if error.kind() == ErrorKind::PermissionDenied {
                format!("this needs more rights. {}", install::advice("update"))
            } else {
                format!("cannot make {}: {error}", path.display())
            }
        })?;
        Ok(Self(path))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn set_automatic(on: bool) -> Result {
    if on {
        if install::package_manager()?.is_some() {
            return Err(
                "it is installed as a package, and updates come with those of the system".into(),
            );
        }
        if !install::is_installed_one()? {
            return Err(format!(
                "this only works with the agent, from the program that it uses. {}",
                install::advice("install")
            )
            .into());
        }
    }
    install::set_automatic_updates(on)?;
    if on {
        println!("\nNew releases are installed every night, without asking.");
    } else {
        println!("Nothing is installed without asking.");
    }
    Ok(())
}
