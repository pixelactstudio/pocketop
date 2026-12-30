//! Pairs devices, and changes what they may do.

use std::fs;
use std::io::{self, IsTerminal, stdout};
use std::time::{Duration, Instant};

use pocketop_core::now;
use pocketop_core::protocol::{
    Device, PairingNetwork, PairingOptions, Permissions, Reply, Request,
};
use pocketop_ipc::Client;
use pocketop_remote::tailscale;
use pocketop_tui::prompt::{self, Choice};
use qrcode::render::unicode::Dense1x2;
use qrcode::{EcLevel, QrCode};
use tokio::time::sleep;

use crate::client::{
    call, call_or_elevate, clean, connect, duration, print_json, table, unexpected,
};
use crate::{Result, face, install};

struct Right {
    /// Of `devices allow`. `pair` has the same with `allow-` in front.
    flag: &'static str,
    name: &'static str,
    hint: &'static str,
    of: fn(&mut Permissions) -> &mut bool,
}

const RIGHTS: [Right; 6] = [
    Right {
        flag: "kill",
        name: "End processes",
        hint: "needs the helper",
        of: |permissions| &mut permissions.kill,
    },
    Right {
        flag: "services",
        name: "Restart services",
        hint: "needs the helper",
        of: |permissions| &mut permissions.services,
    },
    Right {
        flag: "alerts",
        name: "Change alerts",
        hint: "rules, receivers and quiet hours",
        of: |permissions| &mut permissions.alerts,
    },
    Right {
        flag: "logs",
        name: "Read the log",
        hint: "of the whole system, which can hold passwords",
        of: |permissions| &mut permissions.logs,
    },
    Right {
        flag: "settings",
        name: "Change what is recorded",
        hint: "and for how long, which can delete history",
        of: |permissions| &mut permissions.settings,
    },
    Right {
        flag: "invite",
        name: "Let your other devices in",
        hint: "with at most its own rights, and remove them",
        of: |permissions| &mut permissions.invite,
    },
];

const STOPPED: &str = "stopped, and nothing was changed";

pub async fn list(json: bool) -> Result {
    let devices = devices(&mut connect().await?).await?;
    if json {
        return print_json(&devices);
    }
    if devices.is_empty() {
        println!("No paired devices. Pair one with `pocketop pair`.");
        return Ok(());
    }
    let mut rows = vec![["ID", "NAME", "MAY", "LAST SEEN"].map(String::from)];
    rows.extend(devices.into_iter().map(|device| {
        let seen = last_seen(&device);
        let name = match &device.person {
            Some(person) => format!("{} ({person})", device.name),
            None => device.name,
        };
        [device.id, name, allowed(device.permissions), seen]
    }));
    print!("{}", table(&rows));
    Ok(())
}

/// Pick a device, then what to do with it. Without a terminal, only the list.
pub async fn menu() -> Result {
    if !prompt::can_ask() {
        return list(false).await;
    }
    loop {
        let mut agent = connect().await?;
        let devices = devices(&mut agent).await?;
        // Those that are not paired follow the config file.
        let devices: Vec<_> = devices.into_iter().filter(is_paired).collect();
        let mut choices: Vec<_> = devices.iter().map(choice).collect();
        choices.push(simple("Pair a new device", ""));
        choices.push(simple("Done", ""));
        let question = if devices.is_empty() {
            "No paired devices yet."
        } else {
            "Your devices:"
        };
        let Some(chosen) = prompt::one(question, &mut choices)? else {
            return Ok(());
        };
        let Some(device) = devices.get(chosen) else {
            if chosen == devices.len() {
                return pair(Vec::new(), Permissions::default(), false).await;
            }
            return Ok(());
        };
        let name = clean(&device.name);
        let mut actions = [
            simple("Change what it may do", &allowed(device.permissions)),
            simple("Remove it", "it cannot connect any more"),
            simple("Back", ""),
        ];
        match prompt::one(&format!("{name}:"), &mut actions)? {
            Some(0) => {
                if let Some(permissions) = ask_rights(device)? {
                    set_rights(&mut agent, device, permissions).await?;
                }
            }
            Some(1) if confirm_removal(device)? => remove(&mut agent, device).await?,
            _ => {}
        }
        println!();
    }
}

