//! One WebSocket: the hello with the token, and then the messages between the browser and
//! `pocketop api`, here or over SSH, or a paired machine.

use std::future::{Future, pending};
use std::net::SocketAddr;
use std::pin::{Pin, pin};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hyper::header::HeaderMap;
use pocketop_core::protocol::{Access, Call, LEVEL, Permissions, Reply, Request};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Semaphore, mpsc};
use tokio::time::{Instant, interval_at, sleep, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};

use crate::dial::{self, Reason};
use crate::machines::{self, Machine, Said};
use crate::{MAX_PER_MACHINE, Server, Times, http, ssh, store};

/// The ID of this computer.
pub const THIS: &str = "this";
/// Bytes per message before and after the hello.
const MAX_HELLO: usize = 4 << 10;
const MAX_CALL: usize = 64 << 10;
/// For the end of a connection, when there is little left to say.
const GOODBYE: Duration = Duration::from_secs(1);
/// What a login may do on this computer: all that the page can. Another machine says itself.
const ALL: Permissions = Permissions::ALL;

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
        /// The address or, over SSH, the destination that led there. None for this computer.
        #[serde(skip_serializing_if = "Option::is_none")]
        via: Option<&'a str>,
    },
    Denied {
        reason: Reason,
    },
}

type Problem = Box<dyn std::error::Error + Send + Sync>;

/// Whether the page may send this: what a device with these permissions may send. Every device may
/// turn usage data off, but the page only with the right to change settings.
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
    headers: &HeaderMap,
    peer: SocketAddr,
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
    match http::is_login(server, &token, headers, peer) {
        Ok(true) => {}
        Ok(false) => return deny(socket, Reason::Login).await,
        // Not a reason for the page to forget its token.
        Err(problem) => return broken(socket, &problem).await,
    }
    // The library cannot change its limits later. Nothing is lost, because the page sends nothing
    // more until it is answered.
    let stream = socket.into_inner();
    let socket =
        WebSocketStream::from_raw_socket(stream, Role::Server, Some(limits(MAX_CALL))).await;
    let far = match machine {
        THIS => None,
        id => match server.machine(id) {
            Ok(Some(found)) => Some(found),
            Ok(None) => return deny(socket, Reason::Unknown).await,
            Err(problem) => return broken(socket, &problem).await,
        },
    };
    let Ok(_place) = server.live.try_acquire() else {
        return deny(socket, Reason::Limit).await;
    };
    // Until the server stops, the login is gone or has run out, or the machine is removed.
    let gone = async {
        while !*changed.borrow_and_update()
            && matches!(server.knows(&token), Ok(true))
            && (machine == THIS || matches!(server.machine(machine), Ok(Some(_))))
        {
            tokio::select! {
                seen = changed.changed() => if seen.is_err() {
                    break;
                },
                // Nothing says when a sign-in runs out.
                () = sleep(times.recheck), if !token.starts_with(store::OWNER) => {}
            }
        }
    };
    let gone = pin!(gone);
    match far {
        None => local(server, socket, gone).await,
        Some(far) => remote(server, socket, &far, gone).await,
    }
}

