//! `pocketop web --always`: the page starts with the login of this user, through a systemd user
//! unit, a LaunchAgent or the Run key of Windows. All of them are the user's own: nothing here
//! runs as root or in the agent. Also how that server goes on with a new program after an update.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, IsTerminal};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::time::{Instant, sleep, timeout};

use crate::store::Store;
use crate::{
    Options, PORT, chosen_port, open_browser, ours, prepare, say, settings, store, tailscale,
    way_in,
};

#[cfg(target_os = "linux")]
use self::linux as system;
#[cfg(target_os = "macos")]
use self::macos as system;
#[cfg(windows)]
use self::windows as system;

/// How often the running server looks at its program file. Two looks have to see the same new
/// file, so it goes on with an update in less than a minute.
pub const LOOK: Duration = Duration::from_secs(20);
/// A new program that did not start is tried again after this many looks, which are 5 minutes.
const AGAIN: u32 = 15;

/// Lets the page start with the login, starts it now, and says how to get in.
pub async fn turn_on(mut options: Options) -> Result<(), String> {
    let web = settings(&mut options)?;
    let store = prepare()?;
    let port = lasting_port(&store, options.port, web.port, "--always").await?;
    if !start(&store, port, false).await? {
        return Ok(());
    }
    say(&format!(
        "The page now starts with your login, and already runs on port {port}, as you. \
         `pocketop web --always off` stops that."
    ));
    if cfg!(target_os = "linux") {
        say("On a server, `loginctl enable-linger` keeps it running without a login.");
    }
    let (text, address) = way_in(&store, port, options.link)?;
    say(&format!("\n{text}"));
    if options.open {
        open_browser(&address);
    }
    Ok(())
}

/// The port for a page that starts with the login, as `flag` asked for.
pub async fn lasting_port(
    store: &Store,
    asked: Option<u16>,
    written: Option<u16>,
    flag: &str,
) -> Result<u16, String> {
    // The config file goes before what runs, so that a change there moves the page. Without either,
    // the one that runs keeps its port.
    let port = chosen_port(store, asked.or(written), None).await;
    if port == 0 {
        return Err(format!(
            "`{flag} on` needs a port that stays the same, not `--port 0`"
        ));
    }
    Ok(port)
}

/// Lets the page start with the login and starts it now, for `--always on` and `--tailscale on`.
/// False when it only starts with the next login.
pub async fn start(store: &Store, port: u16, for_tailscale: bool) -> Result<bool, String> {
    system::check()?;
    // Something else on the port would keep the new one waiting for good.
    let is_taken = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .is_ok();
    if is_taken && !ours(store, port).await? {
        return Err(format!(
            "a `pocketop web` already runs on port {port}. Stop it with Ctrl-C and run this \
             again. Nothing was changed."
        ));
    }
    let program = env::current_exe().map_err(|error| format!("cannot find itself: {error}"))?;
    let program = stable(program);
    // A restart ends the connections of the browsers, so `--tailscale on` needs a reason for one.
    if for_tailscale && is_taken && system::is_set_up(&program, port) {
        return Ok(true);
    }
    // Looked at first: the new one notes its own port.
    let old = store.noted_always().map(|(old, _)| old);
    let runs = system::turn_on(&program, port)?;
    if let Some(old) = old.filter(|&old| old != port)
        && tailscale::leave(old, io::stdin().is_terminal())
        && !for_tailscale
    {
        say("`pocketop web --tailscale on` passes the new port on.");
    }
    if !runs {
        say(
            "The page now starts with your login. There is no session at the desktop, so it \
             starts with your next one.",
        );
        return Ok(false);
    }
    // It takes a moment until it listens.
    let started = Instant::now();
    while !matches!(ours(store, port).await, Ok(true)) {
        if started.elapsed() > Duration::from_secs(10) {
            return Err(format!(
                "the page starts with your login now, but does not answer. Its log: {}",
                system::LOG
            ));
        }
        sleep(Duration::from_millis(100)).await;
    }
    Ok(true)
}

