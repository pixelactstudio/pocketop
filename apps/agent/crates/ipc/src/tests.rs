use std::fs;
use std::ops::Deref;

use pocketop_core::Needs;
use tokio::task::JoinHandle;

use super::*;

/// Removes its directory in the end.
struct Address(PathBuf);

impl Deref for Address {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Address {
    fn drop(&mut self) {
        if cfg!(unix) {
            let _ = fs::remove_dir_all(self.parent().unwrap());
        }
    }
}

/// A new address for each test, and a server on it that hands over its sessions.
async fn start(name: &str) -> (Address, mpsc::Receiver<Session>, JoinHandle<()>) {
    let address = address_for(name);
    let listener = system::Listener::bind(&address).await.unwrap();
    let (sessions, inbox) = mpsc::channel(1);
    (address, inbox, tokio::spawn(accept(listener, sessions)))
}

fn address_for(name: &str) -> Address {
    let name = format!("pocketop-{}-{name}", std::process::id());
    if cfg!(windows) {
        return Address(format!(r"\\.\pipe\{name}").into());
    }
    Address(std::env::temp_dir().join(name).join("agent.sock"))
}

async fn write(client: &mut Client, bytes: &[u8]) {
    // Fails when the agent hangs up before it has read everything, which is fine.
    let _ = client.stream.write_all(bytes).await;
}

#[tokio::test]
async fn replies_and_updates_arrive_in_any_order() {
    let (address, mut sessions, _server) = start("order").await;
    let mut client = Client::connect_to(&address).await.unwrap();
    let mut session = sessions.recv().await.unwrap();
    let admin = system::am_admin();
    assert_eq!(session.access, Access::Local { admin });

    let alerts = Message::Alerts { alerts: Vec::new() };
    let agent = async {
        let first = session.calls.recv().await.unwrap();
        let second = session.calls.recv().await.unwrap();
        let needs = Needs::default();
        let services = Vec::new();
        assert_eq!(first.request, Request::Watch { needs, services });
        let reply = |id| Message::Reply {
            id,
            reply: Reply::Done,
        };
        for message in [alerts.clone(), reply(second.id), reply(first.id)] {
            session.messages.send(message).await.unwrap();
        }
        first.id
    };
    let caller = async {
        let needs = Needs::default();
        let services = Vec::new();
        let watch = Request::Watch { needs, services };
        let sent = client.send(watch).await.unwrap();
        assert_eq!(client.call(Request::Status).await.unwrap(), Reply::Done);
        assert_eq!(client.next().await.unwrap(), alerts);
        let Message::Reply { id, .. } = client.next().await.unwrap() else {
            panic!("no reply");
        };
        assert_eq!(id, sent);
        sent
    };
    let (received, sent) = tokio::join!(agent, caller);
    assert_eq!(received, sent);

    drop(session);
    let end = client.next().await.unwrap_err();
    assert_eq!(end.kind(), io::ErrorKind::UnexpectedEof);
}

#[tokio::test]
async fn an_answer_of_another_version_fails_alone() {
    let (from_agent, mut agent) = tokio::io::duplex(1 << 10);
    let mut lines = Lines::new(MAX_MESSAGE);
    let text = b"{\"type\":\"news\"}\n{\"type\":\"reply\",\"id\":7,\"reply\":{\"type\":\"status\",\"value\":1}}\n\
                 {\"type\":\"alerts\",\"alerts\":[]}\nhello\n";
    agent.write_all(text).await.unwrap();
    let mut from_agent = from_agent;
    let failed = read_message(&mut lines, &mut from_agent).await.unwrap();
    assert!(matches!(
        failed,
        Message::Reply { id: 7, reply: Reply::Failed(why) } if why.contains("another version")
    ));
    let next = read_message(&mut lines, &mut from_agent).await.unwrap();
    assert_eq!(next, Message::Alerts { alerts: Vec::new() });
    assert!(read_message(&mut lines, &mut from_agent).await.is_err());
}

#[tokio::test]
async fn bad_input_ends_only_that_connection() {
    let (address, mut sessions, _server) = start("bad").await;
    let long = vec![b'x'; 2 * MAX_REQUEST];
    for input in [
        &b"hello\n"[..],
        b"\n",
        b"{\"id\":1}\n",
        b"\xff\xfe\n",
        &long,
    ] {
        let mut client = Client::connect_to(&address).await.unwrap();
        let mut session = sessions.recv().await.unwrap();
        write(&mut client, input).await;
        assert!(session.calls.recv().await.is_none(), "{:?}", &input[..1]);
        assert!(client.next().await.is_err());
    }
    let mut client = Client::connect_to(&address).await.unwrap();
    let mut session = sessions.recv().await.unwrap();
    client.send(Request::Status).await.unwrap();
    assert!(session.calls.recv().await.is_some());
}

#[tokio::test]
async fn clients_are_limited() {
    let (address, mut sessions, _server) = start("limit").await;
    let mut open = Vec::new();
    for _ in 0..MAX_CLIENTS {
        let client = Client::connect_to(&address).await.unwrap();
        open.push((client, sessions.recv().await.unwrap()));
    }
    let mut late = Client::connect_to(&address).await.unwrap();
    assert!(late.next().await.is_err());

    // A place gets free when somebody leaves.
    let (client, mut session) = open.pop().unwrap();
    drop(client);
    assert!(session.calls.recv().await.is_none());
    drop(session);
    let mut tries = 0;
    loop {
        let mut client = Client::connect_to(&address).await.unwrap();
        if let Ok(session) = timeout(Duration::from_millis(500), sessions.recv()).await {
            assert!(session.is_some());
            break;
        }
        assert!(client.next().await.is_err());
        tries += 1;
        assert!(tries < 20, "the place stays taken");
    }
}

#[tokio::test]
async fn a_client_that_does_not_read_fills_only_its_queue() {
    let (address, mut sessions, _server) = start("slow").await;
    let _client = Client::connect_to(&address).await.unwrap();
    let session = sessions.recv().await.unwrap();
    let big = Message::Reply {
        id: 1,
        reply: Reply::Failed("x".repeat(1 << 20)),
    };
    let mut sent = 0;
    while timeout(
        Duration::from_millis(200),
        session.messages.send(big.clone()),
    )
    .await
    .is_ok()
    {
        sent += 1;
        assert!(sent < 2 * QUEUE, "the queue has no end");
    }
}

#[tokio::test]
async fn a_second_agent_does_not_take_over() {
    let (address, mut sessions, server) = start("second").await;
    let error = system::Listener::bind(&address).await.err().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::AddrInUse, "{error}");
    let _client = Client::connect_to(&address).await.unwrap();
    assert!(sessions.recv().await.is_some());

    // The server ends with the agent, and the address is free again.
    drop(sessions);
    server.await.unwrap();
    system::Listener::bind(&address).await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn only_dead_sockets_are_replaced() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    let guard = address_for("dead");
    let address: &Path = &guard;
    fs::create_dir_all(address.parent().unwrap()).unwrap();
    let bind = || system::Listener::bind(address);

    fs::write(address, "important").unwrap();
    assert!(bind().await.is_err());
    assert_eq!(fs::read_to_string(address).unwrap(), "important");
    fs::remove_file(address).unwrap();

    std::os::unix::fs::symlink("/dev/null", address).unwrap();
    assert!(bind().await.is_err());
    assert!(fs::symlink_metadata(address).unwrap().is_symlink());
    fs::remove_file(address).unwrap();

    let other = UnixListener::bind(address).unwrap();
    let error = bind().await.err().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::AddrInUse);
    assert!(address.exists());

    drop(other);
    let listener = bind().await.unwrap();
    let mode = fs::metadata(address).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "others may not connect");
    drop(listener);
    assert!(!address.exists());
}
