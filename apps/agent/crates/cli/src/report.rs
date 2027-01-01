//! A file for bug reports. It ends up in public, so it only has what is known to be harmless:
//! lines of the log that are not known are left out, and values of the config are named one by
//! one. Texts that can quote a server or the config are made again from the parts that are known. What
//! is left goes through [`clean`], which takes out names and addresses.

use std::env::{self, consts::ARCH};
use std::fmt::Write;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};

use pocketop_config::{Config, Error, Face, Ui};
use pocketop_core::protocol::Status;
use pocketop_core::{host_name, kernel, now};
use pocketop_daemon::system_name;

use crate::face::READY_MADE;
use crate::{Result, client, install};

const LINES: usize = 200;

/// How the texts begin that the agent and its service write about themselves. The others are about
/// devices, processes and services, or new: then they have to be looked at before they come here.
const KNOWN: [&str; 41] = [
    "The agent runs",
    "The agent stopped",
    "The last reading did not finish",
    "The machine was not read for ",
    "The config file has changed",
    "The alert rules and receivers that were made",
    "The network meter ",
    "Windows does not let the network meter ",
    "Windows allows no more event tracing sessions",
    "Windows cannot report network use per process",
    "Network use per process ",
    "The Linux kernel ",
    "This Linux kernel ",
    "Pocketop cannot read how this Linux kernel ",
    "Devices can connect to ",
    "Devices can no longer connect",
    "Devices cannot connect: ",
    "Tailscale is not connected ",
    "This machine is not in a local network",
    "cannot listen on ",
    "cannot list the network interfaces: ",
    "Nothing is recorded, ",
    "Cannot use ",
    "Cannot read ",
    "Cannot write ",
    "Cannot keep ",
    "Cannot listen on ",
    "Cannot send alerts: ",
    "processes of other users will lack details: ",
    // Why it did not start.
    "pocketop: ",
    // Where it went wrong. The next line says what, and can quote anything that was read.
    "thread '",
    // systemd shows the name of a service, its description, or both.
    "pocketop.service: ",
    "Starting Pocketop agent",
    "Started Pocketop agent",
    "Stopping Pocketop agent",
    "Stopped Pocketop agent",
    "Starting pocketop.service",
    "Started pocketop.service",
    "Stopping pocketop.service",
    "Stopped pocketop.service",
    "Ignoring ",
];

/// What can go wrong with a receiver. The rest of such a text can be the answer of a server, with
/// addresses of people in it.
const FAILURES: [&str; 19] = [
    "the server answered ",
    "cannot find the server",
    "the server did not answer in time",
    "cannot reach the server",
    "cannot set up an encrypted connection",
    "the address or a header is not valid",
    "the connection failed",
    "the mail server did not take the message",
    "cannot write the email",
    "this system does not trust the certificate",
    "the certificate of the server has expired",
    "the certificate of the server is for another name",
    "the certificate of the server is not valid",
    "cannot use encryption",
    "holds characters that cannot be sent",
    "cannot read ",
    "too many messages",
    "gave up on a message",
    "is gone, dropped a message",
];

pub async fn write() -> Result {
    let status = client::ask_status().await;
    let mut names = vec![host_name()];
    names.extend(status.iter().map(|status| status.host_name.clone()));
    names.extend(["USER", "USERNAME", "SUDO_USER"].map(|name| env::var(name).unwrap_or_default()));
    let home = env::home_dir();
    let home = home.as_deref().and_then(Path::file_name);
    names.extend(home.map(|name| name.to_string_lossy().into_owned()));
    // These are the same everywhere, and `/root` says nothing.
    names.retain(|name| !["", "root", "SYSTEM", "Administrator"].contains(&&**name));
    let text = text(&status, &names);

    let name = format!("pocketop-report-{}.txt", now() / 1000);
    let path = folder()?.join(&name);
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
         https://github.com/pixelactstudio/pocketop/issues/new/choose",
        path.display()
    );
    Ok(())
}

/// The one of the terminal. But where Windows opens a terminal as administrator is no place for it.
fn folder() -> Result<PathBuf> {
    let folder = env::current_dir()?;
    #[cfg(windows)]
    {
        let system = install::known_folder(&windows::Win32::UI::Shell::FOLDERID_System)?;
        if folder.as_os_str().eq_ignore_ascii_case(&system)
            && let Some(home) = env::home_dir()
        {
            return Ok(home);
        }
    }
    Ok(folder)
}

