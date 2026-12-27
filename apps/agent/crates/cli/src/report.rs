//! A file for bug reports. It ends up in public, so it only has what is known to be harmless:
//! lines of the log that are not known are left out, and values of the config are named one by
//! one. What is left goes through [`clean`], which takes out names and addresses.

use std::env::{self, consts::ARCH};
use std::fmt::Write;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::net::IpAddr;

use pocketop_config::{Config, Error, Ui};
use pocketop_core::protocol::Status;
use pocketop_core::{host_name, kernel, now};
use pocketop_daemon::system_name;

use crate::{Result, client, install};

const LINES: usize = 200;

/// How the lines begin that the agent and its service write about themselves. The others are about
/// devices, processes and services, or new: then they have to be looked at before they come here.
const KNOWN: [&str; 27] = [
    "The agent runs",
    "The agent stopped",
    "The last reading did not finish",
    "The machine was not read for ",
    "The config file has changed",
    "The alert rules and receivers that were made",
    "The network meter ",
    "Windows does not let the network meter ",
    "Devices can connect to ",
    "Devices can no longer connect",
    "Devices cannot connect: ",
    "Nothing is recorded, ",
    "Heartbeat: ",
    "Receiver `",
    "Cannot use ",
    "Cannot read ",
    "Cannot write ",
    "Cannot keep ",
    "Cannot listen on ",
    "Cannot send alerts: ",
    "processes of other users will lack details: ",
    // Where it went wrong. The next line says what, and can quote anything that was read.
    "thread '",
    "pocketop.service: ",
    "Starting Pocketop agent",
    "Started Pocketop agent",
    "Stopped Pocketop agent",
    "Stopping Pocketop agent",
];

pub async fn write() -> Result {
    let status = client::ask_status().await;
    let mut hosts = vec![host_name()];
    hosts.extend(status.iter().map(|status| status.host_name.clone()));
    let text = clean(&text(&status), &hosts);

    let name = format!("pocketop-report-{}.txt", now() / 1000);
    let path = env::current_dir()?.join(&name);
    // Never over another file, nor through a link.
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|error| match error.kind() {
            ErrorKind::PermissionDenied => {
                format!(
                    "cannot write {}. Go to a folder of your own first",
                    path.display()
                )
            }
            _ => format!("cannot write {}: {error}", path.display()),
        })?;
    println!(
        "Wrote {}.\n\nNothing was sent. Read it, then add it to your report:\n\
         https://github.com/pixelactstudio/pocketop/issues/new",
        path.display()
    );
    Ok(())
}

fn text(status: &Result<Status>) -> String {
    let mut text = String::from(
        "Pocketop report\n\nWithout passwords, addresses, command lines, and the names of this \
         machine and its users.\n",
    );
    let mut section = |title: &str, content: String| {
        let _ = write!(text, "\n== {title}\n{}\n", content.trim_end());
    };
    section("Program", program());
    section(
        "Agent",
        match status {
            Ok(status) => agent(status),
            Err(error) => error.to_string(),
        },
    );
    section("Config", config());
    section("Interface", interface());
    section("Log of the agent, the newest line last", log());
    text
}

fn rows(rows: &[(&str, String)]) -> String {
    let mut text = String::new();
    for (name, value) in rows {
        let _ = writeln!(text, "{name:<14} {value}");
    }
    text
}

fn program() -> String {
    let variable = |name| env::var(name).unwrap_or_else(|_| "not set".into());
    rows(&[
        ("version", env!("CARGO_PKG_VERSION").into()),
        ("system", format!("{}, {ARCH}", system_name())),
        ("kernel", kernel().unwrap_or_else(|| "unknown".into())),
        ("installed", install::installed().to_string()),
        ("helper", install::has_helper().to_string()),
        ("TERM", variable("TERM")),
        ("COLORTERM", variable("COLORTERM")),
    ])
}

fn agent(status: &Status) -> String {
    let is_on = if status.address.is_some() {
        "on"
    } else {
        "off"
    };
    let oldest = status.oldest.map_or("nothing yet".into(), |oldest| {
        format!("since {} ago", client::duration(now() - oldest))
    });
    let mut text = rows(&[
        ("version", status.version.clone()),
        ("running for", client::duration(now() - status.started)),
        ("cpu", format!("{:.2}% of one core", status.cpu)),
        ("memory", client::size(status.memory)),
        (
            "history",
            format!("{} {oldest}", client::size(status.database_bytes)),
        ),
        ("clients", status.clients.to_string()),
        ("remote access", is_on.into()),
    ]);
    for problem in &status.problems {
        let _ = writeln!(text, "{:<14} {problem}", "problem");
    }
    text
}

