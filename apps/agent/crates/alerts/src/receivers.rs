//! Turns a notification into what each service expects, and sends it.
//!
//! Addresses and tokens are secret: a webhook address is all it takes to post to a channel. So
//! errors never contain them.

use std::error::Error;
use std::io::Read;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use lettre::message::{Mailbox, header::ContentType};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{SmtpTransport, Transport};
use pocketop_config::{ReceiverKind, Secret};
use pocketop_core::Severity;
use rustls::CertificateError;
use serde_json::{Value, json};
use ureq::http::header::{HeaderName, HeaderValue};
use ureq::http::{Response, Uri};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use crate::{Notification, text, time};

/// For a whole request over HTTP, and for each step of sending an email.
const TIMEOUT: Duration = Duration::from_secs(20);
const CONNECT: Duration = Duration::from_secs(10);
/// What can be filled in to the body of a webhook.
const BODY_NAMES: [&str; 10] = [
    "message", "title", "text", "host", "rule", "subject", "severity", "status", "since", "time",
];

/// Why a message did not arrive. The text is for people and holds no secrets.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub text: String,
    pub retry: Retry,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Retry {
    /// It would fail in the same way again.
    Never,
    Later,
    /// The service said when.
    After(Duration),
}

fn never(text: impl Into<String>) -> Failure {
    let text = text.into();
    let retry = Retry::Never;
    Failure { text, retry }
}

fn later(text: impl Into<String>) -> Failure {
    let text = text.into();
    let retry = Retry::Later;
    Failure { text, retry }
}

/// A notification in words. Everything in it is one clean line, except `body`, which has two.
#[derive(Debug, Clone)]
struct Message {
    host: String,
    rule: String,
    subject: String,
    text: String,
    title: String,
    body: String,
    severity: Severity,
    resolved: bool,
    since: i64,
    time: i64,
}

impl Message {
    fn new(host: &str, notification: &Notification) -> Self {
        let Notification {
            alert,
            resolved,
            time,
            ..
        } = notification;
        let host = text::clean(host, 60);
        let rule = text::clean(&alert.rule, 100);
        let text = text::clean(&alert.message, 1000);
        let body = if *resolved {
            let lasted = time::duration(time.saturating_sub(alert.since));
            format!("{text}\nIt lasted {lasted}.")
        } else {
            let since = time::clock(alert.since, *time);
            format!("{text}\n{}, since {since}.", severity_name(alert.severity))
        };
        let end = if *resolved { " (resolved)" } else { "" };
        Self {
            title: format!("{host}: {rule}{end}"),
            subject: text::clean(&alert.subject, 200),
            severity: alert.severity,
            resolved: *resolved,
            since: alert.since,
            time: *time,
            host,
            rule,
            text,
            body,
        }
    }

    fn whole(&self) -> String {
        format!("{}\n{}", self.title, self.body)
    }

    /// Picks by how bad it is: over, info, warning, critical.
    fn pick<T>(&self, [resolved, info, warning, critical]: [T; 4]) -> T {
        match self.severity {
            _ if self.resolved => resolved,
            Severity::Info => info,
            Severity::Warning => warning,
            Severity::Critical => critical,
        }
    }

    fn value(&self, name: &str) -> Option<String> {
        Some(match name {
            "message" => self.whole(),
            "title" => self.title.clone(),
            "text" => self.text.clone(),
            "host" => self.host.clone(),
            "rule" => self.rule.clone(),
            "subject" => self.subject.clone(),
            "severity" => severity_name(self.severity).to_lowercase(),
            "status" if self.resolved => "resolved".into(),
            "status" => "firing".into(),
            "since" => self.since.to_string(),
            "time" => self.time.to_string(),
            _ => return None,
        })
    }
}

fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Info => "Info",
        Severity::Warning => "Warning",
        Severity::Critical => "Critical",
    }
}

