//! One HTTP connection: the files of the page, the login, and the way to the WebSocket.

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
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
use crate::store::{self, Tailnet};
use crate::{Files, Server, found, live, say, ssh};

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

/// Without a code, only for the owner.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Code {
    code: Option<String>,
}

/// What `POST /api/machines` adds. Exactly one of them.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Add {
    Link(String),
    /// A `host` of `GET /api/found`.
    Tailscale(String),
    /// A destination of SSH.
    Ssh(String),
    /// This computer, after it was left out.
    This(bool),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Name {
    name: String,
}

type Body = Full<Bytes>;
/// A WebSocket that is about to start, the machine it asks for, and the headers that asked.
type Upgrade = Mutex<Option<(OnUpgrade, String, HeaderMap)>>;

/// The connection keeps its place until it ends, also as a WebSocket.
pub async fn connection(
    server: Arc<Server>,
    stream: TcpStream,
    peer: SocketAddr,
    _place: OwnedSemaphorePermit,
) {
    let _ = stream.set_nodelay(true);
    let upgrade = Upgrade::default();
    let (shared, wanted) = (&*server, &upgrade);
    let service = service_fn(move |request| async move {
        Ok::<_, Infallible>(answer(shared, wanted, peer, request).await)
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
    if let Some((upgrade, machine, headers)) = upgrade
        && let Ok(stream) = upgrade.await
    {
        let _ = live::talk(&server, TokioIo::new(stream), &machine, &headers, peer).await;
    }
}

async fn answer(
    server: &Server,
    upgrade: &Upgrade,
    peer: SocketAddr,
    request: Request<Incoming>,
) -> Response<Body> {
    let mut response = route(server, upgrade, peer, request).await;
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
    peer: SocketAddr,
    mut request: Request<Incoming>,
) -> Response<Body> {
    if let Some(response) = to_this_computer(server, &request) {
        return response;
    }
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
        "/api/hello" | "/api/found" => "GET, HEAD",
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
        let headers = request.headers().clone();
        let on_upgrade = hyper::upgrade::on(&mut request);
        return match create_response(&request.map(drop)) {
            Ok(response) => {
                *upgrade.lock().unwrap() = Some((on_upgrade, machine.to_owned(), headers));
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
        "/api/login" => return login(server, peer, request).await,
        _ => {}
    }

    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok()?.strip_prefix("Bearer "));
    let Some(token) = token else {
        return error(StatusCode::UNAUTHORIZED, "login");
    };
    match is_login(server, token, request.headers(), peer) {
        Ok(true) => {}
        Ok(false) => return error(StatusCode::UNAUTHORIZED, "login"),
        Err(problem) => return broken(&problem),
    }
    if path == "/api/logout" {
        if let Err(problem) = server.store.logout(token) {
            return broken(&problem);
        }
        // Its connections look again whether they may stay.
        server.changed.send_modify(|_| {});
        return empty(StatusCode::NO_CONTENT);
    }
    if path == "/api/found" {
        return match found::all(server).await {
            Ok(found) => json(StatusCode::OK, &found),
            Err(problem) => broken(&problem),
        };
    }
    if is_read {
        return match list(server) {
            Ok(machines) => {
                let body = json!({
                    "owner": is_owner(server, request.headers(), peer),
                    "computer": server.host_name,
                    "machines": machines,
                });
                json(StatusCode::OK, &body)
            }
            Err(problem) => broken(&problem),
        };
    }
    // What is left changes which machines the page has.
    match one {
        None => add(server, request).await,
        Some(id) if method == Method::PATCH => {
            let id = id.to_owned();
            rename(server, request, &id).await
        }
        Some(live::THIS) => match server.store.hide(true) {
            Ok(_) => empty(StatusCode::NO_CONTENT),
            Err(problem) => broken(&problem),
        },
        Some(id) => remove(server, id),
    }
}

/// Whether the request comes over plain HTTP and not from this computer, as for who typed its short
/// name. Tailscale keeps the host, says where it passes each request on from, says `https` only
/// after TLS, and drops what the browser said about that. What is not known counts as plain.
fn is_plain_from_elsewhere(headers: &HeaderMap) -> bool {
    let is_https = headers
        .get("x-forwarded-proto")
        .is_some_and(|scheme| scheme == "https");
    !is_here(headers) && !is_https
}

/// Whether the request is for a name of this computer, and nothing says that it passed it on.
fn is_here(headers: &HeaderMap) -> bool {
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let name = host.map(|host| host.split_once(':').map_or(host, |(name, _)| name));
    name.is_some_and(|name| {
        name == "127.0.0.1"
            || name.eq_ignore_ascii_case("localhost")
            || name.to_ascii_lowercase().ends_with(".localhost")
    }) && !headers.contains_key("x-forwarded-host")
}

/// Whether the token is a login for this request. One of the owner only works for the owner: who
/// had the port while the server was off can have read it. Both HTTP and the WebSocket ask here.
pub fn is_login(
    server: &Server,
    token: &str,
    headers: &HeaderMap,
    peer: SocketAddr,
) -> Result<bool, String> {
    if token.starts_with(store::OWNER) && !is_owner(server, headers, peer) {
        return Ok(false);
    }
    server.knows(token)
}

/// Whether the request is the owner's, who needs no sign-in: from another of their devices through
/// Tailscale, or from their own user on this computer. See docs/security.md.
fn is_owner(server: &Server, headers: &HeaderMap, peer: SocketAddr) -> bool {
    if is_here(headers) {
        let passed_on = ["x-forwarded-for", "x-forwarded-proto", "forwarded"];
        return !passed_on.iter().any(|name| headers.contains_key(*name))
            && runs_as(peer, server.port, &[]) == Some(true);
    }
    // Tailscale runs as root or as the user. Anyone else here who connects can make its headers up.
    is_from_owner_in_tailnet(server, headers) && runs_as(peer, server.port, &[0]) != Some(false)
}

/// Whether `tailscale serve` passes this on with HTTPS from a device of the owner. It drops what a
/// client says in the headers of Tailscale, and names the user of the device. A device with tags
/// has none. Not from this computer: every user and program here can open its address in the
/// tailnet, and Tailscale names the owner for all of them.
fn is_from_owner_in_tailnet(server: &Server, headers: &HeaderMap) -> bool {
    let Some(Tailnet {
        address,
        owner: Some(owner),
        own,
        ..
    }) = server.store.tailnet()
    else {
        return false;
    };
    // Another proxy that was put in front may pass on what a client made up.
    let is_for_there = only(headers, "host")
        .zip(address.strip_prefix("https://"))
        .is_some_and(|(asked, noted)| asked.eq_ignore_ascii_case(noted));
    is_for_there
        && only(headers, "x-forwarded-proto") == Some("https")
        && only(headers, "tailscale-user-login") == Some(owner.as_str())
        && !headers.contains_key("tailscale-funnel-request")
        && passed_on_from(headers).is_some_and(|from| !own.contains(&from))
}

/// Whether this system says whose a connection is, so that the owner needs no link on this
/// computer.
pub const KNOWS_OWNER: bool = cfg!(target_os = "linux");

/// Whether the program at the other end of the connection runs as the user of this server, or as
/// one of `others`. Only Linux says whose a connection is.
fn runs_as(peer: SocketAddr, port: u16, others: &[u32]) -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        let user = std::fs::read_to_string("/proc/net/tcp")
            .ok()
            .and_then(|table| user_in(&table, peer, port));
        // SAFETY: geteuid cannot fail and touches no memory.
        let own = unsafe { libc::geteuid() };
        Some(user.is_some_and(|user| user == own || others.contains(&user)))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (peer, port, others);
        None
    }
}

