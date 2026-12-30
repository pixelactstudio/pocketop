//! `pocketop web`: a page in the browser that shows this computer and other machines. The server
//! gives out the page, checks the login, and passes messages between the browser and
//! `pocketop api`, here or over SSH, or a machine. It listens on this computer only. What a login
//! may do is in docs/security.md.

mod always;
mod askpass;
mod dial;
mod found;
mod http;
mod link;
mod live;
mod machines;
mod ssh;
mod store;
mod tailscale;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_of_machines;
#[cfg(all(test, unix))]
mod tests_of_ssh;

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

use pocketop_config::Web;
use pocketop_remote::{Found, tailscale::machines as tailnet};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};

pub use always::{turn_off, turn_on};
pub use askpass::askpass;
use store::Store;
pub use tailscale::{turn_off as tailscale_off, turn_on as tailscale_on};

/// The page, as `build.rs` found it: path, content type and gzip bytes of every file.
type Files = &'static [(&'static str, &'static str, &'static [u8])];
const FILES: Files = include!(concat!(env!("OUT_DIR"), "/files.rs"));

const PORT: u16 = 7678;
/// Connections at once, HTTP and WebSocket together. Those that are live, and room for the files of
/// the page beside them.
const MAX_CONNECTIONS: usize = 640;
/// WebSockets that are logged in: one per machine in each open tab, so a fleet fits in a few tabs.
const MAX_LIVE: usize = 512;
/// Those of them to one other machine. It would push out the oldest one itself at one more.
const MAX_PER_MACHINE: usize = 4;
/// Between two tries of the server that starts with the login, when its port is taken.
const TAKEN: Duration = Duration::from_secs(30);

pub struct Options {
    /// `--port`. Without it, the page that starts with the login and the config file decide, see
    /// [`chosen_port`] and [`always::lasting_port`].
    pub port: Option<u16>,
    /// Open the page in the browser. `open = false` in the config file turns it off too.
    pub open: bool,
    /// Also give a link that signs one browser in, for one that is not recognised as the owner's.
    pub link: bool,
    /// The system started it, as `--always on` set it up: it gives no link, waits for its port,
    /// and goes on with a new program after an update.
    pub service: bool,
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
    /// How often a live connection looks whether its sign-in has run out.
    recheck: Duration,
    /// To get to `welcome` of another machine, with all its addresses. Less than `request`, so
    /// that pairing still gets its answer.
    dial: Duration,
    /// For `ssh` to get on, between the questions that it asks.
    ssh: Duration,
    /// For the answer of the user to one of them.
    ask: Duration,
    /// How often a connection over SSH looks whether an address of the machine answers again.
    direct: Duration,
}

const TIMES: Times = Times {
    request: Duration::from_secs(10),
    hello: Duration::from_secs(10),
    ping: Duration::from_secs(20),
    silence: Duration::from_secs(60),
    send: Duration::from_secs(30),
    code: Duration::from_secs(5 * 60),
    recheck: Duration::from_secs(60),
    dial: Duration::from_secs(8),
    ssh: Duration::from_secs(30),
    ask: Duration::from_secs(3 * 60),
    direct: Duration::from_secs(60),
};

struct Server {
    files: Files,
    store: Store,
    host_name: String,
    /// The program that gives the live data, and its arguments: `pocketop api`.
    api: (PathBuf, Vec<String>),
    /// `ssh`, and arguments that go before those of Pocketop.
    ssh: (PathBuf, Vec<String>),
    /// The program that `ssh` starts to ask a question: this one, see [`askpass`].
    askpass: PathBuf,
    /// Where the SSH config of the user is.
    ssh_folder: Option<PathBuf>,
    /// The machines of Tailscale that are on. It waits for Tailscale.
    tailnet: Arc<dyn Fn() -> Vec<Found> + Send + Sync>,
    /// Where their agents listen.
    agent_port: u16,
    /// The one that is listened on.
    port: u16,
    /// Whether this is the server that starts with the login.
    always: bool,
    times: Times,
    /// The `[web]` section as it is now, so that a change applies without a restart.
    web: Box<dyn Fn() -> Result<Web, pocketop_config::Error> + Send + Sync>,
    /// Places for WebSockets that are logged in.
    live: Semaphore,
    /// Places for those to each other machine, by its ID.
    per_machine: Mutex<HashMap<String, Arc<Semaphore>>>,
    passwords: Mutex<ssh::Kept>,
    /// Machines to add over SSH, by ID, until Pocketop has answered there. Then they are in the store.
    waiting: Mutex<HashMap<String, machines::Machine>>,
    /// What a machine without a key said about itself at its last login over SSH, by its ID.
    said: Mutex<HashMap<String, machines::Said>>,
    /// Held while `ssh` logs in to a machine, by its ID.
    logins: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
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
            ssh: ("ssh".into(), Vec::new()),
            askpass: api.0.clone(),
            ssh_folder: env::home_dir().map(|home| home.join(".ssh")),
            tailnet: Arc::new(|| tailnet().unwrap_or_default()),
            agent_port: found::AGENT_PORT,
            api,
            port,
            always: false,
            times,
            web: Box::new(Web::load),
            live: Semaphore::new(MAX_LIVE),
            per_machine: Mutex::default(),
            passwords: Mutex::default(),
            waiting: Mutex::default(),
            said: Mutex::default(),
            logins: Mutex::default(),
            changed: watch::Sender::new(false),
        }
    }

    /// Whether the token is a login that has not run out. Those of the owner never do. Without a
    /// config file that says how long the others last, they do not work.
    fn knows(&self, token: &str) -> Result<bool, String> {
        let lasts = if token.starts_with(store::OWNER) {
            None
        } else {
            let web = (self.web)().map_err(|error| error.to_string())?;
            web.sign_in_lasts.map(|time| time.0)
        };
        self.store.knows(token, lasts)
    }

    async fn stopped(&self) {
        let _ = self.changed.subscribe().wait_for(|stopped| *stopped).await;
    }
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