/// The port of the page that starts with the login, as it noted it. One that has not run yet, as on
/// a Mac without a session, is only known from what Tailscale passes on. Creates nothing.
pub fn noted_port() -> Option<u16> {
    let state = crate::state_dir().filter(|state| state.is_dir())?;
    let store = Store::open(state).ok()?;
    let noted = store.noted_always().map(|(port, _)| port);
    noted.or_else(|| Some(store.tailnet()?.page))
}

/// Stops the page that starts with the login, and removes it. `quiet` says nothing when there is
/// none, as for `pocketop uninstall`.
pub fn turn_off(quiet: bool) -> Result<(), String> {
    crate::refuse_root()?;
    // First: whatever takes the port later must not be passed on to the tailnet. `uninstall` never
    // asks for a password.
    tailscale::leave(
        noted_port().unwrap_or(PORT),
        !quiet && io::stdin().is_terminal(),
    );
    let was_on = system::turn_off()?;
    if let Some(state) = crate::state_dir() {
        // Only now: Windows reads the process from it.
        let _ = fs::remove_file(state.join(store::ALWAYS));
    }
    if was_on {
        say(
            "Stopped the page, and it no longer starts with your login. `pocketop web` still \
             shows it when you run it.",
        );
    } else if !quiet {
        say("The page does not start with your login. Nothing was changed.");
    }
    Ok(())
}

/// Package managers keep each version in a folder of its own. This gives the path that leads to
/// the newest one, so that an update is found there.
pub fn stable(program: PathBuf) -> PathBuf {
    // macOS gives the path of a link as it was called.
    #[cfg(target_os = "macos")]
    let program = program.canonicalize().unwrap_or(program);
    let newest = program.to_str().and_then(newest_of);
    newest.filter(|path| path.exists()).unwrap_or(program)
}

fn newest_of(program: &str) -> Option<PathBuf> {
    // Homebrew, and Scoop on Windows.
    if let Some((homebrew, rest)) = program.split_once("/Cellar/pocketop/") {
        let (_, rest) = rest.split_once('/')?;
        return Some(format!("{homebrew}/opt/pocketop/{rest}").into());
    }
    let (scoop, rest) = program.split_once(r"\apps\pocketop\")?;
    let (_, rest) = rest.split_once('\\')?;
    Some(format!(r"{scoop}\apps\pocketop\current\{rest}").into())
}

/// What tells one program at a path from the next one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    length: u64,
    modified: Option<SystemTime>,
    /// The inode. Windows has none that is this easy to get.
    file: u64,
}

pub fn mark(program: &Path) -> Option<Mark> {
    let found = fs::metadata(program).ok()?;
    #[cfg(unix)]
    let file = std::os::unix::fs::MetadataExt::ino(&found);
    #[cfg(windows)]
    let file = 0;
    Some(Mark {
        length: found.len(),
        modified: found.modified().ok(),
        file,
    })
}

struct Watch {
    own: Option<Mark>,
    last: Option<Mark>,
    /// One that did not start, and the looks since then.
    refused: Option<(Mark, u32)>,
}

impl Watch {
    fn new(own: Option<Mark>) -> Self {
        Self {
            own,
            last: own,
            refused: None,
        }
    }

    /// The program that is worth a try after this look, if there is one.
    fn look(&mut self, now: Option<Mark>) -> Option<Mark> {
        // Not while it is being written, or gone for a moment.
        if std::mem::replace(&mut self.last, now) != now || now == self.own {
            return None;
        }
        let now = now?;
        match &mut self.refused {
            Some((refused, looks)) if *refused == now => {
                *looks += 1;
                (*looks >= AGAIN).then_some(now)
            }
            _ => Some(now),
        }
    }
}

