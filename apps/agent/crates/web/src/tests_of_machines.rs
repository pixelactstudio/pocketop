//! Other machines, against the real `pocketop_remote::Remote` of the agent in the same process:
//! pairing, the live connection, and everything that must not work.

use std::fs;
use std::future::pending;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use data_encoding::BASE64URL_NOPAD;
use futures_util::{SinkExt, StreamExt};
use pocketop_core::protocol::{self, Permissions, Reply, Request};
use pocketop_ipc::Session;
use pocketop_remote::Remote;
use ring::digest::{SHA256, digest};
use ring::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional, duplex};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::client::danger::ServerCertVerifier;
use tokio_rustls::rustls::crypto::ring as provider;
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use tokio_rustls::rustls::server::{ClientHello, ResolvesServerCert};
use tokio_rustls::rustls::sign::CertifiedKey;
use tokio_rustls::rustls::{ServerConfig, SupportedProtocolVersion, version};
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message as Frame;

use crate::dial::{self, Answer, Budget, Pinned, Reason};
use crate::link;
use crate::machines::{FILE, hosts_after};
use crate::tests::*;
use crate::{MAX_PER_MACHINE, Server, Times};

const NONE: Permissions = Permissions {
    kill: false,
    services: false,
    alerts: false,
    logs: false,
    settings: false,
    invite: false,
};
const KILL: Permissions = Permissions { kill: true, ..NONE };
const ALL: Permissions = Permissions::ALL;

/// The agent of another machine, on the loopback interface, and what arrives there.
pub struct Far {
    pub remote: Remote,
    /// Every request that got through to it.
    calls: mpsc::UnboundedReceiver<Request>,
    /// One for each connection that has ended.
    ended: mpsc::UnboundedReceiver<()>,
    /// When it says that it started. Until this is set, it does not say.
    // Only the tests over SSH set it, and those need a Unix shell.
    #[cfg_attr(not(unix), expect(dead_code))]
    pub started: Arc<AtomicI64>,
    dir: Directory,
}

impl Far {
    pub async fn new() -> Self {
        Self::named("far away").await
    }

    async fn named(host_name: &str) -> Self {
        let dir = Directory::new();
        let (sender, mut sessions) = mpsc::channel::<Session>(16);
        let interfaces = if_addrs::get_if_addrs().unwrap();
        let loopback = interfaces.iter().find(|found| found.is_loopback()).unwrap();
        let config = pocketop_config::Remote {
            enabled: true,
            interface: loopback.name.clone(),
            port: 0,
        };
        let remote = Remote::start(&config, Default::default(), host_name, &dir.0, sender)
            .await
            .unwrap();
        let (seen, calls) = mpsc::unbounded_channel();
        let (end, ended) = mpsc::unbounded_channel();
        let started = Arc::new(AtomicI64::new(0));
        let says = started.clone();
        tokio::spawn(async move {
            while let Some(mut session) = sessions.recv().await {
                let (seen, end, says) = (seen.clone(), end.clone(), says.clone());
                tokio::spawn(async move {
                    while let Some(call) = session.calls.recv().await {
                        // Something large, which only fits after `welcome`.
                        let started = says.load(Ordering::Relaxed);
                        let reply = match call.request {
                            Request::Status if started > 0 => status(started),
                            Request::TelemetryReport => Reply::TelemetryReport("a".repeat(1 << 20)),
                            _ => Reply::Done,
                        };
                        let _ = seen.send(call.request);
                        let reply = protocol::Message::Reply { id: call.id, reply };
                        if session.messages.send(reply).await.is_err() {
                            break;
                        }
                    }
                    let _ = end.send(());
                });
            }
        });
        Self {
            remote,
            calls,
            ended,
            started,
            dir,
        }
    }

    /// A pairing link, as `pocketop pair` shows it.
    pub fn link(&self, permissions: Permissions) -> String {
        self.remote
            .pair(None, None, None, permissions)
            .unwrap()
            .link
    }

    /// Waits for connections to end.
    async fn has_ended(&mut self, count: usize) {
        for _ in 0..count {
            timeout(LONG, self.ended.recv()).await.unwrap().unwrap();
        }
    }
}

fn status(started: i64) -> Reply {
    let status = json!({
        "version": "1.0.0", "hostName": "far away", "system": "Linux", "started": started,
        "cpu": 0.0, "memory": 0, "databaseBytes": 0, "clients": 1, "problems": [],
    });
    Reply::Status(serde_json::from_value(status).unwrap())
}

/// The part of a link from `name=` on.
fn part<'a>(link: &'a str, name: &str) -> &'a str {
    let (_, rest) = link.split_once(&format!("&{name}=")).unwrap();
    rest.split('&').next().unwrap()
}

impl Machine {
    /// As the page sends it.
    pub async fn as_user(&self, method: &str, path: &str, token: &str, body: &str) -> (u16, Value) {
        let origin = self.origin();
        let bearer = format!("Bearer {token}");
        let headers = [("Origin", origin.as_str()), ("Authorization", &bearer)];
        let answer = self.request(method, path, &headers, body).await;
        let body = serde_json::from_str(&answer.body).unwrap_or_default();
        (answer.status, body)
    }

    pub async fn add(&self, token: &str, link: &str) -> (u16, Value) {
        let body = json!({ "link": link }).to_string();
        self.as_user("POST", "/api/machines", token, &body).await
    }

