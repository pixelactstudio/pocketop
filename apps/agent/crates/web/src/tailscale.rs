//! `pocketop web --tailscale`: Tailscale passes the page on to the other devices of the tailnet,
//! the only way in from another computer. Tailscale keeps what it passes on, and it is only read
//! from there, so nothing of it is written here.

use std::env;
use std::io::{self, IsTerminal, Read};
use std::iter;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::{Options, PORT, TIMES, always, hand_over, may, prepare, refuse_root, say};

/// For `status`, which only asks the Tailscale of this computer.
const QUICK: Duration = Duration::from_secs(10);
const NEEDED: &str = "this needs Tailscale, which is not installed here: \
                      https://tailscale.com/download. Nothing was changed.";

/// `--tailscale on`: the page starts with the login, and Tailscale passes it on. Gives the link
/// for the other device, unless the page only starts with the next login.
pub async fn turn_on(options: Options) -> Result<Option<String>, String> {
    let store = prepare()?;
    let port = always::lasting_port(&store, options.port, "--tailscale").await?;
    // All that Tailscale can refuse, before anything is changed.
    let node = Node::find(find().ok_or(NEEDED)?)?;
    let is_passed_on = node.check(port)?;
    let runs = always::start(&store, port, true).await?;
    if !is_passed_on {
        node.add(port, io::stdin().is_terminal()).map_err(|error| {
            format!(
                "{error}\nThe page itself is on, for this computer only. Run `pocketop web \
                 --tailscale on` again for a link."
            )
        })?;
    }
    let address = node.address(port);
    say(&format!(
        "Your devices in the tailnet reach the page at {address}\n\
         The page starts with your login. `pocketop web --tailscale on` gives a new link at any \
         time, and `pocketop web --tailscale off` turns this off."
    ));
    if cfg!(target_os = "linux") {
        say("On a server, `loginctl enable-linger` keeps it running without a login.");
    }
    if !runs {
        return Ok(None);
    }
    let link = hand_over(&store, port, TIMES.code, options.control, Some(&address)).await?;
    say(&format!(
        "\nOpen this link on the other device. It works once, for 5 minutes:\n\n    {link}\n\n{}",
        may(options.control, "pocketop web --tailscale on")
    ));
    Ok(Some(link))
}

/// `--tailscale off`: the page stays on, for this computer.
pub fn turn_off(port: Option<u16>) -> Result<(), String> {
    refuse_root()?;
    let node = Node::find(find().ok_or(NEEDED)?)?;
    let port = port.or_else(always::noted_port).unwrap_or(PORT);
    if node.remove(port, io::stdin().is_terminal())? {
        say(&format!(
            "Tailscale no longer passes port {port} on. The page stays on for this computer. \
             `pocketop web --always off` stops it."
        ));
    } else {
        say(&format!(
            "Tailscale does not pass the page on at port {port}. Nothing was changed."
        ));
    }
    Ok(())
}

/// Takes back a port that the page leaves, for `--always off` and another `--port`: whatever takes
/// it later must not be passed on to the tailnet. Silent without Tailscale, and when it does not
/// pass the page on there. True when it did.
pub fn leave(port: u16, can_ask: bool) -> bool {
    let Some(program) = find() else {
        return false;
    };
    let Ok(node) = Node::find(program.clone()) else {
        // Not connected, it changes nothing, but goes on with it later.
        let still = json(&program, &["serve", "status", "--json"])
            .is_ok_and(|config| is_kept(&config, port));
        if still {
            say(&format!(
                "Tailscale is not connected, so it could not be told to stop passing port {port} \
                 on. Once it is connected again, run `tailscale serve --https={port} off`."
            ));
        }
        return still;
    };
    match node.remove(port, can_ask) {
        Ok(false) => return false,
        Ok(true) => say(&format!("Tailscale no longer passes port {port} on.")),
        Err(error) => say(&format!("Tailscale may still pass port {port} on. {error}")),
    }
    true
}

