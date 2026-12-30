//! `pocketop web --tailscale`: Tailscale passes the page on to the other devices of the tailnet,
//! the only way in from another computer. Tailscale keeps what it passes on, and it is only read
//! from there. The page is used with HTTPS. Plain HTTP is passed on too, for the short name of this
//! computer, and the server only sends it on to HTTPS.

use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read};
use std::iter;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::store::{self, Store, Tailnet};
use crate::{
    Options, PORT, TIMES, WHOEVER, always, hand_over, prepare, refuse_root, say, settings,
};

/// For `status`, which only asks the Tailscale of this computer.
const QUICK: Duration = Duration::from_secs(10);
const NEEDED: &str = "this needs Tailscale, which is not installed here: \
                      https://tailscale.com/download. Nothing was changed.";

/// `--tailscale on`: the page starts with the login, and Tailscale passes it on. Gives the link to
/// also show as a code to scan. None without one: the owner's devices need none, and none is made
/// when the page only starts with the next login.
pub async fn turn_on(mut options: Options) -> Result<Option<String>, String> {
    let web = settings(&mut options)?;
    let store = prepare()?;
    let port = always::lasting_port(&store, options.port, web.port, "--tailscale").await?;
    let https = https_port(port, web.tailscale_port)?;
    // All that Tailscale can refuse, before anything is changed.
    let node = Node::find(find().ok_or(NEEDED)?)?;
    let wanted = passes(port, https);
    let missing = node.check(wanted, store.tailnet())?;
    let runs = always::start(&store, port, true).await?;
    let address = node.address(https);
    node.pass_on(&store, wanted, &missing, io::stdin().is_terminal())
        .map_err(|error| {
            format!(
                "{error}\nThe page itself is on, for this computer. Run `pocketop web --tailscale \
                 on` again once this is solved."
            )
        })?;
    let typed = node.typed(port);
    match &node.owner {
        Some(owner) => say(&format!(
            "On your other devices, open: {typed}\n\
             Tailscale has to be on there, signed in as you ({owner}). There is no other sign-in.\n\
             The page starts with your login. `pocketop web --tailscale off` turns this off."
        )),
        None => say(&format!(
            "On your other devices, type this address: {typed}\n\
             It opens {address}. Tailscale has to be on there.\n\
             The page starts with your login. `pocketop web --tailscale on` gives a new link at \
             any time, and `pocketop web --tailscale off` turns this off."
        )),
    }
    if cfg!(target_os = "linux") {
        say("On a server, `loginctl enable-linger` keeps it running without a login.");
    }
    // The owner needs no link.
    if !runs || node.owner.is_some() && !options.link {
        return Ok(None);
    }
    let link = hand_over(&store, port, TIMES.code, Some(&address)).await?;
    say(&format!(
        "\nOpen this link on the other device. It works once, for 5 minutes:\n\n    {link}\n\n\
         {WHOEVER}"
    ));
    Ok(Some(link))
}

/// `--tailscale off`: the page stays on, for this computer.
pub fn turn_off(port: Option<u16>) -> Result<(), String> {
    refuse_root()?;
    let node = Node::find(find().ok_or(NEEDED)?)?;
    let port = port.or_else(always::noted_port).unwrap_or(PORT);
    if node.remove(&passed(port, noted()), io::stdin().is_terminal())? {
        forget_address();
        say(&format!(
            "Tailscale no longer passes the page of port {port} on. It stays on for this \
             computer. `pocketop web --always off` stops it."
        ));
    } else {
        say(&format!(
            "Tailscale does not pass on the page of port {port}. Nothing was changed."
        ));
    }
    Ok(())
}

/// Takes back the ports of a page that leaves them, for `--always off` and another `--port`:
/// whatever takes them later must not be passed on to the tailnet. Silent without Tailscale, and
/// when it does not pass the page on. True when it did.
pub fn leave(port: u16, can_ask: bool) -> bool {
    let Some(program) = find() else {
        return false;
    };
    let before = passed(port, noted());
    let Ok(node) = Node::find(program.clone()) else {
        // Not connected, it changes nothing, but goes on with it later.
        let still = json(&program, &["serve", "status", "--json"])
            .map_or_else(|_| Vec::new(), |config| kept(&config, before));
        if !still.is_empty() {
            let commands: Vec<String> = still
                .iter()
                .map(|pass| format!("`tailscale serve {}`", pass.off().join(" ")))
                .collect();
            say(&format!(
                "Tailscale is not connected, so it could not be told to stop passing the page of \
                 port {port} on. Once it is connected again, run {}.",
                commands.join(" and ")
            ));
        }
        return !still.is_empty();
    };
    match node.remove(&before, can_ask) {
        Ok(false) => return false,
        Ok(true) => {
            forget_address();
            say(&format!(
                "Tailscale no longer passes the page of port {port} on."
            ));
        }
        Err(error) => say(&format!(
            "Tailscale may still pass the page of port {port} on. {error}"
        )),
    }
    true
}