    /// Pairs and gives the ID.
    pub async fn pair(&self, token: &str, far: &Far, permissions: Permissions) -> String {
        let (status, body) = self.add(token, &far.link(permissions)).await;
        assert_eq!(status, 200, "{body}");
        body["id"].as_str().unwrap().to_owned()
    }

    pub async fn machines(&self, token: &str) -> Vec<Value> {
        let (_, body) = self.as_user("GET", "/api/machines", token, "").await;
        body["machines"].as_array().unwrap().clone()
    }

    pub fn file(&self) -> Value {
        let text = fs::read(self.dir.0.join(FILE)).unwrap_or(br#"{"machines":[]}"#.to_vec());
        serde_json::from_slice(&text).unwrap()
    }

    /// Changes what is saved of the only machine.
    pub fn change_file(&self, field: &str, value: Value) {
        let mut file = self.file();
        file["machines"][0][field] = value;
        fs::write(self.dir.0.join(FILE), file.to_string()).unwrap();
    }

    pub async fn live_to(&self, token: &str, id: &str) -> Socket {
        let (socket, welcome) = self.welcome(token, id).await;
        assert_eq!(welcome["type"], "welcome", "{welcome}");
        socket
    }
}

#[tokio::test]
async fn pairs_with_a_real_machine_and_passes_messages() {
    let mut far = Far::new().await;
    let machine = Machine::new().await;
    let token = machine.login().await;
    let link = far.link(ALL);
    let (status, added) = machine.add(&token, &link).await;
    assert_eq!(status, 200, "{added}");
    let id = added["id"].as_str().unwrap().to_owned();
    let host = far.remote.address().unwrap();
    assert!(id.len() == 16 && id.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    assert_eq!(
        added,
        json!({ "id": id, "name": "far away", "hosts": [host] })
    );
    // The page never gets the key.
    assert_eq!(machine.machines(&token).await[1], added);
    let devices = far.remote.devices();
    // The computers of CI can have a long name.
    let host_name: String = pocketop_core::host_name().chars().take(55).collect();
    let name = format!("{host_name}, browser");
    assert_eq!((devices.len(), &devices[0].name), (1, &name));
    let saved = machine.file()["machines"][0].clone();
    assert_eq!(saved["last"], host.as_str());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(machine.dir.0.join(FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    let (mut socket, welcome) = machine.welcome(&token, &id).await;
    assert_eq!(
        welcome,
        json!({
            "type": "welcome",
            "device": devices[0].id,
            "permissions": ALL,
            "hostName": "far away",
            "level": pocketop_core::protocol::LEVEL,
            "via": host
        })
    );
    say(&mut socket, r#"{"id":7,"request":{"type":"status"}}"#).await;
    let reply = r#"{"type":"reply","id":7,"reply":{"type":"done"}}"#;
    assert_eq!(read_text(&mut socket).await.unwrap(), reply);
    assert_eq!(far.calls.recv().await, Some(Request::Status));
    say(
        &mut socket,
        r#"{"id":8,"request":{"type":"telemetryReport"}}"#,
    )
    .await;
    assert!(read_text(&mut socket).await.unwrap().len() > 1 << 20);
    // The page leaves, and the machine notices.
    drop(socket);
    far.has_ended(2).await;

    // Paired again, it keeps its entry, its name and its key.
    let path = format!("/api/machines/{id}");
    let name = r#"{"name":"  atlas\u001b[2J "}"#;
    assert_eq!(machine.as_user("PATCH", &path, &token, name).await.0, 204);
    let (status, again) = machine.add(&token, &far.link(NONE)).await;
    assert_eq!(status, 200, "{again}");
    assert_eq!(
        again,
        json!({ "id": id, "name": "atlas[2J", "hosts": [host] })
    );
    assert_eq!(machine.file()["machines"][0]["key"], saved["key"]);
    assert_eq!(far.remote.devices().len(), 1);
    assert_eq!(machine.machines(&token).await.len(), 2);

    // The machine stops while the page looks.
    let mut socket = machine.live_to(&token, &id).await;
    drop(far.remote);
    assert_eq!(read(&mut socket).await, None);
    let (_, welcome) = machine.welcome(&token, &id).await;
    assert_eq!(Some(welcome), denied("offline"));
}

#[tokio::test]
async fn the_permissions_are_those_that_the_machine_gave() {
    let far = Far::new().await;
    let machine = Machine::new().await;
    let token = machine.login().await;
    for of_machine in [ALL, KILL, NONE] {
        let id = machine.pair(&token, &far, of_machine).await;
        let (_, welcome) = machine.welcome(&token, &id).await;
        assert_eq!(welcome["permissions"], json!(of_machine));
    }
}

#[tokio::test]
async fn a_refused_call_never_reaches_the_machine() {
    let mut far = Far::new().await;
    let machine = Machine::new().await;
    let token = machine.login().await;
    let id = machine.pair(&token, &far, NONE).await;
    far.has_ended(1).await;
    // The login may, but the machine did not let this computer.
    let mut socket = machine.live_to(&token, &id).await;
    let rule = r#""name":"a","when":"cpu.used_percent > 1","severity":"warning","except":[]"#;
    let values = |quiet: &str| {
        format!(
            r#"{{"history":true,"temperatures":true,"gpus":true,"processes":true,"traffic":true,"services":true,"ports":true,"containers":true,"everySystem":"1s","everyProcesses":"1s","keepRaw":"1d","keepMinute":"1d","keepQuarterHour":"1d","keepEvents":"1d","keepAlerts":"1d","maxSize":"1GB","quietHours":{quiet}}}"#
        )
    };
    let receiver =
        r#"{"type":"setReceiver","name":"a","replace":true,"receiver":{"type":"slack","url":"a"}}"#;
    for request in [
        r#"{"type":"kill","pid":2,"started":1}"#.to_owned(),
        r#"{"type":"restartService","name":"a"}"#.to_owned(),
        format!(r#"{{"type":"setRule","rule":{{{rule}}}}}"#),
        r#"{"type":"removeRule","name":"a"}"#.to_owned(),
        r#"{"type":"switchRule","name":"a","on":false}"#.to_owned(),
        receiver.to_owned(),
        r#"{"type":"removeReceiver","name":"a"}"#.to_owned(),
        r#"{"type":"testReceiver","name":"a"}"#.to_owned(),
        r#"{"type":"setTelemetry","usage":true}"#.to_owned(),
        r#"{"type":"setTelemetry","usage":false,"crashes":false}"#.to_owned(),
        r#"{"type":"setTelemetry"}"#.to_owned(),
        format!(
            r#"{{"type":"setRecording","from":{},"values":{}}}"#,
            values("null"),
            values(r#""22:00-07:00""#)
        ),
        r#"{"type":"devices"}"#.to_owned(),
    ] {
        say(&mut socket, &format!(r#"{{"id":1,"request":{request}}}"#)).await;
        let reply = read(&mut socket).await.unwrap();
        assert_eq!(reply["reply"]["type"], "denied", "{request}");
    }
    say(&mut socket, r#"{"id":2,"request":{"type":"status"}}"#).await;
    assert_eq!(read(&mut socket).await.unwrap()["id"], 2);
    assert_eq!(far.calls.recv().await, Some(Request::Status));

    // What the machine allows gets there.
    assert_eq!(machine.pair(&token, &far, KILL).await, id);
    let mut socket = machine.live_to(&token, &id).await;
    let kill = r#"{"id":3,"request":{"type":"kill","pid":2,"started":1}}"#;
    say(&mut socket, kill).await;
    assert_eq!(read(&mut socket).await.unwrap()["id"], 3);
    let kill = Request::Kill { pid: 2, started: 1 };
    assert_eq!(far.calls.recv().await, Some(kill));
}

#[tokio::test]
async fn a_wrong_link_code_or_certificate_does_not_pair() {
    let far = Far::new().await;
    let machine = Machine::new().await;
    let token = machine.login().await;
    let link = far.link(NONE);
    let (code, fingerprint) = (part(&link, "c"), part(&link, "f"));
    for (link, status, error) in [
        (link.replace(code, &"A".repeat(22)), 502, "code"),
        (
            link.replace(fingerprint, &"A".repeat(43)),
            502,
            "certificate",
        ),
        (link.replace("v=1", "v=2"), 502, "version"),
        (link.replace(&format!("&c={code}"), ""), 400, "link"),
        ("https://example.com/pair?v=1".to_owned(), 400, "link"),
        (String::new(), 400, "link"),
    ] {
        let answer = machine.add(&token, &link).await;
        assert_eq!(answer, (status, json!({ "error": error })), "{link}");
    }
    assert!(far.remote.devices().is_empty());
    assert_eq!(machine.machines(&token).await.len(), 1);
    // None of this used up the code. It works once.
    assert_eq!(machine.add(&token, &link).await.0, 200);
    let used = (502, json!({ "error": "code" }));
    assert_eq!(machine.add(&token, &link).await, used);

    let long = json!({ "link": "a".repeat(9000) }).to_string();
    let answer = machine
        .as_user("POST", "/api/machines", &token, &long)
        .await;
    assert_eq!(answer, (413, json!({ "error": "size" })));
    let answer = machine.as_user("POST", "/api/machines", &token, "{}").await;
    assert_eq!(answer, (400, json!({ "error": "request" })));
}

#[tokio::test]
async fn a_revoked_browser_and_another_certificate_are_said() {
    let far = Far::new().await;
    let machine = Machine::new().await;
    let token = machine.login().await;
    let id = machine.pair(&token, &far, NONE).await;
    let fingerprint = machine.file()["machines"][0]["fingerprint"].clone();

    machine.change_file("fingerprint", json!("A".repeat(43)));
    let (_, answer) = machine.welcome(&token, &id).await;
    assert_eq!(Some(answer), denied("certificate"));
    machine.change_file("fingerprint", fingerprint);
    machine.live_to(&token, &id).await;

    let device = far.remote.devices()[0].id.clone();
    let mut socket = machine.live_to(&token, &id).await;
    far.remote.revoke(&device).unwrap();
    assert_eq!(read(&mut socket).await, None);
    let (_, answer) = machine.welcome(&token, &id).await;
    assert_eq!(Some(answer), denied("revoked"));

    let (_, answer) = machine.welcome(&token, "0000000000000000").await;
    assert_eq!(Some(answer), denied("unknown"));
}

#[derive(Debug)]
struct Stolen(Arc<CertifiedKey>);

impl ResolvesServerCert for Stolen {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

/// Whoever connected to a machine once has its certificate. Only the key must get them in.
#[tokio::test]
async fn a_certificate_without_its_key_is_refused() {
    let (copied, other) = (Far::new().await, Far::new().await);
    let pem = |far: &Far| fs::read(far.dir.0.join("identity.pem")).unwrap();
    let certificate = CertificateDer::from_pem_slice(&pem(&copied)).unwrap();
    let fingerprint: [u8; 32] = BASE64URL_NOPAD
        .decode(part(&copied.link(NONE), "f").as_bytes())
        .unwrap()
        .try_into()
        .unwrap();
    for protocol in [&version::TLS12, &version::TLS13] {
        for (keys, refused) in [(&other, true), (&copied, false)] {
            let versions: &[&SupportedProtocolVersion] = &[protocol];
            #[expect(deprecated, reason = "see identity.rs of pocketop-remote")]
            let provider = Arc::new(provider::default_provider());
            let key = PrivateKeyDer::from_pem_slice(&pem(keys)).unwrap();
            let key = provider.key_provider.load_private_key(key).unwrap();
            let certified = Arc::new(CertifiedKey::new(vec![certificate.clone()], key));
            let config = ServerConfig::builder_with_provider(provider)
                .with_protocol_versions(versions)
                .unwrap()
                .with_no_client_auth()
                .with_cert_resolver(Arc::new(Stolen(certified)));
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let host = listener.local_addr().unwrap().to_string();
            tokio::spawn(async move {
                let acceptor = TlsAcceptor::from(Arc::new(config));
                while let Ok((stream, _)) = listener.accept().await {
                    if let Ok(mut stream) = acceptor.accept(stream).await {
                        let _ = stream.read(&mut [0; 1024]).await;
                        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\n\r\n").await;
                    }
                }
            });
            let key = dial::new_key().unwrap();
            let answer = Answer::Hello { device: "a" };
            // Without a certificate to expect, whoever shows one still has to have its key.
            let unknown = dial::look(host.clone()).await;
            let result = dial::connect(&[host], fingerprint, &key, answer, LONG).await;
            let expected = if refused {
                Reason::Certificate
            } else {
                Reason::Version
            };
            assert_eq!(result.err(), Some(expected), "{protocol:?}");
            assert_eq!(unknown.err(), Some(expected), "{protocol:?}");
        }
    }
}

/// Takes connections and says nothing.
async fn silent() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            held.push(stream);
        }
    });
    address
}

#[tokio::test]
async fn the_next_address_is_used_when_one_is_dead() {
    let far = Far::new().await;
    let machine = Machine::new().await;
    let token = machine.login().await;
    let link = far.link(NONE);
    let real = far.remote.address().unwrap();
    let silent = silent().await;
    // One that refuses, one that says nothing, and then the right one.
    let dead = format!("h=127.0.0.1:1&h={silent}&h=");
    let start = Instant::now();
    let (status, added) = machine.add(&token, &link.replacen("h=", &dead, 1)).await;
    assert_eq!(status, 200, "{added}");
    assert!(start.elapsed() < Duration::from_secs(8));
    // Once in, the machine says where it is, so the dead ones are forgotten.
    assert_eq!(added["hosts"], json!([real]));
    assert_eq!(machine.file()["machines"][0]["last"], real.as_str());

    // The one that worked is tried first from then on, so nothing waits.
    let start = Instant::now();
    machine.live_to(&token, added["id"].as_str().unwrap()).await;
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn a_machine_that_does_not_answer_is_offline_in_time() {
    // The real time, with more addresses than it could try one after the other.
    let times = Times {
        dial: crate::TIMES.dial,
        ..PATIENT
    };
    let machine = Machine::with(times, ECHO).await;
    let token = machine.login().await;
    let mut hosts = vec!["h=127.0.0.1:1".to_owned()];
    for _ in 0..7 {
        hosts.push(format!("h={}", silent().await));
    }
    let link = format!(
        "pocketop://pair?v=1&{}&f={}&c={}&n=gone",
        hosts.join("&"),
        "A".repeat(43),
        "A".repeat(22)
    );
    let start = Instant::now();
    let answer = machine.add(&token, &link).await;
    assert_eq!(answer, (502, json!({ "error": "offline" })));
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
async fn at_most_four_connections_to_one_machine() {
    let (mut far, other) = (Far::new().await, Far::new().await);
    let machine = Machine::new().await;
    let token = machine.login().await;
    let id = machine.pair(&token, &far, NONE).await;
    far.has_ended(1).await;
    let mut live = Vec::new();
    for _ in 0..MAX_PER_MACHINE {
        live.push(machine.live_to(&token, &id).await);
    }
    let (_, answer) = machine.welcome(&token, &id).await;
    assert_eq!(Some(answer), denied("limit"));
    // Another machine has places of its own.
    let second = machine.pair(&token, &other, NONE).await;
    machine.live_to(&token, &second).await;

    drop(live.pop());
    far.has_ended(1).await;
    // The place is free a moment later.
    sleep(SHORT).await;
    machine.live_to(&token, &id).await;
}

#[tokio::test]
async fn removal_and_logout_end_the_connections() {
    let mut far = Far::new().await;
    let machine = Machine::new().await;
    let (token, other) = (machine.login().await, machine.login().await);
    let id = machine.pair(&token, &far, NONE).await;
    far.has_ended(1).await;

    let mut leaving = machine.live_to(&other, &id).await;
    let mut socket = machine.live_to(&token, &id).await;
    assert_eq!(machine.post("/api/logout", &other, "").await.status, 204);
    assert_eq!(read(&mut leaving).await, None);
    far.has_ended(1).await;

    let path = format!("/api/machines/{id}");
    assert_eq!(machine.as_user("DELETE", &path, &token, "").await.0, 204);
    assert_eq!(read(&mut socket).await, None);
    far.has_ended(1).await;
    assert_eq!(machine.machines(&token).await.len(), 1);
    assert_eq!(machine.file(), json!({ "machines": [] }));
    assert_eq!(machine.as_user("DELETE", &path, &token, "").await.0, 404);
    let name = r#"{"name":"a"}"#;
    assert_eq!(machine.as_user("PATCH", &path, &token, name).await.0, 404);
    let (_, answer) = machine.welcome(&token, &id).await;
    assert_eq!(Some(answer), denied("unknown"));
}

/// Passes bytes on to `host`, until it is told to hold them back, as a network does that is gone.
async fn proxy(host: String) -> (String, watch::Sender<bool>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (hold, held) = watch::channel(false);
    tokio::spawn(async move {
        while let Ok((mut near, _)) = listener.accept().await {
            let mut far = TcpStream::connect(&host).await.unwrap();
            let mut held = held.clone();
            tokio::spawn(async move {
                let is_held = async {
                    let _ = held.wait_for(|held| *held).await;
                };
                tokio::select! {
                    _ = copy_bidirectional(&mut near, &mut far) => {}
                    () = is_held => pending().await,
                }
            });
        }
    });
    (address, hold)
}

#[tokio::test]
async fn a_machine_that_goes_silent_is_dropped() {
    let times = Times {
        ping: SHORT / 4,
        silence: SHORT * 2,
        ..PATIENT
    };
    let far = Far::new().await;
    let machine = Machine::with(times, ECHO).await;
    let token = machine.login().await;
    let link = far.link(NONE);
    let real = far.remote.address().unwrap();
    let (address, hold) = proxy(real.clone()).await;
    let (status, added) = machine.add(&token, &link.replace(&real, &address)).await;
    assert_eq!(status, 200, "{added}");

    let mut socket = machine.live_to(&token, added["id"].as_str().unwrap()).await;
    // Pings on both sides keep a quiet connection alive. Reading answers those of the server.
    let quiet = timeout(SHORT * 4, read_text(&mut socket)).await;
    assert!(quiet.is_err(), "{quiet:?}");
    hold.send(true).unwrap();
    assert_eq!(read(&mut socket).await, None);
}

#[tokio::test]
async fn a_connection_that_is_still_dialing_ends_at_once() {
    let far = Far::new().await;
    let machine = Machine::new().await;
    let token = machine.login().await;
    let id = machine.pair(&token, &far, NONE).await;
    machine.change_file("hosts", json!([silent().await]));
    machine.change_file("last", json!(null));
    let dialing = async || {
        let mut socket = machine.socket(&id).await;
        say(&mut socket, &hello(&token)).await;
        socket
    };
    // Those that leave give their places back.
    for _ in 0..MAX_PER_MACHINE {
        drop(dialing().await);
    }
    sleep(SHORT).await;
    let mut socket = dialing().await;
    let answer = timeout(SHORT, read(&mut socket)).await;
    assert!(answer.is_err(), "{answer:?}");

    let path = format!("/api/machines/{id}");
    assert_eq!(machine.as_user("DELETE", &path, &token, "").await.0, 204);
    assert_eq!(read(&mut socket).await, None);
}

#[tokio::test]
async fn every_login_changes_which_machines_there_are() {
    let far = Far::new().await;
    let machine = Machine::new().await;
    let token = machine.login().await;
    // One from before this server started is as good.
    let store = &machine.server.store;
    let code = store.add_code(LONG).unwrap();
    let old = store.login(&code, LONG, false).unwrap().unwrap();
    let id = machine.pair(&token, &far, NONE).await;
    let path = format!("/api/machines/{id}");
    let link = json!({ "link": far.link(NONE) }).to_string();
    let name = r#"{"name":"a"}"#;
    for (method, path, body) in [
        ("POST", "/api/machines", link.as_str()),
        ("PATCH", &path, name),
        ("DELETE", &path, ""),
    ] {
        let answer = machine.as_user(method, path, "no", body).await;
        assert_eq!(answer, (401, json!({ "error": "login" })), "{method}");
        let bearer = format!("Bearer {token}");
        let headers = [("Authorization", bearer.as_str())];
        let answer = machine.request(method, path, &headers, body).await;
        assert_eq!(answer.status, 403, "{method} without an origin");
    }
    let empty = r#"{"name":" \u200b "}"#;
    let answer = machine.as_user("PATCH", &path, &old, empty).await;
    assert_eq!(answer, (400, json!({ "error": "name" })));
    assert_eq!(machine.machines(&old).await[1]["name"], "far away");
    assert_eq!(machine.add(&old, &far.link(NONE)).await.0, 200);
    assert_eq!(machine.as_user("PATCH", &path, &old, name).await.0, 204);
    assert_eq!(machine.as_user("DELETE", &path, &old, "").await.0, 204);
}

#[cfg(unix)]
#[tokio::test]
async fn this_computer_is_not_added_twice() {
    let host_name = pocketop_core::host_name();
    let far = Far::named(&host_name).await;
    let link = far.link(NONE);
    // What `pocketop api` says of the agent of this computer.
    let status = json!({
        "type": "reply",
        "id": 1,
        "reply": { "type": "status", "value": {
            "version": "1", "hostName": host_name, "system": "s", "kernel": null, "started": 0,
            "cpu": 0.0, "memory": 0, "databaseBytes": 0, "oldest": null, "clients": 0,
            "address": far.remote.address().unwrap(), "addresses": [], "problems": [],
            "utcOffset": null, "update": null
        }}
    });
    let script = format!("read -r line\necho '{status}'\nread -r line");
    let machine = Machine::with(PATIENT, &script).await;
    let token = machine.login().await;
    let (code, answer) = machine.add(&token, &link).await;
    let this = json!({ "id": "this", "name": host_name });
    assert_eq!(
        (code, answer),
        (409, json!({ "error": "known", "machine": this }))
    );
    assert!(far.remote.devices().is_empty());

    // Left out of the list, its own link brings it back.
    let path = "/api/machines/this";
    assert_eq!(machine.as_user("DELETE", path, &token, "").await.0, 204);
    assert!(machine.machines(&token).await.is_empty());
    assert_eq!(machine.add(&token, &link).await, (200, this.clone()));
    assert_eq!(machine.machines(&token).await, [this]);
    assert!(far.remote.devices().is_empty());

    // Another machine that only has the same name.
    let twin = Far::named(&host_name).await;
    assert_eq!(machine.add(&token, &twin.link(NONE)).await.0, 200);
}

#[tokio::test]
async fn a_machine_cannot_send_much_before_welcome() {
    let (mut near, far) = duplex(64);
    tokio::spawn(async move { near.write_all(&[0; 100]).await });
    let mut stream = Budget::new(far, 40);
    let mut read = Vec::new();
    let error = stream.read_to_end(&mut read).await.unwrap_err();
    assert!(error.to_string().contains("before welcome"), "{error}");
    assert!(read.len() >= 40 && read.len() <= 40 + 64, "{}", read.len());
}

#[test]
fn agrees_with_the_documented_values() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../../../docs/protocol-vectors.json")).unwrap();
    let bytes = |value: &Value| {
        BASE64URL_NOPAD
            .decode(value.as_str().unwrap().as_bytes())
            .unwrap()
    };
    let fingerprint: [u8; 32] = bytes(&vectors["fingerprint"]).try_into().unwrap();
    let nonce: [u8; 32] = bytes(&vectors["nonce"]).try_into().unwrap();
    // What is signed, and the certificate that is taken: the one with this fingerprint.
    for kind in ["pair", "hello"] {
        let signed = pocketop_remote::signed_bytes(kind, &nonce, &fingerprint);
        assert_eq!(signed, bytes(&vectors[kind]["signedBytes"]));
    }
    let certificate = CertificateDer::from(bytes(&vectors["certificate"]));
    let name = ServerName::try_from("pocketop").unwrap();
    for (pinned, takes) in [(fingerprint, true), ([0; 32], false)] {
        let pin = Pinned::new(Some(pinned));
        let result = pin.verify_server_cert(&certificate, &[], &name, &[], UnixTime::now());
        assert_eq!(result.is_ok(), takes);
        assert_eq!(
            pin.refused.load(std::sync::atomic::Ordering::Relaxed),
            !takes
        );
    }

    let expected = &vectors["link"];
    let found = link::parse(expected["text"].as_str().unwrap())
        .ok()
        .unwrap();
    assert_eq!(json!(found.hosts), expected["hosts"]);
    assert_eq!(found.fingerprint, fingerprint);
    assert_eq!(found.code, expected["code"].as_str().unwrap());
    assert_eq!(found.name, expected["name"].as_str().unwrap());
}

#[tokio::test]
async fn this_computer_can_be_left_out() {
    let machine = Machine::new().await;
    let token = machine.login().await;
    let host_name = pocketop_core::host_name();
    let this = json!({ "id": "this", "name": host_name });
    let list = async || machine.as_user("GET", "/api/machines", &token, "").await.1;
    let found = async || machine.as_user("GET", "/api/found", &token, "").await.1;
    assert_eq!(
        found().await,
        json!({ "this": false, "tailscale": [], "ssh": [] })
    );

    let path = "/api/machines/this";
    for _ in 0..2 {
        assert_eq!(machine.as_user("DELETE", path, &token, "").await.0, 204);
    }
    let left = list().await;
    assert_eq!(
        (&left["computer"], &left["machines"]),
        (&json!(host_name), &json!([]))
    );
    assert_eq!(found().await["this"], true);
    // It can still be looked at.
    machine.live_to(&token, "this").await;

    let bring = async |body: &str| machine.as_user("POST", "/api/machines", &token, body).await;
    assert_eq!(bring(r#"{"this":true}"#).await, (200, this.clone()));
    assert_eq!(bring(r#"{"this":true}"#).await, (200, this.clone()));
    assert_eq!(list().await["machines"], json!([this]));
    for wrong in [
        r#"{"this":false}"#,
        "{}",
        r#"{"this":true,"ssh":"a"}"#,
        r#"{"command":"a"}"#,
    ] {
        assert_eq!(
            bring(wrong).await,
            (400, json!({ "error": "request" })),
            "{wrong}"
        );
    }
}

/// Lets `machine` find `far` in Tailscale, under this name.
fn in_tailnet(far: &Far, name: &'static str) -> impl FnOnce(&mut Server, &Path) {
    let address: SocketAddr = far.remote.address().unwrap().parse().unwrap();
    move |server, _| {
        server.agent_port = address.port();
        server.tailnet = Arc::new(move || {
            vec![pocketop_remote::Found {
                name: name.to_owned(),
                address: address.ip(),
            }]
        });
    }
}

#[tokio::test]
async fn only_what_tailscale_names_is_joined() {
    let far = Far::new().await;
    let machine = Machine::set_up(PATIENT, ECHO, in_tailnet(&far, "faraway")).await;
    let token = machine.login().await;
    let host = far.remote.address().unwrap();
    let add = async |host: &str| {
        let body = json!({ "tailscale": host }).to_string();
        machine
            .as_user("POST", "/api/machines", &token, &body)
            .await
    };
    let (_, found) = machine.as_user("GET", "/api/found", &token, "").await;
    assert_eq!(
        found["tailscale"],
        json!([{ "name": "faraway", "host": host }])
    );

    // The real agent, which trusts nobody without pairing.
    assert_eq!(add(&host).await, (502, json!({ "error": "stranger" })));
    assert!(far.remote.devices().is_empty());
    // Also when something listens there.
    let other = silent().await;
    for host in [other.as_str(), "127.0.0.1:22", "nonsense", ""] {
        assert_eq!(
            add(host).await,
            (502, json!({ "error": "offline" })),
            "{host}"
        );
    }

    // Once paired, the same key gets in by `join`, and it stays the same entry.
    let id = machine.pair(&token, &far, KILL).await;
    let saved = machine.file();
    let (status, joined) = add(&host).await;
    assert_eq!((status, &joined["id"]), (200, &json!(id)), "{joined}");
    assert_eq!(machine.file(), saved);
    assert_eq!(saved["machines"][0]["joined"], false);
    assert_eq!(far.remote.devices().len(), 1);
    let (_, found) = machine.as_user("GET", "/api/found", &token, "").await;
    assert_eq!(found["tailscale"], json!([]), "it is there already");
}

/// An agent with the certificate of `like`, which lets a computer in with `join` alone, as after
/// `pocketop devices trust`. With `refusal`, it says no to that. It says what it got.
async fn trusting(
    like: &Far,
    refusal: Option<&'static str>,
) -> (SocketAddr, mpsc::UnboundedReceiver<Value>) {
    let pem = fs::read(like.dir.0.join("identity.pem")).unwrap();
    let certificate = CertificateDer::from_pem_slice(&pem).unwrap();
    let fingerprint: [u8; 32] = digest(&SHA256, &certificate).as_ref().try_into().unwrap();
    let key = PrivateKeyDer::from_pem_slice(&pem).unwrap();
    #[expect(deprecated, reason = "see identity.rs of pocketop-remote")]
    let provider = Arc::new(provider::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (got, messages) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let Ok(stream) = acceptor.accept(stream).await else {
                continue;
            };
            let Ok(mut socket) = accept_async(stream).await else {
                continue;
            };
            let nonce = [7; 32];
            let challenge = json!({
                "type": "challenge", "version": protocol::VERSION,
                "nonce": BASE64URL_NOPAD.encode(&nonce),
            });
            let _ = socket.send(Frame::text(challenge.to_string())).await;
            let Some(Ok(Frame::Text(text))) = socket.next().await else {
                continue;
            };
            let message: Value = serde_json::from_str(&text).unwrap();
            let denied = |reason: &str| json!({ "type": "denied", "reason": reason });
            let answer = if let Some(refusal) = refusal {
                denied(refusal)
            } else if message["type"] != "join" {
                denied("unknown")
            } else {
                let part = |name: &str| {
                    let text = message[name].as_str().unwrap();
                    BASE64URL_NOPAD.decode(text.as_bytes()).unwrap()
                };
                let signed = pocketop_remote::signed_bytes("join", &nonce, &fingerprint);
                UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, part("publicKey"))
                    .verify(&signed, &part("signature"))
                    .expect("the signature covers this certificate");
                json!({
                    "type": "welcome", "device": "visitor1", "permissions": ALL,
                    "hostName": "trusting", "level": 9,
                    "hosts": ["100.64.0.9:7677", "bad host:1", "a/b:2", address.to_string()],
                })
            };
            let _ = got.send(message);
            let _ = socket.send(Frame::text(answer.to_string())).await;
            tokio::spawn(async move { while socket.next().await.is_some() {} });
        }
    });
    (address, messages)
}

#[tokio::test]
async fn a_machine_that_trusts_this_computer_is_joined_each_time() {
    let like = Far::new().await;
    let (address, mut got) = trusting(&like, None).await;
    let machine = Machine::set_up(PATIENT, ECHO, move |server, _| {
        server.agent_port = address.port();
        server.tailnet = Arc::new(move || {
            vec![pocketop_remote::Found {
                name: "found".into(),
                address: address.ip(),
            }]
        });
    })
    .await;
    let token = machine.login().await;
    let body = json!({ "tailscale": address.to_string() }).to_string();
    let (status, added) = machine
        .as_user("POST", "/api/machines", &token, &body)
        .await;
    assert_eq!(status, 200, "{added}");
    let id = added["id"].as_str().unwrap();
    // What is no address is not kept.
    let hosts = json!([address.to_string(), "100.64.0.9:7677"]);
    assert_eq!(
        added,
        json!({ "id": id, "joined": true, "name": "trusting", "hosts": hosts })
    );
    let saved = machine.file()["machines"][0].clone();
    assert_eq!(
        (&saved["joined"], &saved["device"]),
        (&json!(true), &json!("visitor1"))
    );
    let first = got.recv().await.unwrap();
    let name = first["name"].as_str().unwrap();
    assert!(name.ends_with(", browser"), "{name}");

    let (_, welcome) = machine.welcome(&token, id).await;
    assert_eq!(welcome["type"], "welcome", "{welcome}");
    let again = got.recv().await.unwrap();
    assert_eq!(again["type"], "join");
    assert_eq!(again["publicKey"], first["publicKey"]);
    let answer = machine
        .as_user("POST", "/api/machines", &token, &body)
        .await;
    assert_eq!(answer.1["id"], id);
    assert_eq!(machine.machines(&token).await.len(), 2);
}

#[tokio::test]
async fn an_agent_that_does_not_let_this_computer_in_needs_pairing() {
    let like = Far::new().await;
    // An older one does not know `join`.
    for refusal in ["stranger", "version"] {
        let (address, _got) = trusting(&like, Some(refusal)).await;
        let machine = Machine::set_up(PATIENT, ECHO, move |server, _| {
            server.agent_port = address.port();
            server.tailnet = Arc::new(move || {
                vec![pocketop_remote::Found {
                    name: "found".into(),
                    address: address.ip(),
                }]
            });
        })
        .await;
        let token = machine.login().await;
        let body = json!({ "tailscale": address.to_string() }).to_string();
        let answer = machine
            .as_user("POST", "/api/machines", &token, &body)
            .await;
        assert_eq!(answer, (502, json!({ "error": "stranger" })), "{refusal}");
        assert_eq!(machine.machines(&token).await.len(), 1);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn the_certificate_of_this_computer_is_not_joined() {
    let far = Far::new().await;
    let status = json!({
        "type": "reply",
        "id": 1,
        "reply": { "type": "status", "value": {
            "version": "1", "hostName": "here", "system": "s", "kernel": null, "started": 0,
            "cpu": 0.0, "memory": 0, "databaseBytes": 0, "oldest": null, "clients": 0,
            "address": null, "addresses": [], "problems": [],
            "fingerprint": far.remote.fingerprint(), "utcOffset": null, "update": null
        }}
    });
    let script = format!("read -r line\necho '{status}'\nread -r line");
    let machine = Machine::set_up(PATIENT, &script, in_tailnet(&far, "me")).await;
    let token = machine.login().await;
    let body = json!({ "tailscale": far.remote.address().unwrap() }).to_string();
    let (status, answer) = machine
        .as_user("POST", "/api/machines", &token, &body)
        .await;
    assert_eq!((status, &answer["error"]), (409, &json!("known")));
    assert!(far.remote.devices().is_empty());
}

#[test]
fn keeps_the_address_that_worked_first() {
    let of = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
    let before = of(&["a:1", "b:1"]);
    assert_eq!(hosts_after("b:1", &[], &before), before);
    assert_eq!(
        hosts_after("b:1", &of(&["c:1", "b:1"]), &before),
        of(&["b:1", "c:1"])
    );
    let many: Vec<String> = (0..8).map(|one| format!("h{one}:1")).collect();
    let kept = hosts_after("b:1", &many, &before);
    assert_eq!((kept.len(), kept[0].as_str()), (8, "b:1"));
}

/// The same cases as in `packages/client/src/link.test.ts`.
#[test]
fn reads_links_like_the_app() {
    let (f, c) = ("A".repeat(43), "c".repeat(22));
    let good = format!("pocketop://pair?v=1&h=100.64.0.7:7677&f={f}&c={c}&n=work%20station");
    let link = link::parse(&format!("  {good}\n")).ok().unwrap();
    assert_eq!((link.name.as_str(), &link.code), ("work station", &c));
    let more = good.replace("&f=", "&h=%5Bfd7a::1%5D:7677&h=box.lan:1&f=");
    let hosts = link::parse(&more).ok().unwrap().hosts;
    assert_eq!(hosts, ["100.64.0.7:7677", "[fd7a::1]:7677", "box.lan:1"]);

    let problem = |link: &str| link::parse(link).err();
    for (part, broken) in [
        (f.as_str(), "short"),
        (&c, &format!("{c}x")),
        ("&h=100.64.0.7:7677", ""),
        (":7677", ""),
        (":7677", ":0"),
        (":7677", ":70000"),
        (":7677", ":+1"),
        ("100.64.0.7", "user@host"),
        ("100.64.0.7", "host%2Fpath"),
        ("100.64.0.7", "fd7a::1"),
        ("100.64.0.7", "a%0d%0aX-Y"),
        ("v=1", "v="),
    ] {
        let link = good.replace(part, broken);
        assert_eq!(problem(&link), Some(Reason::Link), "{link}");
    }
    assert_eq!(problem(&good.replace("v=1", "v=2")), Some(Reason::Version));
    let many = good.replace("&f=", &format!("{}&f=", "&h=a:1".repeat(8)));
    assert_eq!(problem(&many), Some(Reason::Link));
    let long = format!("{good}&x={}", "a".repeat(4096));
    assert_eq!(problem(&long), Some(Reason::Link));
    assert_eq!(problem("POCKETOP://PAIR/?v=1"), Some(Reason::Link));
    assert_eq!(problem("pocketop://pairs?v=1"), Some(Reason::Link));
    assert_eq!(problem("é pocketop://pair?"), Some(Reason::Link));

    // A name cannot hide or reorder text.
    let evil = format!("a%E2%80%AEb%0A%1B{}", "x".repeat(100));
    let name = link::parse(&good.replace("work%20station", &evil))
        .ok()
        .unwrap()
        .name;
    assert_eq!(name, format!("ab{}", "x".repeat(62)));
    let unnamed = good.replace("work%20station", "");
    assert_eq!(link::parse(&unnamed).ok().unwrap().name, "100.64.0.7:7677");
}