/// The user of the other end of a connection from `peer` to `port` of 127.0.0.1, from the text of
/// `/proc/net/tcp`. The line of that end has the two in this order. The line of the server has them
/// the other way round.
#[cfg(any(target_os = "linux", test))]
fn user_in(table: &str, peer: SocketAddr, port: u16) -> Option<u32> {
    use std::net::Ipv4Addr;

    // The table writes an address as the number that its bytes are in memory.
    let written =
        |ip: Ipv4Addr, port: u16| format!("{:08X}:{port:04X}", u32::from_ne_bytes(ip.octets()));
    let SocketAddr::V4(peer) = peer else {
        return None;
    };
    let from = written(*peer.ip(), peer.port());
    let to = written(Ipv4Addr::LOCALHOST, port);
    table.lines().find_map(|line| {
        let mut fields = line.split_ascii_whitespace().skip(1);
        // Only an open one, state 01: one that is closed counts as of user 0.
        if fields.next()? != from || fields.next()? != to || fields.next()? != "01" {
            return None;
        }
        // The queues, the timer and the retransmits stand before it.
        fields.nth(3)?.parse().ok()
    })
}

/// The page is only given with HTTPS. Over plain HTTP, whoever answers for the short name while
/// Tailscale is off would have the same address as the page, and could read the login or leave a
/// script behind. So such a request only learns where HTTPS is. That never comes from the request.
fn to_https(server: &Server, method: &Method, uri: &Uri) -> Response<Body> {
    if !matches!(*method, Method::GET | Method::HEAD) || uri.path().starts_with("/api/") {
        return error(StatusCode::FORBIDDEN, "https");
    }
    let there = server
        .store
        .tailnet()
        .and_then(|tailnet| redirect(&tailnet.address, uri));
    there.unwrap_or_else(|| {
        let sentence = "Run `pocketop web --tailscale on` on the computer of this page.";
        text(StatusCode::NOT_FOUND, sentence)
    })
}