/// Done when another program is at the path than `own`, and that one starts.
pub async fn replaced(program: &Path, own: Option<Mark>, every: Duration) {
    let mut watch = Watch::new(own);
    loop {
        sleep(every).await;
        let Some(new) = watch.look(mark(program)) else {
            continue;
        };
        if starts(program).await {
            return;
        }
        if watch.refused.is_none_or(|(refused, _)| refused != new) {
            say(&format!(
                "The new program at {} does not start, so the old one goes on.",
                program.display()
            ));
        }
        watch.refused = Some((new, 0));
    }
}

/// Whether the program runs at all, and knows how to be this server.
async fn starts(program: &Path) -> bool {
    let mut command = Command::new(program);
    command
        .args(["web", "--service", "--help"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let ran = timeout(Duration::from_secs(10), command.status()).await;
    matches!(ran, Ok(Ok(status)) if status.success())
}

/// Goes on as the new program, with the same arguments. On Unix it stays the same process, so
/// systemd and launchd see nothing of it. On Windows, the caller ends after this.
pub fn restart(program: &Path) -> io::Result<()> {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        // Only comes back when it fails.
        Err(std::process::Command::new(program).args(arguments).exec())
    }
    #[cfg(windows)]
    {
        windows::start_hidden(program, &arguments)
    }
}

/// What the system does not know from the shell, and the server needs to use the same logins,
/// config file and agent as `pocketop web` does.
#[cfg(unix)]
fn variables() -> Vec<(&'static str, String)> {
    let names = [
        "POCKETOP_CONFIG",
        "POCKETOP_STATE",
        "POCKETOP_SOCKET",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
    ];
    names
        .into_iter()
        .filter_map(|name| Some((name, env::var(name).ok()?)))
        .collect()
}

/// What a program of the system says when it fails.
fn run(program: impl AsRef<Path>, arguments: &[&str]) -> Result<(), String> {
    let program = program.as_ref();
    let output = std::process::Command::new(program)
        .args(arguments)
        .output()
        .map_err(|error| format!("{}: {error}", program.display()))?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr);
    Err(format!("{}: {}", program.display(), text.trim()))
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::ErrorKind;

    use pocketop_remote::private;

    use super::*;

    pub const LOG: &str = "`journalctl --user -u pocketop-web`";

    pub fn check() -> Result<(), String> {
        if !Path::new("/run/systemd/system").exists() {
            return Err(
                "this system does not run systemd, so nothing was changed. Let what it uses \
                 instead start `pocketop web --no-open`."
                    .into(),
            );
        }
        systemctl(&["show-environment"]).map_err(|error| {
            format!(
                "cannot reach the systemd of your user, so nothing was changed. Run this in a \
                 session of your own, not through su or sudo. {error}"
            )
        })
    }

    pub fn turn_on(program: &Path, port: u16) -> Result<bool, String> {
        let unit = Unit::find()?;
        let text = text(program, port, &variables())?;
        let file = unit.folder.join(&unit.name);
        private::directory(&unit.folder)
            .and_then(|()| private::write(&file, text.as_bytes()))
            .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
        systemctl(&["daemon-reload"])?;
        systemctl(&["enable", &unit.name])?;
        // After too many failures, it would not even try.
        let _ = systemctl(&["reset-failed", &unit.name]);
        systemctl(&["restart", &unit.name])?;
        Ok(true)
    }

    pub fn turn_off() -> Result<bool, String> {
        Unit::find()?.turn_off()
    }

    /// Whether the unit is as [`turn_on`] would write it.
    pub fn is_set_up(program: &Path, port: u16) -> bool {
        Unit::find().is_ok_and(|unit| {
            let found = fs::read_to_string(unit.folder.join(&unit.name));
            text(program, port, &variables())
                .is_ok_and(|text| found.is_ok_and(|found| found == text))
        })
    }

    /// A unit of the user.
    pub struct Unit {
        pub name: String,
        pub folder: PathBuf,
    }

    impl Unit {
        fn find() -> Result<Self, String> {
            // Only for tests, so that they never touch the real one.
            let name = env::var("POCKETOP_WEB_UNIT").unwrap_or_else(|_| "pocketop-web".into());
            let config = env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| Some(env::home_dir()?.join(".config")))
                .ok_or("cannot tell where your home folder is")?;
            Ok(Self {
                name: format!("{name}.service"),
                folder: config.join("systemd/user"),
            })
        }

        /// False when there is none.
        pub fn turn_off(&self) -> Result<bool, String> {
            let file = self.folder.join(&self.name);
            let link = self.folder.join("default.target.wants").join(&self.name);
            let is_there = |path: &Path| fs::symlink_metadata(path).is_ok();
            if !is_there(&file) && !is_there(&link) {
                return Ok(false);
            }
            // Without it nothing runs, such as for a user who is not logged in.
            let runs = systemctl(&["show-environment"]).is_ok();
            // A unit that systemd refuses cannot be stopped. It goes all the same.
            let stopped = if runs {
                systemctl(&["disable", "--now", &self.name])
            } else {
                Ok(())
            };
            for path in [link, file] {
                match fs::remove_file(&path) {
                    Err(error) if error.kind() != ErrorKind::NotFound => {
                        return Err(format!("cannot remove {}: {error}", path.display()));
                    }
                    _ => {}
                }
            }
            if runs {
                systemctl(&["daemon-reload"])?;
                if systemctl(&["is-active", &self.name]).is_ok() {
                    stopped?;
                }
            }
            Ok(true)
        }
    }

    fn systemctl(arguments: &[&str]) -> Result<(), String> {
        run("systemctl", &[&["--user"], arguments].concat())
    }

    pub fn text(program: &Path, port: u16, variables: &[(&str, String)]) -> Result<String, String> {
        let program = program.to_string_lossy();
        // systemd takes no program with such a quote.
        if program.contains('\'') {
            return Err(refused(&program));
        }
        let program = plain(&program)?;
        let mut environment = String::new();
        for (name, value) in variables {
            environment += &format!("Environment=\"{name}={}\"\n", plain(value)?);
        }
        Ok(format!(
            "# Written by `pocketop web --always on`, and removed by `pocketop web --always off`.
[Unit]
Description=Pocketop page in the browser
# Once the program is removed, nothing tries to start it.
ConditionFileIsExecutable={program}
StartLimitIntervalSec=0

[Service]
Type=exec
ExecStart=\"{program}\" web --port {port} --service
{environment}Restart=on-failure
RestartSec=30

[Install]
WantedBy=default.target
"
        ))
    }

    /// systemd reads `%`, `$`, quotes and backslashes in a special way.
    fn plain(text: &str) -> Result<String, String> {
        if text
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '\\' | '$'))
        {
            return Err(refused(text));
        }
        Ok(text.replace('%', "%%"))
    }

    fn refused(text: &str) -> String {
        format!(
            "cannot write {text:?} into a systemd unit. It needs a path without quotes, \
             backslashes and `$`."
        )
    }
}

