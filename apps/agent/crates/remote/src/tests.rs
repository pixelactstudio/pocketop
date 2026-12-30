//! The other end of the protocol, and everything that must not work.

use std::fs;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

use data_encoding::BASE64URL_NOPAD;
use futures_util::{SinkExt, StreamExt};
use pocketop_core::protocol::{Access, Message, Permissions, Reply, Request, Route};
use pocketop_ipc::Session;
use ring::digest::{SHA256, digest};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use tokio_rustls::rustls::crypto::{
    CryptoProvider, ring as provider, verify_tls12_signature, verify_tls13_signature,
};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::{
    self, ClientConfig, DigitallySignedStruct, SignatureScheme, SupportedProtocolVersion,
};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error, Message as Frame};
use tokio_tungstenite::{WebSocketStream, client_async};

use crate::connection::Times;
use crate::gate::{self, Answer, Denied, Gate, MAX_FAILURES, MAX_PER_DEVICE, MAX_WAITING};
use crate::providers::Provider;
use crate::{People, Remote, encode, interface};

/// A directory that is gone after the test.
pub struct Directory(pub PathBuf);

impl Directory {
    pub fn new() -> Self {
        let name = data_encoding::HEXLOWER.encode(&gate::random::<8>());
        let path = std::env::temp_dir().join(format!("pocketop-remote-{name}"));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const HOST_NAME: &str = "secret-host & co";
const VIEW: Permissions = Permissions {
    kill: false,
    services: false,
    alerts: false,
    logs: false,
    settings: false,
    invite: false,
};
const KILL: Permissions = Permissions {
    kill: true,
    services: false,
    alerts: false,
    logs: false,
    settings: false,
    invite: false,
};
/// So long that a busy machine does not matter.
const LONG: Duration = Duration::from_secs(120);
const PATIENT: Times = Times {
    open: LONG,
    answer: LONG,
    send: LONG,
    ping: LONG,
    silence: LONG,
    recheck: LONG,
};

fn config() -> pocketop_config::Remote {
    let interfaces = if_addrs::get_if_addrs().unwrap();
    let loopback = interfaces.iter().find(|found| found.is_loopback()).unwrap();
    pocketop_config::Remote {
        enabled: true,
        interface: loopback.name.clone(),
        port: 0,
    }
}

/// The agent, on the loopback interface.
struct Machine {
    remote: Remote,
    sessions: mpsc::Receiver<Session>,
    dir: Directory,
}

impl Machine {
    fn new() -> Self {
        Self::with(PATIENT, Directory::new())
    }

    fn with(times: Times, dir: Directory) -> Self {
        let (sender, sessions) = mpsc::channel(16);
        let remote = {
            let (people, providers) = (Default::default(), Vec::new());
            Remote::open(
                &config(),
                people,
                providers,
                HOST_NAME,
                &dir.0,
                sender,
                times,
            )
        }
        .unwrap();
        Self {
            remote,
            sessions,
            dir,
        }
    }

    fn fingerprint(&self) -> [u8; 32] {
        self.remote.shared.identity.fingerprint
    }

    async fn dial(&self) -> TcpStream {
        TcpStream::connect(self.remote.address().unwrap())
            .await
            .unwrap()
    }

    async fn connect(&self) -> Line {
        self.request("/v1", false).await.unwrap()
    }

    async fn request(&self, path: &str, has_origin: bool) -> Result<Line, Error> {
        let stream = secure(self.dial().await, self.fingerprint(), rustls::ALL_VERSIONS).await;
        let mut request = format!("wss://agent{path}").into_client_request()?;
        if has_origin {
            let origin = "https://example.com".parse().unwrap();
            request.headers_mut().insert("origin", origin);
        }
        let (mut socket, _) = client_async(request, stream).await?;
        let challenge = read(&mut socket).await.unwrap();
        // Nothing else, so nothing about the machine.
        let nonce = challenge["nonce"].as_str().unwrap().to_owned();
        assert_eq!(
            challenge,
            json!({ "type": "challenge", "version": 1, "nonce": nonce })
        );
        Ok(Line {
            socket,
            nonce: decode(&nonce).try_into().unwrap(),
            fingerprint: self.fingerprint(),
        })
    }

    /// Opens a pairing and returns the code.
    fn code(&self, permissions: Permissions) -> String {
        let link = self
            .remote
            .pair(None, None, None, permissions)
            .unwrap()
            .link;
        let (_, code) = link.split_once("&c=").unwrap();
        code.split_once('&').unwrap().0.to_owned()
    }

    async fn pair(&mut self, permissions: Permissions) -> (Phone, Line, Session) {
        let mut phone = Phone::new();
        let mut line = self.connect().await;
        let code = self.code(permissions);
        let welcome = line.pair(&phone, &code).await.unwrap();
        assert_eq!(welcome["type"], "welcome", "{welcome}");
        phone.id = welcome["device"].as_str().unwrap().into();
        let session = self.sessions.recv().await.unwrap();
        (phone, line, session)
    }

    async fn hello(&mut self, phone: &Phone) -> (Value, Line, Session) {
        let mut line = self.connect().await;
        let welcome = line.hello(phone).await.unwrap();
        assert_eq!(welcome["type"], "welcome", "{welcome}");
        let session = self.sessions.recv().await.unwrap();
        (welcome, line, session)
    }
}

struct Phone {
    key: EcdsaKeyPair,
    id: String,
}

impl Phone {
    fn new() -> Self {
        let random = SystemRandom::new();
        let algorithm = &ECDSA_P256_SHA256_ASN1_SIGNING;
        let key = EcdsaKeyPair::generate_pkcs8(algorithm, &random).unwrap();
        Self {
            key: EcdsaKeyPair::from_pkcs8(algorithm, key.as_ref(), &random).unwrap(),
            id: String::new(),
        }
    }

    fn public_key(&self) -> String {
        encode(self.key.public_key().as_ref())
    }

    /// Puts the bytes together on its own, as the app has to.
    fn sign(&self, kind: &str, nonce: &[u8], fingerprint: &[u8]) -> String {
        let mut bytes = format!("pocketop-v1\0{kind}\0").into_bytes();
        bytes.extend(nonce);
        bytes.extend(fingerprint);
        let signature = self.key.sign(&SystemRandom::new(), &bytes).unwrap();
        encode(signature.as_ref())
    }
}

type Socket = WebSocketStream<TlsStream<TcpStream>>;

struct Line {
    socket: Socket,
    nonce: [u8; 32],
    fingerprint: [u8; 32],
}

impl Line {
    /// Sends something and returns the answer. Nothing if the agent hangs up.
    async fn say(&mut self, message: Value) -> Option<Value> {
        self.socket
            .send(Frame::text(message.to_string()))
            .await
            .ok()?;
        read(&mut self.socket).await
    }

    async fn pair(&mut self, phone: &Phone, code: &str) -> Option<Value> {
        let signature = phone.sign("pair", &self.nonce, &self.fingerprint);
        self.say(pair(code, &phone.public_key(), "Pixel 9", &signature))
            .await
    }

    async fn hello(&mut self, phone: &Phone) -> Option<Value> {
        let signature = phone.sign("hello", &self.nonce, &self.fingerprint);
        self.say(hello(&phone.id, &signature)).await
    }

    async fn join(&mut self, phone: &Phone) -> Option<Value> {
        let signature = phone.sign("join", &self.nonce, &self.fingerprint);
        let key = phone.public_key();
        self.say(json!({
            "type": "join", "publicKey": key, "name": "Laptop", "signature": signature
        }))
        .await
    }

    async fn is_closed(&mut self) -> bool {
        read(&mut self.socket).await.is_none()
    }
}

fn pair(code: &str, public_key: &str, name: &str, signature: &str) -> Value {
    json!({
        "type": "pair", "code": code, "publicKey": public_key, "name": name, "signature": signature
    })
}

fn hello(device: &str, signature: &str) -> Value {
    json!({ "type": "hello", "device": device, "signature": signature })
}

fn denied(reason: &str) -> Option<Value> {
    Some(json!({ "type": "denied", "reason": reason }))
}

fn decode(text: &str) -> Vec<u8> {
    BASE64URL_NOPAD.decode(text.as_bytes()).unwrap()
}

/// The next message. Nothing if the agent hangs up.
async fn read(socket: &mut Socket) -> Option<Value> {
    loop {
        match socket.next().await?.ok()? {
            Frame::Text(text) => return serde_json::from_str(&text).unwrap(),
            Frame::Close(_) => return None,
            _ => {}
        }
    }
}

/// Accepts one certificate and nothing else, like the app.
#[derive(Debug)]
struct Pin([u8; 32], Arc<CryptoProvider>);

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        assert_eq!(digest(&SHA256, certificate).as_ref(), self.0);
        let text = String::from_utf8_lossy(certificate);
        assert!(text.contains("pocketop") && !text.contains("secret"));
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let algorithms = &self.1.signature_verification_algorithms;
        verify_tls12_signature(message, certificate, signature, algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let algorithms = &self.1.signature_verification_algorithms;
        verify_tls13_signature(message, certificate, signature, algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.1.signature_verification_algorithms.supported_schemes()
    }
}

async fn secure(
    stream: TcpStream,
    fingerprint: [u8; 32],
    versions: &[&'static SupportedProtocolVersion],
) -> TlsStream<TcpStream> {
    #[expect(deprecated, reason = "see identity.rs")]
    let provider = Arc::new(provider::default_provider());
    let config = ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(versions)
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pin(fingerprint, provider)))
        .with_no_client_auth();
    let name = ServerName::try_from("agent").unwrap();
    let connector = TlsConnector::from(Arc::new(config));
    connector.connect(name, stream).await.unwrap()
}

/// Whether the other end closed the connection.
async fn is_hung_up(stream: &mut TcpStream) -> bool {
    matches!(stream.read(&mut [0; 16]).await, Ok(0) | Err(_))
}

#[tokio::test]
async fn a_device_pairs_talks_and_comes_back() {
    let mut machine = Machine::new();
    let (phone, mut line, mut session) = machine.pair(KILL).await;
    let expected = Access::Device {
        id: phone.id.clone(),
        name: "Pixel 9".into(),
        permissions: KILL,
    };
    assert_eq!(session.access, expected);

    let call = json!({ "id": 7, "request": { "type": "status" } });
    line.socket
        .send(Frame::text(call.to_string()))
        .await
        .unwrap();
    let call = session.calls.recv().await.unwrap();
    assert_eq!((call.id, call.request), (7, Request::Status));
    let reply = Message::Reply {
        id: 7,
        reply: Reply::Done,
    };
    session.messages.send(reply).await.unwrap();
    let reply = read(&mut line.socket).await.unwrap();
    assert_eq!(reply["reply"]["type"], "done");

    let device = &machine.remote.devices()[0];
    assert!(device.online && device.last_seen.is_some());
    assert_eq!((&device.id, device.permissions), (&phone.id, KILL));

    // The agent hangs up when it drops the session, and notices when the device hangs up.
    drop(session);
    assert!(line.is_closed().await);
    let (_, line, mut session) = machine.hello(&phone).await;
    drop(line);
    assert!(session.calls.recv().await.is_none());

    // It still knows the device after a restart, and the device still knows it.
    let fingerprint = machine.fingerprint();
    let (_, mut line, _session) = machine.hello(&phone).await;
    let Machine { remote, dir, .. } = machine;
    drop(remote);
    assert!(line.is_closed().await);
    // As an agent wrote it that did not have all rights yet.
    let file = dir.0.join(gate::FILE);
    let mut devices: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let permissions = devices[0]["permissions"].as_object_mut().unwrap();
    for right in ["logs", "settings", "invite"] {
        permissions.remove(right).unwrap();
    }
    fs::write(&file, devices.to_string()).unwrap();
    let mut machine = Machine::with(PATIENT, dir);
    assert_eq!(machine.fingerprint(), fingerprint);
    let (welcome, ..) = machine.hello(&phone).await;
    assert_eq!(
        welcome,
        json!({
            "type": "welcome",
            "device": phone.id,
            "permissions": {
                "kill": true,
                "services": false,
                "alerts": false,
                "logs": false,
                "settings": false,
                "invite": false
            },
            "hostName": HOST_NAME,
            "level": pocketop_core::protocol::LEVEL,
            "hosts": [machine.remote.address().unwrap()]
        })
    );
}

#[tokio::test]
async fn a_code_works_once_and_not_for_long() {
    let mut machine = Machine::new();
    let phone = Phone::new();
    let wrong = encode(&[0; 16]);
    // Without a pairing, no code is right.
    assert_eq!(
        machine.connect().await.pair(&phone, &wrong).await,
        denied("code")
    );

    let used = {
        let code = machine.code(VIEW);
        for wrong in [&wrong, "", &code[..20], &format!("{code}AA")] {
            let answer = machine.connect().await.pair(&phone, wrong).await;
            assert_eq!(answer, denied("code"), "{wrong}");
        }
        // Wrong codes of others do not use up the right one.
        let welcome = machine.connect().await.pair(&phone, &code).await.unwrap();
        assert_eq!(welcome["type"], "welcome");
        machine.sessions.recv().await.unwrap();
        code
    };
    let other = Phone::new();
    assert_eq!(
        machine.connect().await.pair(&other, &used).await,
        denied("code")
    );

    let replaced = machine.code(VIEW);
    let expired = machine.code(VIEW);
    assert_eq!(
        machine.connect().await.pair(&other, &replaced).await,
        denied("code")
    );
    machine.remote.shared.gate.expire_pairing();
    assert_eq!(
        machine.connect().await.pair(&other, &expired).await,
        denied("code")
    );
    assert_eq!(machine.remote.devices().len(), 1);
}

#[test]
fn only_one_device_wins_a_race_for_a_code() {
    let dir = Directory::new();
    let gate = Arc::new(Gate::open(&dir.0).unwrap());
    let (code, _) = gate.open_pairing(vec!["lan".into()], VIEW);
    let barrier = Barrier::new(8);
    let results: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    let phone = Phone::new();
                    let signature = phone.sign("pair", &[1; 32], &[2; 32]);
                    let answer = Answer::Pair {
                        code: code.to_vec(),
                        public_key: phone.key.public_key().as_ref().to_vec(),
                        name: "phone".into(),
                        signature: decode(&signature),
                    };
                    let (place, _cut) = gate.enter(IpAddr::from([10, 0, 0, 1]));
                    barrier.wait();
                    gate.admit(&place, Some(answer), None, &[1; 32], &[2; 32])
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect()
    });
    let (won, lost): (Vec<_>, Vec<_>) = results.into_iter().partition(Result::is_ok);
    assert_eq!((won.len(), gate.devices().len()), (1, 1));
    assert!(
        lost.iter()
            .all(|result| matches!(result, Err(Denied::Code)))
    );
}

