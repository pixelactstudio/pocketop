//! Tailscale, and Headscale, which has the same program: it knows whose each device in the tailnet
//! is, and which machines there are.

use std::env;
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{Found, Provider};
use crate::interface;

/// It only asks the Tailscale of this computer.
const QUICK: Duration = Duration::from_secs(10);

pub const PROVIDER: Provider = Provider {
    name: "tailscale",
    interface: || interface::find("tailscale").ok(),
    person,
};

fn person(peer: SocketAddr) -> Option<String> {
    let peer = peer.to_string();
    person_in(&json(&find()?, &["whois", "--json", &peer]).ok()?)
}

/// The login in what `tailscale whois --json` says. A device with tags is nobody's.
fn person_in(whois: &Value) -> Option<String> {
    let node = whois["Node"].as_object()?;
    if is_tagged(whois.get("Node")?) || node.get("ID")?.as_u64()? == 0 {
        return None;
    }
    login(&whois["UserProfile"])
}

/// The other devices of the same user and those with tags, which are on right now. Phones are none
/// that anybody watches.
pub fn machines() -> Result<Vec<Found>, String> {
    let program = find().ok_or("Tailscale is not installed here")?;
    Ok(machines_in(&json(&program, &["status", "--json"])?))
}

/// Whose devices may look at this machine if somebody allows that, for a question.
pub fn me() -> Option<String> {
    owner(&json(&find()?, &["status", "--json"]).ok()?)
}

fn machines_in(status: &Value) -> Vec<Found> {
    if status["BackendState"] != "Running" {
        return Vec::new();
    }
    let user = status["Self"]["UserID"].as_u64();
    let peers = status["Peer"].as_object().into_iter().flatten();
    let mut found: Vec<_> = peers
        .filter(|(_, peer)| {
            let system = peer["OS"].as_str().unwrap_or_default();
            peer["Online"] == true
                && !["android", "iOS", "tvOS"].contains(&system)
                && (is_tagged(peer) || peer["UserID"].as_u64() == user)
        })
        .filter_map(|(_, peer)| {
            let own = peer["TailscaleIPs"].as_array()?.iter();
            let address = own
                .filter_map(|one| one.as_str()?.parse::<IpAddr>().ok())
                .find(|one| interface::is_tailscale(*one))?;
            let name = peer["DNSName"].as_str()?.split('.').next()?;
            Some(Found {
                name: if name.is_empty() {
                    peer["HostName"].as_str()?.to_owned()
                } else {
                    name.to_owned()
                },
                address,
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

fn is_tagged(node: &Value) -> bool {
    node["Tags"].as_array().is_some_and(|tags| !tags.is_empty())
}

/// Tailscale writes other than ASCII in a way of its own, so such a login is not taken.
fn login(user: &Value) -> Option<String> {
    let login = user["LoginName"].as_str()?;
    let is_plain = !login.is_empty() && login.bytes().all(|byte| byte.is_ascii_graphic());
    is_plain.then(|| login.to_owned())
}

/// The program of Tailscale, if it is installed.
pub fn find() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "tailscale.exe"
    } else {
        "tailscale"
    };
    // The app of macOS and the installer of Windows do not always put it into PATH.
    let installed = if cfg!(target_os = "macos") {
        Some("/Applications/Tailscale.app/Contents/MacOS/Tailscale".into())
    } else if cfg!(windows) {
        env::var_os("ProgramFiles")
            .map(|folder| PathBuf::from(folder).join(r"Tailscale\tailscale.exe"))
    } else {
        None
    };
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        // `sudo` may run it, so not one from wherever this was started.
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .chain(installed)
        .find(|program| program.is_file())
}

pub fn tailscale(program: &Path) -> Command {
    let mut command = Command::new(program);
    // The program in the app of macOS is also the app. This makes it act as the program.
    command.env("TAILSCALE_BE_CLI", "1").stdin(Stdio::null());
    command
}

/// What `tailscale … --json` says.
pub fn json(program: &Path, arguments: &[&str]) -> Result<Value, String> {
    let failed = |why: String| format!("`tailscale {}` did not work: {why}.", arguments.join(" "));
    let mut child = tailscale(program)
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| failed(error.to_string()))?;
    // Read while it runs: a large tailnet fills the pipe.
    let mut output = child.stdout.take().expect("it is piped");
    let reader = thread::spawn(move || {
        let mut text = String::new();
        output.read_to_string(&mut text).map(|_| text)
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < QUICK => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed("no answer within 10 seconds".into()));
            }
        }
    };
    if !status.success() {
        let mut error = Vec::new();
        if let Some(mut pipe) = child.stderr.take() {
            let _ = pipe.read_to_end(&mut error);
        }
        return Err(failed(short(&error)));
    }
    let text = reader.join().expect("it does not panic");
    let text = text.map_err(|error| failed(error.to_string()))?;
    serde_json::from_str(&text).map_err(|error| failed(error.to_string()))
}

