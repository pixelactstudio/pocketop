//! A browser at the other end, a small script in the place of `pocketop api`, and everything that
//! must not work. The tests that start the script are only for Unix.

use std::fs;
use std::iter;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use futures_util::{SinkExt, StreamExt};
use pocketop_config::Web;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
#[cfg(unix)]
use tokio::time::sleep;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error, Message as Frame};
use tokio_tungstenite::{WebSocketStream, client_async};

#[cfg(unix)]
use crate::MAX_LIVE;
use crate::always::lasting_port;
use crate::store::{self, MAX_LOGINS, Store, Tailnet};
use crate::{
    Files, MAX_CONNECTIONS, PORT, Server, Times, WHOEVER, chosen_port, hand_over, raise_open_files,
    serve, way_in,
};

/// A directory that is gone after the test.
pub struct Directory(pub PathBuf);

impl Directory {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!("pocketop-web-{}", store::random::<8>()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn store(&self) -> Store {
        Store::open(self.0.clone()).unwrap()
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The config file of a [`Machine`], in its directory.
const CONFIG: &str = "config.toml";
const PAGE: Files = &[
    (
        "/assets/app-1.js",
        "text/javascript; charset=utf-8",
        b"code",
    ),
    ("/favicon.svg", "image/svg+xml", b"icon"),
    ("/index.html", "text/html; charset=utf-8", b"page"),
];
/// So long that a busy machine does not matter.
pub const LONG: Duration = Duration::from_secs(120);
pub const SHORT: Duration = Duration::from_secs(1);
pub const PATIENT: Times = Times {
    request: LONG,
    hello: LONG,
    ping: LONG,
    silence: LONG,
    send: LONG,
    code: LONG,
    recheck: LONG,
    dial: LONG,
    ssh: LONG,
    ask: LONG,
    direct: LONG,
};

/// Without the SSH, the config of SSH and the Tailscale of who runs the tests.
fn keep_inside(server: &mut Server, dir: &Path) {
    server.ssh = ("false".into(), Vec::new());
    server.ssh_folder = Some(dir.join(".ssh"));
    server.tailnet = Arc::new(Vec::new);
}
/// Says who it is, then returns every line, and ends at a request for `why`.
pub const ECHO: &str = r#"
echo "{\"pid\":$$}"
while IFS= read -r line; do
  case $line in
    *'"type":"why"'*) exit 0 ;;
  esac
  printf '%s\n' "$line"
done
"#;

/// As a proxy says it: the request is not the owner's, also on this computer.
pub const PASSED_ON: (&str, &str) = ("x-forwarded-for", "192.0.2.7");

pub struct Machine {
    address: SocketAddr,
    pub server: Arc<Server>,
    pub dir: Directory,
    /// On every request and socket, in the place of those with the same name. Lower case.
    pub headers: Vec<(&'static str, &'static str)>,
    /// The server stops when this is dropped.
    #[cfg_attr(not(unix), expect(dead_code))]
    stop: Option<oneshot::Sender<()>>,
    #[cfg_attr(not(unix), expect(dead_code))]
    task: JoinHandle<()>,
}

pub struct Answer {
    pub status: u16,
    head: String,
    pub body: String,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| {
            let (found, value) = line.split_once(": ")?;
            found.eq_ignore_ascii_case(name).then_some(value)
        })
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }
}

impl Machine {
    pub async fn new() -> Self {
        Self::with(PATIENT, ECHO).await
    }

    pub async fn with(times: Times, script: &str) -> Self {
        let api = (
            PathBuf::from("sh"),
            vec!["-c".to_owned(), script.to_owned()],
        );
        Self::running(times, api, false).await
    }

    /// One that says it starts with the login.
    async fn always() -> Self {
        let api = (PathBuf::from("sh"), vec!["-c".to_owned(), ECHO.to_owned()]);
        Self::running(PATIENT, api, true).await
    }

    async fn running(times: Times, api: (PathBuf, Vec<String>), always: bool) -> Self {
        Self::start(times, api, |server, _| server.always = always).await
    }

    /// One that `change` sets up as it wants, with its directory.
    pub async fn set_up(
        times: Times,
        script: &str,
        change: impl FnOnce(&mut Server, &Path),
    ) -> Self {
        let api = (
            PathBuf::from("sh"),
            vec!["-c".to_owned(), script.to_owned()],
        );
        Self::start(times, api, change).await
    }

    async fn start(
        times: Times,
        api: (PathBuf, Vec<String>),
        change: impl FnOnce(&mut Server, &Path),
    ) -> Self {
        let dir = Directory::new();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut server = Server::new(PAGE, dir.store(), api, address.port(), times);
        keep_inside(&mut server, &dir.0);
        change(&mut server, &dir.0);
        // Not the one of who runs the tests. Without the file, all is as without a config.
        let config = dir.0.join(CONFIG);
        server.web = Box::new(move || Web::load_from(&config));
        let server = Arc::new(server);
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(serve(server.clone(), listener, async {
            let _ = stopped.await;
        }));
        Self {
            address,
            server,
            dir,
            headers: Vec::new(),
            stop: Some(stop),
            task,
        }
    }