/// What is wrong with the settings of a receiver, as far as one can tell without reading secrets.
pub fn check(kind: &ReceiverKind) -> Result<(), String> {
    match kind {
        ReceiverKind::Ntfy { url, .. } => {
            check_address(url)?;
            match url {
                Secret::Text(url) => ntfy_topic(url).map(|_| ()),
                _ => Ok(()),
            }
        }
        ReceiverKind::Webhook { url, headers, body } => {
            check_address(url)?;
            for name in headers.keys() {
                name.parse::<HeaderName>()
                    .map_err(|_| format!("`{name}` is no name for a header"))?;
            }
            let Some(body) = body else { return Ok(()) };
            let text = body.trim();
            let looks_like_json = text::placeholder(text).is_none()
                && (text.starts_with('{') || text.starts_with('[') && text.ends_with(']'));
            if looks_like_json && let Err(error) = serde_json::from_str::<Value>(body) {
                return Err(format!(
                    "the body is not valid JSON: {error}. Names in braces must be inside quotes, \
                     such as {{\"text\": \"{{message}}\"}}"
                ));
            }
            text::check_template(body, &BODY_NAMES).map_err(|problem| format!("body: {problem}"))
        }
        ReceiverKind::Telegram { chat, .. } if chat.trim().is_empty() => {
            Err("`chat` is empty. It is a number, or @ and the name of a channel".into())
        }
        ReceiverKind::Telegram { .. } => Ok(()),
        ReceiverKind::Discord { url }
        | ReceiverKind::Slack { url }
        | ReceiverKind::Gotify { url, .. } => check_address(url),
        ReceiverKind::Email {
            host,
            user,
            password,
            from,
            to,
            ..
        } => {
            if host.is_empty() || to.is_empty() {
                return Err("`host` and `to` cannot be empty".into());
            }
            if user.is_some() != password.is_some() {
                return Err("a login needs both `user` and `password`".into());
            }
            for address in to.iter().chain([from]) {
                mailbox(address)?;
            }
            Ok(())
        }
    }
}

pub fn check_address(url: &Secret) -> Result<(), String> {
    match url {
        Secret::Text(url) => address(url).map(|_| ()),
        _ => Ok(()),
    }
}

fn address(url: &str) -> Result<Uri, String> {
    let is_web = |uri: &Uri| {
        matches!(uri.scheme_str(), Some("http" | "https"))
            && uri.host().is_some_and(|host| !host.is_empty())
    };
    let uri = url.parse::<Uri>().ok().filter(is_web);
    let uri = uri.ok_or("the address must look like https://example.com/path")?;
    if uri
        .authority()
        .is_some_and(|host| host.as_str().contains('@'))
    {
        return Err(
            "a name and password in the address do not work. Use a token or a header".into(),
        );
    }
    Ok(uri)
}

fn mailbox(address: &str) -> Result<Mailbox, String> {
    address
        .parse()
        .map_err(|_| format!("`{address}` is no email address"))
}

/// The address of the server, and the topic.
fn ntfy_topic(url: &str) -> Result<(String, String), String> {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let split = path.trim_end_matches('/').rsplit_once('/');
    match split {
        Some((server, topic)) if server.contains("://") => {
            let query = if query.is_empty() {
                String::new()
            } else {
                format!("?{query}")
            };
            Ok((format!("{server}/{query}"), topic.to_owned()))
        }
        _ => Err("the address must end with the topic, such as https://ntfy.sh/my-topic".into()),
    }
}

/// Something to post.
struct Post {
    url: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Post {
    fn json(url: String, body: Value) -> Self {
        Self {
            url,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: body.to_string(),
        }
    }

    fn header(mut self, name: &str, value: String) -> Self {
        self.headers.push((name.into(), value));
        self
    }
}

/// Reads secrets, and remembers them so they can be kept out of errors.
#[derive(Default)]
struct Secrets(Vec<String>);

impl Secrets {
    fn read(&mut self, secret: &Secret) -> Result<String, Failure> {
        // The file may be there the next time, such as one on a disk that is not mounted yet.
        let text = secret.read().map_err(later)?;
        self.0.push(text.clone());
        Ok(text)
    }