fn is_paired(device: &Device) -> bool {
    device.person.is_none()
}

/// Writes whose devices may look into the config file.
pub async fn trust() -> Result {
    let account = tokio::task::spawn_blocking(tailscale::me).await?.ok_or(
        "Tailscale is not connected on this machine, or it has tags there and belongs to nobody",
    )?;
    let file = pocketop_config::path();
    let written = fs::read_to_string(&file).and_then(|text| {
        let text = pocketop_config::let_in(&text, "tailscale", &account)
            .map_err(|error| io::Error::other(format!("{}: {error}", file.display())))?;
        face::write(&file, &text)
    });
    if let Err(error) = written {
        if error.kind() == io::ErrorKind::PermissionDenied {
            return Err(install::elevate(
                "only an administrator may change the config file",
                &["devices".into(), "trust".into()],
            ));
        }
        return Err(error.into());
    }
    println!(
        "Devices that are signed in to Tailscale as {account} may look at this machine from now \
         on, without pairing. The section [people] of {} says so. Remove it there to end this.",
        file.display()
    );
    Ok(())
}

/// `enable` turns access on in the config file without a question.
pub async fn pair(networks: Vec<String>, permissions: Permissions, enable: bool) -> Result {
    let mut agent = connect().await?;
    let mut options = options(&mut agent).await?;
    if !options.enabled {
        options = turn_on(&mut agent, &networks, permissions, enable).await?;
    }
    let networks = if networks.is_empty() {
        choose_networks(&options.networks)?
    } else {
        networks
    };
    let permissions = if permissions == Permissions::default() && prompt::can_ask() {
        choose_rights("What may the device do, besides looking?", permissions)?.ok_or(STOPPED)?
    } else {
        permissions
    };

    offer_helper(&mut agent, permissions).await?;
    let known = devices(&mut agent).await?;
    let request = Request::Pair {
        route: None,
        networks: Some(networks.clone()),
        permissions,
    };
    let again = pair_command(&networks, permissions);
    let Reply::Pairing(pairing) = call_or_elevate(&mut agent, request, &again).await? else {
        return unexpected();
    };
    mention_helper(permissions);
    println!("\nScan this code with the Pocketop app, or open the link on the device.");
    println!(
        "It works once, over {}, and expires in {}. The device may: {}.\n",
        said(&networks),
        duration(pairing.expires - now()),
        allowed(permissions)
    );
    println!("{}\n", pairing.link);
    // Last, so that all of it stays in sight.
    if stdout().is_terminal() {
        enable_colors();
        let code = qr_code(&pairing.link)?;
        println!("{code}\n");
        if prompt::rows() < code.lines().count() + 3 {
            println!("Make this window taller to see the whole code.");
        }
    }
    println!("Waiting for the device. Ctrl-C stops that.");
    while now() < pairing.expires {
        sleep(Duration::from_secs(1)).await;
        // One that pairs again keeps its ID.
        let is_new = |device: &Device| {
            let mut known = known.iter();
            known.all(|known| (&known.id, known.paired) != (&device.id, device.paired))
        };
        if let Some(device) = devices(&mut agent).await?.into_iter().find(is_new) {
            println!(
                "Paired with {} ({}).",
                clean(&device.name),
                clean(&device.id)
            );
            return Ok(());
        }
    }
    Err(
        "no device has paired in time. If it could not connect, check that a firewall does not \
         block the port. See docs/install.md"
            .into(),
    )
}