    async fn send(&self, request: &[u8]) -> Answer {
        let mut stream = TcpStream::connect(self.address).await.unwrap();
        stream.write_all(request).await.unwrap();
        let mut answer = Vec::new();
        // It can be gone before all of a request that is too large has arrived.
        let _ = stream.read_to_end(&mut answer).await;
        let answer = String::from_utf8(answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").expect("an answer");
        Answer {
            status: head.split(' ').nth(1).unwrap().parse().unwrap(),
            head: head.to_owned(),
            body: body.to_owned(),
        }
    }

    pub async fn request(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Answer {
        let mut request = format!(
            "{method} {path} HTTP/1.1\r\nContent-Length: {}\r\n",
            body.len()
        );
        let replaced = |name: &str| {
            let mut own = self.headers.iter();
            own.any(|(other, _)| other.eq_ignore_ascii_case(name))
        };
        let host = self.address.to_string();
        let given = iter::once(("Host", host.as_str())).chain(headers.iter().copied());
        let given = given.filter(|(name, _)| !replaced(name));
        for (name, value) in given.chain(self.headers.iter().copied()) {
            request += &format!("{name}: {value}\r\n");
        }
        self.send(format!("{request}\r\n{body}").as_bytes()).await
    }

    async fn get(&self, path: &str, headers: &[(&str, &str)]) -> Answer {
        self.request("GET", path, headers, "").await
    }

    pub fn origin(&self) -> String {
        format!("http://{}", self.address)
    }

    pub async fn post(&self, path: &str, token: &str, body: &str) -> Answer {
        let origin = self.origin();
        let bearer = format!("Bearer {token}");
        let headers = [("Origin", origin.as_str()), ("Authorization", &bearer)];
        self.request("POST", path, &headers, body).await
    }

    pub async fn try_login(&self, code: &str) -> Answer {
        let body = json!({ "code": code }).to_string();
        self.post("/api/login", "", &body).await
    }

    fn code(&self) -> String {
        self.server.store.add_code(self.server.times.code).unwrap()
    }

    pub async fn login(&self) -> String {
        let answer = self.try_login(&self.code()).await;
        assert_eq!(answer.status, 200, "{}", answer.body);
        answer.json()["token"].as_str().unwrap().to_owned()
    }

    /// A socket to a machine, and the answer to the hello.
    pub async fn welcome(&self, token: &str, machine: &str) -> (Socket, Value) {
        let mut socket = self.socket(machine).await;
        say(&mut socket, &hello(token)).await;
        let answer = read(&mut socket).await.expect("welcome or denied");
        (socket, answer)
    }

    /// Stops the server and starts another one with the same state.
    #[cfg(unix)]
    async fn reopen(mut old: Self) -> Self {
        old.stop.take().unwrap().send(()).unwrap();
        timeout(LONG, &mut old.task).await.unwrap().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let api = old.server.api.clone();
        let store = old.dir.store();
        let mut server = Server::new(PAGE, store, api, address.port(), PATIENT);
        keep_inside(&mut server, &old.dir.0);
        server.web = Box::new(|| Ok(Web::default()));
        let server = Arc::new(server);
        let (stop, stopped) = oneshot::channel();
        let task = tokio::spawn(serve(server.clone(), listener, async {
            let _ = stopped.await;
        }));
        Self {
            address,
            server,
            dir: old.dir,
            headers: old.headers,
            stop: Some(stop),
            task,
        }
    }

    async fn open(&self, machine: &str, origin: Option<&str>) -> Result<Socket, Error> {
        let url = format!("ws://{}/api/machines/{machine}/live", self.address);
        let mut request = url.into_client_request()?;
        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert("origin", origin.parse().unwrap());
        }
        for &(name, value) in &self.headers {
            let headers = request.headers_mut();
            headers.insert(name, value.parse().unwrap());
        }
        let stream = TcpStream::connect(self.address).await.unwrap();
        let (socket, response) = client_async(request, stream).await?;
        assert!(response.headers().contains_key("content-security-policy"));
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
        Ok(socket)
    }

    pub async fn socket(&self, machine: &str) -> Socket {
        self.open(machine, Some(&self.origin())).await.unwrap()
    }

    /// A socket that is logged in, and the process of its child.
    #[cfg(unix)]
    async fn live(&self, token: &str) -> (Socket, i32) {
        let mut socket = self.socket("this").await;
        say(&mut socket, &hello(token)).await;
        let welcome = read(&mut socket).await.unwrap();
        assert_eq!(welcome["type"], "welcome", "{welcome}");
        let pid = read(&mut socket).await.unwrap()["pid"].as_i64().unwrap();
        (socket, pid as i32)
    }
}

pub type Socket = WebSocketStream<TcpStream>;

pub fn hello(token: &str) -> String {
    json!({ "type": "hello", "token": token }).to_string()
}

pub fn denied(reason: &str) -> Option<Value> {
    Some(json!({ "type": "denied", "reason": reason }))
}

pub async fn say(socket: &mut Socket, text: &str) {
    socket.send(Frame::text(text)).await.unwrap();
}

/// The next text. Nothing if the server hangs up.
pub async fn read_text(socket: &mut Socket) -> Option<String> {
    loop {
        let next = timeout(Duration::from_secs(30), socket.next()).await;
        match next.expect("something or the end")?.ok()? {
            Frame::Text(text) => return Some(text.to_string()),
            Frame::Close(_) => return None,
            _ => {}
        }
    }
}

pub async fn read(socket: &mut Socket) -> Option<Value> {
    read_text(socket)
        .await
        .map(|text| serde_json::from_str(&text).unwrap())
}

/// Waits until the process is gone, also as a zombie.
#[cfg(unix)]
pub async fn is_gone(pid: i32) {
    let start = Instant::now();
    // SAFETY: signal 0 only asks whether the process is there.
    while unsafe { libc::kill(pid, 0) } == 0 {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{pid} still runs"
        );
        sleep(Duration::from_millis(10)).await;
    }
}

const GZIP: (&str, &str) = ("Accept-Encoding", "gzip, deflate, br");

#[tokio::test]
async fn removes_the_worker_of_somebody_else() {
    let machine = Machine::new().await;
    for path in ["/sw.js", "/assets/sw.js"] {
        let answer = machine.get(path, &[("Service-Worker", "script")]).await;
        assert_eq!(answer.status, 200);
        assert_eq!(
            answer.header("content-type"),
            Some("text/javascript; charset=utf-8")
        );
        assert!(answer.body.contains("unregister()"));
    }
}

#[tokio::test]
async fn gives_out_the_page() {
    let machine = Machine::new().await;
    for (path, kind, cache, body) in [
        ("/", "text/html; charset=utf-8", "no-cache", "page"),
        (
            "/processes/12?sort=cpu",
            "text/html; charset=utf-8",
            "no-cache",
            "page",
        ),
        (
            "/index.html",
            "text/html; charset=utf-8",
            "no-cache",
            "page",
        ),
        ("/api", "text/html; charset=utf-8", "no-cache", "page"),
        ("/favicon.svg", "image/svg+xml", "no-cache", "icon"),
        (
            "/assets/app-1.js",
            "text/javascript; charset=utf-8",
            "max-age=31536000, immutable",
            "code",
        ),
        // There is no file system to walk out of.
        (
            "/../../etc/passwd",
            "text/html; charset=utf-8",
            "no-cache",
            "page",
        ),
    ] {
        let answer = machine.get(path, &[GZIP]).await;
        assert_eq!((answer.status, answer.body.as_str()), (200, body), "{path}");
        assert_eq!(answer.header("content-type"), Some(kind), "{path}");
        assert_eq!(answer.header("cache-control"), Some(cache), "{path}");
        assert_eq!(answer.header("content-encoding"), Some("gzip"), "{path}");

        let head = machine.request("HEAD", path, &[GZIP], "").await;
        assert_eq!((head.status, head.body.as_str()), (200, ""), "{path}");
        assert_eq!(head.header("content-length"), Some("4"), "{path}");
    }
    for path in ["/assets/nope.js", "/assets/../index.html"] {
        assert_eq!(machine.get(path, &[GZIP]).await.status, 404, "{path}");
    }
    assert_eq!(machine.get("/", &[]).await.status, 406);
}

