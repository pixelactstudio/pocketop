//! systemd.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{
    DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, chown, fchown,
};
use std::path::Path;
use std::process::Command;
use std::{env, fmt};

use super::{Docker, advice, confirm_purge, shortcut};
use crate::{Result, client};

const PROGRAM: &str = "/usr/local/bin/pocketop";
/// Where packages put it. They also replace and remove it.
const PACKAGED: &str = "/usr/bin/pocketop";
/// Also for packages. In /usr/bin, `pacman` would refuse to install when there is another `pkt`.
const SHORTCUT: &str = "/usr/local/bin/pkt";
const CONFIG_DIR: &str = "/etc/pocketop";
const STATE_DIR: &str = "/var/lib/pocketop";
const UNIT_DIR: &str = "/etc/systemd/system";
const USER: &str = "pocketop";
const DOCKER: &str = "docker";

const UNITS: [(&str, &str); 2] = [
    ("pocketop.socket", include_str!("systemd/pocketop.socket")),
    ("pocketop.service", include_str!("systemd/pocketop.service")),
];
const HELPER_UNITS: [(&str, &str); 2] = [
    (
        "pocketop-helper.socket",
        include_str!("systemd/pocketop-helper.socket"),
    ),
    (
        "pocketop-helper.service",
        include_str!("systemd/pocketop-helper.service"),
    ),
];

/// Only after `pocketop update --automatic on`.
const UPDATE_UNITS: [(&str, &str); 2] = [
    (
        "pocketop-update.timer",
        include_str!("systemd/pocketop-update.timer"),
    ),
    (
        "pocketop-update.service",
        include_str!("systemd/pocketop-update.service"),
    ),
];

/// One change to the system. `Display` tells the user about it.
#[derive(Debug, PartialEq)]
enum Step {
    /// The system account that the agent runs as.
    CreateUser,
    DeleteUser,
    AllowDocker,
    CopyProgram,
    /// For the config: root owns it, and the group of the agent may read it.
    CreateConfig,
    WriteUnit(&'static str, String),
    /// Files, and directories with everything in them.
    Remove(String),
    Systemctl(Vec<&'static str>),
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CreateUser => write!(f, "create the system user {USER}"),
            Self::DeleteUser => write!(f, "delete the system user {USER}"),
            Self::AllowDocker => write!(f, "add the user {USER} to the group {DOCKER}"),
            Self::CopyProgram => write!(f, "copy this program to {PROGRAM}"),
            Self::CreateConfig => write!(f, "create {CONFIG_DIR}/config.toml, if there is none"),
            Self::WriteUnit(name, _) => write!(f, "write {UNIT_DIR}/{name}"),
            Self::Remove(path) => write!(f, "remove {path}"),
            Self::Systemctl(arguments) => write!(f, "systemctl {}", arguments.join(" ")),
        }
    }
}

fn install_steps(packaged: bool, owner: u32, helper: bool) -> Vec<Step> {
    let program = if packaged { PACKAGED } else { PROGRAM };
    let mut steps = vec![Step::CreateUser, Step::CreateConfig];
    if packaged {
        // One from the install script. It would be found first, and stay old.
        steps.push(Step::Remove(PROGRAM.into()));
    } else {
        steps.push(Step::CopyProgram);
    }
    let mut units = UNITS.to_vec();
    if helper {
        units.extend(HELPER_UNITS);
    }
    for (name, text) in &units {
        let text = text
            .replace("{program}", program)
            .replace("{owner}", &owner.to_string());
        steps.push(Step::WriteUnit(name, text));
    }
    let names: Vec<_> = units.iter().map(|(name, _)| *name).collect();
    let enabled = enabled(&names);
    steps.push(Step::Systemctl(vec!["daemon-reload"]));
    steps.push(Step::Systemctl([&["enable"], &enabled[..]].concat()));
    // Not `restart`: systemd refuses to restart a socket while its service runs.
    steps.push(Step::Systemctl([&["stop"], &names[..]].concat()));
    steps.push(Step::Systemctl([&["start"], &enabled[..]].concat()));
    steps
}