/// The `[web]` section of the config file, with its `open` already in the options.
fn settings(options: &mut Options) -> Result<Web, String> {
    let web = Web::load().map_err(|error| error.to_string())?;
    options.open &= web.open;
    Ok(web)
}

/// The port that was asked for. Without one, that of the server that starts with the login, if it
/// answers there, and else `written`, that of the config file.
async fn chosen_port(store: &Store, asked: Option<u16>, written: Option<u16>) -> u16 {
    if let Some(port) = asked {
        return port;
    }
    match store.noted_always() {
        Some((port, _)) if matches!(ours(store, port).await, Ok(true)) => port,
        _ => written.unwrap_or(PORT),
    }
}

/// A live machine holds a socket, and over SSH a process with its pipes. [`MAX_LIVE`] of them need
/// more than the 1024 open files that are usual, so this takes what the system lets it have.
fn raise_open_files() {
    #[cfg(unix)]
    {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: both calls only read and write the struct that they get.
        unsafe {
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
                return;
            }
            // macOS refuses more than this, whatever the hard limit says.
            let most = if cfg!(target_os = "macos") {
                limit.rlim_max.min(10240)
            } else {
                limit.rlim_max
            };
            if most > limit.rlim_cur {
                limit.rlim_cur = most;
                libc::setrlimit(libc::RLIMIT_NOFILE, &limit);
            }
        }
    }
}

/// Serves the page until Ctrl-C. When a `pocketop web` of this user already has the port, it only
/// says how to get into that one.
pub async fn run(mut options: Options) -> Result<(), String> {
    // Before the first thread.
    pocketop_lean::keep_heap_small();
    raise_open_files();
    // What the system starts gets its port with `--port` and opens nothing, so it also starts with
    // a broken config file.
    let written = if options.service {
        None
    } else {
        settings(&mut options)?.port
    };
    let store = prepare()?;
    let mut program = env::current_exe().map_err(|error| format!("cannot find itself: {error}"))?;
    if options.service {
        program = always::stable(program);
    }
    // Looked at first, so that an update while this starts is not missed.
    let own = always::mark(&program);

    let port = chosen_port(&store, options.port, written).await;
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
                ours(&store, port).await?;
                let (text, address) = way_in(&store, port, options.link)?;
                say(&format!("`pocketop web` already runs. {text}\n"));
                if options.open {
                    open_browser(&address);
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
    // Not the program that gives the data in development, which cannot answer `ssh`.
    server.askpass.clone_from(&program);
    server.always = options.service;
    let server = Arc::new(server);
    if options.service {
        // Nobody reads this but the log, so there is no link to sign in with.
        let hint = if http::KNOWS_OWNER {
            ""
        } else {
            " `pocketop web` gives a link to sign in."
        };
        say(&format!("Serving on http://127.0.0.1:{port}.{hint}"));
    } else {
        let (text, address) = way_in(&server.store, port, options.link)?;
        say(&format!("{text}\nPress Ctrl-C to stop."));
        if options.open {
            open_browser(&address);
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
        let accepted = listener.accept().await;
        accepted.map(|(stream, peer)| (stream, peer, place))
    };
    // Ends them all when this ends.
    let mut connections = JoinSet::new();
    let mut stop = pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => break,
            accepted = accept() => match accepted {
                Ok((stream, peer, place)) => {
                    connections.spawn(http::connection(server.clone(), stream, peer, place));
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

/// Said with every link that signs in.
const WHOEVER: &str = "Whoever opens it can do all that the page can.";

/// How to get into the page on this computer: what to say, and what to open in the browser. A link
/// that signs in only where the owner is not recognised, and when one was asked for.
fn way_in(store: &Store, port: u16, wants_link: bool) -> Result<(String, String), String> {
    if http::KNOWS_OWNER && !wants_link {
        let text = format!(
            "Open this address in your browser. No sign-in is needed:\n\n    \
             http://127.0.0.1:{port}"
        );
        return Ok((text, link(None, port, None)));
    }
    let link = link(None, port, Some(&store.add_code(TIMES.code)?));
    let text = format!(
        "Open this link in your browser. It works once, for 5 minutes:\n\n    {link}\n\n{WHOEVER}"
    );
    Ok((text, link))
}

/// Somebody else can have had the port while this was off, and can have left a page in the cache of
/// the browser. So each link is an address that no cache knows, and its answer empties the cache.
fn link(url: Option<&str>, port: u16, code: Option<&str>) -> String {
    let local = || format!("http://127.0.0.1:{port}");
    let login = code.map_or_else(String::new, |code| format!("#login={code}"));
    format!(
        "{}/?new={}{login}",
        url.map_or_else(local, ToOwned::to_owned),
        store::random::<6>()
    )
}

/// A new link for the server that has the port, if that is one that reads the same logins.
async fn hand_over(
    store: &Store,
    port: u16,
    lifetime: Duration,
    url: Option<&str>,
) -> Result<String, String> {
    ours(store, port).await?;
    Ok(link(url, port, Some(&store.add_code(lifetime)?)))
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
