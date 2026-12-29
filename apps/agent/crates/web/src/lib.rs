//! `pocketop web`: a page in the browser that shows this computer and paired machines. The server
//! gives out the page, checks the login, and passes messages between the browser and
//! `pocketop api` or a machine. It listens on this computer only. What a login may do is in
//! docs/security.md.

mod always;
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

pub use always::{turn_off, turn_on};
use store::Store;

/// The page, as `build.rs` found it: path, content type and gzip bytes of every file.
type Files = &'static [(&'static str, &'static str, &'static [u8])];
const FILES: Files = include!(concat!(env!("OUT_DIR"), "/files.rs"));

const PORT: u16 = 7678;
/// Connections at once, HTTP and WebSocket together. Far more than the browsers of one user need.
const MAX_CONNECTIONS: usize = 192;
/// WebSockets that are logged in: one per machine in each open tab.
const MAX_LIVE: usize = 128;
/// Those of them to one other machine. It would push out the oldest one itself at one more.
const MAX_PER_MACHINE: usize = 4;
/// Between two tries of the server that starts with the login, when its port is taken.
const TAKEN: Duration = Duration::from_secs(30);

pub struct Options {
    /// Without one, that of the server that starts with the login, or else [`PORT`].
    pub port: Option<u16>,
    /// Open the link in the browser.
    pub open: bool,
    /// The link may change things: end processes, restart services, alert rules and what is
    /// recorded.
    pub control: bool,
    /// The address of a proxy in front, as [`address`] takes it. The link has it in place of
    /// 127.0.0.1, and no browser is opened.
    pub url: Option<String>,
    /// The system started it, as `--always on` set it up: it gives no link, waits for its port,
    /// and goes on with a new program after an update.
    pub service: bool,
}

/// What a login may do on top of looking.
#[derive(Clone, Copy, Default)]
struct Rights {
    /// Made while this server runs. A token from before can have been read by another user of the
    /// computer who took the port while the server was off.
    fresh: bool,
    /// Until when it may change things, as [`since_boot`] counts.
    control: Option<Duration>,
}

impl Rights {
    fn permissions(self) -> Permissions {
        let control = self.control.is_some();
        Permissions {
            kill: control,
            services: control,
            alerts: control,
            logs: self.fresh,
            settings: control,
        }
    }
}

/// The time since the computer started, sleep included. No change of the system time moves it.
fn since_boot() -> Duration {
    #[cfg(unix)]
    {
        // The names of the clock that counts sleep differ.
        #[cfg(target_os = "linux")]
        const CLOCK: libc::clockid_t = libc::CLOCK_BOOTTIME;
        #[cfg(not(target_os = "linux"))]
        const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC_RAW;
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: the time is a local value, and every supported system has the clock, so this
        // cannot fail.
        unsafe { libc::clock_gettime(CLOCK, &mut time) };
        Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
    }
    #[cfg(windows)]
    {
        // SAFETY: cannot fail and touches no memory.
        let time = unsafe { ::windows::Win32::System::SystemInformation::GetTickCount64() };
        Duration::from_millis(time)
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
    /// How long after a login from a `--control` link it may change things. The server that
    /// starts with the login runs for weeks.
    control: Duration,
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
    control: Duration::from_secs(12 * 60 * 60),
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
    /// Whether this is the server that starts with the login.
    always: bool,
    times: Times,
    /// Places for WebSockets that are logged in.
    live: Semaphore,
    /// Places for those to each other machine, by its ID.
    per_machine: Mutex<HashMap<String, Arc<Semaphore>>>,
    /// The logins that were made while this server runs, by the hash of the token, and until when
    /// each may change things. Never written anywhere, so a restart takes these rights away.
    fresh: Mutex<HashMap<String, Option<Duration>>>,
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
            always: false,
            times,
            live: Semaphore::new(MAX_LIVE),
            per_machine: Mutex::default(),
            fresh: Mutex::default(),
            changed: watch::Sender::new(false),
        }
    }

    fn rights(&self, token: &str) -> Rights {
        let found = self.fresh.lock().unwrap().get(&store::hash(token)).copied();
        Rights {
            fresh: found.is_some(),
            control: found.flatten().filter(|&until| since_boot() < until),
        }
    }

    async fn stopped(&self) {
        let _ = self.changed.subscribe().wait_for(|stopped| *stopped).await;
    }
}

/// `http://` or `https://`, a host and perhaps a port, and nothing else: the address of a proxy
/// in front of the page, such as `tailscale serve`.
pub fn address(text: &str) -> Result<String, String> {
    let address = text.strip_suffix('/').unwrap_or(text);
    let host = ["http://", "https://"].iter().find_map(|scheme| {
        let start = address.get(..scheme.len())?;
        start
            .eq_ignore_ascii_case(scheme)
            .then(|| &address[scheme.len()..])
    });
    host.filter(|host| link::is_host(host) || link::is_host(&format!("{host}:1")))
        .map(|_| address.to_owned())
        .ok_or_else(|| {
            "it takes `http://` or `https://`, a host and perhaps a port, and nothing else, such \
             as https://atlas.example.ts.net"
                .into()
        })
}

fn refuse_root() -> Result<(), String> {
    #[cfg(unix)]
    // SAFETY: geteuid cannot fail and touches no memory.
    if unsafe { libc::geteuid() } == 0 {
        return Err("the page does not run as root. Run `pocketop web` without sudo.".into());
    }
    Ok(())
}