/// The helper only starts when the agent asks it, and updates when their timer does, so there is
/// nothing to enable or disable.
fn enabled(units: &[&'static str]) -> Vec<&'static str> {
    let is_enabled =
        |name: &&str| !["pocketop-helper.service", "pocketop-update.service"].contains(name);
    units.iter().copied().filter(is_enabled).collect()
}

/// Those of the units that are there.
fn present(units: &[(&'static str, &str)]) -> Vec<&'static str> {
    let names = units.iter().map(|(name, _)| *name);
    names.filter(|name| unit_exists(name)).collect()
}

fn remove_units(present: &[&'static str]) -> Vec<Step> {
    if present.is_empty() {
        return Vec::new();
    }
    let mut steps = vec![
        Step::Systemctl([&["stop"], present].concat()),
        Step::Systemctl([&["disable"], &enabled(present)[..]].concat()),
    ];
    let files = present.iter().map(|name| format!("{UNIT_DIR}/{name}"));
    steps.extend(files.map(Step::Remove));
    steps.push(Step::Systemctl(vec!["daemon-reload"]));
    steps
}

fn uninstall_steps(present: &[&'static str], packaged: bool, purge: bool) -> Vec<Step> {
    let mut steps = remove_units(present);
    for directory in ["/run/pocketop", "/run/pocketop-helper"] {
        steps.push(Step::Remove(directory.into()));
    }
    if !packaged {
        steps.push(Step::Remove(PROGRAM.into()));
    }
    if purge {
        steps.push(Step::Remove(CONFIG_DIR.into()));
        steps.push(Step::Remove(STATE_DIR.into()));
        steps.push(Step::DeleteUser);
    }
    steps
}

pub fn install(helper: bool, owner: Option<&str>) -> Result {
    let mut command = String::from("install");
    if helper {
        command.push_str(" --helper");
    }
    if let Some(user) = owner {
        command = format!("{command} --owner {user}");
    }
    require(&command)?;
    let owner = owner_of(owner, current_owner())?;
    // Without --helper, an upgrade keeps the helper that is there.
    let helper = helper || has_helper();
    let packaged = is_packaged()?;
    if packaged {
        // From now on, the package manager does that.
        perform(&remove_units(&present(&UPDATE_UNITS)))?;
    }
    perform(&install_steps(packaged, owner, helper))?;
    client::run(client::wait_for_agent())?;
    println!(
        "\nThe agent is running. {} and root can use it.\n\
         `pocketop` opens the interface, and first asks what you want to set up.\n\
         `pocketop status` shows what the agent does.",
        name_of(owner)
    );
    let program = if packaged { PACKAGED } else { PROGRAM };
    shortcut::add(Path::new(SHORTCUT), Path::new(program));
    Ok(())
}

pub fn uninstall(purge: bool) -> Result {
    require(if purge {
        "uninstall --purge"
    } else {
        "uninstall"
    })?;
    let packaged = is_packaged()?;
    if purge {
        confirm_purge(&[CONFIG_DIR, STATE_DIR])?;
    }
    super::turn_off_page(invoking_user()?);
    let present = present(&[UNITS, HELPER_UNITS, UPDATE_UNITS].concat());
    perform(&uninstall_steps(&present, packaged, purge))?;
    shortcut::remove(Path::new(SHORTCUT))?;
    if packaged {
        println!("\nRemove the package to delete the program as well.");
    }
    if !purge {
        println!(
            "\nConfig and history stay, with the user {USER} they belong to. To delete them too:\n\
             sudo rm -r {CONFIG_DIR} {STATE_DIR}; sudo userdel {USER}"
        );
    }
    Ok(())
}

pub fn start() -> Result {
    require("start")?;
    if !installed() {
        return Err(format!("the agent is not installed. {}", advice("install")).into());
    }
    perform(&[Step::Systemctl(vec![
        "start",
        "pocketop.socket",
        "pocketop.service",
    ])])
}

pub fn stop() -> Result {
    require("stop")?;
    // With only the service stopped, the next client would start it again.
    perform(&[Step::Systemctl(vec![
        "stop",
        "pocketop.socket",
        "pocketop.service",
    ])])
}

pub fn installed() -> bool {
    unit_exists("pocketop.service")
}

/// Whether this program is the one that `install` put there, with the agent.
pub fn is_installed_one() -> Result<bool> {
    // Some systems have a link in place of /usr/local.
    let program = fs::canonicalize(PROGRAM).ok();
    Ok(installed() && program == Some(fs::read_link("/proc/self/exe")?))
}

/// The program that the agent runs.
pub fn program_of_agent() -> Result<String> {
    let packaged = Path::new(PACKAGED).exists();
    Ok(if packaged { PACKAGED } else { PROGRAM }.into())
}

/// Whether somebody stopped or disabled the agent. One that failed is still wanted.
pub fn is_switched_off() -> bool {
    let state = |question: &str| {
        let answer = Command::new("systemctl")
            .args([question, "pocketop.service"])
            .env("PATH", "/usr/bin:/bin")
            .output();
        // It also ends with an error when the answer is no.
        answer.map_or(String::new(), |output| {
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        })
    };
    ["disabled", "masked"].contains(&&*state("is-enabled")) || state("is-active") == "inactive"
}

pub fn package_manager(program: &Path) -> Option<&'static str> {
    if program != PACKAGED {
        return None;
    }
    Some(if Path::new("/var/lib/dpkg/info/pocketop.list").exists() {
        "sudo apt update && sudo apt install --only-upgrade pocketop"
    } else if Path::new("/etc/pacman.conf").exists() {
        "sudo pacman -Syu"
    } else if Path::new("/usr/bin/zypper").exists() {
        "sudo zypper refresh && sudo zypper update pocketop"
    } else {
        "sudo dnf upgrade --refresh pocketop"
    })
}

pub fn set_automatic_updates(on: bool) -> Result {
    require(if on {
        "update --automatic on"
    } else {
        "update --automatic off"
    })?;
    let mut steps = remove_units(&present(&UPDATE_UNITS));
    if on {
        steps.extend(UPDATE_UNITS.map(|(name, text)| Step::WriteUnit(name, text.into())));
        steps.push(Step::Systemctl(vec!["daemon-reload"]));
        steps.push(Step::Systemctl(vec!["enable", "--now", UPDATE_UNITS[0].0]));
    }
    perform(&steps)
}

pub fn docker() -> Docker {
    // With this variable, another agent is meant than the one of the system.
    if !installed() || env::var_os("POCKETOP_SOCKET").is_some() {
        return Docker::Absent;
    }
    let group = fs::metadata("/run/docker.sock").map(|socket| socket.gid().to_string());
    let name = group.map(|group| output("getent", &["group", &group]).unwrap_or_default());
    // Any other group, such as that of root, can allow much more than Docker.
    if !name.is_ok_and(|name| name.split(':').next() == Some(DOCKER)) {
        return Docker::Absent;
    }
    let groups = output("id", &["-nG", USER]).unwrap_or_default();
    if groups.split(' ').any(|group| group == DOCKER) {
        Docker::Open
    } else {
        Docker::Closed
    }
}

/// Asks for the password when this is not root.
pub fn allow_docker() -> Result {
    let command = "setup --docker";
    // SAFETY: geteuid cannot fail and touches no memory.
    if unsafe { libc::geteuid() } != 0 {
        println!("This needs root, so sudo may ask for your password.");
        let status = Command::new("sudo")
            .arg(env::current_exe()?)
            .args(command.split(' '))
            .status();
        return match status {
            Ok(status) if status.success() => Ok(()),
            _ => Err(format!("the agent got no access to Docker. {}", advice(command)).into()),
        };
    }
    require(command)?;
    perform(&[
        Step::AllowDocker,
        // A process keeps the groups that it started with.
        Step::Systemctl(vec!["restart", "pocketop.service"]),
    ])?;
    client::run(client::wait_for_agent())
}

pub fn has_helper() -> bool {
    unit_exists("pocketop-helper.socket")
}

pub fn log() -> &'static str {
    "journalctl -u pocketop"
}

fn unit_exists(name: &str) -> bool {
    Path::new(UNIT_DIR).join(name).exists()
}

/// Root and systemd.
fn require(command: &str) -> Result {
    // SAFETY: geteuid cannot fail and touches no memory.
    if unsafe { libc::geteuid() } != 0 {
        return Err(format!("this needs root. {}", advice(command)).into());
    }
    if !Path::new("/run/systemd/system").exists() {
        return Err(
            "this system does not run systemd. Start `pocketop agent` with the service manager \
             you use. See docs/install.md"
                .into(),
        );
    }
    Ok(())
}

fn is_packaged() -> io::Result<bool> {
    Ok(fs::read_link("/proc/self/exe")? == Path::new(PACKAGED))
}

/// Who may use the agent now, if it is installed.
fn current_owner() -> Option<u32> {
    owner_in(&fs::read_to_string(format!("{UNIT_DIR}/pocketop.socket")).ok()?)
}

fn owner_in(unit: &str) -> Option<u32> {
    unit.lines()
        .find_map(|line| line.strip_prefix("SocketUser="))?
        .trim()
        .parse()
        .ok()
}

/// Who gets the socket. `--owner` wins.
fn owner_of(named: Option<&str>, current: Option<u32>) -> Result<u32> {
    match (named, current) {
        // By name or number. `id` fails when there is no such user.
        (Some(user), _) => Ok(output("id", &["-u", "--", user])?.parse()?),
        // Whoever upgrades must not take the access away from the owner.
        (None, Some(owner)) if owner != 0 => Ok(owner),
        (None, _) => invoking_user(),
    }
}

/// The user behind sudo, pkexec or doas, or root. A number, so nothing else can get into the
/// unit through the environment.
fn invoking_user() -> Result<u32> {
    for name in ["SUDO_UID", "PKEXEC_UID"] {
        if let Ok(id) = env::var(name) {
            return Ok(id.parse()?);
        }
    }
    match env::var("DOAS_USER") {
        Ok(name) => Ok(output("id", &["-u", "--", &name])?.parse()?),
        Err(_) => Ok(0),
    }
}

fn name_of(user: u32) -> String {
    output("id", &["-un", "--", &user.to_string()]).unwrap_or_else(|_| format!("User {user}"))
}

fn perform(steps: &[Step]) -> Result {
    for step in steps {
        println!("{step}");
        execute(step).map_err(|error| format!("could not {step}: {error}"))?;
    }
    Ok(())
}

fn execute(step: &Step) -> Result {
    match step {
        Step::CreateUser => create_user(),
        Step::DeleteUser => {
            if output("id", &["-u", USER]).is_ok() {
                output("userdel", &[USER])?;
            }
            Ok(())
        }
        Step::AllowDocker => output("usermod", &["-aG", DOCKER, USER]).map(drop),
        Step::CopyProgram => {
            // Reads the program that is running, even if its path leads elsewhere by now.
            let program = fs::read("/proc/self/exe")?;
            Ok(replace(Path::new(PROGRAM), &program, 0o755)?)
        }
        Step::CreateConfig => {
            let group = output("id", &["-g", USER])?.parse()?;
            Ok(create_config(Path::new(CONFIG_DIR), group)?)
        }
        Step::WriteUnit(name, text) => Ok(replace(
            &Path::new(UNIT_DIR).join(name),
            text.as_bytes(),
            0o644,
        )?),
        Step::Remove(path) => Ok(remove(Path::new(path))?),
        Step::Systemctl(arguments) => output("systemctl", arguments).map(drop),
    }
}

fn create_user() -> Result {
    if let Ok(id) = output("id", &["-u", USER]) {
        // A person with this name could reach the helper and all records.
        if id.parse::<u32>()? >= 1000 {
            return Err(format!("{USER} exists already, and is no system user").into());
        }
        return Ok(());
    }
    output(
        "useradd",
        &[
            "--system",
            "--user-group",
            "--no-create-home",
            "--home-dir",
            STATE_DIR,
            "--shell",
            "/usr/sbin/nologin",
            USER,
        ],
    )
    .map(drop)
}

/// Writes the documented defaults. An existing file is left alone.
fn create_config(directory: &Path, group: u32) -> io::Result<()> {
    match fs::DirBuilder::new().mode(0o750).create(directory) {
        Ok(()) => {
            chown(directory, None, Some(group))?;
            // Again, because the umask may have taken the group its rights.
            fs::set_permissions(directory, fs::Permissions::from_mode(0o750))?;
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(directory.join("config.toml"));
    let mut file = match file {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
        file => file?,
    };
    file.write_all(pocketop_config::TEMPLATE.as_bytes())?;
    fchown(&file, None, Some(group))?;
    // Only now, so the wrong group never has access. The mode also ignores the umask this way.
    file.set_permissions(fs::Permissions::from_mode(0o640))
}

/// Replaces a file in one go. It is never missing or half written, and a program that is running
/// can be replaced too.
fn replace(path: &Path, content: &[u8], mode: u32) -> io::Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    remove(Path::new(&new))?;
    let mut file = OpenOptions::new()
        .write(true)
        // Also refuses to follow a link.
        .create_new(true)
        .mode(0o600)
        .open(&new)?;
    file.write_all(content)?;
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    file.sync_all()?;
    fs::rename(&new, path)
}

/// Never follows a link: it removes the link itself.
fn remove(path: &Path) -> io::Result<()> {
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

/// What a program of the system prints.
fn output(program: &str, arguments: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .args(arguments)
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{program}: {}", text.trim()).into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn directory(name: &str) -> std::path::PathBuf {
        let path = env::temp_dir().join(format!("pocketop-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn unit<'a>(steps: &'a [Step], name: &str) -> &'a str {
        steps
            .iter()
            .find_map(|step| match step {
                Step::WriteUnit(unit, text) if *unit == name => Some(text.as_str()),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn install_gives_the_socket_to_one_user() {
        let steps = install_steps(false, 1000, false);
        assert_eq!(owner_in(unit(&steps, "pocketop.socket")), Some(1000));
        assert!(unit(&steps, "pocketop.socket").contains("SocketMode=0600"));
        assert!(
            unit(&steps, "pocketop.service").contains("ExecStart=/usr/local/bin/pocketop agent")
        );
        let place = |wanted: &Step| steps.iter().position(|step| step == wanted).unwrap();
        // The config belongs to the group of the user, and a running program is only stopped
        // once everything is in place.
        assert!(place(&Step::CreateUser) < place(&Step::CreateConfig));
        let stop = Step::Systemctl(vec!["stop", "pocketop.socket", "pocketop.service"]);
        assert_eq!(place(&stop), steps.len() - 2);
        assert!(!format!("{steps:?}").contains("helper"));
    }

    #[test]
    fn the_named_owner_wins_and_has_to_exist() {
        let owner = |named| owner_of(named, Some(1000));
        assert_eq!(owner(None).unwrap(), 1000);
        assert_eq!(owner(Some("root")).unwrap(), 0);
        assert_eq!(owner(Some("0")).unwrap(), 0);
        for unknown in ["no-such-user-of-pocketop", "4000000000", "", "-u"] {
            assert!(owner(Some(unknown)).is_err(), "{unknown}");
        }
    }

    #[test]
    fn units_have_no_open_places() {
        for (step, packaged) in
            [(false, false), (true, true)]
                .into_iter()
                .flat_map(|(packaged, helper)| {
                    install_steps(packaged, 0, helper)
                        .into_iter()
                        .map(move |step| (step, packaged))
                })
        {
            if let Step::WriteUnit(name, text) = &step {
                assert!(!text.contains(['{', '}']), "{name}");
                assert_eq!(
                    text.contains(PROGRAM),
                    !packaged && name.ends_with("service")
                );
            }
            assert!(!packaged || step != Step::CopyProgram);
            let removes = step == Step::Remove(PROGRAM.into());
            assert!(packaged || !removes, "it was just put there");
        }
    }

    #[test]
    fn uninstall_deletes_records_only_when_asked() {
        let present = ["pocketop.socket", "pocketop.service"];
        let steps = uninstall_steps(&present, false, false);
        let removes = |steps: &[Step], path: &str| steps.contains(&Step::Remove(path.into()));
        assert!(removes(&steps, "/etc/systemd/system/pocketop.service"));
        assert!(removes(&steps, PROGRAM));
        assert!(!removes(&steps, CONFIG_DIR) && !removes(&steps, STATE_DIR));
        assert!(!steps.contains(&Step::DeleteUser));

        let steps = uninstall_steps(&present, true, true);
        assert!(removes(&steps, CONFIG_DIR) && removes(&steps, STATE_DIR));
        assert!(steps.contains(&Step::DeleteUser));
        assert!(!removes(&steps, PROGRAM), "the package owns it");
    }

    #[test]
    fn links_are_replaced_and_never_followed() {
        let directory = directory("links");
        let precious = directory.join("precious");
        fs::write(&precious, "keep").unwrap();
        let target = directory.join("target");
        symlink(&precious, &target).unwrap();
        symlink(&precious, directory.join("target.new")).unwrap();
        replace(&target, b"new", 0o755).unwrap();
        let found = fs::symlink_metadata(&target).unwrap();
        assert!(found.is_file() && found.mode() & 0o777 == 0o755);

        let inside = directory.join("inside");
        fs::create_dir(&inside).unwrap();
        fs::write(inside.join("precious"), "keep").unwrap();
        let link = directory.join("link");
        symlink(&inside, &link).unwrap();
        remove(&link).unwrap();
        remove(&link).unwrap();
        assert_eq!(fs::read_to_string(inside.join("precious")).unwrap(), "keep");
        assert_eq!(fs::read_to_string(&precious).unwrap(), "keep");
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn an_existing_config_is_kept() {
        let directory = directory("config");
        let group = fs::metadata(&directory).unwrap().gid();
        let config = directory.join("new/config.toml");
        create_config(&directory.join("new"), group).unwrap();
        assert_eq!(
            fs::read_to_string(&config).unwrap(),
            pocketop_config::TEMPLATE
        );
        assert_eq!(fs::metadata(&config).unwrap().mode() & 0o777, 0o640);
        fs::write(&config, "mine").unwrap();
        create_config(&directory.join("new"), group).unwrap();
        assert_eq!(fs::read_to_string(&config).unwrap(), "mine");
        fs::remove_dir_all(directory).unwrap();
    }
}
