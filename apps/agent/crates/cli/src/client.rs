//! Commands that ask the running agent.

use std::future::Future;
use std::io::{self, IsTerminal, stdout};
use std::time::Duration;

use pocketop_core::protocol::{Permissions, Reply, Request, Route, Status};
use pocketop_core::{Severity, now};
use pocketop_ipc::Client;
use qrcode::render::unicode::Dense1x2;
use qrcode::{EcLevel, QrCode};
use serde::Serialize;
use tokio::time::{sleep, timeout};

use crate::{Result, install};

pub fn run(command: impl Future<Output = Result>) -> Result {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(command)
}

pub async fn connect() -> Result<Client> {
    Client::connect().await.map_err(|error| match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused if install::installed() => {
            format!("the agent is not running. {}", install::advice("start")).into()
        }
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => {
            format!("the agent is not installed. {}", install::advice("install")).into()
        }
        io::ErrorKind::PermissionDenied => format!(
            "only the user who installed the agent and administrators may use it. {}",
            install::advice("...")
        )
        .into(),
        _ => format!("cannot reach the agent: {error}").into(),
    })
}

pub async fn call(agent: &mut Client, request: Request) -> Result<Reply> {
    // systemd accepts connections even while the agent cannot start.
    let reply = timeout(Duration::from_secs(60), agent.call(request))
        .await
        .map_err(|_| format!("the agent does not answer. Its log: {}", install::log()))?;
    match reply? {
        Reply::Failed(reason) => Err(reason.into()),
        // To give rights is the only thing here that not everyone with access to the agent may do.
        Reply::Denied => {
            let command: Vec<_> = std::env::args().skip(1).collect();
            Err(format!(
                "only an administrator may give rights to a device. {}",
                install::advice(&command.join(" "))
            )
            .into())
        }
        reply => Ok(reply),
    }
}

/// Starting a service succeeds even when the program in it fails right afterwards. So this waits
/// until the agent answers.
pub async fn wait_for_agent() -> Result {
    let answers = async {
        loop {
            if let Ok(mut agent) = Client::connect().await
                && agent.call(Request::Status).await.is_ok()
            {
                return;
            }
            sleep(Duration::from_millis(200)).await;
        }
    };
    timeout(Duration::from_secs(15), answers)
        .await
        .map_err(|_| {
            format!(
                "the agent is installed, but does not answer. Its log: {}",
                install::log()
            )
            .into()
        })
}

/// For requests that only succeed or fail.
pub async fn ask(request: Request, done: String) -> Result {
    call(&mut connect().await?, request).await?;
    println!("{done}");
    Ok(())
}

pub fn unexpected<T>() -> Result<T> {
    Err("the agent has another version. Install both from the same release".into())
}

