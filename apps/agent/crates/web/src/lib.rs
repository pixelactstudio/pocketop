//! `pocketop web`: a page in the browser that shows this computer and paired machines. The server
//! gives out the page, checks the login, and passes messages between the browser and
//! `pocketop api` or a machine. It listens on this computer only. What a login may do is in
//! docs/security.md.

mod dial;
mod http;
mod link;
mod live;
mod machines;
mod store;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_of_machines;

use std::collections::HashMap;
use std::env;
use std::future::Future;
use std::io::{self, ErrorKind, Write};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::pin::pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pocketop_core::protocol::Permissions;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

use store::Store;

/// The page, as `build.rs` found it: path, content type and gzip bytes of every file.
type Files = &'static [(&'static str, &'static str, &'static [u8])];
const FILES: Files = include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// Connections at once, HTTP and WebSocket together. Far more than the browsers of one user need.
const MAX_CONNECTIONS: usize = 64;
/// WebSockets that are logged in.
const MAX_LIVE: usize = 16;
/// Those of them to one other machine. It would push out the oldest one itself at one more.
const MAX_PER_MACHINE: usize = 4;

pub struct Options {
    pub port: u16,
    /// Open the link in the browser.
    pub open: bool,
    /// The link may change things: end processes, restart services, alert rules and what is
    /// recorded.
    pub control: bool,
}

/// What a login may do on top of looking.
#[derive(Clone, Copy, Default)]
struct Rights {
    /// Made while this server runs. A token from before can have been read by another user of the
    /// computer who took the port while the server was off.
    fresh: bool,
    control: bool,
}

impl Rights {
    fn permissions(self) -> Permissions {
        Permissions {
            kill: self.control,
            services: self.control,
            alerts: self.control,
            logs: self.fresh,
            settings: self.control,
        }
    }
}

#[derive(Clone, Copy)]
struct Times {
    /// For one request and its answer.
    request: Duration,
    /// For the first message of a WebSocket.
    hello: Duration,
    ping: Duration,
    /// A browser that says nothing for so long is gone. It has to answer pings.
    silence: Duration,
    /// For one message to the browser. A year of history can take a while.
    send: Duration,
    /// How long a login code works.
    code: Duration,
    /// To get to `welcome` of another machine, with all its addresses. Less than `request`, so
    /// that pairing still gets its answer.
    dial: Duration,
}

const TIMES: Times = Times {
    request: Duration::from_secs(10),
    hello: Duration::from_secs(10),
    ping: Duration::from_secs(20),
    silence: Duration::from_secs(60),
    send: Duration::from_secs(30),
    code: Duration::from_secs(5 * 60),
    dial: Duration::from_secs(8),
};

struct Server {
    files: Files,
    store: Store,
    host_name: String,
    /// The program that gives the live data, and its arguments: `pocketop api`.
    api: (PathBuf, Vec<String>),
    /// The one that is listened on.
    port: u16,
    times: Times,
    /// Places for WebSockets that are logged in.
    live: Semaphore,
    /// Places for those to each other machine, by its ID.
    per_machine: Mutex<HashMap<String, Arc<Semaphore>>>,
    /// The logins that were made while this server runs, by the hash of the token, and whether
    /// each may change things. Never written anywhere, so a restart takes these rights away.
    fresh: Mutex<HashMap<String, bool>>,
    /// True once the server stops. It also counts as changed after a logout or a removed machine,
    /// so that connections look again whether they may stay.
    changed: watch::Sender<bool>,
}

impl Server {
    fn new(
        files: Files,
        store: Store,
        api: (PathBuf, Vec<String>),
        port: u16,
        times: Times,
    ) -> Self {
        Self {
            files,
            store,
            host_name: pocketop_core::host_name(),
            api,
            port,
            times,
            live: Semaphore::new(MAX_LIVE),
            per_machine: Mutex::default(),
            fresh: Mutex::default(),
            changed: watch::Sender::new(false),
        }
    }

    fn rights(&self, token: &str) -> Rights {
        let control = self.fresh.lock().unwrap().get(&store::hash(token)).copied();
        Rights {
            fresh: control.is_some(),
            control: control == Some(true),
        }
    }

    async fn stopped(&self) {
        let _ = self.changed.subscribe().wait_for(|stopped| *stopped).await;
    }
}

/// Serves the page until Ctrl-C. When a `pocketop web` of this user already has the port, it only
/// gets a new link for that one.
pub async fn run(options: Options) -> Result<(), String> {
    // Before the first thread.
    pocketop_lean::keep_heap_small();
    #[cfg(unix)]
    // SAFETY: geteuid cannot fail and touches no memory.
    if unsafe { libc::geteuid() } == 0 {
        return Err("the page does not run as root. Run `pocketop web` without sudo.".into());
    }
    if !FILES.iter().any(|(path, ..)| *path == "/index.html") {
        return Err(
            "this program was built without the page, so `pocketop web` cannot show it".into(),
        );
    }
    let store = Store::open(state_dir().ok_or("cannot tell where your home folder is")?)?;
    let program = env::current_exe().map_err(|error| format!("cannot find itself: {error}"))?;

    let port = options.port;
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
        Ok(listener) => listener,
        // Windows says the second one when the other program keeps the port to itself.
        Err(error)
            if error.kind() == ErrorKind::AddrInUse
                || cfg!(windows) && error.kind() == ErrorKind::PermissionDenied =>
        {
            let link = hand_over(&store, port, TIMES.code, options.control).await?;
            say(&format!(
                "`pocketop web` already runs. Open this link in your browser. It works once, for \
                 5 minutes:\n\n    {link}\n\n{}\n",
                may(options.control)
            ));
            if options.open {
                open_browser(&link);
            }
            return Ok(());
        }
        Err(error) => return Err(format!("cannot listen on 127.0.0.1:{port}: {error}")),
    };
    let port = listener
        .local_addr()
        .map_err(|error| format!("cannot listen: {error}"))?
        .port();
    let stop = stop_signal().map_err(|error| format!("cannot wait for Ctrl-C: {error}"))?;
    let link = link(port, &store.add_code(TIMES.code, options.control)?);
    let api = (program, vec!["api".to_owned()]);
    let server = Arc::new(Server::new(FILES, store, api, port, TIMES));
    say(&format!(
        "Open this link in your browser. It works once, for 5 minutes:\n\n    {link}\n\n\
         {}\nPress Ctrl-C to stop.",
        may(options.control)
    ));
    if options.open {
        open_browser(&link);
    }
    serve(server, listener, stop).await;
    Ok(())
}