#[tokio::test]
async fn a_signature_is_good_for_one_connection_machine_and_message() {
    let mut machine = Machine::new();
    let (phone, ..) = machine.pair(VIEW).await;

    let first = machine.connect().await;
    let replayed = phone.sign("hello", &first.nonce, &first.fingerprint);
    let mut line = machine.connect().await;
    assert_ne!(first.nonce, line.nonce);
    let answer = line.say(hello(&phone.id, &replayed)).await;
    assert_eq!(answer, denied("signature"));
    assert!(line.is_closed().await);

    let mut line = machine.connect().await;
    let other_machine = phone.sign("hello", &line.nonce, &[7; 32]);
    let answer = line.say(hello(&phone.id, &other_machine)).await;
    assert_eq!(answer, denied("signature"));

    let mut line = machine.connect().await;
    let other_type = phone.sign("pair", &line.nonce, &line.fingerprint);
    let answer = line.say(hello(&phone.id, &other_type)).await;
    assert_eq!(answer, denied("signature"));

    let mut line = machine.connect().await;
    let other_key = Phone::new().sign("hello", &line.nonce, &line.fingerprint);
    let answer = line.say(hello(&phone.id, &other_key)).await;
    assert_eq!(answer, denied("signature"));
    drop(first);
}

#[tokio::test]
async fn only_real_keys_and_sensible_names_can_pair() {
    let machine = Machine::new();
    let code = machine.code(VIEW);
    let phone = Phone::new();

    let mut line = machine.connect().await;
    let other_type = phone.sign("hello", &line.nonce, &line.fingerprint);
    let answer = line.say(pair(&code, &phone.public_key(), "phone", &other_type));
    assert_eq!(answer.await, denied("signature"));

    let good = decode(&phone.public_key());
    let mut off_curve = good.clone();
    off_curve[64] ^= 1;
    let mut compressed = good[..33].to_vec();
    compressed[0] = 2 + (good[64] & 1);
    for key in [vec![], vec![4; 65], vec![0; 65], off_curve, compressed] {
        let mut line = machine.connect().await;
        let signature = phone.sign("pair", &line.nonce, &line.fingerprint);
        let answer = line.say(pair(&code, &encode(&key), "phone", &signature));
        assert_eq!(answer.await, denied("signature"));
    }

    let mut line = machine.connect().await;
    let signature = phone.sign("pair", &line.nonce, &line.fingerprint);
    let answer = line.say(pair(
        &code,
        &phone.public_key(),
        "\u{1b}[2Jphone",
        &signature,
    ));
    assert_eq!(answer.await, denied("version"));

    // None of this used up the code.
    assert!(machine.remote.devices().is_empty());
    let welcome = machine.connect().await.pair(&phone, &code).await.unwrap();
    assert_eq!(welcome["type"], "welcome");
}