/// A browser on this computer that opens the page through Tailscale is sent to the local address.
/// There it needs no sign-in only if it runs as the user of the server, see [`is_owner`].
fn to_this_computer(server: &Server, request: &Request<Incoming>) -> Option<Response<Body>> {
    let is_read = matches!(*request.method(), Method::GET | Method::HEAD);
    if !KNOWS_OWNER || !is_read || request.uri().path().starts_with("/api/") {
        return None;
    }
    let from = passed_on_from(request.headers())?;
    let tailnet = server.store.tailnet()?;
    if tailnet.owner.is_none() || !tailnet.own.contains(&from) {
        return None;
    }
    redirect(&format!("http://127.0.0.1:{}", server.port), request.uri())
}

/// Sends to the same path at `address`, which never comes from the request.
fn redirect(address: &str, uri: &Uri) -> Option<Response<Body>> {
    // After the address, so `//other` stays a path there.
    let path = uri.path_and_query().map(|path| path.as_str());
    let path = path.filter(|path| path.starts_with('/')).unwrap_or("/");
    let location = HeaderValue::from_str(&format!("{address}{path}")).ok()?;
    let mut response = empty(StatusCode::TEMPORARY_REDIRECT);
    response.headers_mut().insert(header::LOCATION, location);
    set(&mut response, header::CACHE_CONTROL, "no-store");
    Some(response)
}

/// Where Tailscale, or another proxy, says that it got the request from.
fn passed_on_from(headers: &HeaderMap) -> Option<IpAddr> {
    only(headers, "x-forwarded-for")?.parse().ok()
}

/// This computer, as the page lists it.
fn this(server: &Server) -> serde_json::Value {
    json!({ "id": live::THIS, "name": server.host_name })
}

fn list(server: &Server) -> Result<Vec<serde_json::Value>, String> {
    let hidden = server.store.is_hidden()?;
    let mut machines: Vec<_> = (!hidden).then(|| this(server)).into_iter().collect();
    machines.extend(server.store.machines()?.iter().map(Machine::public));
    Ok(machines)
}