async fn serve(server: Arc<Server>, listener: TcpListener, stop: impl Future<Output = ()>) {
    let places = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let accept = || async {
        let place = places.clone().acquire_owned().await;
        let place = place.expect("it is never closed");
        listener.accept().await.map(|(stream, _)| (stream, place))
    };
    // Ends them all when this ends.
    let mut connections = JoinSet::new();
    let mut stop = pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => break,
            accepted = accept() => match accepted {
                Ok((stream, place)) => {
                    connections.spawn(http::connection(server.clone(), stream, place));
                }
                // Such as too many open files. Trying again at once would keep the CPU busy.
                Err(_) => sleep(Duration::from_millis(100)).await,
            },
            Some(_) = connections.join_next() => {}
        }
    }
    server.changed.send_replace(true);
    // Each one ends its `pocketop api` first.
    while connections.join_next().await.is_some() {}
}

/// What the link may do, in one line.
fn may(control: bool) -> &'static str {
    if control {
        "This link may also change things: end processes, restart services, alert rules and what \
         is recorded."
    } else {
        "This link may look, read logs and add machines. To change things, use `pocketop web \
         --control`."
    }
}

fn link(port: u16, code: &str) -> String {
    format!("http://127.0.0.1:{port}/#login={code}")
}

/// A new link for the server that has the port, if that is one that reads the same logins.
async fn hand_over(
    store: &Store,
    port: u16,
    lifetime: Duration,
    control: bool,
) -> Result<String, String> {
    let nonce = store::random::<16>();
    let answer = timeout(Duration::from_secs(3), ask(port, &nonce)).await;
    let Ok(Some(hello)) = answer else {
        return Err(format!(
            "port {port} is used by another program. Pick another one with `--port`."
        ));
    };
    if hello.proof != Some(store.proof(port, &nonce)?) {
        return Err(format!(
            "port {port} is used by a `pocketop web` that is not yours, such as one of another \
             user. Pick another one with `--port`."
        ));
    }
    Ok(link(port, &store.add_code(lifetime, control)?))
}

/// Asks who is on the port. Nothing if it is no `pocketop web`.
async fn ask(port: u16, nonce: &str) -> Option<http::Hello> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.ok()?;
    let request = format!(
        "GET /api/hello?nonce={nonce} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Connection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.ok()?;
    let mut answer = String::new();
    // The answer of a `pocketop web` is far smaller.
    stream
        .take(4 << 10)
        .read_to_string(&mut answer)
        .await
        .ok()?;
    let (_, body) = answer.split_once("\r\n\r\n")?;
    serde_json::from_str(body).ok()
}

/// The state folder of the user. `POCKETOP_STATE` moves it, as for the saved views.
fn state_dir() -> Option<PathBuf> {
    if let Some(path) = env::var_os("POCKETOP_STATE") {
        return Some(path.into());
    }
    let folder = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let base = if cfg!(windows) {
        folder("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        env::home_dir()?.join("Library/Application Support")
    } else {
        folder("XDG_STATE_HOME").or_else(|| Some(env::home_dir()?.join(".local/state")))?
    };
    Some(base.join("pocketop"))
}

/// Opens the link where there is a screen for it. The printed link is enough everywhere else.
fn open_browser(link: &str) {
    let has = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
    let has_screen = if cfg!(any(windows, target_os = "macos")) {
        !has("SSH_CONNECTION")
    } else {
        // Without them, `xdg-open` can start a browser inside the terminal.
        has("WAYLAND_DISPLAY") || has("DISPLAY")
    };
    if !has_screen {
        return;
    }
    let mut command = if cfg!(windows) {
        // Takes the address as it is, without a shell that reads it.
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else if cfg!(target_os = "macos") {
        Command::new("open")
    } else {
        Command::new("xdg-open")
    };
    // shortcut: other users of the machine can read the code in the arguments of this program and
    // use it first, which `Signed in: …` shows. Open a private file that forwards to the address
    // when that matters.
    command
        .arg(link)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Ctrl-C ends the server, not a browser that this has started.
    #[cfg(unix)]
    command.process_group(0);
    let _ = command.spawn();
}

/// Ends when the program is asked to end.
fn stop_signal() -> io::Result<impl Future<Output = ()>> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        let mut interrupt = signal(SignalKind::interrupt())?;
        let mut terminate = signal(SignalKind::terminate())?;
        Ok(async move {
            tokio::select! {
                _ = interrupt.recv() => {}
                _ = terminate.recv() => {}
            }
        })
    }
    #[cfg(windows)]
    {
        let mut interrupt = tokio::signal::windows::ctrl_c()?;
        Ok(async move {
            interrupt.recv().await;
        })
    }
}

/// A terminal that has gone is no reason to stop.
fn say(text: &str) {
    let _ = writeln!(io::stdout(), "{text}");
}
