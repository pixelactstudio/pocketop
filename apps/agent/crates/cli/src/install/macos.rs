//! launchd. The agent runs as the user who installs it, so root never touches what this user
//! could change: with Homebrew, much of /usr/local belongs to a user.

use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt, lchown};
use std::path::Path;
use std::process::Command;

use super::{Docker, advice, confirm_purge, shortcut};
use crate::{Result, client};

const PROGRAM: &str = "/usr/local/bin/pocketop";
const SHORTCUT: &str = "/usr/local/bin/pkt";
const CONFIG_DIR: &str = "/usr/local/etc/pocketop";
const STATE_DIR: &str = "/usr/local/var/pocketop";
const SERVICE: &str = "system/dev.pocketop.agent";
const PLIST: &str = "/Library/LaunchDaemons/dev.pocketop.agent.plist";

pub fn install(helper: bool, owner: Option<&str>) -> Result {
    if helper {
        return Err("there is no helper for macOS".into());
    }
    require_root(if helper {
        "install --helper"
    } else {
        "install"
    })?;
    // `--owner` wins. Without it, whoever upgrades must not take the agent over.
    let current = fs::read_to_string(PLIST).ok();
    let user: u32 = match owner.or_else(|| owner_in(current.as_deref()?)) {
        // By name or number. `id` fails when there is no such user.
        Some(user) => output("/usr/bin/id", &["-u", "--", user])?.parse()?,
        None => std::env::var("SUDO_UID")
            .ok()
            .and_then(|id| id.parse().ok())
            .unwrap_or(0),
    };
    if user == 0 {
        return Err(
            "the agent runs as a user, not as root. Run this with sudo from your own \
             account, or name a user with --owner"
                .into(),
        );
    }
    let name = output("/usr/bin/id", &["-un", "--", &user.to_string()])?;

    let running = std::env::current_exe()?.canonicalize()?;
    let running = running
        .to_str()
        .ok_or("the path of this program is no text")?;
    for parent in ["/usr/local/bin", "/usr/local/etc", "/usr/local/var"] {
        fs::create_dir_all(parent)?;
    }
    let program = match running.split_once("/Cellar/") {
        // From Homebrew, which replaces and removes it. This path stays the same after upgrades.
        Some((homebrew, _)) => format!("{homebrew}/opt/pocketop/bin/pocketop"),
        None => {
            let new = format!("{PROGRAM}.new");
            remove(&new)?;
            fs::write(&new, fs::read(running)?)?;
            fs::set_permissions(&new, fs::Permissions::from_mode(0o755))?;
            fs::rename(&new, PROGRAM)?;
            PROGRAM.into()
        }
    };
    if create_directory(CONFIG_DIR)? {
        let config = format!("{CONFIG_DIR}/config.toml");
        fs::write(&config, pocketop_config::TEMPLATE)?;
        lchown(&config, Some(user), None)?;
        lchown(CONFIG_DIR, Some(user), None)?;
    }
    if create_directory(STATE_DIR)? {
        lchown(STATE_DIR, Some(user), None)?;
    }
    if owner.is_some() {
        // What a former owner left behind. `-P` follows no links.
        let id = user.to_string();
        output("/usr/sbin/chown", &["-R", "-P", &id, CONFIG_DIR, STATE_DIR])?;
    }
    fs::write(PLIST, plist(&name, &program))?;
    let _ = output("/bin/launchctl", &["bootout", SERVICE]);
    output("/bin/launchctl", &["bootstrap", "system", PLIST])?;
    client::run(client::wait_for_agent())?;
    println!(
        "The agent is running as {name}. `pocketop` opens the interface, and first asks what you want to \
         set up."
    );
    // Homebrew makes its own.
    if program == PROGRAM {
        shortcut::add(Path::new(SHORTCUT), Path::new(PROGRAM));
    }
    Ok(())
}