/// What to do with the rights that somebody names.
#[derive(Clone, Copy, PartialEq)]
pub enum Change {
    Give,
    Take,
    /// Those and no others.
    Set,
}

/// Without a device or without rights, it asks.
pub async fn change(wanted: Option<String>, rights: Permissions, change: Change) -> Result {
    let mut agent = connect().await?;
    let devices = devices(&mut agent).await?;
    let device = match (&wanted, &devices[..]) {
        (None, [only]) => only,
        _ => find(&devices, wanted.as_deref(), "Which device?")?,
    };
    let permissions = if change != Change::Set && rights == Permissions::default() {
        if !prompt::can_ask() {
            return Err(
                "name at least one right, such as --kill. `pocketop devices allow --help` lists them"
                    .into(),
            );
        }
        ask_rights(device)?.ok_or(STOPPED)?
    } else {
        combined(device.permissions, rights, change)
    };
    set_rights(&mut agent, device, permissions).await
}

pub async fn revoke(wanted: Option<String>) -> Result {
    let mut agent = connect().await?;
    let devices = devices(&mut agent).await?;
    let device = find(&devices, wanted.as_deref(), "Remove which device?")?;
    if wanted.is_none() && !confirm_removal(device)? {
        return Err(STOPPED.into());
    }
    remove(&mut agent, device).await
}

fn ask_rights(device: &Device) -> Result<Option<Permissions>> {
    let question = format!("What may {} do, besides looking?", clean(&device.name));
    choose_rights(&question, device.permissions)
}

async fn set_rights(agent: &mut Client, device: &Device, permissions: Permissions) -> Result {
    let mut again = ["devices", "allow", &device.id, "--only"]
        .map(String::from)
        .to_vec();
    again.extend(flags("--", permissions));
    let request = Request::SetPermissions {
        device: device.id.clone(),
        permissions,
    };
    offer_helper(agent, permissions).await?;
    call_or_elevate(agent, request, &again).await?;
    println!("{} may now: {}.", clean(&device.name), allowed(permissions));
    mention_helper(permissions);
    Ok(())
}

fn confirm_removal(device: &Device) -> Result<bool> {
    let mut answers = [
        simple("No", ""),
        simple("Yes", "to connect again, it has to be paired again"),
    ];
    let question = format!("Remove {}?", clean(&device.name));
    Ok(prompt::one(&question, &mut answers)? == Some(1))
}

async fn remove(agent: &mut Client, device: &Device) -> Result {
    let request = Request::Revoke {
        device: device.id.clone(),
    };
    call(agent, request).await?;
    println!("{} cannot connect any more.", clean(&device.name));
    Ok(())
}

fn simple(name: &str, hint: &str) -> Choice {
    Choice {
        name: name.into(),
        hint: hint.into(),
        is_on: false,
    }
}

fn choice(device: &Device) -> Choice {
    let hint = format!(
        "last seen {}, may: {}",
        last_seen(device),
        allowed(device.permissions)
    );
    simple(&clean(&device.name), &hint)
}

async fn devices(agent: &mut Client) -> Result<Vec<Device>> {
    match call(agent, Request::Devices).await? {
        Reply::Devices(devices) => Ok(devices),
        _ => unexpected(),
    }
}

async fn options(agent: &mut Client) -> Result<PairingOptions> {
    match call(agent, Request::PairingOptions).await? {
        Reply::PairingOptions(options) => Ok(options),
        _ => unexpected(),
    }
}