/// The first line of what went wrong that is more than a warning.
pub fn short(stderr: &[u8]) -> String {
    String::from_utf8_lossy(stderr)
        .lines()
        .map(|line| line.trim().trim_end_matches('.'))
        .find(|line| !line.is_empty() && !line.starts_with("Warning:"))
        .unwrap_or("it said nothing")
        .to_owned()
}

/// Whose this computer is, as Tailscale names that user in the requests it passes on. A computer
/// with tags is nobody's.
pub fn owner(status: &Value) -> Option<String> {
    let own = &status["Self"];
    if is_tagged(own) {
        return None;
    }
    login(&status["User"][own["UserID"].as_u64()?.to_string()])
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn knows_whose_a_device_is() {
        let whois = json!({
            "Node": { "ID": 7, "User": 12, "Name": "atlas.tail1234.ts.net." },
            "UserProfile": { "ID": 12, "LoginName": "dana@example.com" },
        });
        assert_eq!(person_in(&whois).as_deref(), Some("dana@example.com"));
        for (at, value) in [
            // The profile of a device with tags says `tagged-devices`.
            ("/Node", json!({ "ID": 7, "Tags": ["tag:server"] })),
            ("/Node", json!(null)),
            ("/Node", json!({})),
            ("/UserProfile", json!(null)),
            ("/UserProfile", json!({ "LoginName": "" })),
            (
                "/UserProfile",
                json!({ "LoginName": "d\u{e4}na@example.com" }),
            ),
            ("/UserProfile", json!({ "LoginName": 5 })),
        ] {
            let mut odd = whois.clone();
            *odd.pointer_mut(at).unwrap() = value;
            assert_eq!(person_in(&odd), None, "{odd}");
        }
        assert_eq!(person_in(&json!(null)), None);
    }

    #[test]
    fn finds_the_machines_of_the_same_user() {
        let peer = |name: &str, more: Value| {
            let mut peer = json!({
                "HostName": name, "DNSName": format!("{name}.tail1234.ts.net."), "OS": "linux",
                "UserID": 12, "Online": true, "TailscaleIPs": ["100.64.0.7", "fd7a:115c:a1e0::7"],
            });
            let more = more.as_object().unwrap().clone();
            peer.as_object_mut().unwrap().extend(more);
            peer
        };
        let status = json!({
            "BackendState": "Running",
            "Self": { "UserID": 12 },
            "Peer": {
                "1": peer("zeus", json!({})),
                "2": peer("atlas", json!({ "UserID": 99, "Tags": ["tag:server"] })),
                "3": peer("phone", json!({ "OS": "android" })),
                "4": peer("off", json!({ "Online": false })),
                "5": peer("other", json!({ "UserID": 13 })),
                "6": peer("odd", json!({ "TailscaleIPs": ["203.0.113.9", "x"] })),
                "7": json!(null),
            },
        });
        let found = machines_in(&status);
        let names: Vec<_> = found.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["atlas", "zeus"]);
        assert_eq!(found[0].address.to_string(), "100.64.0.7");
        assert!(machines_in(&json!({ "BackendState": "Stopped" })).is_empty());
        assert!(machines_in(&json!(null)).is_empty());
    }
}