    fn url(&mut self, secret: &Secret) -> Result<String, Failure> {
        let url = self.read(secret)?;
        address(&url).map_err(never)?;
        // Servers like to repeat a part of the address.
        let parts = url.split(['/', '?', '&', '=']).skip(3);
        self.0.extend(parts.map(str::to_owned));
        Ok(url)
    }

    /// For text from a server, before it is cut.
    fn remove_from(&self, text: &str) -> String {
        let mut text = text.to_owned();
        let mut secrets: Vec<_> = self.0.iter().filter(|secret| secret.len() > 3).collect();
        secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        for secret in secrets {
            text = text.replace(secret, "[secret]");
        }
        text
    }
}

/// Sends one message and waits until the service has taken it.
pub fn deliver(
    kind: &ReceiverKind,
    host: &str,
    notification: &Notification,
) -> Result<(), Failure> {
    let message = Message::new(host, notification);
    let mut secrets = Secrets::default();
    if let ReceiverKind::Email { .. } = kind {
        send_mail(kind, &message, &mut secrets, None)
    } else {
        let post = compose(kind, &message, &mut secrets)?;
        send(&post, kind, &secrets)
    }
}

/// What each service expects.
fn compose(kind: &ReceiverKind, message: &Message, secrets: &mut Secrets) -> Result<Post, Failure> {
    let Message { title, body, .. } = message;
    Ok(match kind {
        ReceiverKind::Ntfy { url, token } => {
            let (server, topic) = ntfy_topic(&secrets.url(url)?).map_err(never)?;
            // As JSON, because headers cannot hold every character.
            let post = Post::json(
                server,
                json!({
                    "topic": topic,
                    "title": title,
                    "message": body,
                    "priority": message.pick([2, 2, 4, 5]),
                    "tags": [message.pick([
                        "white_check_mark",
                        "information_source",
                        "warning",
                        "rotating_light",
                    ])],
                }),
            );
            match token {
                Some(token) => {
                    let token = secrets.read(token)?;
                    post.header("Authorization", format!("Bearer {token}"))
                }
                None => post,
            }
        }
        ReceiverKind::Gotify { url, token } => {
            let url = secrets.url(url)?;
            let url = format!("{}/message", url.trim_end_matches('/'));
            let post = json!({
                "title": title,
                "message": body,
                "priority": message.pick([2, 2, 5, 8]),
            });
            Post::json(url, post).header("X-Gotify-Key", secrets.read(token)?)
        }
        ReceiverKind::Telegram { token, chat } => {
            let token = secrets.read(token)?;
            let url = format!("https://api.telegram.org/bot{token}/sendMessage");
            // Without `parse_mode`, Telegram takes the text as it is.
            let post = json!({
                "chat_id": chat,
                "text": without_mentions(&message.whole()),
                "link_preview_options": { "is_disabled": true },
            });
            Post::json(url, post)
        }
        ReceiverKind::Discord { url } => {
            let post = json!({
                "embeds": [{
                    "title": without_markdown(title),
                    "description": without_markdown(body),
                    "color": message.pick([0x2e_a0_43, 0x3b_82_f6, 0xf5_9e_0b, 0xdc_26_26]),
                }],
                "allowed_mentions": { "parse": [] },
            });
            Post::json(secrets.url(url)?, post)
        }
        ReceiverKind::Slack { url } => {
            // Slack reads commands such as `<!channel>` in any text, so its three special
            // characters are replaced the way its documentation says.
            let text = without_mentions(&message.whole())
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            Post::json(secrets.url(url)?, json!({ "text": text, "mrkdwn": false }))
        }
        ReceiverKind::Webhook { url, headers, body } => {
            let template = body.as_ref();
            let is_json = template.is_none_or(|body| serde_json::from_str::<Value>(body).is_ok());
            let body = match template {
                // In valid JSON, a name in braces can only be inside a string.
                Some(template) => text::fill(template, |name| {
                    let value = message.value(name)?;
                    Some(if is_json { inside_json(&value) } else { value })
                }),
                None => {
                    let values = BODY_NAMES.map(|name| (name.into(), message.value(name).into()));
                    Value::Object(values.into_iter().collect()).to_string()
                }
            };
            let mut post = Post {
                url: secrets.url(url)?,
                headers: Vec::new(),
                body,
            };
            for (name, value) in headers {
                post = post.header(name, secrets.read(value)?);
            }
            let has_type = headers
                .keys()
                .any(|name| name.eq_ignore_ascii_case("content-type"));
            match (has_type, is_json) {
                (true, _) => post,
                (_, true) => post.header("Content-Type", "application/json".into()),
                (_, false) => post.header("Content-Type", "text/plain; charset=utf-8".into()),
            }
        }
        ReceiverKind::Email { .. } => return Err(never("an email is not sent over HTTP")),
    })
}

/// The text as it stands between the quotes of a JSON string.
fn inside_json(text: &str) -> String {
    let quoted = Value::from(text).to_string();
    quoted[1..quoted.len() - 1].to_owned()
}

/// An invisible character after the @ keeps `@everyone` from being a mention.
fn without_mentions(text: &str) -> String {
    text.replace('@', "@\u{200b}")
}

fn without_markdown(text: &str) -> String {
    let mut escaped = String::new();
    for c in without_mentions(text).chars() {
        if "\\*_~`|<>[]()#:-+@".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

fn agent() -> ureq::Agent {
    // Another host must not get the token.
    http(TIMEOUT, 0)
}

/// For any request over HTTP. An answer such as 404 is no error.
pub fn http(timeout: Duration, redirects: u32) -> ureq::Agent {
    #[expect(
        deprecated,
        reason = "ring has no post-quantum key exchange, and needs no C compiler"
    )]
    let provider = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder()
        // The authorities that the system trusts, with those that people added for their own
        // servers.
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(provider))
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(timeout))
        // Then another address of the same server gets its turn.
        .timeout_connect(Some(CONNECT.min(timeout)))
        .max_redirects(redirects)
        .http_status_as_error(false)
        .user_agent(concat!("pocketop/", env!("CARGO_PKG_VERSION")))
        .build();
    ureq::Agent::with_parts(config, DefaultConnector::default(), Lookup::default())
}