/// By ID, or by name in any case. Devices choose their names, so an ID comes first.
fn find<'a>(devices: &'a [Device], wanted: Option<&str>, question: &str) -> Result<&'a Device> {
    if devices.is_empty() {
        return Err("there are no paired devices. Pair one with `pocketop pair`".into());
    }
    let Some(wanted) = wanted else {
        if !prompt::can_ask() {
            return Err("name the device. `pocketop devices` lists them".into());
        }
        let mut choices: Vec<_> = devices.iter().map(choice).collect();
        let chosen = prompt::one(question, &mut choices)?.ok_or(STOPPED)?;
        return Ok(&devices[chosen]);
    };
    if let Some(device) = devices.iter().find(|device| device.id == wanted) {
        return Ok(device);
    }
    let is_called = |device: &&Device| device.name.to_lowercase() == wanted.to_lowercase();
    let found: Vec<_> = devices.iter().filter(is_called).collect();
    match found[..] {
        [device] => Ok(device),
        [] => Err(
            format!("there is no paired device `{wanted}`. `pocketop devices` lists them").into(),
        ),
        _ => Err(format!(
            "{} devices are called {wanted}. Name one by its ID, from `pocketop devices`",
            found.len()
        )
        .into()),
    }
}

fn last_seen(device: &Device) -> String {
    match device.last_seen {
        _ if device.online => "now".into(),
        Some(time) => format!("{} ago", duration(now() - time)),
        None => "never".into(),
    }
}

/// Such as `Tailscale and the local network`.
fn said(networks: &[String]) -> String {
    let names: Vec<_> = networks
        .iter()
        .map(|name| match name.as_str() {
            "tailscale" => "Tailscale".into(),
            "lan" => "the local network".into(),
            name => clean(name),
        })
        .collect();
    names.join(" and ")
}

/// Tailscale and the local network together are the first choice: the device then takes whichever
/// works where it is.
fn choose_networks(networks: &[PairingNetwork]) -> Result<Vec<String>> {
    if networks.is_empty() {
        return Err("the agent has found no network".into());
    }
    let usual = networks.iter().map(|network| network.name.clone());
    let mut usual: Vec<_> = usual
        .filter(|name| ["tailscale", "lan"].contains(&name.as_str()))
        .collect();
    if usual.is_empty() {
        usual.push(networks[0].name.clone());
    }
    if networks.len() == 1 || !prompt::can_ask() {
        return Ok(usual);
    }
    let choice = |network: &PairingNetwork| {
        let (name, hint) = match network.name.as_str() {
            "tailscale" => (
                "Tailscale".into(),
                "from anywhere, if the device has Tailscale too",
            ),
            "lan" => (
                "Local network".into(),
                "only at this place, such as your Wi-Fi at home",
            ),
            name => (clean(name), "if the device is in this network"),
        };
        Choice {
            name,
            hint: format!("{hint} ({})", clean(&network.address)),
            is_on: false,
        }
    };
    let mut choices: Vec<_> = networks.iter().map(choice).collect();
    let has_both = usual.len() > 1;
    if has_both {
        let hint = "takes the one that works where it is";
        choices.insert(0, simple("Both, Tailscale and the local network", hint));
    }
    let chosen = prompt::one("How does the device connect?", &mut choices)?.ok_or(STOPPED)?;
    Ok(match chosen.checked_sub(usize::from(has_both)) {
        None => usual,
        Some(chosen) => vec![networks[chosen].name.clone()],
    })
}

/// Nothing when the user does not want to go on.
fn choose_rights(question: &str, mut permissions: Permissions) -> Result<Option<Permissions>> {
    let mut choices = RIGHTS.each_ref().map(|right| Choice {
        name: right.name.into(),
        hint: right.hint.into(),
        is_on: *(right.of)(&mut permissions),
    });
    if !prompt::several(question, &mut choices)? {
        return Ok(None);
    }
    for (right, choice) in RIGHTS.iter().zip(&choices) {
        *(right.of)(&mut permissions) = choice.is_on;
    }
    Ok(Some(permissions))
}

fn combined(mut has: Permissions, mut named: Permissions, change: Change) -> Permissions {
    for right in &RIGHTS {
        let (has, is_named) = ((right.of)(&mut has), *(right.of)(&mut named));
        *has = match change {
            Change::Give => *has || is_named,
            Change::Take => *has && !is_named,
            Change::Set => is_named,
        };
    }
    has
}