#[tokio::test]
async fn an_unknown_or_revoked_device_stays_out() {
    let mut machine = Machine::new();
    let mut stranger = Phone::new();
    stranger.id = "000000000000".into();
    assert_eq!(
        machine.connect().await.hello(&stranger).await,
        denied("unknown")
    );

    let (phone, mut line, mut session) = machine.pair(KILL).await;
    let (_, mut second, _session) = machine.hello(&phone).await;
    machine.remote.revoke(&phone.id).unwrap();
    assert_eq!(machine.remote.permissions(&phone.id), None);
    assert!(line.is_closed().await && second.is_closed().await);
    assert!(session.calls.recv().await.is_none());
    assert_eq!(
        machine.connect().await.hello(&phone).await,
        denied("unknown")
    );
    let error = machine.remote.revoke(&phone.id).unwrap_err();
    assert!(error.contains("no paired device"), "{error}");

    // Also after a restart.
    let Machine { remote, dir, .. } = machine;
    drop(remote);
    assert!(Gate::open(&dir.0).unwrap().devices().is_empty());
}

#[tokio::test]
async fn permissions_change_at_once() {
    let mut machine = Machine::new();
    let (phone, mut line, mut session) = machine.pair(KILL).await;
    machine.remote.set_permissions(&phone.id, KILL).unwrap();
    assert!(machine.remote.devices()[0].online, "nothing changed");

    machine.remote.set_permissions(&phone.id, VIEW).unwrap();
    assert_eq!(machine.remote.permissions(&phone.id), Some(VIEW));
    assert!(line.is_closed().await);
    assert!(session.calls.recv().await.is_none());
    let (welcome, _line, session) = machine.hello(&phone).await;
    assert_eq!(
        welcome["permissions"],
        json!({
            "kill": false, "services": false, "alerts": false, "logs": false, "settings": false,
            "invite": false,
        })
    );
    assert!(matches!(session.access, Access::Device { permissions, .. } if permissions == VIEW));
    assert!(machine.remote.set_permissions("nobody", VIEW).is_err());

    // To pair again with the same key changes the device instead of adding one.
    let code = machine.code(KILL);
    let again = machine.connect().await.pair(&phone, &code).await.unwrap();
    assert_eq!(again["device"], phone.id);
    assert_eq!(machine.remote.permissions(&phone.id), Some(KILL));
    assert_eq!(machine.remote.devices().len(), 1);
}

