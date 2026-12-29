//! One WebSocket: the hello with the token, and then the messages between the browser and
//! `pocketop api` or a paired machine.

use std::future::{Future, pending};
use std::pin::{Pin, pin};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use futures_util::{SinkExt, StreamExt};
use pocketop_core::protocol::{Access, Call, LEVEL, Permissions, Reply, Request};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Semaphore, mpsc};
use tokio::time::{Instant, interval_at, sleep, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};

use crate::dial::{self, Answer, Reason};
use crate::machines::{Machine, both};
use crate::{MAX_PER_MACHINE, Rights, Server, Times, since_boot};

/// The ID of this computer.
pub const THIS: &str = "this";
/// Bytes per message before and after the hello.
const MAX_HELLO: usize = 4 << 10;
const MAX_CALL: usize = 64 << 10;
/// For the end of a connection, when there is little left to say.
const GOODBYE: Duration = Duration::from_secs(1);

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum Hello {
    Hello { token: String },
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Greeting<'a> {
    Welcome {
        device: &'a str,
        permissions: Permissions,
        host_name: &'a str,
        level: u32,
        /// When the right to change things ends, and the connection with it.
        #[serde(skip)]
        ends: Option<Duration>,
    },
    Denied {
        reason: Reason,
    },
}

type Problem = Box<dyn std::error::Error + Send + Sync>;

/// Whether the page may send this: what a device with these permissions may send. Every device may
/// turn usage data off, but a page that may only look changes nothing.
fn passes(request: &Request, permissions: Permissions) -> bool {
    let device = Access::Device {
        id: String::new(),
        name: String::new(),
        permissions,
    };
    let may_change = permissions.settings || !matches!(request, Request::SetTelemetry { .. });
    may_change && device.allows(request)
}

/// `pocketop api`, as this computer runs it for one connection.
pub fn api(server: &Server) -> std::io::Result<Child> {
    let (program, arguments) = &server.api;
    Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
}

pub async fn talk(
    server: &Server,
    stream: impl AsyncRead + AsyncWrite + Unpin,
    machine: &str,
    is_owner: bool,
) -> Result<(), Problem> {
    let times = &server.times;
    // Before the token is looked at, so that no logout is missed.
    let mut changed = server.changed.subscribe();
    let mut socket =
        WebSocketStream::from_raw_socket(stream, Role::Server, Some(limits(MAX_HELLO))).await;
    let token = tokio::select! {
        token = timeout(times.hello, hello(&mut socket)) => token??,
        () = server.stopped() => return Ok(()),
    };
    let Some(token) = token else {
        return deny(socket, Reason::Login).await;
    };
    match server.store.knows(&token) {
        Ok(true) => {}
        Ok(false) => return deny(socket, Reason::Login).await,
        // Not a reason for the page to forget its token.
        Err(problem) => return broken(socket, &problem).await,
    }
    let far = match machine {
        THIS => None,
        id => match server.store.machine(id) {
            Ok(Some(found)) => Some(found),
            Ok(None) => return deny(socket, Reason::Unknown).await,
            Err(problem) => return broken(socket, &problem).await,
        },
    };
    let Ok(_place) = server.live.try_acquire() else {
        return deny(socket, Reason::Limit).await;
    };
    let login = server.rights(&token, is_owner);
    // Until the server stops, the login is gone, the machine is removed, or the time to change
    // things is up: the page connects again, and is welcomed without that right.
    let gone = async {
        let removed = async {
            while !*changed.borrow_and_update()
                && matches!(server.store.knows(&token), Ok(true))
                && (machine == THIS || matches!(server.store.machine(machine), Ok(Some(_))))
            {
                if changed.changed().await.is_err() {
                    break;
                }
            }
        };
        tokio::select! {
            () = removed => {}
            () = time_is_up(login.control, times.ping) => {}
        }
    };
    let gone = pin!(gone);
    match far {
        None => local(server, socket, login, gone).await,
        Some(far) => remote(server, socket, &far, login, gone).await,
    }
}

/// Done at `ends`, as `since_boot` counts, and never without it. It looks every `step`, because the
/// timers of tokio stand still while the computer sleeps.
async fn time_is_up(ends: Option<Duration>, step: Duration) {
    let Some(ends) = ends else {
        return pending().await;
    };
    while let Some(left) = ends.checked_sub(since_boot())
        && !left.is_zero()
    {
        sleep(left.min(step)).await;
    }
}