fn allowed(mut permissions: Permissions) -> String {
    let rights = RIGHTS.iter().filter(|right| *(right.of)(&mut permissions));
    let names = rights.map(|right| right.name.to_lowercase());
    let all: Vec<_> = std::iter::once("look".into()).chain(names).collect();
    all.join(", ")
}

fn flags(prefix: &str, mut permissions: Permissions) -> Vec<String> {
    let rights = RIGHTS.iter().filter(|right| *(right.of)(&mut permissions));
    rights
        .map(|right| format!("{prefix}{}", right.flag))
        .collect()
}

fn pair_command(networks: &[String], permissions: Permissions) -> Vec<String> {
    let mut command = vec!["pair".into()];
    command.extend(networks.iter().map(|name| match name.as_str() {
        "tailscale" | "lan" => format!("--{name}"),
        name => format!("--network={name}"),
    }));
    command.extend(flags("--allow-", permissions));
    command
}

fn lacks_helper(permissions: Permissions) -> bool {
    (permissions.kill || permissions.services) && !install::has_helper()
}

/// Before the rights are given, because the agent restarts and forgets a code to pair with. Who is
/// no administrator yet gets the question after `sudo`.
async fn offer_helper(agent: &mut Client, permissions: Permissions) -> Result {
    if !lacks_helper(permissions) || !prompt::can_ask() || !install::can_add_helper() {
        return Ok(());
    }
    let mut answers = [
        simple(
            "Yes",
            "a small service with full rights, only for these two",
        ),
        simple("No", "these rights do nothing until it is there"),
    ];
    let question = "Ending processes and restarting services needs the helper. Install it now?";
    if prompt::one(question, &mut answers)?.ok_or(STOPPED)? == 0 {
        install::add_helper()?;
        *agent = connect().await?;
    }
    Ok(())
}

fn mention_helper(permissions: Permissions) {
    if !lacks_helper(permissions) {
        return;
    }
    if cfg!(target_os = "macos") {
        println!("It cannot end processes or restart services: there is no helper for macOS.");
    } else {
        println!(
            "It cannot end processes or restart services until the helper is installed. {}",
            install::advice("install --helper")
        );
    }
}

/// Somebody turned access off, or the config file is from a version that had it off at first.
async fn turn_on(
    agent: &mut Client,
    networks: &[String],
    permissions: Permissions,
    enable: bool,
) -> Result<PairingOptions> {
    let file = pocketop_config::path();
    let mut again = pair_command(networks, permissions);
    again.push("--enable".into());
    if !enable {
        if !prompt::can_ask() {
            return Err(format!(
                "access for devices is off in {}. {}",
                file.display(),
                install::advice(&again.join(" "))
            )
            .into());
        }
        let question = format!(
            "Access for devices is off in {}. Turn it on?",
            file.display()
        );
        let mut answers = [
            (
                "Yes",
                "opens a port, and only in the network of a paired device",
            ),
            ("No", ""),
        ]
        .map(|(name, hint)| Choice {
            name: name.into(),
            hint: hint.into(),
            is_on: false,
        });
        if prompt::one(&question, &mut answers)? != Some(0) {
            return Err(STOPPED.into());
        }
    }
    let written = fs::read_to_string(&file).and_then(|text| {
        let text = pocketop_config::Remote::turned_on(&text)
            .map_err(|error| io::Error::other(format!("{}: {error}", file.display())))?;
        face::write(&file, &text)
    });
    if let Err(error) = written {
        if error.kind() == io::ErrorKind::PermissionDenied {
            return Err(install::elevate(
                "only an administrator may change the config file",
                &again,
            ));
        }
        return Err(error.into());
    }
    println!("Turned on access for devices in {}.", file.display());
    // The agent looks at the file every few seconds.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        sleep(Duration::from_millis(500)).await;
        let options = options(agent).await?;
        if options.enabled {
            return Ok(options);
        }
    }
    Err("the agent has not noticed the change. `pocketop status` may say why".into())
}