/// Looks up names on the thread it is on. With a time limit, ureq starts another thread for that,
/// and panics when the system has none left. The system has its own limit for lookups.
#[derive(Debug, Default)]
struct Lookup(DefaultResolver);

impl Resolver for Lookup {
    fn resolve(
        &self,
        uri: &Uri,
        config: &ureq::config::Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        self.0.resolve(uri, config, NextTimeout::default())
    }
}

fn send(post: &Post, kind: &ReceiverKind, secrets: &Secrets) -> Result<(), Failure> {
    let mut request = agent().post(&post.url);
    for (name, value) in &post.headers {
        let value = HeaderValue::from_str(value).map_err(|_| {
            never(format!(
                "the header `{name}` holds characters that cannot be sent"
            ))
        })?;
        request = request.header(name, value);
    }
    let response = request.send(&post.body);
    judge(
        response.map_err(|error| explain(&error))?,
        Some(kind),
        secrets,
    )
}

/// Requests the address of the heartbeat.
pub fn beat(url: &Secret) -> Result<(), String> {
    let mut secrets = Secrets::default();
    let url = secrets.url(url).map_err(|failure| failure.text)?;
    let response = agent().get(&url).call().map_err(|error| explain(&error));
    let result = response.and_then(|response| judge(response, None, &secrets));
    result.map_err(|failure| failure.text)
}

