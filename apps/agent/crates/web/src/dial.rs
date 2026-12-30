//! The way to a paired machine, as docs/protocol.md describes it: TLS with exactly its
//! certificate, a WebSocket, the signature, and `welcome`. Everything that the machine sends is
//! taken with care, before and after it has shown who it is.

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use futures_util::stream::FuturesUnordered;
use futures_util::{SinkExt, StreamExt};
use pocketop_core::protocol::{Permissions, VERSION};
use pocketop_remote::signed_bytes;
use ring::digest::{SHA256, digest};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use subtle::ConstantTimeEq;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::{sleep, timeout};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::Resumption;
use tokio_rustls::rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use tokio_rustls::rustls::crypto::{self, CryptoProvider};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error as TlsError, SignatureScheme,
};
use tokio_tungstenite::tungstenite::{Error, Message};
use tokio_tungstenite::{WebSocketStream, client_async_with_config};

use crate::link::{MAX_HOSTS, clean, is_host};
use crate::live::limits;

/// How long one address gets before the next one is tried beside it.
const STAGGER: Duration = Duration::from_secs(1);
/// Bytes per message before `welcome`.
const MAX_FIRST: usize = 4 << 10;
/// Bytes of everything before `welcome`: the answer to the request, the challenge and `welcome`.
const MAX_BEFORE: usize = 16 << 10;
/// Bytes per message after `welcome`, as the app takes them.
const MAX_MESSAGE: usize = 8 << 20;

/// Why a connection is refused or cannot be made, as the page gets it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// The token does not work.
    Login,
    /// No such machine in this page.
    Unknown,
    Limit,
    Failed,
    /// No address answered.
    Offline,
    /// The machine does not know this browser any more.
    Revoked,
    /// Another certificate than the paired one.
    Certificate,
    /// One does not understand the other.
    Version,
    /// The pairing code is wrong, used or old.
    Code,
    /// Not a pairing link.
    Link,
    /// The machine lets only paired devices in.
    Stranger,
    /// SSH did not let this computer in, or the user gave up.
    SshLogin,
    /// `pocketop` is not installed on the other side of SSH.
    SshMissing,
    /// Any other problem of SSH.
    Ssh,
    /// It is the same machine as another one of the page, which has the way over SSH now.
    Moved,
}

pub type Socket = WebSocketStream<Budget<TlsStream<TcpStream>>>;

/// The first message to the machine.
pub enum Answer<'a> {
    Pair {
        code: &'a str,
        name: &'a str,
    },
    Hello {
        device: &'a str,
    },
    /// Without a code, because of whose device this computer is.
    Join {
        name: &'a str,
    },
}

pub struct Welcome {
    /// The ID that the machine gave this browser.
    pub device: String,
    /// What it allows this browser.
    pub permissions: Permissions,
    pub host_name: String,
    pub level: u32,
    /// Where the machine can be reached now. Empty from an older one.
    pub hosts: Vec<String>,
}

pub struct Connected {
    pub socket: Socket,
    pub welcome: Welcome,
    /// The address that worked.
    pub host: String,
}

/// A new key, PKCS#8 as base64url.
pub fn new_key() -> Result<String, Reason> {
    let random = SystemRandom::new();
    let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random)
        .map_err(|_| Reason::Failed)?;
    Ok(BASE64URL_NOPAD.encode(key.as_ref()))
}

/// Connects to the machine with this certificate and gets to `welcome`, within `patience`.
pub async fn connect(
    hosts: &[String],
    fingerprint: [u8; 32],
    key: &str,
    answer: Answer<'_>,
    patience: Duration,
) -> Result<Connected, Reason> {
    // What to say when the time is up.
    let mut worst = Reason::Offline;
    let talk = async {
        let opened = reach(hosts, fingerprint, &mut worst).await?;
        greet(opened, key, answer).await
    };
    let done = timeout(patience, talk).await;
    done.unwrap_or(Err(worst))
}

/// Gets as far as the challenge of a machine whose certificate is not known yet. It only has to
/// show that it has the key of that certificate. The caller sets the time limit.
pub async fn look(host: String) -> Result<Opened, Reason> {
    open(host, None).await
}