fn text(status: &Result<Status>, names: &[String]) -> String {
    let mut text = String::from(
        "Pocketop report\n\nPasswords, addresses, command lines, and the names of this machine and \
         its users are left out. Read it before you share it.\n\n== Program\n",
    );
    // A machine can have the name of its system, and `6.6.87.2` can be the version of a kernel.
    text.push_str(&program());
    let mut section = |title: &str, content: String| {
        let content = clean(content.trim_end(), names);
        let _ = write!(text, "\n== {title}\n{content}\n");
    };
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
        let problem = known(problem);
        let problem = problem
            .as_deref()
            .unwrap_or("another one. `pocketop status` shows it");
        let _ = writeln!(text, "{:<14} {problem}", "problem");
    }
    text
}

/// Values that say something about the machine are only counted. The structs are named one by one,
/// so a new section is not in here by accident.
fn config() -> String {
    // The reason can repeat what is in the file.
    let mistake = "It has a mistake. `pocketop config check` shows where.";
    let config = match Config::load(&pocketop_config::path()) {
        Ok(config) if pocketop_alerts::check(&config).is_empty() => config,
        Ok(_) => return mistake.into(),
        Err(Error::Read(_, error)) if error.kind() == ErrorKind::PermissionDenied => {
            return format!(
                "Only administrators may read it. {}",
                install::advice("report")
            );
        }
        Err(Error::Read(_, error)) => return format!("Cannot be read: {error}"),
        Err(Error::Invalid(_)) => return mistake.into(),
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
        "{:?}\n{:?}\n{:?}\n{:?}\nRemote {{ enabled: {}, interface: {interface}, port: {} }}\n\
         Alerting {{ presets: {}, skip: {}, quiet_hours: {:?}, heartbeat: {}, receivers by \
         severity: {:?} {:?} {:?} }}\nReceivers {kinds:?}\n",
        config.sampling,
        config.collectors,
        config.sensors,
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
    let Ok(ui) = Ui::load() else {
        return "The config has a mistake. `pocketop` shows it.".into();
    };
    let one_of = |name: &str, known: &[&str]| match known.contains(&name) {
        true => name.to_owned(),
        false => "an own one".into(),
    };
    let mut known = READY_MADE.map(|(name, _)| name).to_vec();
    known.push(Face::DEFAULT);
    let mut text = rows(&[
        ("face", one_of(&ui.face, &known)),
        ("theme", one_of(&ui.theme, Ui::THEMES)),
        ("own themes", ui.themes.len().to_string()),
        ("overview", format!("{:?}", ui.overview)),
    ]);
    if env::var_os("SUDO_USER").is_some() {
        text.push_str("With sudo, these are the settings of root.\n");
    }
    text
}

fn log() -> String {
    let lines = match log_lines() {
        Ok(lines) => lines,
        Err(error) => return error,
    };
    let mut text = String::new();
    let mut left_out = 0;
    for (time, line) in lines {
        match known(&line) {
            Some(line) => _ = writeln!(text, "{time}{line}"),
            None => left_out += 1,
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

/// A text of the agent, without the parts that can have anything in them.
fn known(text: &str) -> Option<String> {
    if text.starts_with("Receiver `")
        || text.starts_with("receiver `")
        || text.starts_with("Heartbeat: ")
    {
        let who = text.split([' ', ':']).next()?;
        let Some((what, rest)) = FAILURES
            .iter()
            .find_map(|what| Some((what, text.split_once(what)?.1)))
        else {
            return Some(format!("{who}: a failure that `pocketop status` shows"));
        };
        // Such as `404`, `(550)` and `(os error 111)`.
        let is_code = |part: &&str| {
            let number = part.strip_prefix("os error ").unwrap_or(part);
            !number.is_empty() && number.len() < 6 && number.bytes().all(|b| b.is_ascii_digit())
        };
        let code = rest.split(['(', ')', ':']).find(is_code);
        let code = code.map(|code| format!(" ({code})")).unwrap_or_default();
        return Some(format!("{who}: {}{code}", what.trim_end()));
    }
    if let Some((start, rest)) = text.split_once("has a mistake (") {
        // The place can be the name of a receiver or a rule.
        let place = rest.split([',', ')']).next()?;
        let line = place
            .strip_prefix("line ")
            .filter(|line| line.parse::<u32>().is_ok());
        let line = line
            .map(|line| format!(" in line {line}"))
            .unwrap_or_default();
        return (start == "The config file ")
            .then(|| format!("The config file has a mistake{line}"));
    }
    if text.contains("There is no interface `") {
        return Some("There is no interface with the name in remote.interface".into());
    }
    if text.contains("The interface ") && text.contains(" only has public addresses") {
        return Some("The interface only has public addresses".into());
    }
    if text.contains(" is damaged. It had what was changed about the recording") {
        return Some("The changes to the recording are damaged".into());
    }
    // What follows can quote the file, which has names of devices and receivers.
    let text = match text.split_once(" is damaged: ") {
        Some((start, _)) => format!("{start} is damaged"),
        None => text.to_owned(),
    };
    KNOWN
        .iter()
        .any(|start| text.starts_with(start))
        .then_some(text)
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

/// Takes out these names, folders of users, and all addresses.
fn clean(text: &str, names: &[String]) -> String {
    let mut text = without_addresses(text);
    for name in names {
        text = without_name(&text, name);
        // `atlas` is as telling as `atlas.example.com`.
        if let Some((short, _)) = name.split_once('.')
            && !short.is_empty()
        {
            text = without_name(&text, short);
        }
    }
    for (start, ends) in [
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

/// Whole words only, in upper and lower case, with the domain behind the name of a machine.
fn without_name(text: &str, name: &str) -> String {
    let is_word = |letter: Option<char>| letter.is_some_and(char::is_alphanumeric);
    let mut result = String::new();
    let mut before = None;
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let end = if is_word(before) {
            None
        } else {
            end_of(rest, name).filter(|end| !is_word(rest[*end..].chars().next()))
        };
        if let Some(end) = end {
            result.push_str("(name)");
            before = Some(')');
            rest = &rest[end..];
            while let Some(domain) = rest.strip_prefix('.')
                && is_word(domain.chars().next())
            {
                let end = domain.find(|c: char| !c.is_alphanumeric() && c != '-');
                rest = &domain[end.unwrap_or(domain.len())..];
            }
        } else {
            result.push(letter);
            before = Some(letter);
            rest = &rest[letter.len_utf8()..];
        }
    }
    result
}

/// Where `name` ends in `text`, when it begins with it.
fn end_of(text: &str, name: &str) -> Option<usize> {
    let mut letters = text.char_indices();
    for expected in name.chars() {
        let (_, found) = letters.next()?;
        if !found.to_lowercase().eq(expected.to_lowercase()) {
            return None;
        }
    }
    Some(letters.next().map_or(text.len(), |(index, _)| index))
}

fn without_addresses(text: &str) -> String {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || ".:_-%@+".contains(letter);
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
        } else if has_address(word) {
            result.push_str("(address)");
        } else {
            result.push_str(word);
        }
    }
    result.push_str(rest);
    result
}

/// Of a machine, a network card or a person, also with something before or behind it, such as a
/// port. Better too much than too little.
fn has_address(word: &str) -> bool {
    let is_v4 = |part: &str| part.trim_matches('.').parse::<Ipv4Addr>().is_ok();
    let is_card = |separator| {
        let parts: Vec<&str> = word.split(separator).collect();
        let is_byte = |part: &&str| part.len() == 2 && u8::from_str_radix(part, 16).is_ok();
        parts.windows(6).any(|parts| parts.iter().all(is_byte))
    };
    word.contains('@')
        || word
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .any(is_v4)
        || is_card(':')
        || is_card('-')
        || has_v6(word)
}

fn has_v6(word: &str) -> bool {
    let word = word.split('%').next().unwrap_or_default();
    let word = word.trim_matches(['.', '-', '_']);
    // Where a group of digits can begin and end.
    let colons = || word.match_indices(':').map(|(index, _)| index);
    let starts = || {
        [0].into_iter()
            .chain(colons())
            .chain(colons().map(|index| index + 1))
    };
    let ends = || {
        colons()
            .chain(colons().map(|index| index + 1))
            .chain([word.len()])
    };
    starts().any(|start| {
        ends().any(|end| {
            // `de::` is a part of the path of a function.
            let part = &word[start..end.max(start)];
            part.contains(|c: char| c.is_ascii_digit()) && part.parse::<Ipv6Addr>().is_ok()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_addresses_go() {
        let names = ["atlas.example.com", "Łukasz", "jo"].map(str::to_owned);
        for (text, expected) in [
            ("connect to 192.168.1.5:7677", "connect to (address)"),
            (
                "cannot listen on 192.168.1.5:7677: Address already in use (os error 98)",
                "cannot listen on (address) Address already in use (os error 98)",
            ),
            (
                "on [fe80::1%eth0]:7677, 10.0.0.1.",
                "on [(address)]:7677, (address)",
            ),
            ("from 2001:db8::1: refused", "from (address) refused"),
            (
                "IP6:2001:db8::1 ip:10.0.0.5 2001:db8::",
                "(address) (address) (address)",
            ),
            ("aa:bb:cc:dd:ee:ff 00-1a-2B-3c-4d-5e", "(address) (address)"),
            ("to jo.doe@acme.com", "to (address)"),
            ("see https://u:p@a.b/c?token=1 now", "see (address) now"),
            (
                "ATLAS, atlas.corp.example.com. Not atlases",
                "(name), (name). Not atlases",
            ),
            ("łukasz-pc", "(name)-pc"),
            (
                "`sudo /data/jo/bin/pocketop start`",
                "`sudo /data/(name)/bin/pocketop start`",
            ),
            (
                "Cannot read /home/ann/x: no",
                "Cannot read /home/(name)/x: no",
            ),
            (r"C:\Users\Ann Doe\x.db", r"C:\Users\(name)\x.db"),
            (
                "at serde::de::Error, 12:30, 6.12.63-arch1-1",
                "at serde::de::Error, 12:30, 6.12.63-arch1-1",
            ),
            ("a\u{1b}[2Jb\n", "a?[2Jb\n"),
        ] {
            assert_eq!(clean(text, &names), expected);
        }
        assert_eq!(
            without_quoted("disk.used_percent[\"/mnt/jo\"] > 95 and service['x'] == 1"),
            "disk.used_percent[\"...\"] > 95 and service['...'] == 1"
        );
    }

    #[test]
    fn only_known_parts_of_a_text_stay() {
        for (text, expected) in [
            (
                "Receiver `jo`: the mail server did not take the message: permanent error (550): \
                 5.1.1 <jo@acme.com>: Recipient rejected (mx.acme.com). The message is lost",
                Some("Receiver: the mail server did not take the message (550)"),
            ),
            (
                "receiver `jo`: the server answered 404: it does not know this address. Check it, \
                 and the token (no topic jo)",
                Some("receiver: the server answered (404)"),
            ),
            (
                "Heartbeat: cannot reach the server: Connection refused (os error 111)",
                Some("Heartbeat: cannot reach the server (os error 111)"),
            ),
            (
                "Receiver `jo`: cannot read /etc/pocketop/jo.token: no",
                Some("Receiver: cannot read"),
            ),
            (
                "The config file has a mistake (line 12, column 1, receivers.jo), so the defaults",
                Some("The config file has a mistake in line 12"),
            ),
            (
                "The config file has a mistake (receiver `jo`), so the defaults are used",
                Some("The config file has a mistake"),
            ),
            (
                "Devices cannot connect: There is no interface `wg-jo` with an address. Set \
                 remote.interface to one of these: lo, jo",
                Some("There is no interface with the name in remote.interface"),
            ),
            (
                "Devices cannot connect: /x/devices.json is damaged: invalid type: string \"Jo\"",
                Some("Devices cannot connect: /x/devices.json is damaged"),
            ),
            ("The agent runs", Some("The agent runs")),
            ("Cannot pair Phone of Jo: cannot write", None),
            ("Phone of Jo asked to end firefox", None),
        ] {
            assert_eq!(known(text).as_deref(), expected, "{text}");
        }
    }
}