#[tokio::test]
async fn nonsense_and_oversized_messages_end_the_connection() {
    let mut machine = Machine::new();
    for nonsense in [
        "",
        "{",
        "[]",
        r#"{"type":"status"}"#,
        r#"{"type":"hello","device":"a"}"#,
        r#"{"type":"hello","device":"a","signature":"not base64!"}"#,
    ] {
        let mut line = machine.connect().await;
        line.socket.send(Frame::text(nonsense)).await.unwrap();
        assert_eq!(read(&mut line.socket).await, denied("version"));
        assert!(line.is_closed().await);
    }
    let mut line = machine.connect().await;
    line.socket.send(Frame::binary(vec![1])).await.unwrap();
    assert_eq!(read(&mut line.socket).await, denied("version"));

    let mut line = machine.connect().await;
    let _ = line.socket.send(Frame::text(" ".repeat(4097))).await;
    assert!(line.is_closed().await, "no answer to what was never read");

    let (phone, mut line, mut session) = machine.pair(VIEW).await;
    let call = |bytes: usize| {
        let call = r#"{"id":1,"request":{"type":"status"}}"#;
        Frame::text(call.to_owned() + &" ".repeat(bytes - call.len()))
    };
    line.socket.send(call(64 << 10)).await.unwrap();
    assert!(session.calls.recv().await.is_some());
    let _ = line.socket.send(call((64 << 10) + 1)).await;
    assert!(session.calls.recv().await.is_none());

    for nonsense in [Frame::text("{}"), Frame::binary(vec![1])] {
        let (_, mut line, mut session) = machine.hello(&phone).await;
        line.socket.send(nonsense).await.unwrap();
        assert!(session.calls.recv().await.is_none());
    }
}

