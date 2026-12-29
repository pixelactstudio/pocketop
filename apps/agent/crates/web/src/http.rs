//! One HTTP connection: the files of the page, the login, and the way to the WebSocket.

use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{self, HeaderMap, HeaderName, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::upgrade::OnUpgrade;
use hyper::{Method, Request, Response, StatusCode, Uri};
use hyper_util::rt::TokioIo;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::net::TcpStream;
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::handshake::server::create_response;

use crate::dial::Reason;
use crate::link::clean;
use crate::machines::{self, Machine, NotPaired};
use crate::store::{self, Login};
use crate::{Files, Server, live, say, since_boot};

/// Bytes of the request line and the headers together, and of a body.
const MAX_HEAD: usize = 16 << 10;
const MAX_BODY: usize = 4 << 10;
/// A pairing link can have several addresses.
const MAX_MACHINE_BODY: usize = 8 << 10;

/// On every answer.
const HEADERS: [(&str, &str); 5] = [
    (
        "content-security-policy",
        "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
         font-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'none'",
    ),
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "no-referrer"),
    ("cross-origin-resource-policy", "same-origin"),
    ("cross-origin-opener-policy", "same-origin"),
];

/// The answer to `GET /api/hello`.
#[derive(Serialize, Deserialize)]
pub struct Hello {
    /// The version.
    pub pocketop: String,
    /// Only when asked with a nonce. See [`crate::store::Store::proof`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
    /// Also only with a nonce: this server starts with the login.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Code {
    code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    link: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Name {
    name: String,
}

type Body = Full<Bytes>;
/// A WebSocket that is about to start, and the machine it asks for.
type Upgrade = Mutex<Option<(OnUpgrade, String)>>;

/// The connection keeps its place until it ends, also as a WebSocket.
pub async fn connection(server: Arc<Server>, stream: TcpStream, _place: OwnedSemaphorePermit) {
    let _ = stream.set_nodelay(true);
    let upgrade = Upgrade::default();
    let (shared, wanted) = (&*server, &upgrade);
    let service = service_fn(move |request| async move {
        Ok::<_, Infallible>(answer(shared, wanted, request).await)
    });
    let served = http1::Builder::new()
        .max_buf_size(MAX_HEAD)
        .serve_connection(TokioIo::new(stream), service)
        .with_upgrades();
    // One limit for a request that comes slowly, for an answer that is read slowly, and for a
    // connection that says nothing. Problems are not worth a line: the browser shows them.
    tokio::select! {
        served = timeout(server.times.request, served) => {
            if !matches!(served, Ok(Ok(()))) {
                return;
            }
        }
        () = server.stopped() => return,
    }
    let upgrade = upgrade.lock().unwrap().take();
    if let Some((upgrade, machine)) = upgrade
        && let Ok(stream) = upgrade.await
    {
        let _ = live::talk(&server, TokioIo::new(stream), &machine).await;
    }
}

async fn answer(server: &Server, upgrade: &Upgrade, request: Request<Incoming>) -> Response<Body> {
    let mut response = route(server, upgrade, request).await;
    let status = response.status();
    let headers = response.headers_mut();
    for (name, value) in HEADERS {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    }
    // One request per connection, so that the time limit holds for each one.
    if status != StatusCode::SWITCHING_PROTOCOLS {
        headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
    }
    response
}

async fn route(
    server: &Server,
    upgrade: &Upgrade,
    mut request: Request<Incoming>,
) -> Response<Body> {
    // Before all else, so that nothing of the page goes over plain HTTP to another device.
    if is_plain_from_elsewhere(request.headers()) {
        return to_https(server, request.method(), request.uri());
    }
    let path = request.uri().path().to_owned();
    let method = request.method().clone();
    // For HEAD, hyper leaves out the body itself.
    let is_read = method == Method::GET || method == Method::HEAD;
    if !path.starts_with("/api/") {
        return if is_read {
            let from_link = request
                .uri()
                .query()
                .is_some_and(|query| query.starts_with("new="));
            let mut response = file(server.files, &path, request.headers());
            if from_link {
                // See `link`.
                let clear = HeaderName::from_static("clear-site-data");
                set(&mut response, clear, "\"cache\"");
            }
            response
        } else {
            wrong_method("GET, HEAD")
        };
    }

    let rest = path.strip_prefix("/api/machines/");
    let live = rest.and_then(|rest| rest.strip_suffix("/live"));
    let one = rest.filter(|id| !id.contains('/'));
    let takes = match path.as_str() {
        "/api/login" | "/api/logout" => "POST",
        "/api/hello" => "GET, HEAD",
        "/api/machines" => "GET, HEAD, POST",
        _ if live.is_some() => "GET, HEAD",
        _ if one.is_some() => "PATCH, DELETE",
        _ => return empty(StatusCode::NOT_FOUND),
    };
    if !takes.split(", ").any(|one| one == method.as_str()) {
        return wrong_method(takes);
    }
    // Browsers say which page sends these. Only the one from here has any business with them.
    if (!is_read || live.is_some()) && !is_same_origin(request.headers()) {
        return error(StatusCode::FORBIDDEN, "origin");
    }

    if let Some(machine) = live {
        // A browser cannot send headers with a WebSocket, so its token comes in the first message.
        let on_upgrade = hyper::upgrade::on(&mut request);
        return match create_response(&request.map(drop)) {
            Ok(response) => {
                *upgrade.lock().unwrap() = Some((on_upgrade, machine.to_owned()));
                response.map(|()| Body::default())
            }
            Err(_) => error(StatusCode::BAD_REQUEST, "request"),
        };
    }
    match path.as_str() {
        "/api/hello" => {
            let nonce = request.uri().query().and_then(|q| q.strip_prefix("nonce="));
            let hello = Hello {
                pocketop: env!("CARGO_PKG_VERSION").into(),
                proof: nonce.and_then(|nonce| server.store.proof(server.port, nonce).ok()),
                always: nonce.is_some() && server.always,
            };
            return json(StatusCode::OK, &hello);
        }
        "/api/login" => return login(server, request).await,
        _ => {}
    }

    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok()?.strip_prefix("Bearer "));
    let Some(token) = token else {
        return error(StatusCode::UNAUTHORIZED, "login");
    };
    match server.store.knows(token) {
        Ok(true) => {}
        Ok(false) => return error(StatusCode::UNAUTHORIZED, "login"),
        Err(problem) => return broken(&problem),
    }
    let rights = server.rights(token);
    if path == "/api/logout" {
        server.fresh.lock().unwrap().remove(&store::hash(token));
        if let Err(problem) = server.store.logout(token) {
            return broken(&problem);
        }
        // Its connections look again whether they may stay.
        server.changed.send_modify(|_| {});
        return empty(StatusCode::NO_CONTENT);
    }
    if is_read {
        return match server.store.machines() {
            Ok(others) => {
                let mut machines = vec![json!({ "id": live::THIS, "name": server.host_name })];
                machines.extend(others.iter().map(Machine::public));
                let body = json!({
                    "fresh": rights.fresh,
                    "control": rights.control.is_some(),
                    "machines": machines,
                });
                json(StatusCode::OK, &body)
            }
            Err(problem) => broken(&problem),
        };
    }
    // What is left changes which machines the page has.
    if !rights.fresh {
        return error(StatusCode::FORBIDDEN, "old");
    }
    match one {
        None => add(server, request).await,
        Some(id) if method == Method::PATCH => {
            let id = id.to_owned();
            rename(server, request, &id).await
        }
        Some(id) => remove(server, id),
    }
}