/// The program of Tailscale, if it is installed.
fn find() -> Option<PathBuf> {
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

fn tailscale(program: &Path) -> Command {
    let mut command = Command::new(program);
    // The program in the app of macOS is also the app. This makes it act as the program.
    command.env("TAILSCALE_BE_CLI", "1").stdin(Stdio::null());
    command
}

/// What `tailscale … --json` says.
fn json(program: &Path, arguments: &[&str]) -> Result<Value, String> {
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
fn short(stderr: &[u8]) -> String {
    String::from_utf8_lossy(stderr)
        .lines()
        .map(|line| line.trim().trim_end_matches('.'))
        .find(|line| !line.is_empty() && !line.starts_with("Warning:"))
        .unwrap_or("it said nothing")
        .to_owned()
}

/// What Tailscale passes a port on to.
fn target(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// What Tailscale does with a port of this computer in the tailnet.
#[derive(Debug, PartialEq)]
enum Entry {
    Free,
    /// It passes the page on.
    Ours,
    /// It passes something else on.
    Taken,
    /// It passes the port on to the whole internet.
    Funnel,
}

/// From `tailscale serve status --json`, which is `{}` or `null` when nothing is passed on.
fn entry(config: &Value, name: &str, port: u16) -> Entry {
    // Also what a `tailscale serve` that runs in a terminal passes on.
    let sessions = config["Foreground"].as_object().into_iter().flatten();
    let mut all = iter::once(config).chain(sessions.map(|(_, session)| session));
    let host = format!("{name}:{port}");
    if all.clone().any(|one| one["AllowFunnel"][&host] == true) {
        Entry::Funnel
    } else if is_ours(config, name, port) {
        Entry::Ours
    } else if all.any(|one| !one["TCP"][port.to_string()].is_null()) {
        Entry::Taken
    } else {
        Entry::Free
    }
}

/// The page and nothing else: the one path `/`, to the same port of this computer.
fn is_ours(config: &Value, name: &str, port: u16) -> bool {
    let handlers = config["Web"][format!("{name}:{port}")]["Handlers"].as_object();
    handlers.is_some_and(|handlers| {
        handlers.len() == 1
            && handlers
                .get("/")
                .is_some_and(|handler| handler["Proxy"] == target(port))
    })
}

/// Whether the page is what is passed on at the port, when Tailscale does not say the name of this
/// computer.
fn is_kept(config: &Value, port: u16) -> bool {
    let hosts = config["Web"].as_object().into_iter().flatten();
    hosts
        .filter_map(|(host, _)| host.strip_suffix(&format!(":{port}")))
        .any(|name| is_ours(config, name, port))
}

/// This computer in its tailnet, through the `tailscale` program.
struct Node {
    program: PathBuf,
    /// Such as `atlas.tail1234.ts.net`.
    name: String,
    /// Whether HTTPS is on for the tailnet.
    has_https: bool,
}

impl Node {
    fn find(program: PathBuf) -> Result<Self, String> {
        let status = json(&program, &["status", "--json"]).map_err(|error| {
            format!("{error}\nOpen Tailscale, then run this again. Nothing was changed.")
        })?;
        Self::read(program, &status)
    }

    fn read(program: PathBuf, status: &Value) -> Result<Self, String> {
        if status["BackendState"] != "Running" {
            return Err(
                "Tailscale is not connected. Open Tailscale or run `tailscale up`, then run \
                 this again. Nothing was changed."
                    .into(),
            );
        }
        let name = status["Self"]["DNSName"].as_str().unwrap_or_default();
        let name = name.trim_end_matches('.');
        if name.is_empty() {
            return Err(
                "this computer has no name in your tailnet, because MagicDNS is off. Turn it on \
                 in the DNS settings of the tailnet, https://login.tailscale.com/admin/dns, then \
                 run this again. Nothing was changed."
                    .into(),
            );
        }
        let certificates = status["CertDomains"].as_array();
        Ok(Self {
            program,
            name: name.to_owned(),
            has_https: certificates.is_some_and(|names| !names.is_empty()),
        })
    }

    fn address(&self, port: u16) -> String {
        format!("https://{}:{port}", self.name)
    }

    fn config(&self) -> Result<Value, String> {
        json(&self.program, &["serve", "status", "--json"])
    }

    /// Whether the page is passed on already. An error when the port cannot be had for it.
    fn check(&self, port: u16) -> Result<bool, String> {
        let config = self
            .config()
            .map_err(|error| format!("{error} Nothing was changed."))?;
        match entry(&config, &self.name, port) {
            Entry::Free => Ok(false),
            Entry::Ours => Ok(true),
            Entry::Taken => Err(format!(
                "Tailscale already passes port {port} on to something else, as `tailscale serve \
                 status` shows. Pick another port with `--port`. Nothing was changed."
            )),
            Entry::Funnel => Err(format!(
                "Tailscale Funnel opens port {port} to the whole internet, and the page must not \
                 be there. `tailscale funnel --https={port} off` ends that. Nothing was changed."
            )),
        }
    }

    fn add(&self, port: u16, can_ask: bool) -> Result<(), String> {
        if !self.has_https {
            say(
                "Tailscale may now show an address to allow HTTPS for your tailnet. Open it, and \
                 this goes on.",
            );
        }
        let https = format!("--https={port}");
        self.serve(&["--bg", "--yes", &https, &target(port)], can_ask)?;
        // It can end well after it only showed where to allow HTTPS.
        if !is_ours(&self.config()?, &self.name, port) {
            return Err(
                "Tailscale does not pass the page on yet. Allow HTTPS for your tailnet at the \
                 address that Tailscale shows, or at https://login.tailscale.com/admin/dns, then \
                 run this again."
                    .into(),
            );
        }
        Ok(())
    }

    /// Stops passing the port on, only when the page is what is passed on there. False when not.
    fn remove(&self, port: u16, can_ask: bool) -> Result<bool, String> {
        let https = format!("--https={port}");
        let config = self.config().map_err(|error| {
            format!(
                "{error} If `tailscale serve status` shows the page, remove it with `tailscale \
                 serve {https} off`."
            )
        })?;
        if !is_ours(&config, &self.name, port) {
            return Ok(false);
        }
        self.serve(&[&https, "off"], can_ask)?;
        Ok(true)
    }

    /// `tailscale serve`, as the user. On Linux, only root and the operator of Tailscale may, so
    /// then `sudo` asks for the password, if `can_ask`.
    fn serve(&self, arguments: &[&str], can_ask: bool) -> Result<(), String> {
        // Without HTTPS in the tailnet, it prints where to allow that, and waits.
        let shown = || {
            if self.has_https {
                Stdio::null()
            } else {
                Stdio::inherit()
            }
        };
        // Windows has it in PATH, and in a folder with a space.
        let program = if cfg!(windows) {
            Path::new("tailscale")
        } else {
            &self.program
        };
        let mut by_hand = format!("{} serve {}", program.display(), arguments.join(" "));
        let output = tailscale(&self.program)
            .arg("serve")
            .args(arguments)
            .stdout(shown())
            .stderr(Stdio::piped())
            .output()
            .map_err(|error| format!("cannot run {}: {error}", self.program.display()))?;
        if output.status.success() {
            return Ok(());
        }
        let error = String::from_utf8_lossy(&output.stderr).to_lowercase();
        let why = if cfg!(unix) && error.contains("access denied") {
            by_hand = format!("sudo {by_hand}");
            if can_ask {
                say("Tailscale needs an administrator for this, so `sudo` asks for your password.");
                let status = Command::new("sudo")
                    .arg(&self.program)
                    .arg("serve")
                    .args(arguments)
                    .stdout(shown())
                    .status();
                if status.is_ok_and(|status| status.success()) {
                    return Ok(());
                }
                "That did not work.".into()
            } else {
                "Tailscale needs an administrator for this.".into()
            }
        } else {
            format!("`tailscale serve` did not work: {}.", short(&output.stderr))
        };
        Err(format!("{why} Run it yourself: `{by_hand}`"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NAME: &str = "atlas.tail1234.ts.net";

    /// What Tailscale says when it passes `port` of the tailnet on to `proxy`.
    fn passes(port: u16, proxy: &str) -> Value {
        json!({
            "TCP": { port.to_string(): { "HTTPS": true } },
            "Web": { format!("{NAME}:{port}"): { "Handlers": { "/": { "Proxy": proxy } } } },
        })
    }

    #[test]
    fn tells_what_tailscale_does_with_a_port() {
        let ours = passes(9000, "http://127.0.0.1:9000");
        for nothing in [json!(null), json!({}), passes(443, "http://127.0.0.1:9000")] {
            assert_eq!(entry(&nothing, NAME, 9000), Entry::Free, "{nothing}");
        }
        assert_eq!(entry(&ours, NAME, 9000), Entry::Ours);
        // Also without the name of this computer.
        assert!(is_kept(&ours, 9000));
        assert!(!is_kept(&ours, 900) && !is_kept(&json!(null), 9000));

        let mut more = ours.clone();
        more["Web"][format!("{NAME}:9000")]["Handlers"]["/api"] = json!({ "Proxy": "x" });
        for other in [
            more,
            passes(9000, "http://127.0.0.1:3000"),
            json!({ "TCP": { "9000": { "TCPForward": "127.0.0.1:22" } } }),
            // A `tailscale serve` in a terminal.
            json!({ "Foreground": { "session": ours.clone() } }),
        ] {
            assert_eq!(entry(&other, NAME, 9000), Entry::Taken, "{other}");
        }

        let funnel = json!({ format!("{NAME}:9000"): true });
        let mut open = ours.clone();
        open["AllowFunnel"] = funnel.clone();
        assert_eq!(entry(&open, NAME, 9000), Entry::Funnel);
        // It is still the page, so it can be removed.
        assert!(is_ours(&open, NAME, 9000));
        let session = json!({ "Foreground": { "session": { "AllowFunnel": funnel } } });
        assert_eq!(entry(&session, NAME, 9000), Entry::Funnel);
    }

    #[test]
    fn reads_the_name_of_this_computer() {
        let read = |status: Value| Node::read("tailscale".into(), &status);
        let status = json!({
            "BackendState": "Running",
            "Self": { "DNSName": format!("{NAME}.") },
            "CertDomains": null,
        });
        let node = read(status.clone()).unwrap();
        assert_eq!(node.address(9000), "https://atlas.tail1234.ts.net:9000");
        assert!(!node.has_https);
        let mut secure = status.clone();
        secure["CertDomains"] = json!([NAME]);
        assert!(read(secure).unwrap().has_https);

        for (field, value, said) in [
            ("BackendState", json!("Stopped"), "tailscale up"),
            ("Self", json!({ "DNSName": "" }), "MagicDNS"),
        ] {
            let mut status = status.clone();
            status[field] = value;
            let error = read(status).err().unwrap();
            assert!(error.contains(said), "{error}");
        }
    }

    /// A script in the place of `tailscale`. It keeps what it passes on in `serve.json`, and
    /// writes each call into `calls`.
    #[cfg(unix)]
    struct Fake(crate::tests::Directory);

    #[cfg(unix)]
    impl Fake {
        const SCRIPT: &str = r#"#!/bin/sh
cd "${0%/*}"
echo "$*" >> calls
case "$*" in
    "status --json") cat status.json ;;
    "serve status --json") cat serve.json 2>/dev/null || echo '{}' ;;
    *)
        if [ -f denied ]; then echo 'error: Access denied: serve config denied' >&2; exit 1; fi
        if [ -f no-https ]; then exit 0; fi
        case "$*" in
            "serve --bg --yes --https=9000 http://127.0.0.1:9000") cp ours.json serve.json ;;
            "serve --https=9000 off") rm serve.json ;;
            *) exit 2 ;;
        esac ;;
esac
"#;

        fn new() -> Self {
            let folder = crate::tests::Directory::new();
            let fake = Self(folder);
            // Written by another process: a file that this one still has open for another test
            // that starts a program cannot be run.
            let written = Command::new("sh")
                .args(["-c", r#"printf %s "$1" > "$0" && chmod +x "$0""#])
                .arg(fake.program())
                .arg(Self::SCRIPT)
                .status();
            assert!(written.unwrap().success());
            fake.put(
                "status.json",
                &json!({
                    "BackendState": "Running",
                    "Self": { "DNSName": format!("{NAME}.") },
                    "CertDomains": [NAME],
                }),
            );
            fake.put("ours.json", &passes(9000, "http://127.0.0.1:9000"));
            fake
        }

        fn program(&self) -> PathBuf {
            self.0.0.join("tailscale")
        }

        fn put(&self, file: &str, value: &Value) {
            std::fs::write(self.0.0.join(file), value.to_string()).unwrap();
        }

        fn node(&self) -> Node {
            Node::find(self.program()).unwrap()
        }

        /// The calls that would have changed something.
        fn changes(&self) -> Vec<String> {
            let calls = std::fs::read_to_string(self.0.0.join("calls")).unwrap();
            calls
                .lines()
                .filter(|call| !call.contains("status"))
                .map(str::to_owned)
                .collect()
        }
    }

    #[cfg(unix)]
    #[test]
    fn passes_the_page_on_and_takes_it_back() {
        let fake = Fake::new();
        let node = fake.node();
        assert_eq!(node.check(9000), Ok(false));
        node.add(9000, false).unwrap();
        assert_eq!(node.check(9000), Ok(true));
        assert_eq!(node.remove(9000, false), Ok(true));
        assert_eq!(node.remove(9000, false), Ok(false));
        assert_eq!(
            fake.changes(),
            [
                "serve --bg --yes --https=9000 http://127.0.0.1:9000",
                "serve --https=9000 off"
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn leaves_what_is_not_the_page_alone() {
        let fake = Fake::new();
        let mut open = passes(9000, "http://127.0.0.1:9000");
        open["AllowFunnel"] = json!({ format!("{NAME}:9000"): true });
        for (config, said) in [
            (passes(9000, "http://127.0.0.1:3000"), "`--port`"),
            (open, "Funnel"),
        ] {
            fake.put("serve.json", &config);
            let error = fake.node().check(9000).unwrap_err();
            assert!(
                error.contains(said) && error.ends_with("Nothing was changed."),
                "{error}"
            );
        }
        fake.put("serve.json", &passes(9000, "http://127.0.0.1:3000"));
        assert_eq!(fake.node().remove(9000, false), Ok(false));
        assert!(fake.changes().is_empty(), "{:?}", fake.changes());
    }

    #[cfg(unix)]
    #[test]
    fn says_what_to_run_when_it_cannot_do_it() {
        let fake = Fake::new();
        std::fs::write(fake.0.0.join("denied"), "").unwrap();
        let program = fake.program().display().to_string();
        let error = fake.node().add(9000, false).unwrap_err();
        let command =
            format!("`sudo {program} serve --bg --yes --https=9000 http://127.0.0.1:9000`");
        assert!(error.contains(&command), "{error}");
        fake.put("serve.json", &passes(9000, "http://127.0.0.1:9000"));
        let error = fake.node().remove(9000, false).unwrap_err();
        let command = format!("`sudo {program} serve --https=9000 off`");
        assert!(error.contains(&command), "{error}");

        // It ends well, but only showed where to allow HTTPS.
        std::fs::remove_file(fake.0.0.join("denied")).unwrap();
        std::fs::remove_file(fake.0.0.join("serve.json")).unwrap();
        std::fs::write(fake.0.0.join("no-https"), "").unwrap();
        let error = fake.node().add(9000, false).unwrap_err();
        assert!(error.contains("Allow HTTPS"), "{error}");
    }
}