// The tests for Linux also build this, so that it cannot break unseen.
#[cfg(any(target_os = "macos", all(test, unix)))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod macos {
    use std::thread;

    use pocketop_remote::private;

    use super::*;

    const LABEL: &str = "dev.pocketop.web";
    pub const LOG: &str = "~/Library/Logs/pocketop-web.log";

    pub fn check() -> Result<(), String> {
        Ok(())
    }

    fn files() -> Result<(PathBuf, PathBuf), String> {
        let home = env::home_dir().ok_or("cannot tell where your home folder is")?;
        Ok((
            home.join(format!("Library/LaunchAgents/{LABEL}.plist")),
            home.join("Library/Logs/pocketop-web.log"),
        ))
    }

    /// The session of this user at the desktop.
    fn domain() -> String {
        // SAFETY: getuid cannot fail and touches no memory.
        format!("gui/{}", unsafe { libc::getuid() })
    }

    fn launchctl(arguments: &[&str]) -> Result<(), String> {
        run("/bin/launchctl", arguments)
    }

    /// False when it only starts with the next session.
    pub fn turn_on(program: &Path, port: u16) -> Result<bool, String> {
        let (file, log) = files()?;
        let text = plist(&program.to_string_lossy(), port, &log, &variables());
        for path in [&file, &log] {
            let folder = path.parent().expect("it is in the home folder");
            private::directory(folder)
                .map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
        }
        private::write(&file, text.as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
        let domain = domain();
        let service = format!("{domain}/{LABEL}");
        // The one from before, if it is loaded.
        let _ = launchctl(&["bootout", &service]);
        // Without a session at the desktop, such as over SSH, there is no such domain.
        if launchctl(&["print", &domain]).is_err() {
            return Ok(false);
        }
        let _ = launchctl(&["enable", &service]);
        let file = file.to_string_lossy();
        let mut tries = 0;
        // The one from before can still be on its way out.
        loop {
            match launchctl(&["bootstrap", &domain, &file]) {
                Ok(()) => return Ok(true),
                Err(error) if tries == 10 => return Err(error),
                Err(_) => tries += 1,
            }
            thread::sleep(Duration::from_millis(300));
        }
    }

    /// Whether the file is as [`turn_on`] would write it.
    pub fn is_set_up(program: &Path, port: u16) -> bool {
        files().is_ok_and(|(file, log)| {
            let text = plist(&program.to_string_lossy(), port, &log, &variables());
            fs::read_to_string(file).is_ok_and(|found| found == text)
        })
    }

    pub fn turn_off() -> Result<bool, String> {
        let (file, _) = files()?;
        if fs::symlink_metadata(&file).is_err() {
            return Ok(false);
        }
        // Fails when it is not loaded.
        let _ = launchctl(&["bootout", &format!("{}/{LABEL}", domain())]);
        fs::remove_file(&file)
            .map_err(|error| format!("cannot remove {}: {error}", file.display()))?;
        Ok(true)
    }

    pub fn plist(program: &str, port: u16, log: &Path, variables: &[(&str, String)]) -> String {
        let xml = |text: &str| {
            text.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        let environment: String = variables
            .iter()
            .map(|(name, value)| format!("<key>{name}</key><string>{}</string>", xml(value)))
            .collect();
        let (program, log) = (xml(program), xml(&log.to_string_lossy()));
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- Written by `pocketop web --always on`, and removed by `pocketop web --always off`. -->
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key><array><string>{program}</string><string>web</string><string>--port</string><string>{port}</string><string>--service</string></array>
  <key>EnvironmentVariables</key><dict>{environment}</dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ThrottleInterval</key><integer>30</integer>
  <key>StandardOutPath</key><string>{log}</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#
        )
    }
}