#[tokio::test]
async fn every_answer_has_the_headers() {
    let machine = Machine::new().await;
    let token = machine.login().await;
    let large = "x".repeat(5000);
    let origin = machine.origin();
    let origin = ("Origin", origin.as_str());
    let bearer = format!("Bearer {token}");
    let bearer = ("Authorization", bearer.as_str());
    let code = format!(r#"{{"code":"{}"}}"#, machine.code());
    for (status, method, path, headers, body) in [
        (200, "GET", "/", &[GZIP][..], ""),
        (200, "GET", "/assets/app-1.js", &[GZIP], ""),
        (200, "GET", "/api/hello", &[], ""),
        (200, "HEAD", "/api/hello", &[], ""),
        (200, "GET", "/api/machines", &[bearer], ""),
        (200, "POST", "/api/login", &[origin], &code),
        (400, "POST", "/api/login", &[origin], r#"{"token":"a"}"#),
        (
            400,
            "POST",
            "/api/login",
            &[origin],
            r#"{"code":"a","b":1}"#,
        ),
        (400, "GET", "/api/machines/this/live", &[origin], ""),
        (401, "GET", "/api/machines", &[], ""),
        (
            401,
            "GET",
            "/api/machines",
            &[("Authorization", "Bearer no")],
            "",
        ),
        (
            401,
            "GET",
            "/api/machines",
            &[("Authorization", &token)],
            "",
        ),
        (401, "POST", "/api/logout", &[origin], ""),
        (403, "POST", "/api/login", &[origin], r#"{"code":"no"}"#),
        (403, "POST", "/api/login", &[], r#"{"code":"no"}"#),
        (403, "POST", "/api/login", &[], "{}"),
        (403, "GET", "/api/machines/this/live", &[], ""),
        (404, "GET", "/assets/no", &[GZIP], ""),
        (404, "GET", "/api/no", &[], ""),
        (405, "PUT", "/", &[], ""),
        (405, "POST", "/assets/app-1.js", &[origin], ""),
        (405, "GET", "/api/login", &[], ""),
        (405, "DELETE", "/api/machines", &[bearer], ""),
        (405, "POST", "/api/hello", &[origin], ""),
        (406, "GET", "/", &[], ""),
        (413, "POST", "/api/login", &[origin], &large),
        (204, "POST", "/api/logout", &[origin, bearer], ""),
    ] {
        let answer = machine.request(method, path, headers, body).await;
        assert_eq!(answer.status, status, "{method} {path}: {}", answer.head);
        for (name, value) in [
            ("x-content-type-options", "nosniff"),
            ("referrer-policy", "no-referrer"),
            ("cross-origin-resource-policy", "same-origin"),
            ("cross-origin-opener-policy", "same-origin"),
            ("connection", "close"),
        ] {
            assert_eq!(answer.header(name), Some(value), "{method} {path}");
        }
        assert_eq!(
            answer.header("content-security-policy"),
            Some(
                "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
                 font-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; \
                 form-action 'none'; frame-ancestors 'none'"
            ),
            "{method} {path}"
        );
        if status == 405 {
            assert!(answer.header("allow").is_some(), "{method} {path}");
        }
    }
}

#[tokio::test]
async fn a_code_works_once_and_not_for_long() {
    let machine = Machine::new().await;
    let code = machine.code();
    for wrong in ["", "no", &code[..20], &format!("{code}A")] {
        let answer = machine.try_login(wrong).await;
        assert_eq!(
            (answer.status, answer.json()),
            (403, json!({ "error": "code" }))
        );
    }
    // Two at once.
    let (first, second) = tokio::join!(machine.try_login(&code), machine.try_login(&code));
    let mut statuses = [first.status, second.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 403]);
    assert_eq!(machine.try_login(&code).await.status, 403);

    let old = machine.server.store.add_code(Duration::ZERO).unwrap();
    assert_eq!(machine.try_login(&old).await.status, 403);
    // A clock that was set back does not make a code live longer.
    let later = machine.server.store.add_code(LONG * 10).unwrap();
    assert_eq!(machine.try_login(&later).await.status, 403);
}

#[test]
fn only_one_wins_a_race_for_a_code_and_nothing_gets_lost() {
    let dir = Directory::new();
    let code = dir.store().add_code(LONG).unwrap();
    let barrier = Barrier::new(8);
    // Each with a store of its own, as two processes have.
    let (tokens, codes): (Vec<_>, Vec<_>) = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    let store = dir.store();
                    barrier.wait();
                    let token = store.login(&code, LONG, false).unwrap();
                    let code = store.add_code(LONG).unwrap();
                    (token, code)
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .unzip()
    });
    let tokens: Vec<_> = tokens.into_iter().flatten().collect();
    assert_eq!(tokens.len(), 1);
    let store = dir.store();
    assert!(store.knows(&tokens[0], None).unwrap());
    for code in codes {
        assert!(store.login(&code, LONG, false).unwrap().is_some());
    }
}

/// The state file of before has a `control` for each code.
#[test]
fn takes_a_code_from_an_older_file() {
    let dir = Directory::new();
    let old = json!({ "codes": [
        { "hash": store::hash("a"), "expires": pocketop_core::now() + 60_000, "control": true }
    ] });
    fs::write(dir.0.join(store::FILE), old.to_string()).unwrap();
    assert!(dir.store().login("a", LONG, false).unwrap().is_some());
}

#[test]
fn gives_a_link_that_signs_in_only_where_it_is_needed() {
    let dir = Directory::new();
    let store = dir.store();
    let (text, open) = way_in(&store, 9000, false).unwrap();
    if cfg!(target_os = "linux") {
        assert!(text.contains("No sign-in is needed"), "{text}");
        assert!(text.ends_with("http://127.0.0.1:9000"), "{text}");
        assert!(open.starts_with("http://127.0.0.1:9000/?new="), "{open}");
        assert!(!open.contains('#'), "{open}");
        assert!(!dir.0.join(store::FILE).exists(), "no code was made");
    } else {
        assert!(open.contains("#login="), "{open}");
    }
    let (text, open) = way_in(&store, 9000, true).unwrap();
    assert!(text.contains(&open) && text.ends_with(WHOEVER), "{text}");
    let (_, code) = open.split_once("#login=").unwrap();
    assert!(
        store
            .login(code, crate::TIMES.code, false)
            .unwrap()
            .is_some()
    );
}

#[test]
fn keeps_only_hashes_of_the_logins_used_last_in_a_private_file() {
    let dir = Directory::new();
    let store = dir.store();
    let login = || {
        let code = store.add_code(LONG).unwrap();
        let token = store.login(&code, LONG, false).unwrap().unwrap();
        (code, token)
    };
    let (code, first) = login();
    let (_, second) = login();
    for _ in 2..MAX_LOGINS {
        login();
    }
    let file = dir.0.join(store::FILE);
    let content = fs::read_to_string(&file).unwrap();
    assert!(!content.contains(&code) && !content.contains(&first));

    assert!(store.knows(&first, None).unwrap());
    login();
    assert!(store.knows(&first, None).unwrap());
    assert!(
        !store.knows(&second, None).unwrap(),
        "was used least recently"
    );

    #[cfg(unix)]
    for file in [store::FILE, "web.lock"] {
        use std::os::unix::fs::PermissionsExt;

        let mode = fs::metadata(dir.0.join(file)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{file}");
    }

    fs::write(&file, r#"{"logins":"secret"}"#).unwrap();
    let error = store.knows(&first, None).unwrap_err();
    assert!(
        error.contains("is damaged") && !error.contains("secret"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), r#"{"logins":"secret"}"#);
}

#[tokio::test]
async fn a_second_command_hands_a_code_to_the_server() {
    let machine = Machine::new().await;
    let port = machine.address.port();
    let link = hand_over(&machine.dir.store(), port, LONG, None)
        .await
        .unwrap();
    let (start, code) = link.split_once("#login=").unwrap();
    let path = start.strip_prefix(&machine.origin()).unwrap();
    assert!(path.starts_with("/?new=") && path.len() > 12, "{path}");
    let page = machine.get(path, &[GZIP]).await;
    assert_eq!(page.header("clear-site-data"), Some("\"cache\""));
    let page = machine.get("/", &[GZIP]).await;
    assert_eq!(page.header("clear-site-data"), None);
    assert_eq!(machine.try_login(code).await.status, 200);

    let hello = machine.get("/api/hello", &[]).await.json();
    assert_eq!(hello, json!({ "pocketop": env!("CARGO_PKG_VERSION") }));

    let other = Directory::new();
    let error = hand_over(&other.store(), port, LONG, None)
        .await
        .unwrap_err();
    assert!(
        error.contains("not yours") && error.contains("--port"),
        "{error}"
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\n\r\nhello").await;
    });
    let error = hand_over(&other.store(), port, LONG, None)
        .await
        .unwrap_err();
    assert!(error.contains("another program"), "{error}");
    let content = fs::read_to_string(other.0.join(store::FILE)).unwrap();
    assert!(content.contains(r#""codes":[]"#), "{content}");
}

#[tokio::test]
async fn without_a_port_finds_the_server_that_starts_with_the_login() {
    let machine = Machine::always().await;
    let store = machine.dir.store();
    let port = machine.address.port();
    assert_eq!(chosen_port(&store, None, None).await, PORT);
    assert_eq!(chosen_port(&store, None, Some(8)).await, 8);
    store.note_always(port);
    assert_eq!(store.noted_always(), Some((port, std::process::id())));
    // What runs goes before the config file, for `pocketop web` alone.
    assert_eq!(chosen_port(&store, None, Some(8)).await, port);
    assert_eq!(chosen_port(&store, Some(9), Some(8)).await, 9);
    // For a page that starts with the login, the config file goes first.
    for (asked, written, chosen) in [
        (None, None, port),
        (None, Some(8), 8),
        (Some(9), Some(8), 9),
    ] {
        let found = lasting_port(&store, asked, written, "--always").await;
        assert_eq!(found, Ok(chosen), "{asked:?} {written:?}");
    }
    let error = lasting_port(&store, Some(0), Some(8), "--always")
        .await
        .unwrap_err();
    assert!(error.contains("--port 0"), "{error}");

    // What is noted can be old: nobody has the port, or the `pocketop web` of another user, or
    // one that was started in a terminal.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gone = listener.local_addr().unwrap().port();
    drop(listener);
    let other = Machine::always().await;
    for port in [gone, other.address.port()] {
        store.note_always(port);
        assert_eq!(chosen_port(&store, None, None).await, PORT, "{port}");
        assert_eq!(chosen_port(&store, None, Some(8)).await, 8, "{port}");
    }
    let terminal = Machine::new().await;
    let store = terminal.dir.store();
    store.note_always(terminal.address.port());
    assert_eq!(chosen_port(&store, None, None).await, PORT);
}

#[tokio::test]
async fn tokens_and_logout() {
    let machine = Machine::new().await;
    let (token, other) = (machine.login().await, machine.login().await);
    let machines = |token: &str| {
        let bearer = format!("Bearer {token}");
        let machine = &machine;
        async move {
            machine
                .get("/api/machines", &[("Authorization", &bearer)])
                .await
        }
    };
    let answer = machines(&token).await;
    assert_eq!(
        answer.json(),
        json!({
            "owner": cfg!(target_os = "linux"),
            "computer": pocketop_core::host_name(),
            "machines": [{ "id": "this", "name": pocketop_core::host_name() }]
        })
    );
    assert_eq!(answer.header("cache-control"), Some("no-store"));

    assert_eq!(machine.post("/api/logout", &token, "").await.status, 204);
    assert_eq!(machines(&token).await.status, 401);
    let mut socket = machine.socket("this").await;
    say(&mut socket, &hello(&token)).await;
    assert_eq!(read(&mut socket).await, denied("login"));
    assert_eq!(machines(&other).await.status, 200);
}

#[cfg(unix)]
#[tokio::test]
async fn logout_ends_the_connections_of_the_token() {
    let machine = Machine::new().await;
    let (token, other) = (machine.login().await, machine.login().await);
    let (mut socket, pid) = machine.live(&token).await;
    let (mut staying, _) = machine.live(&other).await;
    assert_eq!(machine.post("/api/logout", &token, "").await.status, 204);
    assert_eq!(read(&mut socket).await, None);
    is_gone(pid).await;

    say(&mut staying, r#"{"id":1,"request":{"type":"status"}}"#).await;
    assert_eq!(read(&mut staying).await.unwrap()["id"], 1);
}

#[tokio::test]
async fn only_the_page_from_here_gets_in() {
    let machine = Machine::new().await;
    let port = machine.address.port();
    let code = machine.code();
    let body = json!({ "code": code }).to_string();
    for origin in [
        "null",
        "http://evil.example",
        &format!("http://localhost:{port}"),
        &format!("http://127.0.0.1:{}", port.wrapping_add(1)),
        &format!("http://127.0.0.1:{port}.evil.example"),
        &format!("127.0.0.1:{port}"),
    ] {
        let headers = [("Origin", origin)];
        let answer = machine.request("POST", "/api/login", &headers, &body).await;
        assert_eq!(answer.status, 403, "{origin}");
        assert!(
            machine.open("this", Some(origin)).await.is_err(),
            "{origin}"
        );
    }
    assert!(machine.open("this", None).await.is_err());
    // Twice is no answer to where it comes from.
    let origin = machine.origin();
    let headers = [("Origin", origin.as_str()), ("Origin", &origin)];
    let answer = machine.request("POST", "/api/login", &headers, &body).await;
    assert_eq!(answer.status, 403);
    // None of this used up the code.
    assert_eq!(machine.try_login(&code).await.status, 200);
}

/// As `tailscale serve` does it with HTTPS: it passes the `Host` of the browser on, and says so.
/// The browser says `https` in `Origin`, without a port when it is 443.
#[tokio::test]
async fn gets_in_behind_a_proxy_that_passes_the_host_on() {
    let machine = Machine::new().await;
    for (host, origin, status) in [
        ("atlas.example.ts.net", "https://atlas.example.ts.net", 200),
        (
            "atlas.example.ts.net:7679",
            "https://atlas.example.ts.net:7679",
            200,
        ),
        ("atlas.example.ts.net", "https://evil.example.ts.net", 403),
    ] {
        let body = json!({ "code": machine.code() }).to_string();
        let request = format!(
            "POST /api/login HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\n\
             X-Forwarded-Host: {host}\r\nX-Forwarded-Proto: https\r\n\
             Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let answer = machine.send(request.as_bytes()).await;
        assert_eq!(answer.status, status, "{host} {origin}");
    }
}

/// What `tailscale serve` passes on from plain HTTP, as for who typed the short name.
#[tokio::test]
async fn plain_http_through_tailscale_only_learns_where_https_is() {
    let machine = Machine::new().await;
    let token = machine.login().await;
    let bearer = format!("Bearer {token}");
    let origin = machine.origin();
    let plain = [
        ("X-Forwarded-Host", "atlas:7678"),
        ("Origin", &origin),
        ("Authorization", &bearer),
    ];

    let answer = machine.get("/", &plain).await;
    assert_eq!(answer.status, 404);
    assert!(answer.body.contains("--tailscale on"), "{}", answer.body);

    note(&machine, None);
    for (path, there) in [
        ("/", "/"),
        ("/?new=a", "/?new=a"),
        ("/m/this?tab=history", "/m/this?tab=history"),
        ("/assets/app-1.js", "/assets/app-1.js"),
        ("/api", "/api"),
        // None of these may lead to another computer.
        ("//evil.example/a", "//evil.example/a"),
        (r"/\evil.example", r"/\evil.example"),
        ("http://evil.example/a", "/a"),
    ] {
        for method in ["GET", "HEAD"] {
            let answer = machine.request(method, path, &plain, "").await;
            assert_eq!(answer.status, 307, "{method} {path}");
            let location = format!("{HTTPS}{there}");
            assert_eq!(answer.header("location"), Some(&*location), "{path}");
            assert_eq!(answer.header("cache-control"), Some("no-store"));
            assert_eq!(answer.body, "");
        }
    }

    // Nothing else, also not with a right login.
    let code = machine.code();
    let body = json!({ "code": code }).to_string();
    for (method, path) in [
        ("POST", "/api/login"),
        ("POST", "/api/machines"),
        ("GET", "/api/machines"),
        ("HEAD", "/api/hello"),
        ("POST", "/api/logout"),
        ("POST", "/"),
    ] {
        let answer = machine.request(method, path, &plain, &body).await;
        assert_eq!(answer.status, 403, "{method} {path}");
        assert_eq!(answer.header("location"), None, "{method} {path}");
    }
    let url = format!("ws://{}/api/machines/this/live", machine.address);
    for (scheme, is_let_in) in [(None, false), (Some("http"), false), (Some("https"), true)] {
        let mut request = url.as_str().into_client_request().unwrap();
        let headers = request.headers_mut();
        headers.insert("origin", origin.parse().unwrap());
        headers.insert("x-forwarded-host", "atlas:7678".parse().unwrap());
        if let Some(scheme) = scheme {
            headers.insert("x-forwarded-proto", scheme.parse().unwrap());
        }
        let stream = TcpStream::connect(machine.address).await.unwrap();
        match client_async(request, stream).await {
            Ok(_) => assert!(is_let_in, "{scheme:?}"),
            Err(Error::Http(answer)) => {
                assert!(!is_let_in && answer.status() == 403, "{scheme:?}");
            }
            Err(error) => panic!("{scheme:?}: {error}"),
        }
    }

    // A proxy that says nothing, or a name that somebody made lead here.
    for (host, status) in [
        ("Host: atlas:7678\r\n", 307),
        ("Host: 127.0.0.1.evil.example\r\n", 307),
        ("Host: localhost:7678\r\n", 200),
        ("Host: pocketop.localhost:7678\r\n", 200),
    ] {
        let request = format!("GET / HTTP/1.1\r\n{host}Accept-Encoding: gzip\r\n\r\n");
        assert_eq!(
            machine.send(request.as_bytes()).await.status,
            status,
            "{host}"
        );
    }

    // On this computer itself all is as before, and the code is not used up.
    assert_eq!(
        machine.get("/", &[("Accept-Encoding", "gzip")]).await.body,
        "page"
    );
    assert_eq!(machine.try_login(&code).await.status, 200);
}

const HTTPS: &str = "https://atlas.tail1234.ts.net:7679";
const OWNER: &str = "dana@example.com";
/// The addresses of this computer in the tailnet.
const OWN: [&str; 2] = ["100.64.0.1", "fd7a:115c:a1e0::1"];
/// As `tailscale serve` passes on what a device of the owner asks.
const FROM_OWNER: [(&str, &str); 6] = [
    ("host", "atlas.tail1234.ts.net:7679"),
    ("origin", "https://atlas.tail1234.ts.net:7679"),
    ("x-forwarded-host", "atlas.tail1234.ts.net:7679"),
    ("x-forwarded-proto", "https"),
    ("x-forwarded-for", "192.0.2.7"),
    ("tailscale-user-login", OWNER),
];

/// As `--tailscale on` does.
fn note(machine: &Machine, owner: Option<&str>) {
    let tailnet = Tailnet {
        address: HTTPS.to_owned(),
        owner: owner.map(str::to_owned),
        own: OWN.map(|one| one.parse().unwrap()).to_vec(),
        page: 7678,
    };
    machine.server.store.note_tailnet(&tailnet).unwrap();
}

/// [`FROM_OWNER`] with these in the place of those of the same name.
fn from_owner_but(changes: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let kept = FROM_OWNER
        .iter()
        .filter(|(name, _)| !changes.iter().any(|(other, _)| other == name));
    kept.chain(changes).copied().collect()
}

impl Machine {
    /// Asks for a login without a code.
    async fn sign_in(&self) -> Answer {
        let origin = self.origin();
        self.request("POST", "/api/login", &[("origin", &origin)], "{}")
            .await
    }

    /// What `GET /api/machines` answers to this login.
    async fn list(&self, token: &str) -> Answer {
        let bearer = format!("Bearer {token}");
        self.get("/api/machines", &[("Authorization", &bearer)])
            .await
    }
}

const DAY: i64 = 86_400_000;

impl Machine {
    fn config(&self, web: &str) {
        fs::write(self.dir.0.join(CONFIG), format!("[web]\n{web}")).unwrap();
    }

    /// Changes when the token signed in, to this long before now. None takes the time away, as in
    /// a file from before.
    fn signed_in(&self, token: &str, ago: Option<i64>) {
        let file = self.dir.0.join(store::FILE);
        let mut data: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        let since = data["since"].as_object_mut().unwrap();
        match ago {
            Some(ago) => {
                let at = json!(pocketop_core::now() - ago);
                since.insert(store::hash(token), at);
            }
            None => drop(since.remove(&store::hash(token))),
        }
        fs::write(file, data.to_string()).unwrap();
    }

    /// The hashes of the logins that are in the file.
    fn logins(&self) -> Value {
        let file = fs::read(self.dir.0.join(store::FILE)).unwrap();
        serde_json::from_slice::<Value>(&file).unwrap()["logins"].take()
    }
}

#[tokio::test]
async fn a_sign_in_lasts_as_long_as_the_config_file_says() {
    let mut machine = Machine::new().await;
    // Not the owner, also on this computer.
    machine.headers = vec![PASSED_ON];
    let (token, old) = (machine.login().await, machine.login().await);
    machine.signed_in(&token, Some(29 * DAY));
    machine.signed_in(&old, Some(31 * DAY));
    // Without a limit, and with `never`, the time does not matter.
    assert_eq!(machine.list(&old).await.status, 200);
    machine.config("sign_in_lasts = \"never\"");
    assert_eq!(machine.list(&old).await.status, 200);

    // A change applies at once. Use does not make it last longer.
    machine.config("sign_in_lasts = \"30d\"");
    for _ in 0..2 {
        assert_eq!(machine.list(&token).await.status, 200);
    }
    let answer = machine.list(&old).await;
    assert_eq!(
        (answer.status, answer.json()),
        (401, json!({ "error": "login" }))
    );
    // It is gone from the file, so it does not come back.
    assert_eq!(machine.logins(), json!([store::hash(&token)]));
    machine.config("");
    assert_eq!(machine.list(&old).await.status, 401);
    let (_socket, answer) = machine.welcome(&old, "this").await;
    assert_eq!(Some(answer), denied("login"));

    // A clock that was set back does not make one last longer. A little is only its correction.
    machine.config("sign_in_lasts = \"30d\"");
    machine.signed_in(&token, Some(-1_000));
    assert_eq!(machine.list(&token).await.status, 200);
    machine.signed_in(&token, Some(-DAY));
    assert_eq!(machine.list(&token).await.status, 401);
    assert_eq!(machine.logins(), json!([]));
}

#[tokio::test]
async fn a_login_from_before_has_no_time() {
    let mut machine = Machine::new().await;
    machine.headers = vec![PASSED_ON];
    let token = machine.login().await;
    // As the version before wrote the file.
    let old = json!({ "logins": [store::hash(&token)] });
    fs::write(machine.dir.0.join(store::FILE), old.to_string()).unwrap();
    assert_eq!(machine.list(&token).await.status, 200);
    machine.config("sign_in_lasts = \"1y\"");
    assert_eq!(machine.list(&token).await.status, 401);
    assert_eq!(machine.logins(), json!([]));
}

#[tokio::test]
async fn the_sign_in_of_the_owner_does_not_run_out() {
    let mut machine = Machine::new().await;
    note(&machine, Some(OWNER));
    machine.headers = from_owner_but(&[]);
    let token = machine.sign_in().await.json()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    machine.config("sign_in_lasts = \"1m\"");
    for ago in [Some(365 * DAY), None, Some(-DAY)] {
        machine.signed_in(&token, ago);
        assert_eq!(machine.list(&token).await.status, 200, "{ago:?}");
    }
}

/// Closed to who signed in with a link, and as before for the owner. The page keeps its token.
#[tokio::test]
async fn a_broken_config_file_only_lets_the_owner_in() {
    let mut machine = Machine::new().await;
    note(&machine, Some(OWNER));
    machine.headers = vec![PASSED_ON];
    let token = machine.login().await;
    machine.headers = from_owner_but(&[]);
    let owner = machine.sign_in().await.json()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    for wrong in ["sign_in_lasts = \"soon\"", "port = "] {
        machine.config(wrong);
        assert_eq!(machine.list(&owner).await.status, 200, "{wrong}");
        machine.headers = vec![PASSED_ON];
        let answer = machine.list(&token).await;
        assert_eq!(
            (answer.status, answer.json()),
            (500, json!({ "error": "state" })),
            "{wrong}"
        );
        let (_socket, answer) = machine.welcome(&token, "this").await;
        assert_eq!(Some(answer), denied("failed"), "{wrong}");
        machine.headers = from_owner_but(&[]);
    }
    machine.config("");
    machine.headers = vec![PASSED_ON];
    assert_eq!(machine.list(&token).await.status, 200);
}

#[cfg(unix)]
#[tokio::test]
async fn an_open_connection_ends_when_its_sign_in_runs_out() {
    let times = Times {
        recheck: Duration::from_millis(50),
        ..PATIENT
    };
    let mut machine = Machine::with(times, ECHO).await;
    note(&machine, Some(OWNER));
    machine.headers = vec![PASSED_ON];
    let token = machine.login().await;
    let (mut socket, pid) = machine.live(&token).await;
    machine.headers = from_owner_but(&[]);
    let owner = machine.sign_in().await.json()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut staying = machine.socket("this").await;
    say(&mut staying, &hello(&owner)).await;
    assert_eq!(read(&mut staying).await.unwrap()["type"], "welcome");
    read(&mut staying).await.unwrap();

    // The file changes while both are open, and nothing else happens.
    machine.signed_in(&owner, Some(DAY));
    machine.signed_in(&token, Some(DAY));
    machine.config("sign_in_lasts = \"1h\"");
    assert_eq!(read(&mut socket).await, None);
    is_gone(pid).await;
    say(&mut staying, r#"{"id":1,"request":{"type":"status"}}"#).await;
    assert_eq!(read(&mut staying).await.unwrap()["id"], 1);
}

#[tokio::test]
async fn a_device_of_the_owner_needs_no_code_through_tailscale() {
    let mut machine = Machine::new().await;
    note(&machine, Some(OWNER));

    let without = |name| {
        let mut headers = from_owner_but(&[]);
        headers.retain(|(other, _)| *other != name);
        headers
    };
    let and = |header| {
        let mut headers = from_owner_but(&[]);
        headers.push(header);
        headers
    };
    let at = |host, origin| from_owner_but(&[("host", host), ("origin", origin)]);
    for (what, headers) in [
        (
            "another user",
            from_owner_but(&[("tailscale-user-login", "eve@example.com")]),
        ),
        ("no login", without("tailscale-user-login")),
        ("no address", without("x-forwarded-for")),
        (
            "this computer",
            from_owner_but(&[("x-forwarded-for", OWN[0])]),
        ),
        (
            "this computer by IPv6",
            from_owner_but(&[("x-forwarded-for", OWN[1])]),
        ),
        ("two logins", and(("tailscale-user-login", OWNER))),
        ("funnel", and(("tailscale-funnel-request", "?1"))),
        (
            "another name",
            at("evil.example:7679", "https://evil.example:7679"),
        ),
        (
            "another port",
            at("atlas.tail1234.ts.net", "https://atlas.tail1234.ts.net"),
        ),
        ("no scheme", without("x-forwarded-proto")),
        ("plain", from_owner_but(&[("x-forwarded-proto", "http")])),
        (
            "another page",
            from_owner_but(&[("origin", "https://evil.example")]),
        ),
    ] {
        machine.headers = headers;
        let answer = machine.sign_in().await;
        assert_eq!(answer.status, 403, "{what}: {}", answer.body);
    }

    machine.headers = from_owner_but(&[]);
    // A tagged computer, and a note from before.
    note(&machine, None);
    assert_eq!(machine.sign_in().await.status, 403);
    fs::write(machine.dir.0.join(store::ADDRESS), HTTPS).unwrap();
    assert_eq!(machine.sign_in().await.status, 403);

    note(&machine, Some(OWNER));
    // Names take no notice of case.
    machine.headers = at(
        "Atlas.tail1234.ts.net:7679",
        "https://atlas.tail1234.ts.net:7679",
    );
    let answer = machine.sign_in().await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    let token = answer.json()["token"].as_str().unwrap().to_owned();
    assert!(token.starts_with(store::OWNER), "{token}");
    assert_eq!(machine.list(&token).await.json()["owner"], true);
}

/// Every user of this computer can open its address in the tailnet.
#[tokio::test]
async fn a_page_from_this_computer_through_tailscale_goes_to_the_local_address() {
    let mut machine = Machine::new().await;
    note(&machine, Some(OWNER));
    let there = format!("http://127.0.0.1:{}/m/this?a=b", machine.address.port());
    for scheme in ["https", "http"] {
        machine.headers =
            from_owner_but(&[("x-forwarded-for", OWN[0]), ("x-forwarded-proto", scheme)]);
        let answer = machine.get("/m/this?a=b", &[GZIP]).await;
        if cfg!(target_os = "linux") {
            assert_eq!(answer.status, 307, "{scheme}");
            assert_eq!(answer.header("location"), Some(&*there), "{scheme}");
        } else {
            assert_ne!(answer.header("location"), Some(&*there), "{scheme}");
        }
    }
    // Only pages, and only where somebody needs no sign-in.
    assert_ne!(machine.get("/api/hello", &[]).await.status, 307);
    note(&machine, None);
    machine.headers = from_owner_but(&[("x-forwarded-for", OWN[0])]);
    assert_eq!(machine.get("/", &[GZIP]).await.status, 200);
}

/// On Linux, the programs of the same user. The tests are those.
#[tokio::test]
async fn the_owner_needs_no_code_on_this_computer() {
    let mut machine = Machine::new().await;
    for header in [
        PASSED_ON,
        ("x-forwarded-host", "127.0.0.1"),
        ("x-forwarded-proto", "https"),
        ("forwarded", "for=192.0.2.7"),
        ("origin", "http://evil.example"),
    ] {
        machine.headers = vec![header];
        assert_eq!(machine.sign_in().await.status, 403, "{header:?}");
    }
    machine.headers.clear();
    let answer = machine.sign_in().await;
    if !cfg!(target_os = "linux") {
        assert_eq!(answer.status, 403);
        return;
    }
    assert_eq!(answer.status, 200, "{}", answer.body);
    let token = answer.json()["token"].as_str().unwrap().to_owned();
    assert!(token.starts_with(store::OWNER), "{token}");
    assert_eq!(machine.list(&token).await.json()["owner"], true);
}

#[cfg(unix)]
fn all_rights() -> Value {
    json!({ "kill": true, "services": true, "alerts": true, "logs": true, "settings": true, "invite": true })
}

#[cfg(unix)]
#[tokio::test]
async fn a_token_of_the_owner_is_worthless_to_anybody_else() {
    let mut machine = Machine::new().await;
    note(&machine, Some(OWNER));
    machine.headers = from_owner_but(&[]);
    // Without a code, and with one.
    let answer = machine.sign_in().await;
    let without = answer.json()["token"].as_str().unwrap().to_owned();
    let with = machine.login().await;
    machine.headers = vec![PASSED_ON];
    let plain = machine.login().await;

    // Also after a restart.
    let mut machine = Machine::reopen(machine).await;
    for token in [&without, &with] {
        let bare = token.strip_prefix(store::OWNER).unwrap();
        machine.headers = vec![PASSED_ON];
        for token in [token, bare] {
            let answer = machine.list(token).await;
            assert_eq!(answer.status, 401, "{}", answer.body);
            assert_eq!(answer.json(), json!({ "error": "login" }));
            assert_eq!(machine.post("/api/logout", token, "").await.status, 401);
            let (_socket, answer) = machine.welcome(token, "this").await;
            assert_eq!(Some(answer), denied("login"));
        }
        // It is still a login, and only with its prefix.
        machine.headers = from_owner_but(&[]);
        assert_eq!(machine.list(token).await.status, 200);
        assert_eq!(machine.list(bare).await.status, 401);
        let (_socket, welcome) = machine.welcome(token, "this").await;
        assert_eq!(welcome["permissions"], all_rights());

        assert_eq!(machine.post("/api/logout", token, "").await.status, 204);
        assert_eq!(machine.list(token).await.status, 401);
    }
    // Nor can the prefix be added.
    let added = format!("{}{plain}", store::OWNER);
    assert_eq!(machine.list(&added).await.status, 401);
    assert_eq!(machine.list(&plain).await.status, 200);
}

#[tokio::test]
async fn a_socket_needs_a_token_and_a_machine() {
    let machine = Machine::new().await;
    let token = machine.login().await;
    for first in [
        r#"{"id":1,"request":{"type":"status"}}"#.to_owned(),
        hello("no"),
        hello(""),
        "hello".to_owned(),
        json!({ "type": "hello", "token": token, "more": 1 }).to_string(),
    ] {
        let mut socket = machine.socket("this").await;
        say(&mut socket, &first).await;
        assert_eq!(read(&mut socket).await, denied("login"), "{first}");
        assert_eq!(read(&mut socket).await, None);
    }
    let mut socket = machine.socket("other").await;
    say(&mut socket, &hello(&token)).await;
    assert_eq!(read(&mut socket).await, denied("unknown"));

    let api = (PathBuf::from("/nonexistent/pocketop"), Vec::new());
    let machine = Machine::running(PATIENT, api, false).await;
    let token = machine.login().await;
    let mut socket = machine.socket("this").await;
    say(&mut socket, &hello(&token)).await;
    assert_eq!(read(&mut socket).await, denied("failed"));
}

#[cfg(unix)]
#[tokio::test]
async fn welcomes_like_the_agent_with_every_right() {
    let machine = Machine::new().await;
    let token = machine.login().await;
    let mut socket = machine.socket("this").await;
    say(&mut socket, &hello(&token)).await;
    let welcome = read(&mut socket).await.unwrap();
    assert_eq!(
        welcome,
        json!({
            "type": "welcome",
            "device": "this",
            "permissions": all_rights(),
            "hostName": pocketop_core::host_name(),
            "level": pocketop_core::protocol::LEVEL
        })
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_token_from_a_link_does_all_that_the_page_can_also_after_a_restart() {
    let mut machine = Machine::new().await;
    // For a browser that is not recognised as the owner's.
    machine.headers = vec![PASSED_ON];
    let port = machine.address.port();
    let link = hand_over(&machine.dir.store(), port, LONG, None)
        .await
        .unwrap();
    let (_, code) = link.split_once("#login=").unwrap();
    let token = machine.try_login(code).await.json()["token"].clone();
    let token = token.as_str().unwrap().to_owned();
    assert!(!token.starts_with(store::OWNER), "{token}");

    let machine = Machine::reopen(machine).await;
    let (mut socket, welcome) = machine.welcome(&token, "this").await;
    assert_eq!(welcome["permissions"], all_rights());
    read(&mut socket).await.unwrap();
    for call in [
        r#"{"id":1,"request":{"type":"kill","pid":4194303,"started":1}}"#,
        r#"{"id":2,"request":{"type":"restartService","name":"a"}}"#,
        r#"{"id":3,"request":{"type":"removeRule","name":"a"}}"#,
        r#"{"id":4,"request":{"type":"setTelemetry","usage":false,"crashes":true}}"#,
    ] {
        say(&mut socket, call).await;
        assert_eq!(read_text(&mut socket).await.unwrap(), call);
    }
    // Not even with every right.
    for request in [
        r#"{"type":"forceKill","pid":4194303,"started":1}"#,
        r#"{"type":"setPermissions","device":"a","permissions":{}}"#,
        r#"{"type":"used","what":[]}"#,
        r#"{"type":"crashed","crash":{}}"#,
    ] {
        say(&mut socket, &format!(r#"{{"id":5,"request":{request}}}"#)).await;
        let reply = read(&mut socket).await.unwrap();
        assert_eq!(reply["reply"]["type"], "denied", "{request}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn messages_pass_as_they_are() {
    let odd = r#"{ "odd" :  "é 😀 \u2028" }"#;
    let script = format!("printf '%s\\n' '{odd}'\n{ECHO}");
    let machine = Machine::with(PATIENT, &script).await;
    let token = machine.login().await;
    let mut socket = machine.socket("this").await;
    say(&mut socket, &hello(&token)).await;
    assert_eq!(read(&mut socket).await.unwrap()["type"], "welcome");
    assert_eq!(read_text(&mut socket).await.unwrap(), odd);
    read(&mut socket).await.unwrap();

    for call in [
        r#"{"id":1,"request":{"type":"status"}}"#,
        r#"{"id":2,"request":{"type":"telemetry"}}"#,
        r#"{"id":3,"request":{"type":"alerts"}}"#,
        // For sharing this computer. `pocketop api` lets a user give no rights.
        r#"{"id":5,"request":{"type":"devices"}}"#,
        r#"{"id":6,"request":{"type":"revoke","device":"a"}}"#,
        r#"{"id":4,"request":{"type":"logs","query":{"service":null,"after":null,"before":null,"limit":5,"severity":null,"search":null}}}"#,
    ] {
        say(&mut socket, call).await;
        assert_eq!(read_text(&mut socket).await.unwrap(), call);
    }

    // What is for the computer itself, with every right.
    let all = all_rights().to_string();
    let refused = [
        r#"{"type":"forceKill","pid":1,"started":1}"#.to_owned(),
        format!(r#"{{"type":"setPermissions","device":"a","permissions":{all}}}"#),
        r#"{"type":"used","what":[]}"#.to_owned(),
        r#"{"type":"crashed","crash":{}}"#.to_owned(),
    ];
    for (id, request) in refused.iter().enumerate() {
        say(
            &mut socket,
            &format!(r#"{{"id":{id},"request":{request}}}"#),
        )
        .await;
        let reply = read(&mut socket).await.unwrap();
        assert_eq!(
            reply,
            json!({ "type": "reply", "id": id, "reply": { "type": "denied" } }),
            "{request}"
        );
    }

    // A second line must not get to the child inside a call that is fine.
    let kill = r#"{"id":9,"request":{"type":"forceKill","pid":1,"started":1}}"#;
    let smuggled = format!("{{\"id\":8,\"request\":{{\"type\":\"status\"}},\"more\":\n{kill}\n}}");
    say(&mut socket, &smuggled).await;
    let status = r#"{"id":8,"request":{"type":"status"}}"#;
    assert_eq!(read_text(&mut socket).await.unwrap(), status);
    // Nothing else has reached the child.
    say(&mut socket, r#"{"id":10,"request":{"type":"devicesx"}}"#).await;
    assert_eq!(read(&mut socket).await, None);
}

#[cfg(unix)]
#[tokio::test]
async fn what_is_no_call_ends_the_connection() {
    let machine = Machine::new().await;
    let token = machine.login().await;
    let large = format!(
        r#"{{"id":1,"request":{{"type":"restartService","name":"{}"}}}}"#,
        "a".repeat(70_000)
    );
    for bad in [
        Frame::text("hello"),
        Frame::text("{}"),
        Frame::text(r#"{"id":1,"request":{"type":"selfDestruct"}}"#),
        Frame::text(r#"{"id":-1,"request":{"type":"status"}}"#),
        Frame::binary(&b"{}"[..]),
        Frame::text(large),
    ] {
        let (mut socket, pid) = machine.live(&token).await;
        socket.send(bad.clone()).await.unwrap();
        assert_eq!(read(&mut socket).await, None, "{:.80}", bad.to_string());
        is_gone(pid).await;
    }
    // Before the hello, much less is taken.
    let mut socket = machine.socket("this").await;
    say(&mut socket, &hello(&"a".repeat(5000))).await;
    assert_eq!(read(&mut socket).await, None);
}

#[cfg(unix)]
#[tokio::test]
async fn the_child_and_the_socket_end_together() {
    let large = "a".repeat(3_000_000);
    let script = format!(
        "echo \"{{\\\"pid\\\":$$}}\"\nhead -c 3000000 /dev/zero | tr '\\0' a; echo\n\
         {}",
        ECHO.replace(r#"echo "{\"pid\":$$}""#, "")
    );
    let mut machine = Machine::with(PATIENT, &script).await;
    let token = machine.login().await;
    let why = r#"{"id":1,"request":{"type":"why"}}"#;

    // A long line passes in one piece.
    let (mut socket, pid) = machine.live(&token).await;
    assert_eq!(read_text(&mut socket).await.unwrap(), large);
    say(&mut socket, why).await;
    assert_eq!(read(&mut socket).await, None, "the child has ended");
    is_gone(pid).await;

    let (socket, pid) = machine.live(&token).await;
    drop(socket);
    is_gone(pid).await;

    let (mut socket, pid) = machine.live(&token).await;
    socket.close(None).await.unwrap();
    is_gone(pid).await;

    // With the server.
    let (mut socket, pid) = machine.live(&token).await;
    assert_eq!(read_text(&mut socket).await.unwrap(), large);
    machine.stop.take().unwrap().send(()).unwrap();
    assert_eq!(read(&mut socket).await, None);
    timeout(LONG, &mut machine.task).await.unwrap().unwrap();
    // SAFETY: signal 0 only asks whether the process is there.
    assert_ne!(unsafe { libc::kill(pid, 0) }, 0, "ended before the server");
}

#[cfg(unix)]
#[tokio::test]
async fn a_browser_that_does_not_read_is_dropped() {
    let times = Times {
        send: SHORT,
        ..PATIENT
    };
    let script = format!("echo \"{{\\\"pid\\\":$$}}\"\nexec yes {}", "a".repeat(1000));
    let machine = Machine::with(times, &script).await;
    let token = machine.login().await;
    let (socket, pid) = machine.live(&token).await;
    is_gone(pid).await;
    drop(socket);
}

#[cfg(unix)]
#[tokio::test]
async fn a_silent_browser_is_dropped() {
    let times = Times {
        silence: SHORT,
        ping: SHORT / 4,
        ..PATIENT
    };
    let machine = Machine::with(times, ECHO).await;
    let token = machine.login().await;
    let (mut socket, pid) = machine.live(&token).await;
    // It answers pings only while it reads, so it is silent.
    is_gone(pid).await;
    assert_eq!(read(&mut socket).await, None);
}

#[tokio::test]
async fn limits_the_time_and_the_number_of_connections() {
    let times = Times {
        request: SHORT,
        hello: SHORT,
        ..PATIENT
    };
    let machine = Machine::with(times, ECHO).await;
    // Half a request, and nothing at all.
    for start in ["GET / HTTP/1.1\r\nHost:", ""] {
        let mut stream = TcpStream::connect(machine.address).await.unwrap();
        stream.write_all(start.as_bytes()).await.unwrap();
        let read = timeout(LONG, stream.read(&mut [0; 16])).await.unwrap();
        assert!(matches!(read, Ok(0) | Err(_)));
    }
    let mut socket = machine.socket("this").await;
    assert_eq!(read(&mut socket).await, None, "no hello");

    // As much as is taken and not the end of it. More would be left unread, and could cost the
    // answer.
    let mut large = "GET / HTTP/1.1\r\nHost: a\r\nX: ".to_owned();
    large += &"a".repeat((16 << 10) - large.len());
    assert_eq!(machine.send(large.as_bytes()).await.status, 431);

    raise_open_files();
    let machine = Machine::new().await;
    let mut idle = Vec::new();
    for _ in 0..MAX_CONNECTIONS {
        idle.push(TcpStream::connect(machine.address).await.unwrap());
    }
    let waiting = machine.get("/api/hello", &[]);
    tokio::pin!(waiting);
    assert!(timeout(SHORT / 2, &mut waiting).await.is_err());
    idle.pop();
    assert_eq!(timeout(LONG, waiting).await.unwrap().status, 200);
}

#[cfg(unix)]
#[tokio::test]
async fn at_most_so_many_are_live() {
    raise_open_files();
    let machine = Machine::new().await;
    let token = machine.login().await;
    let mut live = Vec::new();
    for _ in 0..MAX_LIVE {
        live.push(machine.live(&token).await);
    }
    let mut socket = machine.socket("this").await;
    say(&mut socket, &hello(&token)).await;
    assert_eq!(read(&mut socket).await, denied("limit"));

    let (socket, pid) = live.pop().unwrap();
    drop(socket);
    is_gone(pid).await;
    // The place is free right after the child is gone, but not before.
    sleep(SHORT).await;
    machine.live(&token).await;
}

#[test]
fn names_only_known_browsers() {
    let name = |agent: &str| {
        let mut headers = hyper::HeaderMap::new();
        headers.insert("user-agent", agent.parse().unwrap());
        crate::http::browser(&headers)
    };
    for (agent, expected) in [
        (
            "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
            "Firefox on Linux",
        ),
        (
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like \
             Gecko) Version/19.0 Safari/605.1.15",
            "Safari on macOS",
        ),
        (
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/140.0 Safari/537.36 Edg/140.0",
            "Edge on Windows",
        ),
        (
            "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/140.0 Mobile Safari/537.36",
            "Chrome on Android",
        ),
        (
            "curl/8.0 \u{9}evil",
            "an unknown browser on an unknown system",
        ),
    ] {
        assert_eq!(name(agent), expected, "{agent}");
    }
}