fn judge(
    mut response: Response<ureq::Body>,
    kind: Option<&ReceiverKind>,
    secrets: &Secrets,
) -> Result<(), Failure> {
    let status = response.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(());
    }
    let wait = response
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| retry_after(value, SystemTime::now()));
    let mut body = Vec::new();
    // Without a reason from the service, the status has to do.
    let _ = response
        .body_mut()
        .as_reader()
        .take(4096)
        .read_to_end(&mut body);
    let body: Value = serde_json::from_slice(&body)
        .unwrap_or_else(|_| String::from_utf8_lossy(&body).into_owned().into());
    let wait = wait.or_else(|| {
        let seconds = body.pointer("/parameters/retry_after")?.as_u64()?;
        Some(Duration::from_secs(seconds))
    });

    let advice = match status {
        300..=399 => "it wants to redirect. Use the final address, maybe with https",
        401 | 403 => "it refused the login. Check the token or address",
        404 | 410 => "it does not know this address. Check it, and the token",
        429 => "too many messages",
        500.. => "it has a problem of its own",
        _ => "it did not accept the message",
    };
    let mut text = format!("the server answered {status}: {advice}");
    // The servers of others can answer with anything, so only the known ones are quoted.
    let reason = match kind {
        Some(ReceiverKind::Slack { .. }) => body.as_str(),
        Some(
            ReceiverKind::Ntfy { .. }
            | ReceiverKind::Gotify { .. }
            | ReceiverKind::Telegram { .. }
            | ReceiverKind::Discord { .. },
        ) => ["errorDescription", "description", "message", "error"]
            .iter()
            .find_map(|name| body.get(name)?.as_str()),
        _ => None,
    };
    // Not a page for a browser.
    if let Some(reason) = reason.filter(|reason| !reason.is_empty() && !reason.contains('<')) {
        text = format!(
            "{text} ({})",
            text::clean(&secrets.remove_from(reason), 150)
        );
    }
    let retry = match (status, wait) {
        (408 | 425 | 429 | 500.., Some(wait)) => Retry::After(wait),
        (408 | 425 | 429 | 500.., None) => Retry::Later,
        _ => Retry::Never,
    };
    Err(Failure { text, retry })
}

/// Seconds, or a date.
fn retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    if let Ok(seconds) = value.trim().parse() {
        return Some(Duration::from_secs(seconds));
    }
    let date = httpdate::parse_http_date(value).ok()?;
    Some(date.duration_since(now).unwrap_or_default())
}

/// ureq puts the address into some of its errors, so only those without one are shown.
fn explain(error: &ureq::Error) -> Failure {
    if let Some(problem) = certificate_problem(error) {
        return later(problem);
    }
    match error {
        ureq::Error::HostNotFound => {
            later("cannot find the server. Check the address and the network")
        }
        ureq::Error::Timeout(_) => later("the server did not answer in time"),
        ureq::Error::Io(error) => later(format!("cannot reach the server: {error}")),
        ureq::Error::Rustls(_) | ureq::Error::Tls(_) => {
            later("cannot set up an encrypted connection")
        }
        ureq::Error::BadUri(_) | ureq::Error::Http(_) => {
            never("the address or a header is not valid")
        }
        _ => later("the connection failed"),
    }
}