/// Always dark on light, whatever the colors of the terminal are: many readers cannot read it
/// the other way round. The image includes the light margin that readers need.
pub(crate) fn qr_code(link: &str) -> Result<String> {
    let image = QrCode::with_error_correction_level(link, EcLevel::L)
        .map_err(|error| error.to_string())?
        .render::<Dense1x2>()
        .module_dimensions(1, 1)
        .build();
    let lines: Vec<String> = image
        .lines()
        .map(|line| format!("\x1b[38;5;16;48;5;231m{line}\x1b[0m"))
        .collect();
    Ok(lines.join("\n"))
}

/// The classic Windows console prints color codes as text until it is told otherwise.
pub(crate) fn enable_colors() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Console::{
            CONSOLE_MODE, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle,
            STD_OUTPUT_HANDLE, SetConsoleMode,
        };
        let mut mode = CONSOLE_MODE::default();
        // SAFETY: the mode outlives the call, and a wrong handle only makes the calls fail.
        unsafe {
            if let Ok(output) = GetStdHandle(STD_OUTPUT_HANDLE)
                && GetConsoleMode(output, &mut mode).is_ok()
            {
                let _ = SetConsoleMode(output, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> Device {
        Device {
            id: id.into(),
            name: name.into(),
            permissions: Permissions::default(),
            paired: 0,
            last_seen: None,
            online: false,
            person: None,
        }
    }

    #[test]
    fn finds_a_device_by_id_and_name() {
        let devices = [
            device("1a", "Pixel 9"),
            // Named after the ID of another one.
            device("2b", "1a"),
            device("3c", "Tablet"),
            device("4d", "tablet"),
        ];
        let id = |wanted| find(&devices, Some(wanted), "").map(|device| device.id.as_str());
        assert_eq!(id("pixel 9").unwrap(), "1a");
        assert_eq!(id("1a").unwrap(), "1a");
        assert!(id("Tablet").unwrap_err().to_string().contains("2 devices"));
        assert!(id("Pixel").unwrap_err().to_string().contains("no paired"));
        assert!(find(&[], None, "").is_err());
    }

    #[test]
    fn rights_are_given_and_taken_one_by_one() {
        let of = |names: &[&str]| {
            let mut permissions = Permissions::default();
            for right in RIGHTS.iter().filter(|right| names.contains(&right.flag)) {
                *(right.of)(&mut permissions) = true;
            }
            permissions
        };
        let has = of(&["kill", "alerts"]);
        let named = of(&["alerts", "logs"]);
        let after = |change| flags("--", combined(has, named, change));
        assert_eq!(after(Change::Give), ["--kill", "--alerts", "--logs"]);
        assert_eq!(after(Change::Take), ["--kill"]);
        assert_eq!(after(Change::Set), ["--alerts", "--logs"]);
        assert_eq!(allowed(has), "look, end processes, change alerts");
        assert_eq!(
            pair_command(&["lan".into(), "wg0".into()], has),
            [
                "pair",
                "--lan",
                "--network=wg0",
                "--allow-kill",
                "--allow-alerts"
            ]
        );
    }

    #[test]
    fn qr_code_sets_both_colors_and_has_a_margin() {
        let image = qr_code("pocketop://pair?v=1&h=100.64.0.7:7677&f=x&c=y&n=z").unwrap();
        let lines: Vec<&str> = image.lines().collect();
        for line in &lines {
            assert!(
                line.starts_with("\x1b[38;5;16;48;5;231m    ") && line.ends_with("    \x1b[0m")
            );
        }
        let empty = |line: &str| !line.contains(['█', '▀', '▄']);
        assert!(empty(lines[0]) && empty(lines[1]) && !empty(lines[2]));
    }
}