/// Whether the request comes over plain HTTP and not from this computer, as for who typed its short
/// name. Tailscale keeps the host, says where it passes each request on from, says `https` only
/// after TLS, and drops what the browser said about that. What is not known counts as plain.
fn is_plain_from_elsewhere(headers: &HeaderMap) -> bool {
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let name = host.map(|host| host.split_once(':').map_or(host, |(name, _)| name));
    let is_here = name.is_some_and(|name| {
        name == "127.0.0.1"
            || name.eq_ignore_ascii_case("localhost")
            || name.to_ascii_lowercase().ends_with(".localhost")
    }) && !headers.contains_key("x-forwarded-host");
    let is_https = headers
        .get("x-forwarded-proto")
        .is_some_and(|scheme| scheme == "https");
    !is_here && !is_https
}

/// The page is only given with HTTPS. Over plain HTTP, whoever answers for the short name while
/// Tailscale is off would have the same address as the page, and could read the login or leave a
/// script behind. So such a request only learns where HTTPS is. That never comes from the request.
fn to_https(server: &Server, method: &Method, uri: &Uri) -> Response<Body> {
    if !matches!(*method, Method::GET | Method::HEAD) || uri.path().starts_with("/api/") {
        return error(StatusCode::FORBIDDEN, "https");
    }
    // After the address of this computer, so `//other` stays a path here.
    let path = uri.path_and_query().map(|path| path.as_str());
    let path = path.filter(|path| path.starts_with('/')).unwrap_or("/");
    let location = server
        .store
        .noted_address()
        .and_then(|address| HeaderValue::from_str(&format!("{address}{path}")).ok());
    let Some(location) = location else {
        let sentence = "Run `pocketop web --tailscale on` on the computer of this page.";
        return text(StatusCode::NOT_FOUND, sentence);
    };
    let mut response = empty(StatusCode::TEMPORARY_REDIRECT);
    response.headers_mut().insert(header::LOCATION, location);
    set(&mut response, header::CACHE_CONTROL, "no-store");
    response
}