/// What a server needs before it starts.
fn prepare() -> Result<Store, String> {
    refuse_root()?;
    if !FILES.iter().any(|(path, ..)| *path == "/index.html") {
        return Err(
            "this program was built without the page, so `pocketop web` cannot show it".into(),
        );
    }
    Store::open(state_dir().ok_or("cannot tell where your home folder is")?)
}

/// The port that was asked for. Without one, that of the server that starts with the login, if it
/// answers there.
async fn chosen_port(store: &Store, asked: Option<u16>) -> u16 {
    if let Some(port) = asked {
        return port;
    }
    match store.noted_always() {
        Some((port, _)) if matches!(ours(store, port).await, Ok(true)) => port,
        _ => PORT,
    }
}

/// Serves the page until Ctrl-C. When a `pocketop web` of this user already has the port, it only
/// gets a new link for that one.
pub async fn run(options: Options) -> Result<(), String> {
    // Before the first thread.
    pocketop_lean::keep_heap_small();
    let store = prepare()?;
    let mut program = env::current_exe().map_err(|error| format!("cannot find itself: {error}"))?;
    if options.service {
        program = always::stable(program);
    }
    // Looked at first, so that an update while this starts is not missed.
    let own = always::mark(&program);
    let url = options.url.as_deref();

    let port = chosen_port(&store, options.port).await;
    if options.service {
        store.note_always(port);
    }
    let mut has_waited = false;
    let listener = loop {
        match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
            Ok(listener) => break listener,
            // Windows says the second one when the other program keeps the port to itself.
            Err(error)
                if error.kind() == ErrorKind::AddrInUse
                    || cfg!(windows) && error.kind() == ErrorKind::PermissionDenied =>
            {
                // Such as a `pocketop web` in a terminal. It takes over when that one ends.
                if options.service {
                    if !has_waited {
                        say(&format!("Port {port} is taken. Waiting until it is free."));
                        has_waited = true;
                    }
                    sleep(TAKEN).await;
                    continue;
                }
                let link = hand_over(&store, port, TIMES.code, options.control, url).await?;
                say(&format!(
                    "`pocketop web` already runs. Open this link in your browser. It works once, \
                     for 5 minutes:\n\n    {link}\n\n{}\n",
                    may(options.control)
                ));
                if options.open && url.is_none() {
                    open_browser(&link);
                }
                return Ok(());
            }
            Err(error) => return Err(format!("cannot listen on 127.0.0.1:{port}: {error}")),
        }
    };
    let port = listener
        .local_addr()
        .map_err(|error| format!("cannot listen: {error}"))?
        .port();
    let stop = stop_signal().map_err(|error| format!("cannot wait for Ctrl-C: {error}"))?;
    let api = (program.clone(), vec!["api".to_owned()]);
    // Only in development: another program, such as the demo of the faces, gives the data.
    #[cfg(debug_assertions)]
    let api = env::var_os("POCKETOP_WEB_API").map_or(api, |demo| (demo.into(), Vec::new()));
    let mut server = Server::new(FILES, store, api, port, TIMES);
    server.always = options.service;
    let server = Arc::new(server);
    if options.service {
        // Nobody reads this but the log, so there is no link to sign in with.
        say(&format!(
            "Serving on http://127.0.0.1:{port}. `pocketop web` gives a link to sign in."
        ));
    } else {
        let code = server.store.add_code(TIMES.code, options.control)?;
        let link = link(url, port, &code);
        say(&format!(
            "Open this link in your browser. It works once, for 5 minutes:\n\n    {link}\n\n\
             {}\nPress Ctrl-C to stop.",
            may(options.control)
        ));
        if options.open && url.is_none() {
            open_browser(&link);
        }
    }
    let mut is_updated = false;
    serve(server, listener, async {
        tokio::select! {
            () = stop => {}
            () = always::replaced(&program, own, always::LOOK), if options.service => {
                is_updated = true;
            }
        }
    })
    .await;
    if is_updated {
        say("The program was updated. Going on with the new one.");
        always::restart(&program)
            .map_err(|error| format!("cannot start the new program: {error}"))?;
    }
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
        "This link may also change what the machine allows: end processes, restart services, change \
         alert rules and more. That right ends 12 hours after the sign-in."
    } else {
        "This link may look, read logs and add machines. To change things, use `pocketop web \
         --control`."
    }
}

/// Somebody else can have had the port while this was off, and can have left a page in the cache of
/// the browser. So each link is an address that no cache knows, and its answer empties the cache.
fn link(url: Option<&str>, port: u16, code: &str) -> String {
    let local = || format!("http://127.0.0.1:{port}");
    format!(
        "{}/?new={}#login={code}",
        url.map_or_else(local, ToOwned::to_owned),
        store::random::<6>()
    )
}

/// A new link for the server that has the port, if that is one that reads the same logins.
async fn hand_over(
    store: &Store,
    port: u16,
    lifetime: Duration,
    control: bool,
    url: Option<&str>,
) -> Result<String, String> {
    ours(store, port).await?;
    Ok(link(url, port, &store.add_code(lifetime, control)?))
}

/// Says why when the port is not held by a `pocketop web` of this user. Otherwise whether that is
/// the one that starts with the login.
async fn ours(store: &Store, port: u16) -> Result<bool, String> {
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
    Ok(hello.always)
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