/// Answers the challenge and gets to `welcome`. The signature covers the certificate that the other
/// end has shown, so it is of no use anywhere else. The caller sets the time limit.
pub async fn greet(opened: Opened, key: &str, answer: Answer<'_>) -> Result<Connected, Reason> {
    let Opened {
        mut socket,
        nonce,
        fingerprint,
        host,
    } = opened;
    let random = SystemRandom::new();
    let key = BASE64URL_NOPAD
        .decode(key.as_bytes())
        .ok()
        .and_then(|pkcs8| {
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &pkcs8, &random).ok()
        })
        .ok_or(Reason::Failed)?;
    let kind = match answer {
        Answer::Pair { .. } => "pair",
        Answer::Hello { .. } => "hello",
        Answer::Join { .. } => "join",
    };
    let signature = key
        .sign(&random, &signed_bytes(kind, &nonce, &fingerprint))
        .map_err(|_| Reason::Failed)?;
    let signature = BASE64URL_NOPAD.encode(signature.as_ref());
    let public_key = BASE64URL_NOPAD.encode(key.public_key().as_ref());
    let message = match answer {
        Answer::Pair { code, name } => json!({
            "type": kind,
            "code": code,
            "publicKey": public_key,
            "name": name,
            "signature": signature,
        }),
        Answer::Hello { device } => {
            json!({ "type": kind, "device": device, "signature": signature })
        }
        Answer::Join { name } => json!({
            "type": kind,
            "publicKey": public_key,
            "name": name,
            "signature": signature,
        }),
    };
    socket
        .send(Message::text(message.to_string()))
        .await
        .map_err(|_| Reason::Offline)?;
    // An agent with a problem of its own only hangs up.
    let welcome = match first(&mut socket, Reason::Failed).await? {
        Greeting::Welcome {
            device,
            permissions,
            host_name,
            level,
            hosts,
        } => {
            // The page shows it as a part of commands to copy.
            let is_id = (1..=128).contains(&device.len())
                && device
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte));
            if !is_id {
                return Err(Reason::Version);
            }
            Welcome {
                device,
                permissions,
                host_name: clean(&host_name),
                level: level.unwrap_or(1),
                // They are dialed later, so as careful as those of a link.
                hosts: hosts
                    .into_iter()
                    .filter(|host| is_host(host))
                    .take(MAX_HOSTS)
                    .collect(),
            }
        }
        Greeting::Denied { reason } => {
            return Err(match (reason.as_str(), kind) {
                ("unknown", _) | ("signature", "hello") => Reason::Revoked,
                ("code", _) => Reason::Code,
                ("limit", _) => Reason::Limit,
                // An older agent does not know `join`. Pairing is the way there.
                ("stranger", _) | ("version", "join") => Reason::Stranger,
                ("version", _) => Reason::Version,
                _ => Reason::Failed,
            });
        }
    };
    socket.get_mut().left = usize::MAX;
    Ok(Connected {
        socket,
        welcome,
        host,
    })
}

/// A connection that waits for the answer to its challenge.
pub struct Opened {
    socket: Socket,
    nonce: [u8; 32],
    /// Of the certificate that the other end has the key of.
    pub fingerprint: [u8; 32],
    host: String,
}

/// The first address that gets as far as the challenge. They start in their order, each one a
/// moment after the one before, so that a dead one does not use up the time.
async fn reach(
    hosts: &[String],
    fingerprint: [u8; 32],
    worst: &mut Reason,
) -> Result<Opened, Reason> {
    let mut hosts = hosts.iter();
    let mut attempts = FuturesUnordered::new();
    loop {
        if let Some(host) = hosts.next() {
            attempts.push(open(host.clone(), Some(fingerprint)));
        }
        let has_more = hosts.len() > 0;
        tokio::select! {
            attempt = attempts.next() => match attempt {
                Some(Ok(opened)) => return Ok(opened),
                // Something that answered tells more than nothing at all.
                Some(Err(reason)) => {
                    if reason == Reason::Certificate || *worst == Reason::Offline {
                        *worst = reason;
                    }
                }
                None => return Err(*worst),
            },
            () = sleep(STAGGER), if has_more => {}
        }
    }
}

/// With a `fingerprint`, only that certificate is taken.
async fn open(host: String, fingerprint: Option<[u8; 32]>) -> Result<Opened, Reason> {
    let stream = TcpStream::connect(&host)
        .await
        .map_err(|_| Reason::Offline)?;
    let _ = stream.set_nodelay(true);
    let pin = Arc::new(Pinned::new(fingerprint));
    // The certificate alone counts, so the name is the same for every machine.
    let name = ServerName::try_from("pocketop").map_err(|_| Reason::Failed)?;
    let stream = TlsConnector::from(Arc::new(pin.config()?))
        .connect(name, stream)
        .await
        .map_err(|_| {
            if pin.refused.load(Ordering::Relaxed) {
                Reason::Certificate
            } else {
                Reason::Offline
            }
        })?;
    let stream = Budget::new(stream, MAX_BEFORE);
    // No `Origin`: only browsers send one, and the agent refuses it.
    let url = format!("wss://{host}/v1");
    let (mut socket, _) = client_async_with_config(url, stream, Some(limits(MAX_MESSAGE)))
        .await
        .map_err(|error| match error {
            Error::Io(_) => Reason::Offline,
            _ => Reason::Version,
        })?;
    let challenge: Challenge = first(&mut socket, Reason::Offline).await?;
    let nonce = BASE64URL_NOPAD.decode(challenge.nonce.as_bytes()).ok();
    let fingerprint = pin.seen.get().copied().ok_or(Reason::Failed)?;
    match nonce.and_then(|nonce| nonce.try_into().ok()) {
        Some(nonce) if challenge.kind == "challenge" && challenge.version == VERSION => {
            Ok(Opened {
                socket,
                nonce,
                fingerprint,
                host,
            })
        }
        _ => Err(Reason::Version),
    }
}

