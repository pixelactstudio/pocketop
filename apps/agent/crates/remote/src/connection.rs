//! One connection: TLS, WebSocket, the proof, and then the messages of the session.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use pocketop_core::protocol::{Access, LEVEL, Permissions, VERSION};
use pocketop_ipc::Session;
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, interval_at, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::{WebSocketStream, accept_hdr_async_with_config};

use crate::gate::{Denied, Place, random};
use crate::{Shared, encode};

/// Bytes per message before and after the device has proven who it is.
const MAX_ANSWER: usize = 4 << 10;
const MAX_CALL: usize = 64 << 10;
/// Messages that wait for a device that does not read.
const QUEUE: usize = 16;

pub struct Times {
    /// For TLS and the WebSocket request.
    pub open: Duration,
    /// For the answer to the challenge.
    pub answer: Duration,
    /// For one message to a device. A year of history over a slow network takes a while.
    pub send: Duration,
    pub ping: Duration,
    /// A device that says nothing for so long is gone. It has to answer pings.
    pub silence: Duration,
}

pub const TIMES: Times = Times {
    open: Duration::from_secs(10),
    answer: Duration::from_secs(10),
    send: Duration::from_secs(30),
    ping: Duration::from_secs(20),
    silence: Duration::from_secs(60),
};

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Greeting<'a> {
    Challenge {
        version: u32,
        nonce: String,
    },
    Welcome {
        device: &'a str,
        permissions: Permissions,
        host_name: &'a str,
        /// See [`LEVEL`].
        level: u32,
        /// Where the device can reach this machine, in all networks it may use.
        hosts: Vec<String>,
    },
    Denied {
        reason: Denied,
    },
}

type Problem = Box<dyn std::error::Error + Send + Sync>;

/// Problems of a connection are not worth a log entry: anyone in the network can cause them.
pub async fn serve(
    shared: Arc<Shared>,
    stream: impl AsyncRead + AsyncWrite + Unpin,
    place: Place,
    cut: oneshot::Receiver<()>,
) {
    tokio::select! {
        biased;
        _ = cut => {}
        _ = talk(&shared, stream, &place) => {}
    }
}

async fn talk(
    shared: &Shared,
    stream: impl AsyncRead + AsyncWrite + Unpin,
    place: &Place,
) -> Result<(), Problem> {
    let times = &shared.times;
    let mut socket = timeout(times.open, async {
        let stream = shared.identity.tls.accept(stream).await?;
        let limit = Some(limits(MAX_ANSWER));
        Ok::<_, Problem>(accept_hdr_async_with_config(stream, check, limit).await?)
    })
    .await??;

    let nonce = random();
    let answer = timeout(times.answer, async {
        let challenge = Greeting::Challenge {
            version: VERSION,
            nonce: encode(&nonce),
        };
        socket.send(text(&challenge)?).await?;
        loop {
            match socket.next().await.ok_or("closed")?? {
                Message::Text(text) => break Ok::<_, Problem>(serde_json::from_str(&text).ok()),
                Message::Ping(_) | Message::Pong(_) => {}
                Message::Close(_) => return Err("closed".into()),
                _ => break Ok(None),
            }
        }
    })
    .await??;

    let fingerprint = &shared.identity.fingerprint;
    let device = match shared.gate.admit(place, answer, &nonce, fingerprint) {
        Ok(device) => device,
        Err(Denied::Broken) => return Ok(()),
        Err(reason) => {
            return timeout(times.answer, async {
                socket.send(text(&Greeting::Denied { reason })?).await?;
                socket.close(None).await?;
                // To hang up while something from the device is still on its way could destroy
                // the reason before the device reads it.
                while let Some(Ok(_)) = socket.next().await {}
                Ok(())
            })
            .await?;
        }
    };

    // The library cannot change its limits later. Nothing is lost, because the device waits for
    // `welcome` before it sends more.
    let limits = Some(limits(MAX_CALL));
    let socket = WebSocketStream::from_raw_socket(socket.into_inner(), Role::Server, limits).await;
    let (mut to, mut from) = socket.split();
    let welcome = Greeting::Welcome {
        device: &device.id,
        permissions: device.permissions,
        host_name: &shared.host_name,
        level: LEVEL,
        hosts: shared.hosts(&device.id),
    };
    timeout(times.send, to.send(text(&welcome)?)).await??;

    // Room for one call, so at most one is left when the permissions change.
    let (calls, inbox) = mpsc::channel(1);
    let (outbox, mut messages) = mpsc::channel(QUEUE);
    let session = Session {
        access: Access::Device {
            id: device.id,
            name: device.name,
            permissions: device.permissions,
        },
        calls: inbox,
        messages: outbox,
    };
    shared.sessions.send(session).await?;

    let read = async {
        // Anything that is no call ends the connection.
        while let Some(message) = timeout(times.silence, from.next()).await? {
            match message? {
                Message::Text(text) => calls.send(serde_json::from_str(&text)?).await?,
                Message::Ping(_) | Message::Pong(_) | Message::Close(_) => {}
                _ => return Err("binary".into()),
            }
        }
        Ok::<_, Problem>(())
    };
    let write = async {
        let mut ping = interval_at(Instant::now() + times.ping, times.ping);
        loop {
            let message = tokio::select! {
                message = messages.recv() => match message {
                    Some(message) => text(&message)?,
                    None => break,
                },
                _ = ping.tick() => Message::Ping(Default::default()),
            };
            timeout(times.send, to.send(message)).await??;
        }
        timeout(times.answer, to.close()).await??;
        Ok::<_, Problem>(())
    };
    tokio::select! {
        end = read => end,
        end = write => end,
    }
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

/// The app sends no `Origin`. Browsers always do, and web pages have no business here.
fn check(request: &Request, response: Response) -> Result<Response, ErrorResponse> {
    let status = if request.uri().path() != "/v1" {
        StatusCode::NOT_FOUND
    } else if request.headers().contains_key("origin") {
        StatusCode::FORBIDDEN
    } else {
        return Ok(response);
    };
    let mut refusal = ErrorResponse::new(None);
    *refusal.status_mut() = status;
    Err(refusal)
}