async fn add(server: &Server, request: Request<Incoming>) -> Response<Body> {
    let what = match body(request, MAX_MACHINE_BODY).await {
        Ok(what) => what,
        Err(problem) => return problem,
    };
    let added = match what {
        Add::Link(link) => machines::pair(server, &link).await,
        Add::Tailscale(host) => machines::join(server, &host).await,
        // Whether it works shows on the live connection, where SSH can ask.
        Add::Ssh(destination) => {
            let Some(to) = ssh::destination(&destination) else {
                return error(StatusCode::BAD_REQUEST, "destination");
            };
            return match server.add_ssh(&destination, &clean(to.host)) {
                Ok((machine, is_waiting)) => {
                    let mut body = machine.public();
                    if is_waiting {
                        body["waiting"] = json!(true);
                    }
                    json(StatusCode::OK, &body)
                }
                Err(problem) => broken(&problem),
            };
        }
        Add::This(true) => {
            return match server.store.hide(false) {
                Ok(_) => json(StatusCode::OK, &this(server)),
                Err(problem) => broken(&problem),
            };
        }
        Add::This(false) => return error(StatusCode::BAD_REQUEST, "request"),
    };
    match added {
        Ok(machine) => json(StatusCode::OK, &machine.public()),
        // It comes back when it was left out. Else it is there already.
        Err(NotPaired::Own) => match server.store.hide(false) {
            Ok(true) => json(StatusCode::OK, &this(server)),
            Ok(false) => {
                let body = json!({ "error": "known", "machine": this(server) });
                json(StatusCode::CONFLICT, &body)
            }
            Err(problem) => broken(&problem),
        },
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
    match server.forget_machine(id) {
        Ok(true) => {
            server
                .passwords
                .lock()
                .unwrap()
                .retain(|(machine, _), _| machine != id);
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

async fn login(server: &Server, peer: SocketAddr, request: Request<Incoming>) -> Response<Body> {
    let headers = request.headers().clone();
    let browser = browser(&headers);
    let Code { code } = match body(request, MAX_BODY).await {
        Ok(code) => code,
        Err(problem) => return problem,
    };
    let is_owner = is_owner(server, &headers, peer);
    let found = match code {
        Some(code) => server.store.login(&code, server.times.code, is_owner),
        None if is_owner => server.store.sign_in().map(Some),
        None => Ok(None),
    };
    match found {
        Ok(Some(token)) => {
            say(&format!("Signed in: {browser}"));
            json(StatusCode::OK, &json!({ "token": token }))
        }
        Ok(None) => error(StatusCode::FORBIDDEN, "code"),
        Err(problem) => broken(&problem),
    }
}

/// The value of a header that comes once.
fn only<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

/// Whether the request comes from the page that is served here: browsers say in `Origin` where
/// it comes from.
fn is_same_origin(headers: &HeaderMap) -> bool {
    let (Some(origin), Some(host)) = (only(headers, "origin"), only(headers, "host")) else {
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

#[cfg(all(test, target_endian = "little"))]
mod tests {
    use super::*;

    #[test]
    fn finds_the_user_of_the_other_end() {
        // Port 7678 is 1DFE and 50000 is C350. The server is of user 1000, who asks of user 1001.
        let server =
            "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid
   0: 0100007F:1DFE 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 1
   1: 0100007F:1DFE 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 2
";
        let both = format!(
            "{server}   2: 0100007F:C350 0100007F:1DFE 01 00000000:00000000 02:00000A6D 00000000  1001        0 3\n"
        );
        let user = |table: &str, peer: &str, port| user_in(table, peer.parse().unwrap(), port);
        assert_eq!(user(&both, "127.0.0.1:50000", 7678), Some(1001));
        // The line of the server has the two the other way round.
        assert_eq!(user(server, "127.0.0.1:50000", 7678), None);
        assert_eq!(user(&both, "127.0.0.1:50001", 7678), None);
        assert_eq!(user(&both, "127.0.0.2:50000", 7678), None);
        assert_eq!(user(&both, "127.0.0.1:50000", 7679), None);
        assert_eq!(user(&both, "[::1]:50000", 7678), None);
        // Closed, and so of user 0 by now.
        let closed = both.replace(
            "01 00000000:00000000 02:00000A6D 00000000  1001",
            "05 00000000:00000000 03:00000A6D 00000000     0",
        );
        assert_ne!(closed, both);
        assert_eq!(user(&closed, "127.0.0.1:50000", 7678), None);
    }
}