#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
fn run_command(conhost: &str, program: &str, port: u16) -> Result<String, String> {
    // A console program would open a window that stays. `conhost --headless` gives it none.
    let command = format!("\"{conhost}\" --headless \"{program}\" web --port {port} --service");
    // Windows ignores longer entries of the Run key.
    if command.encode_utf16().count() > 260 {
        return Err(format!(
            "the path {program} is too long for Windows to start it at login. Put the program \
             into a shorter one."
        ));
    }
    Ok(command)
}

#[cfg(windows)]
mod windows {
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::process::CommandExt;

    use ::windows::Win32::System::SystemInformation::GetSystemDirectoryW;

    use super::*;

    /// Programs in this list start with the login of the user. It needs no administrator.
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "Pocketop web";
    pub const LOG: &str = "none on Windows. Run `pocketop web` to see what is wrong";

    pub fn check() -> Result<(), String> {
        Ok(())
    }

    /// Asks Windows instead of the environment, which users can change for themselves.
    /// `uninstall` runs this as administrator.
    fn system_folder() -> PathBuf {
        let mut path = [0; 260];
        // SAFETY: Windows writes at most as many characters as the buffer has.
        let length = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
        OsString::from_wide(&path[..length.min(path.len())]).into()
    }

    fn registry(arguments: &[&str]) -> Result<(), String> {
        run(system_folder().join("reg.exe"), arguments)
    }

