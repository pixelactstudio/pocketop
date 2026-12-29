//! One WebSocket: the hello with the token, and then the messages between the browser and
//! `pocketop api`.

use std::process::Stdio;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use pocketop_core::protocol::{Access, Call, LEVEL, Permissions, Reply, Request};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio::time::{Instant, interval_at, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};

use crate::Server;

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
    },
    Denied {
        reason: Denied,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Denied {
    Login,
    Unknown,
    Limit,
    Failed,
}

type Problem = Box<dyn std::error::Error + Send + Sync>;

/// Whether the page may send this: what a device with these permissions may send, and never a
/// change of the usage data, which every device may turn off.
fn passes(request: &Request, permissions: Permissions) -> bool {
    let device = Access::Device {
        id: String::new(),
        name: String::new(),
        permissions,
    };
    !matches!(request, Request::SetTelemetry { .. }) && device.allows(request)
}

pub async fn talk(
    server: &Server,
    stream: impl AsyncRead + AsyncWrite + Unpin,
    machine: &str,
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
        return deny(socket, Denied::Login).await;
    };
    match server.store.knows(&token) {
        Ok(true) => {}
        Ok(false) => return deny(socket, Denied::Login).await,
        // Not a reason for the page to forget its token.
        Err(problem) => {
            eprintln!("pocketop: {problem}");
            return deny(socket, Denied::Failed).await;
        }
    }
    if machine != THIS {
        return deny(socket, Denied::Unknown).await;
    }
    let Ok(_place) = server.live.try_acquire() else {
        return deny(socket, Denied::Limit).await;
    };
    let (program, arguments) = &server.api;
    let started = Command::new(program)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let Ok(mut child) = started else {
        return deny(socket, Denied::Failed).await;
    };
    let mut stdin = child.stdin.take().ok_or("no input")?;
    let stdout = child.stdout.take().ok_or("no output")?;

    // The library cannot change its limits later. Nothing is lost, because the page waits for
    // `welcome` before it sends more.
    let stream = socket.into_inner();
    let socket =
        WebSocketStream::from_raw_socket(stream, Role::Server, Some(limits(MAX_CALL))).await;
    let (mut to, mut from) = socket.split();
    let (refuse, mut refused) = mpsc::channel(16);
    let permissions = server.rights(&token).permissions();

    let read = async {
        // Anything that is no call ends the connection.
        while let Some(message) = timeout(times.silence, from.next()).await? {
            match message? {
                Message::Text(text) => {
                    let call: Call = serde_json::from_str(&text)?;
                    if passes(&call.request, permissions) {
                        // Written anew, so the child gets exactly what was looked at, on one
                        // line.
                        let mut line = serde_json::to_vec(&call)?;
                        line.push(b'\n');
                        stdin.write_all(&line).await?;
                        stdin.flush().await?;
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
        let welcome = Greeting::Welcome {
            device: THIS,
            permissions,
            host_name: &server.host_name,
            level: LEVEL,
        };
        timeout(times.send, to.send(text(&welcome)?)).await??;
        // shortcut: a line can have any length, because `pocketop api` writes a year of history in
        // one. Limit it when something else than our own program writes here.
        let mut lines = BufReader::new(stdout).lines();
        let mut ping = interval_at(Instant::now() + times.ping, times.ping);
        loop {
            let message = tokio::select! {
                line = lines.next_line() => match line? {
                    Some(line) => Message::text(line),
                    None => break,
                },
                Some(id) = refused.recv() => {
                    let reply = Reply::Denied;
                    text(&pocketop_core::protocol::Message::Reply { id, reply })?
                }
                _ = ping.tick() => Message::Ping(Default::default()),
            };
            // Nothing is read from the child while this waits, so a browser that does not read
            // cannot fill the memory.
            timeout(times.send, to.send(message)).await??;
        }
        Ok::<_, Problem>(())
    };
    // Until the server stops or the login is gone.
    let gone = async {
        while !*changed.borrow_and_update() && matches!(server.store.knows(&token), Ok(true)) {
            if changed.changed().await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        () = gone => {}
        _ = read => {}
        _ = write => {}
    }

    // Also waits for it, so nothing of it is left.
    let _ = child.kill().await;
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

/// Says why and hangs up, after the browser has had the time to read it.
async fn deny(
    mut socket: WebSocketStream<impl AsyncRead + AsyncWrite + Unpin>,
    reason: Denied,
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

fn text(value: &impl Serialize) -> serde_json::Result<Message> {
    Ok(Message::text(serde_json::to_string(value)?))
}

fn limits(message: usize) -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(message))
        .max_frame_size(Some(message))
        // The defaults keep 128 KB per connection.
        .read_buffer_size(4 << 10)
        .write_buffer_size(0)
}