/// The note of `--tailscale on`. Creates nothing.
fn noted() -> Option<Tailnet> {
    let state = crate::state_dir().filter(|state| state.is_dir())?;
    Store::open(state).ok()?.tailnet()
}

/// The server sends nobody on from plain HTTP any more.
fn forget_address() {
    if let Some(state) = crate::state_dir() {
        let _ = fs::remove_file(state.join(store::ADDRESS));
    }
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

/// Whose this computer is, as Tailscale names that user in the requests it passes on. A computer
/// with tags is nobody's. It writes other than ASCII in a way of its own, so such a login is not
/// taken.
fn owner(status: &Value) -> Option<String> {
    let own = &status["Self"];
    if own["Tags"].as_array().is_some_and(|tags| !tags.is_empty()) {
        return None;
    }
    let login = status["User"][own["UserID"].as_u64()?.to_string()]["LoginName"].as_str()?;
    let is_plain = !login.is_empty() && login.bytes().all(|byte| byte.is_ascii_graphic());
    is_plain.then(|| login.to_owned())
}

/// What Tailscale passes a port on to.
fn target(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// A port of this computer in the tailnet that Tailscale passes on to the page.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pass {
    /// `https` or `http`.
    scheme: &'static str,
    /// The port in the tailnet.
    at: u16,
    /// The port of the page on this computer.
    page: u16,
}

impl Pass {
    /// The arguments of `tailscale serve` that pass it on.
    fn on(self) -> Vec<String> {
        let flag = format!("--{}={}", self.scheme, self.at);
        vec!["--bg".into(), "--yes".into(), flag, target(self.page)]
    }

    fn off(self) -> Vec<String> {
        vec![format!("--{}={}", self.scheme, self.at), "off".into()]
    }
}

/// HTTPS on a port of its own, where the page is used, and plain HTTP on the port of the page, for
/// the short name, which has no certificate. HTTPS first: only that can need the user to allow
/// something.
fn passes(page: u16, https: u16) -> [Pass; 2] {
    let pass = |scheme, at| Pass { scheme, at, page };
    [pass("https", https), pass("http", page)]
}

/// What was passed on for the page: HTTPS where the note of `--tailscale on` says, and without a
/// note for this page on the next port.
fn passed(page: u16, note: Option<Tailnet>) -> [Pass; 2] {
    let note = note.filter(|note| note.page == page);
    passes(page, note.map_or(page.saturating_add(1), |note| note.at()))
}

/// The HTTPS port in the tailnet: `written`, that of the config file, or the one after the page.
fn https_port(page: u16, written: Option<u16>) -> Result<u16, String> {
    let https = written.or_else(|| page.checked_add(1)).ok_or(
        "`--tailscale on` also takes the port after that of the page, so not port 65535, unless \
         `tailscale_port` in [web] of the config file names another one. Nothing was changed.",
    )?;
    if https == page {
        return Err(format!(
            "`tailscale_port` in [web] of the config file is {https}, which is the port of the \
             page. They must not be the same. Nothing was changed."
        ));
    }
    Ok(https)
}

/// What Tailscale does with a port that the page wants.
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
fn entry(config: &Value, name: &str, pass: Pass) -> Entry {
    // Also what a `tailscale serve` that runs in a terminal passes on.
    let sessions = config["Foreground"].as_object().into_iter().flatten();
    let mut all = iter::once(config).chain(sessions.map(|(_, session)| session));
    let host = format!("{name}:{}", pass.at);
    if all.clone().any(|one| one["AllowFunnel"][&host] == true) {
        Entry::Funnel
    } else if is_ours(config, name, pass) {
        Entry::Ours
    } else if all.any(|one| !one["TCP"][pass.at.to_string()].is_null()) {
        Entry::Taken
    } else {
        Entry::Free
    }
}

/// The page and nothing else: the right scheme, and the one path `/` to the port of the page.
fn is_ours(config: &Value, name: &str, pass: Pass) -> bool {
    let scheme = pass.scheme.to_ascii_uppercase();
    let handlers = config["Web"][format!("{name}:{}", pass.at)]["Handlers"].as_object();
    config["TCP"][pass.at.to_string()][scheme] == true
        && handlers.is_some_and(|handlers| {
            handlers.len() == 1
                && handlers
                    .get("/")
                    .is_some_and(|handler| handler["Proxy"] == target(pass.page))
        })
}

/// What of `passes` is passed on, when Tailscale does not say the name of this computer.
fn kept(config: &Value, passes: [Pass; 2]) -> Vec<Pass> {
    let is_kept = |pass: &Pass| {
        let hosts = config["Web"].as_object().into_iter().flatten();
        let end = format!(":{}", pass.at);
        hosts
            .filter_map(|(host, _)| host.strip_suffix(&end))
            .any(|name| is_ours(config, name, *pass))
    };
    passes.into_iter().filter(is_kept).collect()
}

/// Why `tailscale serve` did not do it.
struct Refused {
    why: String,
    /// By hand, it takes `sudo`.
    sudo: bool,
}

/// This computer in its tailnet, through the `tailscale` program.
struct Node {
    program: PathBuf,
    /// Such as `atlas.tail1234.ts.net`.
    name: String,
    /// Whether HTTPS is on for the tailnet.
    has_https: bool,
    /// The login whose devices need no sign-in, see [`owner`].
    owner: Option<String>,
    /// Its addresses in the tailnet.
    own: Vec<IpAddr>,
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
        let own = status["Self"]["TailscaleIPs"].as_array();
        let own = own.into_iter().flatten().filter_map(Value::as_str);
        Ok(Self {
            program,
            name: name.to_owned(),
            has_https: certificates.is_some_and(|names| !names.is_empty()),
            owner: owner(status),
            own: own.filter_map(|one| one.parse().ok()).collect(),
        })
    }

    /// Where the page is used.
    fn address(&self, https: u16) -> String {
        // Browsers leave 443 out of what they send, and the server compares that with this.
        let port = if https == 443 {
            String::new()
        } else {
            format!(":{https}")
        };
        format!("https://{}{port}", self.name)
    }

    /// What people type on their other devices: the short name, which plain HTTP takes.
    fn typed(&self, page: u16) -> String {
        let name = self.name.split('.').next().unwrap_or_default();
        format!("{name}:{page}")
    }

    fn config(&self) -> Result<Value, String> {
        json(&self.program, &["serve", "status", "--json"])
    }

    /// What is missing to pass the page on. An error when one of its ports cannot be had. What the
    /// note of before says is passed on goes first, so that is in nobody's way.
    fn check(&self, wanted: [Pass; 2], note: Option<Tailnet>) -> Result<Vec<Pass>, String> {
        let config = self
            .config()
            .map_err(|error| format!("{error} Nothing was changed."))?;
        let before = note.map(|note| passes(note.page, note.at()));
        let [https, http] = wanted;
        let mut missing = Vec::new();
        for pass in wanted {
            let port = pass.at;
            let is_leaving = before
                .iter()
                .flatten()
                .any(|old| old.at == port && is_ours(&config, &self.name, *old));
            match entry(&config, &self.name, pass) {
                Entry::Free => missing.push(pass),
                Entry::Ours => {}
                Entry::Taken if is_leaving => missing.push(pass),
                Entry::Taken => {
                    return Err(format!(
                        "Tailscale already passes port {port} on to something else, as \
                         `tailscale serve status` shows. The page needs ports {} and {}. Pick \
                         another one with `--port`, or with `port` or `tailscale_port` in [web] of \
                         the config file. Nothing was changed.",
                        http.at, https.at
                    ));
                }
                Entry::Funnel => {
                    return Err(format!(
                        "Tailscale Funnel opens port {port} to the whole internet, and the page \
                         must not be there. `tailscale funnel --https={port} off` ends that. \
                         Nothing was changed."
                    ));
                }
            }
        }
        Ok(missing)
    }

    /// Takes back what was passed on before and is not wanted any more, notes the new address for
    /// the server, and passes on what is missing.
    fn pass_on(
        &self,
        store: &Store,
        wanted: [Pass; 2],
        missing: &[Pass],
        can_ask: bool,
    ) -> Result<(), String> {
        let [https, _] = wanted;
        // First, while the note still says what it was, so that running this again after a failure
        // finds it. `always::start` has done it for a page that moved, unless that failed.
        if let Some(note) = store.tailnet() {
            let mut old = passes(note.page, note.at()).to_vec();
            old.retain(|pass| !wanted.contains(pass));
            if !old.is_empty() {
                self.remove(&old, can_ask)?;
            }
        }
        // Before anything is passed on: the server sends plain HTTP there, and lets the owner in.
        store.note_tailnet(&Tailnet {
            address: self.address(https.at),
            owner: self.owner.clone(),
            own: self.own.clone(),
            page: https.page,
        })?;
        self.add(https.at, missing, can_ask)
    }

    /// Passes on what is missing, and says what works when not all of it could be.
    fn add(&self, https: u16, missing: &[Pass], can_ask: bool) -> Result<(), String> {
        for (done, &pass) in missing.iter().enumerate() {
            let is_https = pass.scheme == "https";
            let works = if is_https {
                "Other devices do not reach the page yet.".into()
            } else {
                format!(
                    "The page is reached at {}, but typing {} does not work yet.",
                    self.address(https),
                    self.typed(pass.page)
                )
            };
            // Only HTTPS may have to be allowed first.
            let shows = is_https && !self.has_https;
            if shows {
                say(
                    "Tailscale may now show an address to allow HTTPS for your tailnet. Open it, \
                     and this goes on.",
                );
            }
            if let Err(refused) = self.serve(&pass.on(), shows, can_ask) {
                // The others take the same.
                let rest = missing[done..].iter().map(|pass| pass.on());
                let commands = self.by_hand(rest, refused.sudo);
                return Err(format!(
                    "{} Run it yourself: {commands}\n{works}",
                    refused.why
                ));
            }
            // It can end well after it only showed where to allow HTTPS.
            if !is_ours(&self.config()?, &self.name, pass) {
                return Err(format!(
                    "Tailscale does not pass port {} on yet. Allow HTTPS for your tailnet at the \
                     address that Tailscale shows, or at https://login.tailscale.com/admin/dns, \
                     then run this again.\n{works}",
                    pass.at
                ));
            }
        }
        Ok(())
    }

    /// Stops passing on what of `passes` is passed on. False when nothing is.
    fn remove(&self, passes: &[Pass], can_ask: bool) -> Result<bool, String> {
        let config = self.config().map_err(|error| {
            let commands = self.by_hand(passes.iter().map(|pass| pass.off()), false);
            format!("{error} If `tailscale serve status` shows the page, remove it: {commands}")
        })?;
        let mut found = false;
        let mut left = Vec::new();
        let mut last = None;
        for &pass in passes {
            if !is_ours(&config, &self.name, pass) {
                continue;
            }
            found = true;
            // The other one is taken back also when this one cannot be.
            if let Err(refused) = self.serve(&pass.off(), false, can_ask) {
                left.push(pass.off());
                last = Some(refused);
            }
        }
        match last {
            None => Ok(found),
            Some(Refused { why, sudo }) => {
                let commands = self.by_hand(left.into_iter(), sudo);
                Err(format!("{why} Run it yourself: {commands}"))
            }
        }
    }

    /// The commands that run `tailscale serve` with each of `arguments`.
    fn by_hand(&self, arguments: impl Iterator<Item = Vec<String>>, sudo: bool) -> String {
        // Windows has it in PATH, and in a folder with a space.
        let program = if cfg!(windows) {
            Path::new("tailscale")
        } else {
            &self.program
        };
        let sudo = if sudo { "sudo " } else { "" };
        let commands: Vec<String> = arguments
            .map(|arguments| {
                format!(
                    "`{sudo}{} serve {}`",
                    program.display(),
                    arguments.join(" ")
                )
            })
            .collect();
        commands.join(" and ")
    }

    /// `tailscale serve`, as the user. On Linux, only root and the operator of Tailscale may, so
    /// then `sudo` asks for the password, if `can_ask`. With `shows`, it can print where to allow
    /// HTTPS, and wait.
    fn serve(&self, arguments: &[String], shows: bool, can_ask: bool) -> Result<(), Refused> {
        let shown = || {
            if shows {
                Stdio::inherit()
            } else {
                Stdio::null()
            }
        };
        let output = tailscale(&self.program)
            .arg("serve")
            .args(arguments)
            .stdout(shown())
            .stderr(Stdio::piped())
            .output()
            .map_err(|error| Refused {
                why: format!("cannot run {}: {error}.", self.program.display()),
                sudo: false,
            })?;
        if output.status.success() {
            return Ok(());
        }
        let error = String::from_utf8_lossy(&output.stderr).to_lowercase();
        if !(cfg!(unix) && error.contains("access denied")) {
            return Err(Refused {
                why: format!("`tailscale serve` did not work: {}.", short(&output.stderr)),
                sudo: false,
            });
        }
        if !can_ask {
            return Err(Refused {
                why: "Tailscale needs an administrator for this.".into(),
                sudo: true,
            });
        }
        say(&format!(
            "Tailscale needs an administrator for this, so `sudo` runs `tailscale serve {}`. It \
             may ask for your password.",
            arguments.join(" ")
        ));
        let status = Command::new("sudo")
            .arg(&self.program)
            .arg("serve")
            .args(arguments)
            .stdout(shown())
            .status();
        if status.is_ok_and(|status| status.success()) {
            return Ok(());
        }
        Err(Refused {
            why: "That did not work.".into(),
            sudo: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NAME: &str = "atlas.tail1234.ts.net";

    /// What Tailscale says when it passes a port of the tailnet on to `proxy`.
    fn says(scheme: &str, port: u16, proxy: &str) -> Value {
        json!({
            "TCP": { port.to_string(): { scheme: true } },
            "Web": { format!("{NAME}:{port}"): { "Handlers": { "/": { "Proxy": proxy } } } },
        })
    }

    #[test]
    fn tells_what_tailscale_does_with_a_port() {
        let [https, http] = passes(9000, 9001);
        assert_eq!((https.scheme, https.at, https.page), ("https", 9001, 9000));
        assert_eq!((http.scheme, http.at, http.page), ("http", 9000, 9000));
        let ours = says("HTTPS", 9001, "http://127.0.0.1:9000");
        for nothing in [json!(null), json!({}), says("HTTPS", 443, &target(9000))] {
            assert_eq!(entry(&nothing, NAME, https), Entry::Free, "{nothing}");
        }
        assert_eq!(entry(&ours, NAME, https), Entry::Ours);
        assert_eq!(entry(&ours, NAME, http), Entry::Free);
        let typed = says("HTTP", 9000, &target(9000));
        assert_eq!(entry(&typed, NAME, http), Entry::Ours);
        // Also without the name of this computer.
        assert_eq!(kept(&ours, [https, http]), [https]);
        assert_eq!(kept(&typed, [https, http]), [http]);
        assert!(kept(&ours, passes(900, 9001)).is_empty());
        assert!(kept(&json!(null), [https, http]).is_empty());

        let mut more = ours.clone();
        more["Web"][format!("{NAME}:9001")]["Handlers"]["/api"] = json!({ "Proxy": "x" });
        for other in [
            more,
            says("HTTPS", 9001, "http://127.0.0.1:3000"),
            says("HTTP", 9001, &target(9000)),
            json!({ "TCP": { "9001": { "TCPForward": "127.0.0.1:22" } } }),
            // A `tailscale serve` in a terminal.
            json!({ "Foreground": { "session": ours.clone() } }),
        ] {
            assert_eq!(entry(&other, NAME, https), Entry::Taken, "{other}");
        }

        let funnel = json!({ format!("{NAME}:9001"): true });
        let mut open = ours.clone();
        open["AllowFunnel"] = funnel.clone();
        assert_eq!(entry(&open, NAME, https), Entry::Funnel);
        // It is still the page, so it can be removed.
        assert!(is_ours(&open, NAME, https));
        let session = json!({ "Foreground": { "session": { "AllowFunnel": funnel } } });
        assert_eq!(entry(&session, NAME, https), Entry::Funnel);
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
        assert_eq!(node.address(9001), "https://atlas.tail1234.ts.net:9001");
        assert_eq!(node.address(443), "https://atlas.tail1234.ts.net");
        assert_eq!(node.typed(9000), "atlas:9000");
        assert_eq!(node.own, [] as [IpAddr; 0]);
        let mut addressed = status.clone();
        addressed["Self"]["TailscaleIPs"] = json!(["100.64.0.1", "fd7a:115c:a1e0::1"]);
        let own = ["100.64.0.1", "fd7a:115c:a1e0::1"].map(|one| one.parse::<IpAddr>().unwrap());
        assert_eq!(read(addressed).unwrap().own, own);
        assert!(!node.has_https);
        let mut secure = status.clone();
        secure["CertDomains"] = json!([NAME]);
        assert!(read(secure).unwrap().has_https);

        // Whose it is.
        let mut owned = status.clone();
        owned["Self"]["UserID"] = json!(12);
        owned["User"] = json!({ "12": { "LoginName": "dana@example.com" } });
        let owner = read(owned.clone()).unwrap().owner;
        assert_eq!(owner.as_deref(), Some("dana@example.com"));
        assert_eq!(node.owner, None);
        for (part, value) in [
            (
                "Self",
                json!({ "DNSName": NAME, "UserID": 12, "Tags": ["tag:server"] }),
            ),
            ("Self", json!({ "DNSName": NAME, "UserID": 13 })),
            (
                "User",
                json!({ "12": { "LoginName": "d\u{e4}na@example.com" } }),
            ),
        ] {
            let mut status = owned.clone();
            status[part] = value;
            assert_eq!(read(status).unwrap().owner, None);
        }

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

    /// A script in the place of `tailscale`. It keeps each port that it passes on in a file
    /// `on-<port>`, and writes each call into `calls`.
    #[cfg(unix)]
    struct Fake(crate::tests::Directory);

    #[cfg(unix)]
    impl Fake {
        const SCRIPT: &str = r#"#!/bin/sh
cd "${0%/*}"
echo "$*" >> calls
case "$*" in
    "status --json") exec cat status.json ;;
    "serve status --json")
        if [ -f serve.json ]; then exec cat serve.json; fi
        tcp= web= sep=
        for file in on-*; do
            [ -f "$file" ] || continue
            read -r scheme proxy < "$file"
            tcp="$tcp$sep\"${file#on-}\":{\"$scheme\":true}"
            web="$web$sep\"atlas.tail1234.ts.net:${file#on-}\":{\"Handlers\":{\"/\":{\"Proxy\":\"$proxy\"}}}"
            sep=,
        done
        echo "{\"TCP\":{$tcp},\"Web\":{$web}}"
        exit ;;
esac
if [ -f denied ] && echo "$*" | grep -qF -e "$(cat denied)"; then
    echo 'error: Access denied: serve config denied' >&2
    exit 1
fi
if [ -f no-https ]; then exit 0; fi
case "$*" in
    "serve --bg --yes --https="*) echo "HTTPS $5" > "on-${4#*=}" ;;
    "serve --bg --yes --http="*) echo "HTTP $5" > "on-${4#*=}" ;;
    "serve --http"*" off") rm "on-${2#*=}" ;;
    *) exit 2 ;;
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
            let status = json!({
                "BackendState": "Running",
                "Self": { "DNSName": format!("{NAME}.") },
                "CertDomains": [NAME],
            });
            fake.put("status.json", &status.to_string());
            fake
        }

        fn program(&self) -> PathBuf {
            self.0.0.join("tailscale")
        }

        fn put(&self, file: &str, content: &str) {
            std::fs::write(self.0.0.join(file), content).unwrap();
        }

        fn delete(&self, file: &str) {
            std::fs::remove_file(self.0.0.join(file)).unwrap();
        }

        fn node(&self) -> Node {
            Node::find(self.program()).unwrap()
        }

        /// The ports that are passed on.
        fn on(&self) -> Vec<String> {
            let mut ports: Vec<String> = std::fs::read_dir(&self.0.0)
                .unwrap()
                .filter_map(|file| {
                    let name = file.unwrap().file_name().into_string().unwrap();
                    name.strip_prefix("on-").map(str::to_owned)
                })
                .collect();
            ports.sort();
            ports
        }

        /// The calls that would have changed something, since the last time.
        fn changes(&self) -> Vec<String> {
            let calls = std::fs::read_to_string(self.0.0.join("calls")).unwrap();
            self.put("calls", "");
            calls
                .lines()
                .filter(|call| !call.contains("status"))
                .map(str::to_owned)
                .collect()
        }
    }

    #[cfg(unix)]
    const HTTPS_ON: &str = "serve --bg --yes --https=9001 http://127.0.0.1:9000";
    #[cfg(unix)]
    const HTTP_ON: &str = "serve --bg --yes --http=9000 http://127.0.0.1:9000";

    #[cfg(unix)]
    #[test]
    fn passes_the_page_on_and_takes_it_back() {
        let fake = Fake::new();
        let node = fake.node();
        let wanted = passes(9000, 9001);
        let missing = node.check(wanted, None).unwrap();
        assert_eq!(missing, wanted);
        node.add(9001, &missing, false).unwrap();
        assert_eq!(node.check(wanted, None), Ok(Vec::new()));
        assert_eq!(fake.changes(), [HTTPS_ON, HTTP_ON]);
        assert_eq!(node.remove(&wanted, false), Ok(true));
        assert_eq!(node.remove(&wanted, false), Ok(false));
        assert_eq!(
            fake.changes(),
            ["serve --https=9001 off", "serve --http=9000 off"]
        );

        // Only what is missing is added.
        fake.put("on-9001", &format!("HTTPS {}", target(9000)));
        let missing = node.check(wanted, None).unwrap();
        node.add(9001, &missing, false).unwrap();
        assert_eq!(fake.changes(), [HTTP_ON]);
    }

    #[cfg(unix)]
    #[test]
    fn leaves_what_is_not_the_page_alone() {
        let fake = Fake::new();
        let other = format!("HTTPS {}", target(3000));
        let wanted = passes(9000, 9001);
        for port in ["on-9000", "on-9001"] {
            fake.put(port, &other);
            let error = fake.node().check(wanted, None).unwrap_err();
            assert!(
                error.contains("`--port`") && error.ends_with("Nothing was changed."),
                "{error}"
            );
            fake.delete(port);
        }
        let mut open = says("HTTPS", 9001, &target(9000));
        open["AllowFunnel"] = json!({ format!("{NAME}:9001"): true });
        fake.put("serve.json", &open.to_string());
        let error = fake.node().check(wanted, None).unwrap_err();
        assert!(error.contains("Funnel"), "{error}");
        fake.delete("serve.json");
        assert!(fake.changes().is_empty());

        // Of the two, only the page is taken back.
        fake.put("on-9001", &other);
        fake.put("on-9000", &format!("HTTP {}", target(9000)));
        assert_eq!(fake.node().remove(&wanted, false), Ok(true));
        assert_eq!(fake.changes(), ["serve --http=9000 off"]);
        assert_eq!(fake.on(), ["9001"]);
    }

    #[cfg(unix)]
    #[test]
    fn says_what_to_run_when_it_cannot_do_it() {
        let fake = Fake::new();
        let node = fake.node();
        let program = fake.program().display().to_string();
        let by_hand = |command: &str| format!("`sudo {program} {command}`");
        let both = passes(9000, 9001);

        fake.put("denied", "serve");
        let error = node.add(9001, &both, false).unwrap_err();
        let commands = format!("{} and {}", by_hand(HTTPS_ON), by_hand(HTTP_ON));
        assert!(error.contains(&commands), "{error}");
        assert!(error.ends_with("do not reach the page yet."), "{error}");
        assert_eq!(fake.changes(), [HTTPS_ON]);

        // Only the second one fails.
        fake.put("denied", "--http=");
        let error = node.add(9001, &both, false).unwrap_err();
        assert!(error.contains(&by_hand(HTTP_ON)), "{error}");
        assert!(!error.contains(&by_hand(HTTPS_ON)), "{error}");
        assert!(
            error.contains("reached at https://atlas.tail1234.ts.net:9001")
                && error.contains("typing atlas:9000 does not work"),
            "{error}"
        );
        assert_eq!(fake.on(), ["9001"]);

        // The second one is tried, even when the first cannot be taken back.
        fake.put("on-9000", &format!("HTTP {}", target(9000)));
        fake.put("denied", "serve");
        fake.changes();
        let error = node.remove(&both, false).unwrap_err();
        let commands = format!(
            "{} and {}",
            by_hand("serve --https=9001 off"),
            by_hand("serve --http=9000 off")
        );
        assert!(error.contains(&commands), "{error}");
        assert_eq!(fake.changes().len(), 2);

        // It ends well, but only showed where to allow HTTPS.
        fake.delete("denied");
        fake.delete("on-9000");
        fake.delete("on-9001");
        fake.put("no-https", "");
        let error = node.add(9001, &both, false).unwrap_err();
        assert!(error.contains("Allow HTTPS"), "{error}");
        assert_eq!(fake.changes(), [HTTPS_ON]);
    }

    #[test]
    fn takes_the_https_port_of_the_config_file() {
        assert_eq!(https_port(9000, None), Ok(9001));
        assert_eq!(https_port(9000, Some(443)), Ok(443));
        // 65535 only matters when the port after it would be taken.
        assert_eq!(https_port(u16::MAX, Some(443)), Ok(443));
        let error = https_port(u16::MAX, None).unwrap_err();
        assert!(error.contains("65535"), "{error}");
        let error = https_port(9000, Some(9000)).unwrap_err();
        assert!(error.contains("not be the same"), "{error}");
    }

    #[test]
    fn takes_back_the_https_port_that_was_used() {
        let dir = crate::tests::Directory::new();
        let store = Store::open(dir.0.clone()).unwrap();
        assert_eq!(passed(9000, None), passes(9000, 9001));
        let note = |content: &str| {
            fs::write(dir.0.join(store::ADDRESS), content).unwrap();
            store.tailnet()
        };
        for (content, https) in [
            (format!("https://{NAME}:8443\n\n\n9000\n"), 8443),
            (format!("https://{NAME}\nd\n100.64.0.1\n9000\n"), 443),
            // A note from before: the port before that of HTTPS.
            (format!("https://{NAME}:9001\n\n\n"), 9001),
            // Of another page.
            (format!("https://{NAME}:8443\n\n\n7000\n"), 9001),
        ] {
            assert_eq!(
                passed(9000, note(&content)),
                passes(9000, https),
                "{content}"
            );
        }
    }

    /// What `--tailscale on` does with Tailscale, after the page has started.
    #[cfg(unix)]
    fn turn_on_again(node: &Node, store: &Store, wanted: [Pass; 2]) -> Result<(), String> {
        let missing = node.check(wanted, store.tailnet())?;
        node.pass_on(store, wanted, &missing, false)
    }

    #[cfg(unix)]
    #[test]
    fn another_https_port_takes_the_place_of_the_old_one() {
        let fake = Fake::new();
        let dir = crate::tests::Directory::new();
        let store = Store::open(dir.0.clone()).unwrap();
        let node = fake.node();
        let noted = || store.tailnet().map(|note| (note.at(), note.page));
        // What the user passes on themself.
        fake.put("on-443", &format!("HTTPS {}", target(3000)));

        turn_on_again(&node, &store, passes(9000, 9001)).unwrap();
        assert_eq!(fake.changes(), [HTTPS_ON, HTTP_ON]);
        assert_eq!(noted(), Some((9001, 9000)));

        turn_on_again(&node, &store, passes(9000, 8443)).unwrap();
        let on = |port, page: u16| format!("serve --bg --yes --https={port} {}", target(page));
        assert_eq!(fake.changes(), ["serve --https=9001 off", &on(8443, 9000)]);
        assert_eq!(fake.on(), ["443", "8443", "9000"]);
        assert_eq!(noted(), Some((8443, 9000)));

        // The old one cannot be taken back: the note still has it, for the next time.
        fake.put("denied", "off");
        let error = turn_on_again(&node, &store, passes(9000, 7000)).unwrap_err();
        assert!(error.contains("serve --https=8443 off"), "{error}");
        assert_eq!(noted(), Some((8443, 9000)));
        fake.delete("denied");
        fake.changes();
        // The new one cannot be added: running it again does.
        fake.put("denied", "--https=7000 http");
        turn_on_again(&node, &store, passes(9000, 7000)).unwrap_err();
        assert_eq!(noted(), Some((7000, 9000)));
        assert_eq!(fake.on(), ["443", "9000"]);
        fake.delete("denied");
        turn_on_again(&node, &store, passes(9000, 7000)).unwrap();
        assert_eq!(fake.on(), ["443", "7000", "9000"]);

        // The page moves and keeps its HTTPS port, which only passes on the page of before.
        fake.changes();
        let moved = passes(9500, 7000);
        assert!(node.check(moved, None).is_err());
        turn_on_again(&node, &store, moved).unwrap();
        assert_eq!(
            fake.changes(),
            [
                "serve --https=7000 off".to_owned(),
                "serve --http=9000 off".to_owned(),
                on(7000, 9500),
                format!("serve --bg --yes --http=9500 {}", target(9500)),
            ]
        );
        assert_eq!(noted(), Some((7000, 9500)));

        // What the user has put in the place of the page stays.
        fake.put("on-7000", &format!("HTTPS {}", target(3000)));
        turn_on_again(&node, &store, passes(9500, 9501)).unwrap();
        assert_eq!(fake.on(), ["443", "7000", "9500", "9501"]);
        // And is in the way when it is wanted.
        let error = turn_on_again(&node, &store, passes(9500, 443)).unwrap_err();
        assert!(error.contains("`tailscale_port`"), "{error}");
    }
}
