//! Commands that ask the running agent.

use std::future::Future;
use std::io;
use std::time::Duration;

use pocketop_core::protocol::{Reply, Request, Status};
use pocketop_core::{Severity, now};
pub use pocketop_daemon::why::size;
use pocketop_ipc::Client;
use serde::Serialize;
use tokio::time::{sleep, timeout};

use crate::{Result, install};

pub fn run<T>(command: impl Future<Output = Result<T>>) -> Result<T> {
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
    let command: Vec<_> = std::env::args().skip(1).collect();
    call_or_elevate(agent, request, &command).await
}

/// `command` does the same as an administrator, if only one may do it.
pub async fn call_or_elevate(
    agent: &mut Client,
    request: Request,
    command: &[String],
) -> Result<Reply> {
    // systemd accepts connections even while the agent cannot start.
    let reply = timeout(Duration::from_secs(60), agent.call(request))
        .await
        .map_err(|_| format!("the agent does not answer. Its log: {}", install::log()))?;
    match reply? {
        Reply::Failed(reason) => Err(reason.into()),
        // To give rights is the only thing here that not everyone with access to the agent may do.
        Reply::Denied => Err(install::elevate(
            "only an administrator may give rights to a device",
            command,
        )),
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

pub fn print_json(value: &impl Serialize) -> Result {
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
    let remote = status
        .address
        .unwrap_or_else(|| "not in use. `pocketop pair` connects a device".into());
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
}