/// This computer: the messages of `pocketop api`, a line each.
async fn local(
    server: &Server,
    socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    login: Rights,
    gone: Pin<&mut impl Future<Output = ()>>,
) -> Result<(), Problem> {
    let Ok(mut child) = api(server) else {
        return deny(socket, Reason::Failed).await;
    };
    let mut stdin = child.stdin.take().ok_or("no input")?;
    let stdout = child.stdout.take().ok_or("no output")?;
    let welcome = Greeting::Welcome {
        device: THIS,
        permissions: login.permissions(),
        host_name: &server.host_name,
        level: LEVEL,
        ends: login.control,
    };
    let (calls, mut inbox) = mpsc::channel::<String>(1);
    let (outbox, lines) = mpsc::channel(1);
    // Both ways at once, or the two could wait for each other.
    let backend = async move {
        let write = async {
            while let Some(mut line) = inbox.recv().await {
                line.push('\n');
                stdin.write_all(line.as_bytes()).await?;
                stdin.flush().await?;
            }
            Ok::<_, Problem>(())
        };
        let read = async {
            // shortcut: a line can have any length, because `pocketop api` writes a year of
            // history in one. Limit it when something else than our own program writes here.
            let mut lines = BufReader::new(stdout).lines();
            while let Some(line) = lines.next_line().await? {
                outbox.send(Message::text(line)).await?;
            }
            Ok::<_, Problem>(())
        };
        tokio::select! {
            _ = write => {}
            _ = read => {}
        }
    };
    let ended = relay(server, socket, welcome, calls, lines, backend, gone).await;
    // Also waits for it, so nothing of it is left.
    let _ = child.kill().await;
    ended
}

/// Another machine: its messages as they are.
async fn remote(
    server: &Server,
    mut socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    far: &Machine,
    login: Rights,
    mut gone: Pin<&mut impl Future<Output = ()>>,
) -> Result<(), Problem> {
    let places = server
        .per_machine
        .lock()
        .unwrap()
        .entry(far.id.clone())
        .or_insert_with(|| Arc::new(Semaphore::new(MAX_PER_MACHINE)))
        .clone();
    let Ok(_place) = places.try_acquire() else {
        return deny(socket, Reason::Limit).await;
    };
    let fingerprint = BASE64URL_NOPAD.decode(far.fingerprint.as_bytes()).ok();
    let Some(fingerprint) = fingerprint.and_then(|bytes| bytes.try_into().ok()) else {
        return deny(socket, Reason::Failed).await;
    };
    let hosts = far.order();
    let answer = Answer::Hello {
        device: &far.device,
    };
    let connected = tokio::select! {
        connected = dial::connect(&hosts, fingerprint, &far.key, answer, server.times.dial) => {
            connected
        }
        () = gone.as_mut() => return Ok(()),
        // The page says nothing before it is answered, so it has left.
        () = left(&mut socket) => return Ok(()),
    };
    let connected = match connected {
        Ok(connected) => connected,
        Err(reason) => return deny(socket, reason).await,
    };
    if let Err(problem) = server.store.reached(&far.id, &connected.host) {
        eprintln!("pocketop: {problem}");
    }
    let welcome = Greeting::Welcome {
        device: &connected.welcome.device,
        permissions: both(connected.welcome.permissions, login.permissions()),
        host_name: &connected.welcome.host_name,
        level: connected.welcome.level,
        ends: login.control,
    };
    let (calls, inbox) = mpsc::channel(1);
    let (outbox, lines) = mpsc::channel(1);
    let backend = pass(&server.times, connected.socket, inbox, outbox);
    relay(server, socket, welcome, calls, lines, backend, gone).await
}

/// Sends the calls to the machine and passes on what it says, until one side ends.
async fn pass(
    times: &Times,
    socket: dial::Socket,
    mut calls: mpsc::Receiver<String>,
    lines: mpsc::Sender<Message>,
) {
    let (mut to, mut from) = socket.split();
    let write = async {
        let mut ping = interval_at(Instant::now() + times.ping, times.ping);
        loop {
            let message = tokio::select! {
                call = calls.recv() => match call {
                    Some(call) => Message::text(call),
                    None => break,
                },
                _ = ping.tick() => Message::Ping(Default::default()),
            };
            if !matches!(timeout(times.send, to.send(message)).await, Ok(Ok(()))) {
                break;
            }
        }
    };
    let read = async {
        while let Ok(Some(Ok(message))) = timeout(times.silence, from.next()).await {
            match message {
                // Waits while the browser is busy, so the machine cannot fill the memory.
                Message::Text(_) => {
                    if lines.send(message).await.is_err() {
                        break;
                    }
                }
                Message::Ping(_) | Message::Pong(_) => {}
                _ => break,
            }
        }
    };
    tokio::select! {
        () = write => {}
        () = read => {}
    }
}