#[derive(Deserialize)]
struct Challenge {
    #[serde(rename = "type")]
    kind: String,
    version: u32,
    nonce: String,
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Greeting {
    Welcome {
        device: String,
        #[serde(default)]
        permissions: Permissions,
        host_name: String,
        level: Option<u32>,
        #[serde(default)]
        hosts: Vec<String>,
    },
    Denied {
        reason: String,
    },
}

/// The next message before `welcome`. `gone` is the reason when there is none.
async fn first<T: DeserializeOwned>(socket: &mut Socket, gone: Reason) -> Result<T, Reason> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) if text.len() <= MAX_FIRST => {
                return serde_json::from_str(&text).map_err(|_| Reason::Version);
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
            _ => return Err(gone),
        }
    }
}

/// Reads no more than `left` bytes, so that a machine cannot send a lot before `welcome`.
pub struct Budget<S> {
    stream: S,
    left: usize,
}

impl<S> Budget<S> {
    pub fn new(stream: S, left: usize) -> Self {
        Self { stream, left }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Budget<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.left == 0 {
            return Poll::Ready(Err(io::Error::other("too much before welcome")));
        }
        let before = buffer.filled().len();
        ready!(Pin::new(&mut self.stream).poll_read(context, buffer))?;
        self.left = self.left.saturating_sub(buffer.filled().len() - before);
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Budget<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(context, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}

/// Accepts exactly one certificate, known by the SHA-256 of its DER bytes, and only from who has
/// its key. Nothing else counts: not the name, the issuer or the dates. Without one to expect, any
/// certificate is taken from who has its key, and noted to be pinned from then on.
#[derive(Debug)]
pub struct Pinned {
    fingerprint: Option<[u8; 32]>,
    /// Of the certificate that was shown.
    seen: OnceLock<[u8; 32]>,
    provider: Arc<CryptoProvider>,
    /// The other end is not the paired machine.
    pub refused: AtomicBool,
}

impl Pinned {
    pub fn new(fingerprint: Option<[u8; 32]>) -> Self {
        #[expect(deprecated, reason = "see identity.rs of pocketop-remote")]
        let provider = Arc::new(crypto::ring::default_provider());
        Self {
            fingerprint,
            seen: OnceLock::new(),
            provider,
            refused: AtomicBool::new(false),
        }
    }

    fn config(self: &Arc<Self>) -> Result<ClientConfig, Reason> {
        let mut config = ClientConfig::builder_with_provider(self.provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(|_| Reason::Failed)?
            .dangerous()
            .with_custom_certificate_verifier(self.clone())
            .with_no_client_auth();
        // A resumed session would skip the checks.
        config.resumption = Resumption::disabled();
        Ok(config)
    }

    fn checked<T>(&self, result: Result<T, TlsError>) -> Result<T, TlsError> {
        if result.is_err() {
            self.refused.store(true, Ordering::Relaxed);
        }
        result
    }
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        let actual = digest(&SHA256, certificate);
        if let Ok(shown) = actual.as_ref().try_into() {
            let _ = self.seen.set(shown);
        }
        let is_same = self
            .fingerprint
            .is_none_or(|expected| bool::from(actual.as_ref().ct_eq(&expected)));
        let refusal = CertificateError::ApplicationVerificationFailure;
        self.checked(
            is_same
                .then(ServerCertVerified::assertion)
                .ok_or_else(|| refusal.into()),
        )
    }

    // The certificate is no secret. Only the signature shows that the other end has its key.
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        let algorithms = &self.provider.signature_verification_algorithms;
        self.checked(crypto::verify_tls12_signature(
            message,
            certificate,
            signature,
            algorithms,
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        let algorithms = &self.provider.signature_verification_algorithms;
        self.checked(crypto::verify_tls13_signature(
            message,
            certificate,
            signature,
            algorithms,
        ))
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}