pub fn uninstall(purge: bool) -> Result {
    require_root(if purge {
        "uninstall --purge"
    } else {
        "uninstall"
    })?;
    if purge {
        confirm_purge(&[CONFIG_DIR, STATE_DIR])?;
    }
    let user = std::env::var("SUDO_UID")
        .ok()
        .and_then(|id| id.parse().ok());
    super::turn_off_page(user.unwrap_or(0));
    let _ = output("/bin/launchctl", &["bootout", SERVICE]);
    remove(PLIST)?;
    // A link there belongs to Homebrew.
    if fs::symlink_metadata(PROGRAM).is_ok_and(|found| found.is_file()) {
        remove(PROGRAM)?;
    }
    shortcut::remove(Path::new(SHORTCUT))?;
    if purge {
        remove(CONFIG_DIR)?;
        remove(STATE_DIR)?;
    } else {
        println!(
            "Config and history stay. To delete them too:\n\
             sudo rm -r {CONFIG_DIR} {STATE_DIR}"
        );
    }
    println!("The agent is gone.");
    Ok(())
}

pub fn start() -> Result {
    require_root("start")?;
    if !installed() {
        return Err(format!("the agent is not installed. {}", advice("install")).into());
    }
    output("/bin/launchctl", &["bootstrap", "system", PLIST]).map(drop)
}

pub fn stop() -> Result {
    require_root("stop")?;
    output("/bin/launchctl", &["bootout", SERVICE]).map(drop)
}

pub fn installed() -> bool {
    Path::new(PLIST).exists()
}

/// Whether this program is the one that `install` put there, with the agent.
pub fn is_installed_one() -> Result<bool> {
    let program = fs::canonicalize(PROGRAM).ok();
    Ok(installed() && program == Some(std::env::current_exe()?.canonicalize()?))
}

/// The program that the agent runs.
pub fn program_of_agent() -> Result<String> {
    Ok(PROGRAM.into())
}

/// Whether somebody stopped the agent.
pub fn is_switched_off() -> bool {
    output("/bin/launchctl", &["print", SERVICE]).is_err()
}

pub fn package_manager(_: &Path) -> Option<&'static str> {
    None
}

pub fn set_automatic_updates(_: bool) -> Result {
    Err("there are no automatic updates on macOS. Use `pocketop update`".into())
}

/// The agent runs as the user, who can use Docker anyway.
pub fn docker() -> Docker {
    let own = std::env::home_dir().map(|home| home.join(".docker/run/docker.sock"));
    let is_there =
        Path::new("/var/run/docker.sock").exists() || own.is_some_and(|own| own.exists());
    if installed() && is_there {
        Docker::Open
    } else {
        Docker::Absent
    }
}

pub fn allow_docker() -> Result {
    Ok(())
}

pub fn has_helper() -> bool {
    false
}

pub fn log() -> &'static str {
    "/usr/local/var/pocketop/agent.log"
}

/// Whom the agent runs as.
fn owner_in(plist: &str) -> Option<&str> {
    let (_, rest) = plist.split_once("<key>UserName</key><string>")?;
    Some(rest.split_once("</string>")?.0)
}

fn plist(user: &str, program: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>dev.pocketop.agent</string>
  <key>ProgramArguments</key><array><string>{program}</string><string>agent</string></array>
  <key>UserName</key><string>{user}</string>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>StandardErrorPath</key><string>{STATE_DIR}/agent.log</string>
  <key>Umask</key><integer>63</integer>
</dict>
</plist>
"#
    )
}

fn require_root(command: &str) -> Result {
    // SAFETY: geteuid cannot fail and touches no memory.
    if unsafe { libc::geteuid() } == 0 {
        Ok(())
    } else {
        Err(format!("this needs root. {}", advice(command)).into())
    }
}

/// False when it was there already.
fn create_directory(path: &str) -> io::Result<bool> {
    match DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if fs::symlink_metadata(path)?.is_dir() {
                Ok(false)
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    }
}

fn remove(path: &str) -> io::Result<()> {
    let result = match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn output(program: &str, arguments: &[&str]) -> Result<String> {
    let output = Command::new(program).args(arguments).output()?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{program}: {}", text.trim()).into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