#[tokio::test]
async fn too_many_failures_block_an_address_but_not_a_paired_device() {
    let mut machine = Machine::new();
    let (phone, ..) = machine.pair(VIEW).await;
    let code = machine.code(VIEW);
    let mut stranger = Phone::new();
    for _ in 0..MAX_FAILURES {
        assert_eq!(
            machine.connect().await.hello(&stranger).await,
            denied("unknown")
        );
    }
    stranger.id = phone.id.clone();
    assert_eq!(
        machine.connect().await.hello(&stranger).await,
        denied("limit")
    );
    let answer = machine.connect().await.pair(&stranger, &code).await;
    assert_eq!(answer, denied("limit"), "not even with the right code");
    machine.hello(&phone).await;
}

#[tokio::test]
async fn a_crowd_of_silent_connections_keeps_nobody_out() {
    let mut machine = Machine::new();
    let (phone, _line, _session) = machine.pair(VIEW).await;
    let mut crowd = Vec::new();
    for _ in 0..3 * MAX_WAITING {
        crowd.push(machine.dial().await);
    }
    // The oldest ones had to go.
    for stream in &mut crowd[..2 * MAX_WAITING] {
        assert!(is_hung_up(stream).await);
    }
    machine.hello(&phone).await;
    assert!(is_hung_up(&mut crowd[2 * MAX_WAITING]).await);
}

#[test]
fn an_address_only_pushes_out_itself() {
    let dir = Directory::new();
    let gate = Arc::new(Gate::open(&dir.0).unwrap());
    let honest = IpAddr::from([10, 0, 0, 1]);
    let greedy = IpAddr::from([10, 0, 0, 2]);
    let (_place, mut honest) = gate.enter(honest);
    let mut places: Vec<_> = (0..100).map(|_| gate.enter(greedy)).collect();
    assert!(honest.try_recv().unwrap_err() == tokio::sync::oneshot::error::TryRecvError::Empty);
    let is_cut = |(_, cut): &mut (gate::Place, tokio::sync::oneshot::Receiver<()>)| {
        cut.try_recv() == Err(tokio::sync::oneshot::error::TryRecvError::Closed)
    };
    let cut = places
        .iter_mut()
        .filter_map(|place| is_cut(place).then_some(()));
    assert_eq!(cut.count(), 100 - (MAX_WAITING - 1));
    assert!(!is_cut(places.last_mut().unwrap()));
}

#[tokio::test]
async fn a_device_has_a_few_connections() {
    let mut machine = Machine::new();
    let (phone, mut first, mut first_session) = machine.pair(VIEW).await;
    let mut others = Vec::new();
    for _ in 1..MAX_PER_DEVICE {
        others.push(machine.hello(&phone).await);
    }
    let call = json!({ "id": 1, "request": { "type": "alerts" } });
    first
        .socket
        .send(Frame::text(call.to_string()))
        .await
        .unwrap();
    assert!(first_session.calls.recv().await.is_some());
    others.push(machine.hello(&phone).await);
    assert!(first.is_closed().await);
    assert!(first_session.calls.recv().await.is_none());
    assert!(machine.remote.devices()[0].online);
}