async fn add(server: &Server, request: Request<Incoming>) -> Response<Body> {
    let Link { link } = match body(request, MAX_MACHINE_BODY).await {
        Ok(link) => link,
        Err(problem) => return problem,
    };
    match machines::pair(server, &link).await {
        Ok(machine) => json(StatusCode::OK, &machine.public()),
        Err(NotPaired::Own) => {
            let machine = json!({ "id": live::THIS, "name": server.host_name });
            let body = json!({ "error": "known", "machine": machine });
            json(StatusCode::CONFLICT, &body)
        }
        Err(NotPaired::Refused(reason)) => {
            let status = if reason == Reason::Link {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::BAD_GATEWAY
            };
            json(status, &json!({ "error": reason }))
        }
        Err(NotPaired::State(problem)) => broken(&problem),
    }
}

async fn rename(server: &Server, request: Request<Incoming>, id: &str) -> Response<Body> {
    let Name { name } = match body(request, MAX_MACHINE_BODY).await {
        Ok(name) => name,
        Err(problem) => return problem,
    };
    let name = clean(&name);
    if name.is_empty() {
        return error(StatusCode::BAD_REQUEST, "name");
    }
    match server.store.rename_machine(id, &name) {
        Ok(true) => empty(StatusCode::NO_CONTENT),
        Ok(false) => error(StatusCode::NOT_FOUND, "unknown"),
        Err(problem) => broken(&problem),
    }
}

fn remove(server: &Server, id: &str) -> Response<Body> {
    match server.store.forget_machine(id) {
        Ok(true) => {
            // Its connections look again whether they may stay.
            server.changed.send_modify(|_| {});
            empty(StatusCode::NO_CONTENT)
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "unknown"),
        Err(problem) => broken(&problem),
    }
}

/// The JSON of a request, or the answer that says what is wrong with it.
async fn body<T: DeserializeOwned>(
    request: Request<Incoming>,
    most: usize,
) -> Result<T, Response<Body>> {
    let Ok(body) = Limited::new(request.into_body(), most).collect().await else {
        return Err(error(StatusCode::PAYLOAD_TOO_LARGE, "size"));
    };
    serde_json::from_slice(&body.to_bytes()).map_err(|_| error(StatusCode::BAD_REQUEST, "request"))
}

async fn login(server: &Server, request: Request<Incoming>) -> Response<Body> {
    let browser = browser(request.headers());
    let Code { code } = match body(request, MAX_BODY).await {
        Ok(code) => code,
        Err(problem) => return problem,
    };
    match server.store.login(&code, server.times.code) {
        Ok(Some(Login { token, control })) => {
            let until = control.then(|| since_boot() + server.times.control);
            let mut fresh = server.fresh.lock().unwrap();
            fresh.insert(store::hash(&token), until);
            drop(fresh);
            say(&format!("Signed in: {browser}"));
            json(StatusCode::OK, &json!({ "token": token }))
        }
        Ok(None) => error(StatusCode::FORBIDDEN, "code"),
        Err(problem) => broken(&problem),
    }
}

/// Whether the request comes from the page that is served here: browsers say in `Origin` where
/// it comes from.
fn is_same_origin(headers: &HeaderMap) -> bool {
    let only = |name| {
        let mut values = headers.get_all(name).iter();
        let value = values.next()?.to_str().ok()?;
        values.next().is_none().then_some(value)
    };
    let (Some(origin), Some(host)) = (only(header::ORIGIN), only(header::HOST)) else {
        return false;
    };
    origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .is_some_and(|origin| origin.eq_ignore_ascii_case(host))
}