/// Values that say something about the machine are only counted. The structs are named one by one,
/// so a new section is not in here by accident.
fn config() -> String {
    let config = match Config::load(&pocketop_config::path()) {
        Ok(config) => config,
        Err(Error::Read(_, error)) if error.kind() == ErrorKind::PermissionDenied => {
            return format!(
                "Only administrators may read it. {}",
                install::advice("report")
            );
        }
        Err(Error::Read(_, error)) => return format!("Cannot be read: {error}"),
        // The reason can repeat what is in the file.
        Err(Error::Invalid(_)) => {
            return "It has a mistake. `pocketop config check` shows where.".into();
        }
    };
    let alerting = &config.alerting;
    let count = |names: &Option<Vec<String>>| names.as_ref().map(Vec::len);
    let routes = &alerting.routes;
    let interface = match &*config.remote.interface {
        known @ ("tailscale" | "lan") => known,
        _ => "another one",
    };
    let kinds: Vec<&str> = config
        .receivers
        .values()
        .map(|receiver| pocketop_alerts::kind(&receiver.kind))
        .collect();
    let mut text = format!(
        "{:?}\n{:?}\n{:?}\nRemote {{ enabled: {}, interface: {interface}, port: {} }}\n\
         Alerting {{ presets: {}, skip: {}, quiet_hours: {:?}, heartbeat: {}, receivers by \
         severity: {:?} {:?} {:?} }}\nReceivers {kinds:?}\n",
        config.sampling,
        config.collectors,
        config.history,
        config.remote.enabled,
        config.remote.port,
        alerting.presets,
        alerting.skip.len(),
        alerting.quiet_hours,
        alerting.heartbeat.is_some(),
        count(&routes.info),
        count(&routes.warning),
        count(&routes.critical),
    );
    for rule in &config.alerts {
        let _ = writeln!(
            text,
            "Rule {{ when: {}, for: {:?}, cooldown: {:?}, severity: {:?}, except: {}, notify: {:?} }}",
            without_quoted(&rule.when),
            rule.lasting,
            rule.cooldown,
            rule.severity,
            rule.except.len(),
            count(&rule.notify),
        );
    }
    text
}

fn interface() -> String {
    match Ui::load() {
        Ok(ui) => format!("{ui:?}"),
        Err(_) => "The config has a mistake. `pocketop` shows it.".into(),
    }
}

fn log() -> String {
    let lines = match log_lines() {
        Ok(lines) => lines,
        Err(error) => return error,
    };
    let mut text = String::new();
    let mut left_out = 0;
    for (time, line) in lines {
        if KNOWN.iter().any(|start| line.starts_with(start)) && !line.starts_with("Cannot pair") {
            let _ = writeln!(text, "{time}{line}");
        } else {
            left_out += 1;
        }
    }
    let _ = writeln!(
        text,
        "{left_out} other lines are left out. They can name devices, processes or services."
    );
    text
}

/// When, and what.
#[cfg(target_os = "linux")]
fn log_lines() -> std::result::Result<Vec<(String, String)>, String> {
    let query = pocketop_core::LogQuery {
        service: Some("pocketop.service".into()),
        limit: LINES,
        ..Default::default()
    };
    let line = |line: pocketop_core::LogLine| {
        let time = format!("{} ago: ", client::duration(now() - line.time));
        (time, line.message)
    };
    Ok(pocketop_core::logs(&query)?.into_iter().map(line).collect())
}

#[cfg(not(target_os = "linux"))]
fn log_lines() -> std::result::Result<Vec<(String, String)>, String> {
    let bytes = std::fs::read(pocketop_config::state_dir().join("agent.log"))
        .map_err(|error| format!("Cannot be read: {error}. It is in {}", install::log()))?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<_> = text.lines().rev().take(LINES).collect();
    lines.reverse();
    let line = |line: &str| (String::new(), line.to_owned());
    Ok(lines.into_iter().map(line).collect())
}

/// Names of disks, services and others in a condition.
fn without_quoted(condition: &str) -> String {
    let mut text = String::new();
    let mut open = None;
    for letter in condition.chars() {
        match open {
            Some(quote) if letter == quote => {
                text.push_str("...");
                text.push(letter);
                open = None;
            }
            Some(_) => {}
            None => {
                text.push(letter);
                open = Some(letter).filter(|letter| "\"'".contains(*letter));
            }
        }
    }
    text
}