#[tokio::test]
async fn slow_devices_are_dropped() {
    let short = Duration::from_millis(200);
    // Says nothing at all.
    let machine = Machine::with(
        Times {
            open: short,
            ..PATIENT
        },
        Directory::new(),
    );
    assert!(is_hung_up(&mut machine.dial().await).await);

    // Does not answer the challenge.
    let machine = Machine::with(
        Times {
            answer: short,
            ..PATIENT
        },
        Directory::new(),
    );
    assert!(machine.connect().await.is_closed().await);

    // Does not read.
    let mut machine = Machine::with(
        Times {
            send: short,
            ..PATIENT
        },
        Directory::new(),
    );
    let (phone, _line, session) = machine.pair(VIEW).await;
    let large = Message::Reply {
        id: 1,
        reply: Reply::Failed("x".repeat(1 << 20)),
    };
    while session.messages.send(large.clone()).await.is_ok() {}
    let Machine { remote, dir, .. } = machine;
    drop(remote);

    // Is gone without a word, and does not answer pings.
    let times = Times {
        ping: short / 4,
        silence: short,
        ..PATIENT
    };
    let mut machine = Machine::with(times, dir);
    let (_, mut line, mut session) = machine.hello(&phone).await;
    assert!(session.calls.recv().await.is_none());
    let ping = line.socket.next().await.unwrap().unwrap();
    assert!(matches!(ping, Frame::Ping(_)), "{ping:?}");
}

#[tokio::test]
async fn browsers_and_other_paths_are_refused() {
    let machine = Machine::new();
    for (path, has_origin, expected) in [
        ("/v1", true, 403),
        ("/", false, 404),
        ("/v2", false, 404),
        ("/v1/", false, 404),
    ] {
        match machine.request(path, has_origin).await {
            Err(Error::Http(response)) => {
                assert_eq!(response.status(), expected, "{path}");
                assert!(!format!("{response:?}").contains("secret"));
            }
            other => panic!("{path}: {:?}", other.err()),
        }
    }
    // Android before 10 has no TLS 1.3.
    let stream = machine.dial().await;
    let versions = [&rustls::version::TLS12];
    secure(stream, machine.fingerprint(), &versions).await;
}

#[tokio::test]
async fn the_devices_file_is_private_and_rarely_written() {
    let mut machine = Machine::new();
    let (phone, line, _) = machine.pair(VIEW).await;
    drop(line);
    let path = machine.dir.0.join(gate::FILE);
    let text = fs::read_to_string(&path).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file[0]["publicKey"], phone.public_key());
    #[cfg(unix)]
    for name in [gate::FILE, crate::identity::FILE] {
        use std::os::unix::fs::PermissionsExt;
        let path = machine.dir.0.join(name);
        let mode = fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{name}");
    }

    // Whoever connects often does not cause a write each time.
    fs::write(&path, format!("{text} ")).unwrap();
    for _ in 0..3 {
        machine.hello(&phone).await;
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), format!("{text} "));

    let Machine { remote, dir, .. } = machine;
    drop(remote);
    fs::write(&path, &text[..text.len() / 2]).unwrap();
    let error = Gate::open(&dir.0).err().unwrap();
    assert!(error.contains("is damaged"), "{error}");
}

#[tokio::test]
async fn a_device_that_cannot_be_saved_is_not_paired() {
    let machine = Machine::new();
    let phone = Phone::new();
    let code = machine.code(VIEW);
    // Makes the file impossible to write, on every system and for every user.
    let in_the_way = machine.dir.0.join("devices.new");
    fs::create_dir(&in_the_way).unwrap();
    assert_eq!(machine.connect().await.pair(&phone, &code).await, None);
    assert!(machine.remote.devices().is_empty());
    fs::remove_dir(&in_the_way).unwrap();
    let welcome = machine.connect().await.pair(&phone, &code).await.unwrap();
    assert_eq!(welcome["type"], "welcome");
}

#[tokio::test]
async fn the_link_fits_the_route() {
    let machine = Machine::new();
    let address = machine.remote.address().unwrap();
    assert!(address.starts_with("127.0.0.1:"), "{address}");
    let pairing = machine
        .remote
        .pair(Some(Route::Lan), None, None, VIEW)
        .unwrap();
    let code = pairing.link.split_once("&c=").unwrap().1;
    let code = code.split_once('&').unwrap().0;
    assert_eq!(decode(code).len(), 16);
    let fingerprint = encode(&machine.fingerprint());
    assert_eq!(
        pairing.link,
        format!(
            "pocketop://pair?v=1&h={address}&f={fingerprint}&c={code}&n=secret-host%20%26%20co"
        )
    );
    let minutes = (pairing.expires - pocketop_core::now()) as f64 / 60_000.0;
    assert!((4.0..=5.0).contains(&minutes), "{minutes}");
    let error = machine
        .remote
        .pair(Some(Route::Tailscale), None, None, VIEW);
    assert!(error.unwrap_err().contains("interface = \"auto\""));
    let networks = machine.remote.networks().unwrap();
    assert_eq!(networks.len(), 1);
    assert_eq!(networks[0].route, Route::Lan);
    assert_eq!(networks[0].address, "127.0.0.1");
}