/// Such as `Firefox on Linux`. Only known names, because anyone can send anything.
pub fn browser(headers: &HeaderMap) -> String {
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let known = |names: &[(&str, &'static str)]| {
        let found = names.iter().find(|(mark, _)| agent.contains(mark));
        found.map(|(_, name)| *name)
    };
    // Most browsers also claim to be one that comes further down.
    let browser = known(&[
        ("Edg", "Edge"),
        ("OPR/", "Opera"),
        ("Vivaldi/", "Vivaldi"),
        ("SamsungBrowser/", "Samsung Internet"),
        ("Firefox/", "Firefox"),
        ("FxiOS/", "Firefox"),
        ("CriOS/", "Chrome"),
        ("Chrome/", "Chrome"),
        ("Safari/", "Safari"),
    ]);
    let system = known(&[
        ("Android", "Android"),
        ("iPhone", "iOS"),
        ("iPad", "iPadOS"),
        ("Windows", "Windows"),
        ("Mac OS X", "macOS"),
        ("CrOS", "ChromeOS"),
        ("Linux", "Linux"),
    ]);
    format!(
        "{} on {}",
        browser.unwrap_or("an unknown browser"),
        system.unwrap_or("an unknown system")
    )
}

/// The page has no service worker. One that asks for its script is from somebody else who had the
/// port, and could show its own page for ever. This one takes its place and removes itself.
const NO_WORKER: &str = "addEventListener('install', () => skipWaiting());
addEventListener('activate', (event) => event.waitUntil(registration.unregister()));
";

/// A file of the page. Other paths are pages of it, which its own router shows.
fn file(files: Files, path: &str, headers: &HeaderMap) -> Response<Body> {
    if headers.contains_key("service-worker") {
        let mut response = respond(StatusCode::OK, NO_WORKER.into());
        set(
            &mut response,
            header::CONTENT_TYPE,
            "text/javascript; charset=utf-8",
        );
        set(&mut response, header::CACHE_CONTROL, "no-store");
        return response;
    }
    let find = |path: &str| files.iter().find(|(name, ..)| *name == path);
    let found = find(path).or_else(|| {
        let is_asset = path.starts_with("/assets/");
        (!is_asset).then(|| find("/index.html")).flatten()
    });
    let Some(&(name, kind, content)) = found else {
        return empty(StatusCode::NOT_FOUND);
    };
    let takes_gzip = headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|one| {
            one.split(';')
                .next()
                .is_some_and(|name| name.trim() == "gzip")
        });
    if !takes_gzip {
        let sentence = "The page is only here compressed with gzip, which every browser takes.";
        return text(StatusCode::NOT_ACCEPTABLE, sentence);
    }
    // Their names change with their content.
    let cache = if name.starts_with("/assets/") {
        "max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut response = respond(StatusCode::OK, Bytes::from_static(content));
    set(&mut response, header::CONTENT_TYPE, kind);
    set(&mut response, header::CONTENT_ENCODING, "gzip");
    set(&mut response, header::CACHE_CONTROL, cache);
    response
}

fn respond(status: StatusCode, body: Bytes) -> Response<Body> {
    let mut response = Response::new(Full::new(body));
    *response.status_mut() = status;
    response
}

fn set(response: &mut Response<Body>, name: HeaderName, value: &'static str) {
    response
        .headers_mut()
        .insert(name, HeaderValue::from_static(value));
}

fn empty(status: StatusCode) -> Response<Body> {
    respond(status, Bytes::new())
}

/// One sentence for a person, where the page is not there to say it.
fn text(status: StatusCode, sentence: &'static str) -> Response<Body> {
    let mut response = respond(status, sentence.into());
    set(
        &mut response,
        header::CONTENT_TYPE,
        "text/plain; charset=utf-8",
    );
    response
}

fn json(status: StatusCode, value: &impl Serialize) -> Response<Body> {
    let body = serde_json::to_vec(value).unwrap_or_default();
    let mut response = respond(status, body.into());
    set(&mut response, header::CONTENT_TYPE, "application/json");
    set(&mut response, header::CACHE_CONTROL, "no-store");
    response
}

fn error(status: StatusCode, what: &str) -> Response<Body> {
    json(status, &json!({ "error": what }))
}

fn wrong_method(allowed: &'static str) -> Response<Body> {
    let mut response = empty(StatusCode::METHOD_NOT_ALLOWED);
    set(&mut response, header::ALLOW, allowed);
    response
}

/// The file with the logins cannot be used. The terminal says why.
fn broken(problem: &str) -> Response<Body> {
    eprintln!("pocketop: {problem}");
    error(StatusCode::INTERNAL_SERVER_ERROR, "state")
}