    pub fn turn_on(program: &Path, port: u16) -> Result<bool, String> {
        let conhost = system_folder().join("conhost.exe");
        let command = run_command(&conhost.to_string_lossy(), &program.to_string_lossy(), port)?;
        registry(&["add", KEY, "/v", NAME, "/t", "REG_SZ", "/d", &command, "/f"])?;
        stop(program)?;
        let port = port.to_string();
        let arguments = ["web", "--port", &port, "--service"].map(OsString::from);
        start_hidden(program, &arguments)
            .map_err(|error| format!("cannot start {}: {error}", program.display()))?;
        Ok(true)
    }

    /// A server that answers as the one of this entry goes on with new programs by itself, so it
    /// is enough that the entry is there.
    pub fn is_set_up(_program: &Path, _port: u16) -> bool {
        registry(&["query", KEY, "/v", NAME]).is_ok()
    }

    pub fn turn_off() -> Result<bool, String> {
        let is_there = registry(&["query", KEY, "/v", NAME]).is_ok();
        if is_there {
            registry(&["delete", KEY, "/v", NAME, "/f"])?;
        }
        let program = env::current_exe().map_err(|error| format!("cannot find itself: {error}"))?;
        stop(&program)?;
        Ok(is_there)
    }

    /// Ends the one that runs, if it is still a Pocketop: the number can be another one by now.
    /// Windows has no supervisor that could do it.
    fn stop(program: &Path) -> Result<(), String> {
        let noted = crate::state_dir()
            .and_then(|state| store::Store::open(state).ok())
            .and_then(|store| store.noted_always());
        let Some((_, id)) = noted else {
            return Ok(());
        };
        let image = program.file_name().unwrap_or_default().to_string_lossy();
        run(
            system_folder().join("taskkill.exe"),
            &["/F", "/IM", &image, "/FI", &format!("PID eq {id}")],
        )
    }

