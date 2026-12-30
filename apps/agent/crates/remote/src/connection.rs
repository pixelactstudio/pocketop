//! One connection: TLS, WebSocket, the proof, and then the messages of the session.

use std::future::pending;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use pocketop_config::Right;
use pocketop_core::protocol::{Access, LEVEL, Permissions, VERSION};
use pocketop_ipc::Session;
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::task::spawn_blocking;
use tokio::time::{Instant, interval_at, sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::{WebSocketStream, accept_hdr_async_with_config};

use crate::gate::{Answer, Denied, Person, Place, random};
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
    /// How often to ask again whose device it is, when that is why it is here.
    pub recheck: Duration,
}

pub const TIMES: Times = Times {
    open: Duration::from_secs(10),
    answer: Duration::from_secs(10),
    send: Duration::from_secs(30),
    ping: Duration::from_secs(20),
    silence: Duration::from_secs(60),
    recheck: Duration::from_secs(5 * 60),
};

/// Where a connection comes from.
pub struct Peer {
    pub address: SocketAddr,
    /// The interface that it came in through.
    pub interface: String,
}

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
    peer: Peer,
    place: Place,
    cut: oneshot::Receiver<()>,
) {
    tokio::select! {
        biased;
        _ = cut => {}
        _ = talk(&shared, stream, &peer, &place) => {}
    }
}

async fn talk(
    shared: &Shared,
    stream: impl AsyncRead + AsyncWrite + Unpin,
    peer: &Peer,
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
    let person = match answer {
        Some(Answer::Join { .. }) if !shared.gate.is_blocked(peer.address.ip()) => {
            whose(shared, peer).await
        }
        _ => None,
    };
    let device = match shared
        .gate
        .admit(place, answer, person.clone(), &nonce, fingerprint)
    {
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
            id: device.id.clone(),
            // The log says who it was, and the device chose its name itself.
            name: match &device.person {
                Some(person) => format!("{} ({person})", device.name),
                None => device.name,
            },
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
    // Whoever is no longer one of these people there has no access here either.
    let leave = async {
        if device.person.is_none() {
            return pending().await;
        }
        loop {
            sleep(times.recheck).await;
            if whose(shared, peer).await != person {
                return shared.gate.send_away(&device.id);
            }
        }
    };
    tokio::select! {
        end = read => end,
        end = write => end,
        () = leave => Ok(()),
    }
}

/// The person from the config file whose device is at the other end. Each provider only counts for
/// what comes in through its own interface.
async fn whose(shared: &Shared, peer: &Peer) -> Option<Person> {
    let address = peer.address;
    let interface = peer.interface.clone();
    let providers = shared.providers.clone();
    let people = shared.people.clone();
    if people.is_empty() {
        return None;
    }
    // They start other programs, and go on when the connection is gone. So this many at once.
    static ASKING: Semaphore = Semaphore::const_new(8);
    let place = ASKING.acquire().await.ok()?;
    let ask = spawn_blocking(move || {
        let _place = place;
        providers.iter().find_map(|provider| {
            (provider.interface)().filter(|own| own.name == interface)?;
            let id = (provider.person)(address)?;
            let mut people = people.iter();
            let (name, person) = people.find(|(_, person)| person.is(provider.name, &id))?;
            Some(Person {
                name: name.clone(),
                permissions: permissions(&person.may),
            })
        })
    });
    ask.await.ok()?
}

fn permissions(may: &[Right]) -> Permissions {
    let has = |right| may.contains(&right);
    Permissions {
        kill: has(Right::Kill),
        services: has(Right::Services),
        alerts: has(Right::Alerts),
        logs: has(Right::Logs),
        settings: has(Right::Settings),
        invite: has(Right::Invite),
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