fn print_json(value: &impl Serialize) -> Result {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

pub async fn ask_status() -> Result<Status> {
    match call(&mut connect().await?, Request::Status).await? {
        Reply::Status(status) => Ok(*status),
        _ => unexpected(),
    }
}

pub async fn status(json: bool) -> Result {
    let status = ask_status().await?;
    if json {
        return print_json(&status);
    }
    let history = status.oldest.map_or("nothing yet".into(), |oldest| {
        format!(
            "{} since {} ago",
            size(status.database_bytes),
            duration(now() - oldest)
        )
    });
    let remote = status.address.unwrap_or_else(|| "off".into());
    for (name, value) in [
        ("agent", format!("running, version {}", status.version)),
        (
            "machine",
            [Some(status.host_name), Some(status.system), status.kernel]
                .iter()
                .flatten()
                .map(|text| clean(text))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        ("running for", duration(now() - status.started)),
        ("cpu", format!("{:.2}% of one core", status.cpu)),
        ("memory", size(status.memory)),
        ("history", history),
        ("clients", status.clients.to_string()),
        ("remote access", remote),
    ] {
        println!("{name:<14} {value}");
    }
    if let Some(update) = &status.update {
        println!(
            "{:<14} {} is out. `pocketop update` gets it",
            "update",
            clean(update)
        );
    }
    for problem in &status.problems {
        println!("{:<14} {}", "problem", clean(problem));
    }
    Ok(())
}

pub async fn devices(json: bool) -> Result {
    let Reply::Devices(devices) = call(&mut connect().await?, Request::Devices).await? else {
        return unexpected();
    };
    if json {
        return print_json(&devices);
    }
    if devices.is_empty() {
        println!("No paired devices. Pair one with `pocketop pair`.");
        return Ok(());
    }
    let mut rows = vec![["ID", "NAME", "MAY", "LAST SEEN"].map(String::from)];
    rows.extend(devices.into_iter().map(|device| {
        [
            device.id,
            device.name,
            allowed(device.permissions),
            match device.last_seen {
                _ if device.online => "now".into(),
                Some(time) => format!("{} ago", duration(now() - time)),
                None => "never".into(),
            },
        ]
    }));
    print!("{}", table(&rows));
    Ok(())
}

pub async fn alerts(json: bool) -> Result {
    let mut agent = connect().await?;
    let Reply::AlertRules(rules) = call(&mut agent, Request::AlertRules).await? else {
        return unexpected();
    };
    if json {
        return print_json(&rules);
    }
    let Reply::Alerts(firing) = call(&mut agent, Request::Alerts).await? else {
        return unexpected();
    };
    if rules.is_empty() {
        println!("No alert rules.");
        return Ok(());
    }
    let mut rows = vec![["STATE", "NAME", "SEVERITY", "WHEN", "GOES TO"].map(String::from)];
    rows.extend(rules.into_iter().map(|rule| {
        let is_firing = firing.iter().any(|alert| alert.rule == rule.settings.name);
        [
            match (rule.on, is_firing) {
                (false, _) => "off",
                (true, true) => "firing",
                (true, false) => "ok",
            }
            .into(),
            rule.settings.name,
            match rule.settings.severity {
                Severity::Info => "info",
                Severity::Warning => "warning",
                Severity::Critical => "critical",
            }
            .into(),
            rule.settings.when,
            if rule.goes_to.is_empty() {
                "nobody".into()
            } else {
                rule.goes_to.join(", ")
            },
        ]
    }));
    print!("{}", table(&rows));
    Ok(())
}

pub async fn pair(route: Option<Route>, permissions: Permissions) -> Result {
    let mut agent = connect().await?;
    let Reply::Status(status) = call(&mut agent, Request::Status).await? else {
        return unexpected();
    };
    if status.address.is_none() {
        let interface = match route {
            Some(Route::Lan) => "lan",
            _ => "tailscale",
        };
        let mut text = format!(
            "remote access is off. To turn it on, put this into {}:\n\n\
             [remote]\nenabled = true\ninterface = \"{interface}\"\n\n\
             The agent notices the change by itself. Then run `pocketop pair` again.",
            pocketop_config::path().display()
        );
        for problem in &status.problems {
            text.push_str("\nThe agent reports: ");
            text.push_str(&clean(problem));
        }
        return Err(text.into());
    }
    let known = paired(&mut agent).await?;
    let request = Request::Pair { route, permissions };
    let Reply::Pairing(pairing) = call(&mut agent, request).await? else {
        return unexpected();
    };
    if (permissions.kill || permissions.services) && !install::has_helper() {
        println!(
            "The device will not be able to end processes or restart services until the helper \
             is installed. {}\n",
            install::advice("install --helper")
        );
    }
    println!("Scan this code with the Pocketop app, or open the link on the device.\n");
    if stdout().is_terminal() {
        enable_colors();
        println!("{}\n", qr_code(&pairing.link)?);
    }
    println!("{}\n", pairing.link);
    println!(
        "It works once, and expires in {}. The device may: {}.",
        duration(pairing.expires - now()),
        allowed(permissions)
    );
    while now() < pairing.expires {
        sleep(Duration::from_secs(1)).await;
        if let Some((id, name)) = paired(&mut agent)
            .await?
            .into_iter()
            .find(|(id, _)| known.iter().all(|(known, _)| known != id))
        {
            println!("Paired with {} ({}).", clean(&name), clean(&id));
            return Ok(());
        }
    }
    Err(
        "no device has paired in time. If it could not connect, check that a firewall does not \
         block the port. See docs/install.md"
            .into(),
    )
}

/// ID and name of each device.
async fn paired(agent: &mut Client) -> Result<Vec<(String, String)>> {
    match call(agent, Request::Devices).await? {
        Reply::Devices(devices) => Ok(devices
            .into_iter()
            .map(|device| (device.id, device.name))
            .collect()),
        _ => unexpected(),
    }
}

/// Always dark on light, whatever the colors of the terminal are: many readers cannot read it
/// the other way round. The image includes the light margin that readers need.
fn qr_code(link: &str) -> Result<String> {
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
fn enable_colors() {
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

pub fn allowed(permissions: Permissions) -> String {
    let rights = [
        (true, "look"),
        (permissions.kill, "end processes"),
        (permissions.services, "restart services"),
        (permissions.alerts, "change alerts"),
        (permissions.logs, "read the log"),
        (permissions.settings, "change what is recorded"),
    ];
    let rights = rights.iter().filter(|(may, _)| *may);
    rights.map(|(_, what)| *what).collect::<Vec<_>>().join(", ")
}

/// Devices choose their names, so a name could hold codes that control the terminal.
pub fn clean(text: &str) -> String {
    text.replace(char::is_control, "?")
}

pub fn table<const N: usize>(rows: &[[String; N]]) -> String {
    let rows: Vec<[String; N]> = rows
        .iter()
        .map(|row| row.each_ref().map(|cell| clean(cell)))
        .collect();
    let mut widths = [0; N];
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = cell.chars().count().max(*width);
        }
    }
    let mut text = String::new();
    for row in &rows {
        let mut line = String::new();
        for (width, cell) in widths.iter().zip(row) {
            line.push_str(&format!("{cell:<width$}  "));
        }
        text.push_str(line.trim_end());
        text.push('\n');
    }
    text
}

pub fn size(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / f64::from(1 << 20))
}

/// The two largest units, such as `3d 4h`.
pub fn duration(millis: i64) -> String {
    let seconds = millis.max(0) / 1000;
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        3600..86400 => format!("{}h {}m", seconds / 3600, seconds / 60 % 60),
        _ => format!("{}d {}h", seconds / 86400, seconds / 3600 % 24),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_from_devices_cannot_control_the_terminal() {
        let rows = [
            ["ID", "NAME"].map(String::from),
            ["1".into(), "\x1b[2Jphone\n".into()],
        ];
        assert_eq!(table(&rows), "ID  NAME\n1   ?[2Jphone?\n");
    }

    #[test]
    fn durations() {
        for (millis, text) in [
            (-5, "0s"),
            (59_999, "59s"),
            (61_000, "1m 1s"),
            (3_600_000, "1h 0m"),
            (90_000_000, "1d 1h"),
        ] {
            assert_eq!(duration(millis), text);
        }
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