/// Takes out the names of the machine, users and receivers, and all addresses.
fn clean(text: &str, hosts: &[String]) -> String {
    let mut names: Vec<&str> = hosts.iter().map(String::as_str).collect();
    // `atlas` is as telling as `atlas.example.com`.
    names.extend(hosts.iter().filter_map(|host| host.split('.').next()));
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    let mut text = without_addresses(text);
    for name in names.into_iter().filter(|name| !name.is_empty()) {
        text = without_name(&text, name);
    }
    for (start, ends) in [
        ("eceiver `", "`\n"),
        ("lert `", "`\n"),
        ("/home/", "/ :'\"`,\n"),
        ("/Users/", "/ :'\"`,\n"),
        // Such a name can have spaces.
        (r"\Users\", "\\:'\"`,\n"),
    ] {
        text = without_part(&text, start, ends);
    }
    let is_strange = |letter: char| letter.is_control() && letter != '\n';
    text.replace(is_strange, "?")
}

/// Replaces what stands between `start` and one of `ends`.
fn without_part(text: &str, start: &str, ends: &str) -> String {
    let mut parts = text.split(start);
    let mut result = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let end = part
            .find(|letter| ends.contains(letter))
            .unwrap_or(part.len());
        result.push_str(start);
        result.push_str("(name)");
        result.push_str(&part[end..]);
    }
    result
}

/// Whole words only, in upper and lower case.
fn without_name(text: &str, name: &str) -> String {
    // The positions stay the same.
    let (low, name) = (text.to_ascii_lowercase(), name.to_ascii_lowercase());
    let is_word = |letter: Option<char>| letter.is_some_and(char::is_alphanumeric);
    let mut result = String::new();
    let mut done = 0;
    for (start, _) in low.match_indices(&name) {
        let end = start + name.len();
        let (before, after) = (low[..start].chars().next_back(), low[end..].chars().next());
        if !is_word(before) && !is_word(after) {
            result.push_str(&text[done..start]);
            result.push_str("(machine)");
            done = end;
        }
    }
    result.push_str(&text[done..]);
    result
}

fn without_addresses(text: &str) -> String {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || ".:_-%".contains(letter);
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(is_part) {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(|letter| !is_part(letter)).unwrap_or(rest.len());
        let word = &rest[..end];
        rest = &rest[end..];
        if rest.starts_with("//") && word.ends_with(':') {
            // A whole address of a website, up to the next space.
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            rest = &rest[end..];
            result.push_str("(address)");
        } else if is_address(word) {
            result.push_str("(address)");
        } else {
            result.push_str(word);
        }
    }
    result.push_str(rest);
    result
}

/// With or without a port, the scope of IPv6, and the end of a sentence.
fn is_address(word: &str) -> bool {
    let word = word.trim_matches(['.', '-', '_']);
    let word = word.split('%').next().unwrap_or_default();
    let is_ip = |text: &str| text.parse::<IpAddr>().is_ok();
    let without_port = word.rsplit_once(':').map_or(word, |(address, _)| address);
    // `::` alone is a part of the path of a function.
    word.len() > 2 && (is_ip(word) || is_ip(word.trim_end_matches(':')) || is_ip(without_port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_addresses_go() {
        let hosts = ["atlas.example.com".to_owned()];
        for (text, expected) in [
            (
                "Devices can connect to 192.168.1.5:7677",
                "Devices can connect to (address)",
            ),
            (
                "on [fe80::1%eth0]:7677, 10.0.0.1.",
                "on [(address)]:7677, (address)",
            ),
            ("from 2001:db8::1: refused", "from (address) refused"),
            ("see https://u:p@a.b/c?token=1 now", "see (address) now"),
            (
                "ATLAS and atlas.example.com, not atlases",
                "(machine) and (machine), not atlases",
            ),
            (
                "Cannot read /home/jo/x: no",
                "Cannot read /home/(name)/x: no",
            ),
            (r"C:\Users\Jo Doe\x.db", r"C:\Users\(name)\x.db"),
            ("Receiver `jo`: gone", "Receiver `(name)`: gone"),
            (
                "at std::io::Error, 12:30, 6.12.63-arch1-1",
                "at std::io::Error, 12:30, 6.12.63-arch1-1",
            ),
            ("a\u{1b}[2Jb\n", "a?[2Jb\n"),
        ] {
            assert_eq!(clean(text, &hosts), expected);
        }
        assert_eq!(
            without_quoted("disk.used_percent[\"/mnt/jo\"] > 95 and service['x'] == 1"),
            "disk.used_percent[\"...\"] > 95 and service['...'] == 1"
        );
    }
}