/// Whose device it is, as a provider for the loopback interface says it.
static WHOSE: Mutex<Option<&str>> = Mutex::new(None);

#[tokio::test]
async fn devices_of_known_people_need_no_pairing() {
    let loopback = Provider {
        name: "tailscale",
        interface: || interface::find(&config().interface).ok(),
        person: |_| WHOSE.lock().unwrap().map(str::to_owned),
    };
    // It would say the same about any connection, but only counts on its own interface.
    let elsewhere = Provider {
        interface: || None,
        person: |_| Some("maya@example.com".into()),
        ..loopback
    };
    let person = |id: &str, may| pocketop_config::Person {
        is: vec![format!("tailscale:{id}")],
        may,
    };
    let people = People::from([
        ("guest".into(), person("guest@example.com", vec![])),
        (
            "maya".into(),
            person("maya@example.com", vec![pocketop_config::Right::Kill]),
        ),
    ]);
    let dir = Directory::new();
    let (sender, sessions) = mpsc::channel(16);
    let times = Times {
        recheck: Duration::from_millis(100),
        ..PATIENT
    };
    let providers = vec![elsewhere, loopback];
    let remote = Remote::open(
        &config(),
        people,
        providers,
        HOST_NAME,
        &dir.0,
        sender,
        times,
    );
    let mut machine = Machine {
        remote: remote.unwrap(),
        sessions,
        dir,
    };
    let laptop = Phone::new();
    for nobody in [None, Some("other@example.com")] {
        *WHOSE.lock().unwrap() = nobody;
        let answer = machine.connect().await.join(&laptop).await;
        assert_eq!(answer, denied("stranger"));
    }

    *WHOSE.lock().unwrap() = Some("maya@example.com");
    let mut line = machine.connect().await;
    let welcome = line.join(&laptop).await.unwrap();
    assert_eq!(welcome["type"], "welcome", "{welcome}");
    assert_eq!(welcome["permissions"]["kill"], true);
    assert_eq!(welcome["permissions"]["services"], false);
    let address = machine.remote.address().unwrap();
    assert_eq!(welcome["hosts"], json!([address]));
    let session = machine.sessions.recv().await.unwrap();
    let Access::Device { id, name, .. } = session.access else {
        panic!("{:?}", session.access);
    };
    assert_eq!(name, "Laptop (maya)");
    let device = &machine.remote.devices()[0];
    assert_eq!((&device.id, device.online), (&id, true));
    assert_eq!(device.person.as_deref(), Some("maya"));
    assert!(machine.remote.permissions(&id).unwrap().kill);
    let error = machine.remote.revoke(&id).unwrap_err();
    assert!(error.contains("[people.maya]"), "{error}");
    let error = machine.remote.set_permissions(&id, VIEW).unwrap_err();
    assert!(error.contains("[people.maya]"), "{error}");
    // Nothing of it stays, so nothing has to be taken back later.
    assert!(!machine.dir.0.join(gate::FILE).exists());

    // It is somebody else's now.
    *WHOSE.lock().unwrap() = Some("guest@example.com");
    assert!(line.is_closed().await);
    assert_eq!(machine.remote.permissions(&id), None);

    // With a code, it gets rights of its own, and keeps them whichever way it comes.
    let code = machine.code(VIEW);
    let paired = machine.connect().await.pair(&laptop, &code).await.unwrap();
    *WHOSE.lock().unwrap() = Some("maya@example.com");
    let joined = machine.connect().await.join(&laptop).await.unwrap();
    assert_eq!(joined["device"], paired["device"]);
    assert_eq!(joined["permissions"]["kill"], false);
    assert_eq!(machine.remote.devices().len(), 1);
}

#[test]
fn a_device_only_opens_the_networks_that_it_uses() {
    let dir = Directory::new();
    let known = |networks: Value| {
        json!([{
            "id": "0a", "name": "Phone", "publicKey": "", "permissions": {}, "route": "lan",
            "networks": networks, "paired": 0, "lastSeen": null
        }])
    };
    let open = |networks| {
        fs::write(dir.0.join(gate::FILE), known(networks).to_string()).unwrap();
        Gate::open(&dir.0).unwrap()
    };
    assert_eq!(
        open(json!(["wg0", "lan"])).networks_of("0a"),
        ["wg0", "lan"]
    );
    assert_eq!(open(json!([])).networks_of("0a"), ["lan"], "older versions");
    assert!(open(json!([])).networks_of("1b").is_empty());
}