    /// Without a window, and it goes on when the terminal closes.
    pub fn start_hidden(program: &Path, arguments: &[OsString]) -> io::Result<()> {
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new(program)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
            .spawn()
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_path_that_an_update_keeps() {
        let newest = |path| newest_of(path).map(|path| path.to_string_lossy().into_owned());
        assert_eq!(
            newest("/opt/homebrew/Cellar/pocketop/0.3.0/bin/pocketop").as_deref(),
            Some("/opt/homebrew/opt/pocketop/bin/pocketop")
        );
        assert_eq!(
            newest(r"C:\Users\a\scoop\apps\pocketop\0.3.0\pocketop.exe").as_deref(),
            Some(r"C:\Users\a\scoop\apps\pocketop\current\pocketop.exe")
        );
        assert_eq!(newest("/usr/local/bin/pocketop"), None);
        assert_eq!(newest(r"C:\Program Files\pocketop\pocketop.exe"), None);
        // A folder that is not there is not taken.
        let gone = PathBuf::from("/none/Cellar/pocketop/1/bin/pocketop");
        assert_eq!(stable(gone.clone()), gone);
    }

    fn marked(length: u64) -> Option<Mark> {
        Some(Mark {
            length,
            modified: None,
            file: 0,
        })
    }

    #[test]
    fn tries_a_new_program_once_it_is_complete() {
        let mut watch = Watch::new(marked(1));
        assert_eq!(watch.look(marked(1)), None);
        // Gone, then half written, then more of it.
        for look in [None, None, marked(2), marked(3)] {
            assert_eq!(watch.look(look), None, "{look:?}");
        }
        assert_eq!(watch.look(marked(3)), marked(3));

        // It did not start: not again for a long time.
        watch.refused = marked(3).map(|mark| (mark, 0));
        for _ in 1..AGAIN {
            assert_eq!(watch.look(marked(3)), None);
        }
        assert_eq!(watch.look(marked(3)), marked(3));
        // Another one at once.
        assert_eq!(watch.look(marked(4)), None);
        assert_eq!(watch.look(marked(4)), marked(4));
        // And never the one that runs.
        assert_eq!(watch.look(marked(1)), None);
        assert_eq!(watch.look(marked(1)), None);
    }

    /// Small scripts stand for programs that start and that do not. One that was just written
    /// cannot always be started while other tests start programs, and is then tried again.
    #[cfg(unix)]
    #[tokio::test]
    async fn goes_on_only_with_a_new_program_that_starts() {
        use std::os::unix::fs::PermissionsExt;

        let folder = crate::tests::Directory::new();
        let program = folder.0.join("pocketop");
        // In one step, as updates do it.
        let put = |script: &str| {
            let new = folder.0.join("new");
            fs::write(&new, script).unwrap();
            fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).unwrap();
            fs::rename(new, &program).unwrap();
        };
        put("old");
        let own = mark(&program);
        let watched = program.clone();
        let task =
            tokio::spawn(async move { replaced(&watched, own, Duration::from_millis(20)).await });
        let pause = || sleep(Duration::from_millis(300));

        pause().await;
        assert!(!task.is_finished(), "nothing changed");
        fs::remove_file(&program).unwrap();
        pause().await;
        assert!(!task.is_finished(), "it is gone");
        put("#!/bin/sh\nexit 1\n");
        pause().await;
        assert!(!task.is_finished(), "it does not start");
        put("#!/bin/sh\nexit 0\n");
        timeout(crate::tests::LONG, task).await.unwrap().unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn writes_a_unit_of_the_user() {
        let program = Path::new("/home/a b/100%/pocketop");
        let variables = [("POCKETOP_STATE", "/tmp/state dir".to_owned())];
        let text = linux::text(program, 9000, &variables).unwrap();
        for line in [
            "ConditionFileIsExecutable=/home/a b/100%%/pocketop",
            "ExecStart=\"/home/a b/100%%/pocketop\" web --port 9000 --service",
            "Environment=\"POCKETOP_STATE=/tmp/state dir\"",
            "Restart=on-failure",
            "WantedBy=default.target",
        ] {
            assert!(text.lines().any(|found| found == line), "{line}\n{text}");
        }
        assert!(!text.contains("User="), "{text}");
        for path in ["/a\"b", "/a'b", "/a$b", "/a\\b", "/a\nExecStart=/bin/sh"] {
            assert!(linux::text(Path::new(path), 1, &[]).is_err(), "{path:?}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn off_without_on_changes_nothing() {
        let folder = crate::tests::Directory::new();
        let unit = linux::Unit {
            name: "pocketop-web-test-off.service".into(),
            folder: folder.0.join("systemd/user"),
        };
        assert_eq!(unit.turn_off(), Ok(false));
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn writes_a_launch_agent() {
        let text = macos::plist(
            "/Users/a&b/pocketop",
            9000,
            Path::new("/Users/a&b/log"),
            &[("POCKETOP_STATE", "<x>".to_owned())],
        );
        assert!(text.contains("<string>/Users/a&amp;b/pocketop</string><string>web</string>"));
        assert!(text.contains("<string>9000</string><string>--service</string>"));
        assert!(text.contains("<key>POCKETOP_STATE</key><string>&lt;x&gt;</string>"));
    }

    #[test]
    fn writes_the_entry_of_the_run_key() {
        let command = run_command(r"C:\W\conhost.exe", r"C:\P F\pocketop.exe", 9000).unwrap();
        assert_eq!(
            command,
            r#""C:\W\conhost.exe" --headless "C:\P F\pocketop.exe" web --port 9000 --service"#
        );
        assert!(run_command("c", &"p".repeat(260), 1).is_err());
    }
}