/// Looks for a problem with TLS inside other errors. The names in a certificate stay out of it.
fn certificate_problem(error: &(dyn Error + 'static)) -> Option<String> {
    if let Some(error) = error.downcast_ref::<rustls::Error>() {
        return Some(match error {
            rustls::Error::InvalidCertificate(problem) => match problem {
                // The signature is wrong when an authority was made again with the same name.
                CertificateError::UnknownIssuer | CertificateError::BadSignature => {
                    "this system does not trust the certificate of the server. If it comes from \
                     your own authority, add that to the certificates of the system"
                        .into()
                }
                CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
                    "the certificate of the server has expired, or the clock here is wrong".into()
                }
                CertificateError::NotValidForName
                | CertificateError::NotValidForNameContext { .. } => {
                    "the certificate of the server is for another name".into()
                }
                _ => "the certificate of the server is not valid".into(),
            },
            rustls::Error::General(problem) => format!("cannot use encryption: {problem}"),
            _ => "cannot set up an encrypted connection. Check the port, and https or http".into(),
        });
    }
    if let Some(inner) = error
        .downcast_ref::<std::io::Error>()
        .and_then(|io| io.get_ref())
        && let Some(problem) = certificate_problem(inner)
    {
        return Some(problem);
    }
    if let Some(ureq::Error::Io(inner)) = error.downcast_ref()
        && let Some(problem) = certificate_problem(inner)
    {
        return Some(problem);
    }
    if let Some(ureq::Error::Rustls(inner)) = error.downcast_ref() {
        return certificate_problem(inner);
    }
    certificate_problem(error.source()?)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Encryption {
    /// Only to this machine itself, such as a mail server that passes messages on.
    None,
    StartTls,
    FromTheStart,
}

fn encryption(host: &str, port: u16) -> Encryption {
    let is_here = host == "localhost" || host.parse().is_ok_and(|ip: IpAddr| ip.is_loopback());
    match port {
        _ if is_here => Encryption::None,
        465 => Encryption::FromTheStart,
        _ => Encryption::StartTls,
    }
}

fn send_mail(
    kind: &ReceiverKind,
    message: &Message,
    secrets: &mut Secrets,
    forced: Option<Encryption>,
) -> Result<(), Failure> {
    let ReceiverKind::Email {
        host,
        port,
        user,
        password,
        from,
        to,
    } = kind
    else {
        return Err(never("this is no email"));
    };
    let mut mail = lettre::Message::builder()
        .from(mailbox(from).map_err(never)?)
        .subject(&message.title)
        .header(ContentType::TEXT_PLAIN)
        // Keeps replies such as "I am on vacation" away.
        .raw_header(lettre::message::header::HeaderValue::new(
            lettre::message::header::HeaderName::new_from_ascii_str("Auto-Submitted"),
            "auto-generated".into(),
        ))
        .message_id(None);
    for address in to {
        mail = mail.to(mailbox(address).map_err(never)?);
    }
    let mail = mail
        .body(message.body.clone())
        .map_err(|error| never(format!("cannot write the email: {error}")))?;

    let port = port.unwrap_or(587);
    let tls = || {
        TlsParameters::builder(host.clone())
            .build()
            .map_err(|error| later(certificate_problem(&error).unwrap_or(error.to_string())))
    };
    let tls = match forced.unwrap_or(encryption(host, port)) {
        Encryption::None => Tls::None,
        // Not an option but a must: a login never goes over an open connection.
        Encryption::StartTls => Tls::Required(tls()?),
        Encryption::FromTheStart => Tls::Wrapper(tls()?),
    };
    let mut server = SmtpTransport::builder_dangerous(host)
        .port(port)
        .timeout(Some(TIMEOUT))
        // One wrong address must not keep the alert from the others.
        .allow_partial_recipients(true)
        .tls(tls);
    if let (Some(user), Some(password)) = (user, password) {
        server = server.credentials(Credentials::new(user.clone(), secrets.read(password)?));
    }
    match server.build().send(&mail) {
        Ok(_) => Ok(()),
        Err(error) => {
            let text = certificate_problem(&error).unwrap_or_else(|| {
                let error = text::clean(&secrets.remove_from(&error.to_string()), 200);
                format!("the mail server did not take the message: {error}")
            });
            let is_final = error.is_permanent() || error.is_client();
            Err(if is_final { never(text) } else { later(text) })
        }
    }
}

#[cfg(test)]
mod tests;