/// This computer: the messages of `pocketop api`, a line each.
async fn local(
    server: &Server,
    socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    gone: Pin<&mut impl Future<Output = ()>>,
) -> Result<(), Problem> {
    let Ok(mut child) = api(server) else {
        return deny(socket, Reason::Failed).await;
    };
    let mut stdin = child.stdin.take().ok_or("no input")?;
    let stdout = child.stdout.take().ok_or("no output")?;
    let welcome = Greeting::Welcome {
        device: THIS,
        permissions: ALL,
        host_name: &server.host_name,
        level: LEVEL,
        via: None,
    };
    let (calls, mut inbox) = mpsc::channel::<String>(1);
    let (outbox, lines) = mpsc::channel(1);
    // Both ways at once, or the two could wait for each other.
    let backend = async move {
        let write = feed(&mut stdin, &mut inbox);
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

/// Writes the calls to `pocketop api`, a line each.
async fn feed(stdin: &mut ChildStdin, calls: &mut mpsc::Receiver<String>) -> Result<(), Problem> {
    while let Some(mut line) = calls.recv().await {
        line.push('\n');
        stdin.write_all(line.as_bytes()).await?;
        stdin.flush().await?;
    }
    Ok(())
}

/// Another machine: its messages as they are. Its addresses first, and SSH when those do not get
/// in.
async fn remote(
    server: &Server,
    mut socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    far: &Machine,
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
    // One that was only added over SSH has no key and no address.
    if far.key.is_empty() || far.hosts.is_empty() {
        return match &far.ssh {
            Some(destination) => over_ssh(server, socket, far, destination, gone).await,
            None => deny(socket, Reason::Failed).await,
        };
    }
    let connected = tokio::select! {
        connected = machines::reach(server, far) => connected,
        () = gone.as_mut() => return Ok(()),
        // The page says nothing before it is answered, so it has left.
        () = left(&mut socket) => return Ok(()),
    };
    let connected = match connected {
        Ok(connected) => connected,
        // Not there, or it does not let this key in any more. SSH has its own way in.
        Err(reason) => match &far.ssh {
            Some(destination)
                if matches!(reason, Reason::Offline | Reason::Revoked | Reason::Stranger) =>
            {
                return over_ssh(server, socket, far, destination, gone).await;
            }
            _ => return deny(socket, reason).await,
        },
    };
    let reached = server
        .store
        .reached(&far.id, &connected.host, &connected.welcome.hosts);
    if let Err(problem) = reached {
        eprintln!("pocketop: {problem}");
    }
    let welcome = Greeting::Welcome {
        device: &connected.welcome.device,
        permissions: connected.welcome.permissions,
        host_name: &connected.welcome.host_name,
        level: connected.welcome.level,
        via: Some(&connected.host),
    };
    let (calls, inbox) = mpsc::channel(1);
    let (outbox, lines) = mpsc::channel(1);
    let backend = pass(&server.times, connected.socket, inbox, outbox);
    relay(server, socket, welcome, calls, lines, backend, gone).await
}

/// Another machine over SSH: the messages of `pocketop api` there, a line each.
async fn over_ssh(
    server: &Server,
    mut socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    far: &Machine,
    destination: &str,
    mut gone: Pin<&mut impl Future<Output = ()>>,
) -> Result<(), Problem> {
    // From the file, so it is looked at again before it becomes an argument of a program.
    let Some(to) = ssh::destination(destination) else {
        return deny(socket, Reason::Failed).await;
    };
    // One login at a time, or two tabs would both ask for the password.
    let login = server
        .logins
        .lock()
        .unwrap()
        .entry(far.id.clone())
        .or_default()
        .clone();
    let login = tokio::select! {
        login = login.lock() => login,
        () = gone.as_mut() => return Ok(()),
        () = left(&mut socket) => return Ok(()),
    };
    // It may have become another one while this waited.
    match server.machine(&far.id) {
        Ok(Some(_)) => {}
        Ok(None) => return deny(socket, Reason::Unknown).await,
        Err(problem) => return broken(socket, &problem).await,
    }
    let session = tokio::select! {
        session = ssh::open(server, &mut socket, &far.id, &to) => session,
        () = gone.as_mut() => return Ok(()),
    };
    let session = match session {
        Ok(session) => session,
        Err(failed) => return failed_ssh(socket, failed).await,
    };
    if let Err(problem) = server.has_answered(&far.id) {
        return broken(socket, &problem).await;
    }
    let ssh::Session {
        mut child,
        mut stdin,
        lines: mut from,
        mut stderr,
        held,
        level,
        host_name,
        fingerprint,
        started,
        passwords,
    } = session;
    let fingerprint = fingerprint.unwrap_or_default();
    let known = match server.store.other_with(&far.id, &fingerprint) {
        // One with a key stays what it is, whatever the other side says.
        Ok(known) => known.filter(|_| far.key.is_empty()),
        Err(problem) => return broken(socket, &problem).await,
    };
    let is_proven = match &known {
        Some(known) => tokio::select! {
            is_same = machines::is_same(server, known, started) => is_same,
            () = gone.as_mut() => return Ok(()),
            () = left(&mut socket) => return Ok(()),
        },
        None => false,
    };
    // One that the user has told apart stays so, unless it is proven.
    if let Some(known) = known.filter(|_| !is_proven && !far.apart) {
        let is_same = tokio::select! {
            is_same = ssh::is_same(server, &mut socket, &known.name) => is_same,
            () = gone.as_mut() => return Ok(()),
        };
        match is_same {
            Ok(true) => {}
            Ok(false) => {
                if let Err(problem) = server.store.keep_apart(&far.id) {
                    return broken(socket, &problem).await;
                }
            }
            Err(failed) => return failed_ssh(socket, failed).await,
        }
    }
    let moved = match server.store.seen_over_ssh(&far.id, &fingerprint, is_proven) {
        Ok(moved) => moved,
        Err(problem) => return broken(socket, &problem).await,
    };
    let id = moved.as_ref().unwrap_or(&far.id);
    {
        let mut kept = server.passwords.lock().unwrap();
        for (prompt, password) in passwords {
            kept.insert((id.clone(), prompt), password);
        }
    }
    drop(login);
    if let Some(machine) = moved {
        // Other connections of the entry that is gone end.
        server.changed.send_modify(|_| {});
        let denied = json!({ "type": "denied", "reason": Reason::Moved, "machine": machine });
        return refuse(socket, &denied).await;
    }
    // For when it is added at an address too.
    if let Some(started) = started.filter(|_| far.key.is_empty() && !fingerprint.is_empty()) {
        let said = Said {
            fingerprint,
            started,
        };
        server.said.lock().unwrap().insert(far.id.clone(), said);
    }
    let welcome = Greeting::Welcome {
        // This way the browser is no device there, also when it is paired. No ID has these letters.
        device: "ssh",
        // The account that SSH logs in to decides. `pocketop api` refuses what it may not.
        permissions: ALL,
        host_name: host_name.as_ref().unwrap_or(&far.name),
        level,
        via: Some(destination),
    };
    let (calls, mut inbox) = mpsc::channel::<String>(1);
    let (outbox, lines) = mpsc::channel(1);
    let backend = async move {
        let write = feed(&mut stdin, &mut inbox);
        let read = async {
            for line in held {
                outbox.send(Message::text(line)).await?;
            }
            while let Some(line) = from.next().await {
                outbox.send(Message::text(line)).await?;
            }
            Ok::<_, Problem>(())
        };
        // Read to the end, or `ssh` waits when the pipe is full.
        let complaints = async {
            while stderr.read().await {}
            pending::<()>().await;
        };
        tokio::select! {
            _ = write => {}
            _ = read => {}
            () = complaints => {}
        }
    };
    // The page connects again by itself, and then the address comes first.
    let gone = pin!(async {
        tokio::select! {
            () = gone => {}
            () = answers_again(server, &far.id) => {}
        }
    });
    let ended = relay(server, socket, welcome, calls, lines, backend, gone).await;
    let _ = child.kill().await;
    ended
}

/// Done when the machine lets this computer in at one of its addresses, which it may have got
/// meanwhile.
async fn answers_again(server: &Server, id: &str) {
    loop {
        sleep(server.times.direct).await;
        let Ok(Some(far)) = server.machine(id) else {
            continue;
        };
        if far.key.is_empty() || far.hosts.is_empty() {
            continue;
        }
        match machines::reach(server, &far).await {
            Ok(_) => return,
            Err(Reason::Offline) => {}
            // It says no, and counts each attempt.
            Err(_) => pending().await,
        }
    }
}

async fn failed_ssh(
    socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    failed: ssh::Failed,
) -> Result<(), Problem> {
    let ssh::Failed { reason, detail } = failed;
    // Without one, the page has left.
    let Some(reason) = reason else { return Ok(()) };
    let denied = json!({ "type": "denied", "reason": reason, "detail": detail });
    refuse(socket, &denied).await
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
    let permissions = match &welcome {
        Greeting::Welcome { permissions, .. } => *permissions,
        Greeting::Denied { .. } => Permissions::default(),
    };
    let (mut to, mut from) = socket.split();
    let (refuse, mut refused) = mpsc::channel(16);

    let read = async {
        // Anything that is no call ends the connection.
        while let Some(message) = timeout(times.silence, from.next()).await? {
            match message? {
                Message::Text(text) => {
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
    socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    reason: Reason,
) -> Result<(), Problem> {
    refuse(socket, &Greeting::Denied { reason }).await
}

/// [`deny`] with more to say than a reason.
async fn refuse(
    mut socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    denied: &impl Serialize,
) -> Result<(), Problem> {
    // Short, so that it never holds up the end of the server.
    timeout(GOODBYE, async {
        socket.send(text(denied)?).await?;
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