#[tokio::test]
async fn follows_the_interface() {
    let machine = Machine::new();
    let shared = &machine.remote.shared;
    let address = machine.remote.address().unwrap();
    let wanted = |name: &str| shared.networks.lock().unwrap()[0].wanted = name.into();
    let look = || shared.networks.lock().unwrap()[0].look(0, &[]);

    wanted("gone0");
    look();
    let problems = machine.remote.problems();
    assert!(problems[0].contains("gone0"), "{problems:?}");
    TcpStream::connect(&address).await.unwrap_err();

    wanted(&config().interface);
    look();
    assert!(machine.remote.problems().is_empty());
    let address = machine.remote.address().unwrap();
    let link = machine.remote.pair(None, None, None, VIEW).unwrap().link;
    assert!(link.contains(&format!("h={address}&")), "{link}");

    // Nothing has changed, and a new listener would get another port.
    look();
    assert_eq!(machine.remote.address().unwrap(), address);
}

#[tokio::test]
async fn only_listens_where_a_device_needs_it() {
    let dir = Directory::new();
    let auto = pocketop_config::Remote {
        port: 0,
        ..pocketop_config::Remote::default()
    };
    let open = |dir: &Directory| {
        let (sender, sessions) = mpsc::channel(16);
        let (people, providers) = (Default::default(), Vec::new());
        let remote =
            Remote::open(&auto, people, providers, HOST_NAME, &dir.0, sender, PATIENT).unwrap();
        (remote, sessions)
    };
    let (remote, _sessions) = open(&dir);
    assert_eq!(remote.address(), None, "nobody is paired");
    assert!(remote.problems().is_empty());
    let Ok(networks) = remote.networks() else {
        return println!("not tried, because this machine is in no network");
    };
    let route = networks[0].route;
    let nowhere = remote.pair(None, Some(vec!["nowhere0".into()]), None, VIEW);
    assert!(nowhere.unwrap_err().contains("nowhere0"));
    let one = Some(vec![networks[0].name.clone()]);
    let link = remote.pair(None, one, None, VIEW).unwrap().link;
    assert_eq!(link.matches("&h=").count() + link.matches("?h=").count(), 1);

    // Until the code is used or too old.
    remote.pair(Some(route), None, None, VIEW).unwrap();
    let address = remote.address().unwrap();
    TcpStream::connect(&address).await.unwrap();
    remote.shared.follow();
    assert_eq!(remote.address(), Some(address));
    remote.shared.gate.expire_pairing();
    remote.shared.follow();
    assert_eq!(remote.address(), None);

    // A device keeps it open, also after a restart.
    let link = remote.pair(None, None, None, VIEW).unwrap().link;
    let code = link.split_once("&c=").unwrap().1.split_once('&').unwrap().0;
    let stream = {
        let addresses = remote.address().unwrap();
        let first = addresses.split(", ").next().unwrap();
        TcpStream::connect(first).await.unwrap()
    };
    let fingerprint = remote.shared.identity.fingerprint;
    let stream = secure(stream, fingerprint, rustls::ALL_VERSIONS).await;
    let (mut socket, _) = client_async("wss://agent/v1", stream).await.unwrap();
    let challenge = read(&mut socket).await.unwrap();
    let nonce = decode(challenge["nonce"].as_str().unwrap());
    let mut line = Line {
        socket,
        nonce: nonce.try_into().unwrap(),
        fingerprint,
    };
    let welcome = line.pair(&Phone::new(), code).await.unwrap();
    assert_eq!(welcome["type"], "welcome", "{welcome}");
    remote.shared.follow();
    assert!(remote.address().is_some());
    drop(remote);
    let (remote, _sessions) = open(&dir);
    assert!(remote.address().is_some());

    let id = remote.devices()[0].id.clone();
    remote.revoke(&id).unwrap();
    remote.shared.follow();
    assert_eq!(remote.address(), None);
}

/// The app checks itself against the same file. It was made with OpenSSL.
#[test]
fn agrees_with_the_documented_values() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../../../docs/protocol-vectors.json")).unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let bytes = |value: &Value| decode(value.as_str().unwrap());

    let fingerprint: [u8; 32] = bytes(&vectors["fingerprint"]).try_into().unwrap();
    let certificate = bytes(&vectors["certificate"]);
    assert_eq!(digest(&SHA256, &certificate).as_ref(), fingerprint);
    let nonce: [u8; 32] = bytes(&vectors["nonce"]).try_into().unwrap();
    for kind in ["pair", "hello"] {
        let signed = gate::signed_bytes(kind, &nonce, &fingerprint);
        assert_eq!(signed, bytes(&vectors[kind]["signedBytes"]));
        let signature = bytes(&vectors[kind]["signature"]);
        let key = bytes(&vectors["publicKey"]);
        assert!(gate::is_signed(&key, &signed, &signature));
    }

    let link = &vectors["link"];
    let hosts: Vec<_> = link["hosts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|host| text(host).parse().unwrap())
        .collect();
    let code = bytes(&link["code"]);
    assert_eq!(
        crate::link(&hosts, &fingerprint, &code, &text(&link["name"])),
        text(&link["text"])
    );
}