/// The browser on one side, the computer or machine behind `backend` on the other, which gets
/// the calls that pass and gives the messages.
async fn relay(
    server: &Server,
    socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    welcome: Greeting<'_>,
    calls: mpsc::Sender<String>,
    mut lines: mpsc::Receiver<Message>,
    backend: impl Future<Output = ()>,
    gone: Pin<&mut impl Future<Output = ()>>,
) -> Result<(), Problem> {
    let times = &server.times;
    let (permissions, ends) = match &welcome {
        Greeting::Welcome {
            permissions, ends, ..
        } => (*permissions, *ends),
        Greeting::Denied { .. } => (Permissions::default(), None),
    };
    // The library cannot change its limits later. Nothing is lost, because the page waits for
    // `welcome` before it sends more.
    let stream = socket.into_inner();
    let socket =
        WebSocketStream::from_raw_socket(stream, Role::Server, Some(limits(MAX_CALL))).await;
    let (mut to, mut from) = socket.split();
    let (refuse, mut refused) = mpsc::channel(16);

    let read = async {
        // Anything that is no call ends the connection.
        while let Some(message) = timeout(times.silence, from.next()).await? {
            match message? {
                Message::Text(text) => {
                    // `gone` can be late, such as after the computer slept.
                    if ends.is_some_and(|ends| since_boot() >= ends) {
                        break;
                    }
                    let call: Call = serde_json::from_str(&text)?;
                    if passes(&call.request, permissions) {
                        // Written anew, so the other side gets exactly what was looked at, on
                        // one line.
                        calls.send(serde_json::to_string(&call)?).await?;
                    } else {
                        refuse.send(call.id).await?;
                    }
                }
                Message::Ping(_) | Message::Pong(_) | Message::Close(_) => {}
                _ => return Err("binary".into()),
            }
        }
        Ok::<_, Problem>(())
    };
    let write = async {
        timeout(times.send, to.send(text(&welcome)?)).await??;
        let mut ping = interval_at(Instant::now() + times.ping, times.ping);
        loop {
            let message = tokio::select! {
                line = lines.recv() => match line {
                    Some(line) => line,
                    None => break,
                },
                Some(id) = refused.recv() => {
                    let reply = Reply::Denied;
                    text(&pocketop_core::protocol::Message::Reply { id, reply })?
                }
                _ = ping.tick() => Message::Ping(Default::default()),
            };
            // Nothing is taken from the other side while this waits, so a browser that does not
            // read cannot fill the memory.
            timeout(times.send, to.send(message)).await??;
        }
        Ok::<_, Problem>(())
    };
    // Its end shows in `lines`, after the last message.
    let backend = async {
        backend.await;
        pending::<()>().await;
    };
    tokio::select! {
        () = gone => {}
        _ = read => {}
        _ = write => {}
        () = backend => {}
    }

    let _ = timeout(GOODBYE, async {
        to.close().await?;
        while from.next().await.is_some_and(|message| message.is_ok()) {}
        Ok::<_, Problem>(())
    })
    .await;
    Ok(())
}

/// The token from the first message. Nothing when that is something else.
async fn hello(
    socket: &mut WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
) -> Result<Option<String>, Problem> {
    loop {
        match socket.next().await.ok_or("closed")?? {
            Message::Text(text) => {
                let hello = serde_json::from_str(&text).ok();
                return Ok(hello.map(|Hello::Hello { token }| token));
            }
            Message::Ping(_) | Message::Pong(_) => {}
            Message::Close(_) => return Err("closed".into()),
            _ => return Ok(None),
        }
    }
}

/// Done when the browser hangs up or says something.
async fn left(socket: &mut WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>) {
    while let Some(Ok(Message::Ping(_) | Message::Pong(_))) = socket.next().await {}
}

/// Says why and hangs up, after the browser has had the time to read it.
async fn deny(
    mut socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    reason: Reason,
) -> Result<(), Problem> {
    // Short, so that it never holds up the end of the server.
    timeout(GOODBYE, async {
        socket.send(text(&Greeting::Denied { reason })?).await?;
        socket.close(None).await?;
        while let Some(Ok(_)) = socket.next().await {}
        Ok(())
    })
    .await?
}

/// A file of the page cannot be used. The terminal says why.
async fn broken(
    socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    problem: &str,
) -> Result<(), Problem> {
    eprintln!("pocketop: {problem}");
    deny(socket, Reason::Failed).await
}

fn text(value: &impl Serialize) -> serde_json::Result<Message> {
    Ok(Message::text(serde_json::to_string(value)?))
}

pub fn limits(message: usize) -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(message))
        .max_frame_size(Some(message))
        // The defaults keep 128 KB per connection.
        .read_buffer_size(4 << 10)
        .write_buffer_size(0)
}
