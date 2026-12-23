use pocketop_config::Config;
use pocketop_core::protocol::Alert;

use super::*;
use crate::test_server::{self, Server, http};

/// What someone could call a process to cause trouble.
const NASTY: &str = "x\"}], \"content\": \"@everyone\n<!channel> *b* [l](http://e.vil) {host} \\";

fn receiver(text: &str) -> ReceiverKind {
    let config = Config::parse(&format!("[receivers.r]\n{text}")).unwrap();
    assert_eq!(crate::check(&config), Vec::<String>::new());
    config.receivers["r"].kind.clone()
}

fn problems(text: &str) -> String {
    let config = Config::parse(&format!("[receivers.r]\n{text}")).unwrap();
    crate::check(&config).join("\n")
}

fn notification(subject: &str, severity: Severity, resolved: bool) -> Notification {
    let since = 1_798_000_000_000;
    Notification {
        to: Vec::new(),
        alert: Alert {
            rule: "process too big".into(),
            subject: subject.into(),
            severity,
            message: format!("Process {subject}: 3.0 GB of memory"),
            since,
        },
        resolved,
        time: since + 125_000,
    }
}

/// Sends a nasty warning, and returns the head of the request with its body.
fn received(server: &Server, kind: &ReceiverKind) -> (String, Value) {
    deliver(kind, "box", &notification(NASTY, Severity::Warning, false)).unwrap();
    let request = server.next();
    let (head, body) = request.split_once("\r\n\r\n").unwrap();
    (head.to_lowercase(), serde_json::from_str(body).unwrap())
}

#[test]
fn messages_name_the_machine_the_value_and_the_time() {
    let message = Message::new("box", &notification("node", Severity::Critical, false));
    assert_eq!(message.title, "box: process too big");
    assert!(
        message
            .body
            .starts_with("Process node: 3.0 GB of memory\nCritical, since ")
    );
    let message = Message::new("box", &notification("node", Severity::Critical, true));
    assert_eq!(message.title, "box: process too big (resolved)");
    assert_eq!(
        message.body,
        "Process node: 3.0 GB of memory\nIt lasted 2m 5s."
    );

    let long = Message::new(
        &"h".repeat(999),
        &notification(&"é".repeat(9999), Severity::Info, false),
    );
    assert!(long.whole().chars().count() < 1300);
}

#[test]
fn ntfy() {
    let server = http(&["200 OK"]);
    let url = server.url("/sub/topic?up=1");
    let kind = receiver(&format!("type = 'ntfy'\nurl = '{url}'\ntoken = 'tk_1'"));
    let (head, body) = received(&server, &kind);
    assert!(head.starts_with("post /sub/?up=1 http/1.1"), "{head}");
    assert!(head.contains("authorization: bearer tk_1"));
    assert_eq!(body["topic"], "topic");
    assert_eq!(body["title"], "box: process too big");
    assert_eq!(
        (&body["priority"], &body["tags"]),
        (&json!(4), &json!(["warning"]))
    );
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .contains("@everyone <!channel>"),
        "plain text"
    );
}

#[test]
fn gotify() {
    let server = http(&["200 OK"]);
    let url = server.url("/");
    let kind = receiver(&format!("type = 'gotify'\nurl = '{url}'\ntoken = 'A1'"));
    let (head, body) = received(&server, &kind);
    assert!(
        head.starts_with("post /message http") && head.contains("x-gotify-key: a1"),
        "{head}"
    );
    assert_eq!(body["priority"], 5);
    assert_eq!(body["title"], "box: process too big");
}

#[test]
fn discord() {
    let server = http(&["204 No Content"]);
    let url = server.url("/api/webhooks/1/x");
    let kind = receiver(&format!("type = 'discord'\nurl = '{url}'"));
    let (_, body) = received(&server, &kind);
    assert_eq!(body["allowed_mentions"], json!({ "parse": [] }));
    assert_eq!(body.get("content"), None);
    let text = body["embeds"][0]["description"].as_str().unwrap();
    assert!(!text.contains("@everyone"), "{text}");
    assert!(
        text.contains("\\<!channel\\> \\*b\\* \\[l\\]\\(http\\://e.vil\\)"),
        "{text}"
    );
}

#[test]
fn slack() {
    let server = http(&["200 OK\r\n\r\nok"]);
    let url = server.url("/services/T/B/x");
    let kind = receiver(&format!("type = 'slack'\nurl = '{url}'"));
    let (_, body) = received(&server, &kind);
    assert_eq!(body["mrkdwn"], false);
    let text = body["text"].as_str().unwrap();
    assert!(
        text.contains("&lt;!channel&gt;") && !text.contains("@everyone"),
        "{text}"
    );
}

#[test]
fn telegram() {
    let kind = receiver("type = 'telegram'\ntoken = '1:AB'\nchat = '-100'");
    let message = Message::new("box", &notification(NASTY, Severity::Warning, false));
    let post = compose(&kind, &message, &mut Secrets::default()).unwrap();
    assert_eq!(post.url, "https://api.telegram.org/bot1:AB/sendMessage");
    let body: Value = serde_json::from_str(&post.body).unwrap();
    assert_eq!(body["chat_id"], "-100");
    assert_eq!(
        body.get("parse_mode"),
        None,
        "so nothing in the text is markup"
    );
    assert!(!body["text"].as_str().unwrap().contains("@everyone"));
}

#[test]
fn webhook_values_cannot_break_out_of_the_body() {
    let server = http(&["200 OK"]);
    let url = server.url("/hook");
    let base = format!("type = 'webhook'\nurl = '{url}'\nheaders = {{ X-Key = 'k1' }}");
    let kind = receiver(&format!(
        "{base}\nbody = '{{\"text\": \"{{message}}\", \"a\": [1, \"{{severity}} {{status}}\"]}}'"
    ));
    let (head, body) = received(&server, &kind);
    assert!(head.contains("x-key: k1") && head.contains("content-type: application/json"));
    assert_eq!(body.as_object().unwrap().len(), 2);
    assert_eq!(body["a"], json!([1, "warning firing"]));
    let text = body["text"].as_str().unwrap();
    assert!(
        text.starts_with("box: process too big\nProcess x\"}], \"content\""),
        "{text}"
    );
    assert!(text.contains("{host}"), "values are not filled in again");

    // Without a body of its own, everything is in it.
    let (_, body) = received(&server, &receiver(&base));
    assert_eq!(body.as_object().unwrap().len(), BODY_NAMES.len());
    assert_eq!(body["host"], "box");

    // Any other text is sent as it is.
    let kind = receiver(&format!("{base}\nbody = '{{host}} says {{rule}}'"));
    deliver(&kind, "box", &notification("a", Severity::Info, true)).unwrap();
    let request = server.next();
    assert!(request.to_lowercase().contains("content-type: text/plain"));
    assert!(
        request.ends_with("\r\n\r\nbox says process too big"),
        "{request}"
    );
}

#[test]
fn wrong_settings_are_explained() {
    for (text, hint) in [
        ("type = 'ntfy'\nurl = 'https://ntfy.sh'", "topic"),
        ("type = 'ntfy'\nurl = 'https://ntfy.sh/'", "topic"),
        ("type = 'ntfy'\nurl = 'ntfy.sh/topic'", "https://"),
        (
            "type = 'slack'\nurl = 'https://me:pw@example.com/x'",
            "token or a header",
        ),
        (
            "type = 'webhook'\nurl = 'https://a.b/'\nheaders = { 'a b' = 'c' }",
            "`a b`",
        ),
        (
            "type = 'webhook'\nurl = 'https://a.b/'\nbody = '{\"a\": {message}}'",
            "inside quotes",
        ),
        (
            "type = 'webhook'\nurl = 'https://a.b/'\nbody = '{\"a\": \"{massage}\"}'",
            "`{message}`",
        ),
        ("type = 'telegram'\ntoken = 'a'\nchat = ''", "`chat`"),
        (
            "type = 'email'\nhost = 'a'\nfrom = 'me'\nto = ['a@b.c']",
            "`me` is no email",
        ),
        (
            "type = 'email'\nhost = 'a'\nfrom = 'a@b.c'\nto = []",
            "`to`",
        ),
        (
            "type = 'email'\nhost = 'a'\nfrom = 'a@b.c'\nto = ['a@b.c']\nuser = 'x'",
            "`password`",
        ),
    ] {
        let problem = problems(text);
        assert!(
            problem.starts_with("receiver `r`: ") && problem.contains(hint),
            "{text}: {problem}"
        );
    }
}

#[test]
fn answers_decide_whether_to_try_again() {
    let failure = |answer: &str| {
        let server = http(&[answer]);
        let kind = receiver(&format!("type = 'slack'\nurl = '{}'", server.url("/x")));
        deliver(&kind, "box", &notification("a", Severity::Info, false)).unwrap_err()
    };
    assert_eq!(failure("500 Oh").retry, Retry::Later);
    let seconds = |seconds| Retry::After(Duration::from_secs(seconds));
    assert_eq!(failure("429 Slow\r\nRetry-After: 7").retry, seconds(7));
    assert_eq!(
        failure("503 Busy\r\nRetry-After: Sun, 06 Nov 1994 08:49:37 GMT").retry,
        seconds(0)
    );
    assert_eq!(
        failure("429 Slow\r\n\r\n{\"parameters\": {\"retry_after\": 9}}").retry,
        seconds(9)
    );
    for answer in ["400 Bad", "401 Who", "403 No", "404 What", "410 Gone"] {
        assert_eq!(failure(answer).retry, Retry::Never, "{answer}");
    }
    let bad = failure("403 No\r\n\r\ninvalid_token");
    assert!(
        bad.text.contains("403") && bad.text.contains("(invalid_token)"),
        "{}",
        bad.text
    );

    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(784_111_777);
    let wait = retry_after("Sun, 06 Nov 1994 08:50:00 GMT", now);
    assert_eq!(wait, Some(Duration::from_secs(23)));
    assert_eq!(retry_after("soon", now), None);
}

#[test]
fn redirects_are_not_followed() {
    let other = http(&["200 OK"]);
    let answer = format!("307 Moved\r\nLocation: {}", other.url("/stolen"));
    let server = http(&[&answer]);
    let kind = receiver(&format!(
        "type = 'gotify'\nurl = '{}'\ntoken = 'A1'",
        server.url("")
    ));
    let failure = deliver(&kind, "box", &notification("a", Severity::Info, false)).unwrap_err();
    assert_eq!(failure.retry, Retry::Never);
    assert!(failure.text.contains("redirect"), "{}", failure.text);
    assert!(other.is_silent(Duration::from_millis(100)));
}

/// Every way to fail, for every receiver, with a server that repeats all it was told.
#[test]
fn secrets_stay_out_of_errors() {
    const SECRET: &str = "s3cr3tT0k3n";
    let echo = test_server::listen(|_, mut stream| {
        let request = test_server::read_request(&mut stream)?;
        let lines = request.lines().filter(|line| line.contains(SECRET));
        let echo: String = lines.collect();
        let echo = json!({ "description": echo, "error": echo }).to_string();
        test_server::write_answer(&mut stream, &format!("400 Bad\r\n\r\n{echo}"));
        Some(request)
    });
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let bases = [
        echo.url(""),
        format!("http://{closed}"),
        "https://does-not-exist.invalid".to_owned(),
        // Not TLS, so the handshake fails.
        echo.url("").replace("http:", "https:"),
        "http://127.0.0.1:0".to_owned(),
    ];
    let mut texts = Vec::new();
    for base in bases {
        for text in [
            format!("type = 'ntfy'\nurl = '{base}/{SECRET}'\ntoken = '{SECRET}'"),
            format!("type = 'gotify'\nurl = '{base}'\ntoken = '{SECRET}'"),
            format!("type = 'discord'\nurl = '{base}/api/{SECRET}'"),
            format!("type = 'slack'\nurl = '{base}/services/{SECRET}?key={SECRET}'"),
            format!("type = 'webhook'\nurl = '{base}/{SECRET}'\nheaders = {{ X = '{SECRET}' }}"),
        ] {
            let result = deliver(
                &receiver(&text),
                "box",
                &notification("a", Severity::Info, false),
            );
            texts.push(result.unwrap_err().text);
        }
        texts.push(beat(&Secret::Text(format!("{base}/{SECRET}"))).unwrap_err());
    }
    // A secret with characters that a header or an address cannot have.
    for text in [
        format!("type = 'gotify'\nurl = 'http://127.0.0.1:1'\ntoken = \"{SECRET}\\n\""),
        format!("type = 'telegram'\ntoken = \"{SECRET} \\n\"\nchat = '1'"),
    ] {
        let result = deliver(
            &receiver(&text),
            "box",
            &notification("a", Severity::Info, false),
        );
        texts.push(result.unwrap_err().text);
    }
    texts.push(beat(&Secret::Text(format!("no address {SECRET}"))).unwrap_err());
    for text in &texts {
        assert!(!text.contains(SECRET), "{text}");
        assert!(text.len() > 10);
    }
    assert!(
        texts[0].contains("[secret]"),
        "the answer of a known service is quoted: {}",
        texts[0]
    );
}

fn email(port: u16, more: &str) -> ReceiverKind {
    receiver(&format!(
        "type = 'email'\nhost = '127.0.0.1'\nport = {port}\nfrom = 'Pocketop <p@example.com>'\n\
         to = ['a@example.com', 'b@example.com']\n{more}"
    ))
}

#[test]
fn emails() {
    let server =
        test_server::listen(|_, mut stream| Some(test_server::smtp(&mut stream, true, |_| None)));
    let kind = email(server.port, "user = 'me'\npassword = 'pw'");
    deliver(
        &kind,
        "box",
        &notification("a\r\nBcc: x@example.com", Severity::Info, false),
    )
    .unwrap();
    let said = server.next();
    assert!(said.contains("AUTH PLAIN AG1lAHB3"), "{said}");
    for line in [
        "MAIL FROM:<p@example.com>",
        "RCPT TO:<b@example.com>",
        "Subject: box: process too big\r\n",
        "Auto-Submitted: auto-generated",
        "Process a  Bcc: x@example.com: 3.0 GB of memory",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    assert!(!said.contains("\nBcc:"));

    // The login is optional.
    deliver(
        &email(server.port, ""),
        "box",
        &notification("a", Severity::Info, false),
    )
    .unwrap();
    assert!(!server.next().contains("AUTH"));
}

#[test]
fn a_mail_server_can_refuse() {
    let failure = |command: &'static str, answer: &'static str| {
        let server = test_server::listen(move |_, mut stream| {
            let answer = |line: &str| line.starts_with(command).then_some(answer);
            Some(test_server::smtp(&mut stream, true, answer))
        });
        let kind = email(server.port, "user = 'me'\npassword = 'hunter22'");
        deliver(&kind, "box", &notification("a", Severity::Info, false)).unwrap_err()
    };
    let refused = failure("AUTH", "535 wrong password hunter22");
    assert_eq!(refused.retry, Retry::Never);
    assert!(
        refused.text.contains("wrong password [secret]"),
        "{}",
        refused.text
    );
    assert_eq!(failure("RCPT", "451 later please").retry, Retry::Later);

    // The others still get it.
    let server = test_server::listen(|_, mut stream| {
        let refuse = |line: &str| (line == "RCPT TO:<a@example.com>").then_some("550 who?");
        Some(test_server::smtp(&mut stream, true, refuse))
    });
    deliver(
        &email(server.port, ""),
        "box",
        &notification("a", Severity::Info, false),
    )
    .unwrap();
    assert!(server.next().contains("Subject: "));
}

#[test]
fn mail_is_encrypted_unless_it_stays_on_this_machine() {
    assert_eq!(encryption("smtp.example.com", 587), Encryption::StartTls);
    assert_eq!(encryption("smtp.example.com", 25), Encryption::StartTls);
    assert_eq!(
        encryption("smtp.example.com", 465),
        Encryption::FromTheStart
    );
    assert_eq!(encryption("127.0.0.1", 25), Encryption::None);
    assert_eq!(encryption("192.168.1.2", 25), Encryption::StartTls);
    assert_eq!(
        encryption("localhost.example.com", 25),
        Encryption::StartTls
    );

    // A server without encryption gets neither the login nor the message.
    let server =
        test_server::listen(|_, mut stream| Some(test_server::smtp(&mut stream, true, |_| None)));
    let kind = email(server.port, "user = 'me'\npassword = 'pw'");
    let message = Message::new("box", &notification("a", Severity::Info, false));
    let mut secrets = Secrets::default();
    let result = send_mail(&kind, &message, &mut secrets, Some(Encryption::StartTls));
    assert!(result.is_err());
    let said = server.next();
    assert!(!said.contains("AUTH") && !said.contains("MAIL"), "{said}");
}

/// People run ntfy, Gotify and mail servers at home with their own authority. It has to be in the
/// certificates of the system, which can only be replaced for a whole process. So this test
/// starts itself again.
#[cfg(target_os = "linux")]
#[test]
fn own_authorities_are_trusted_and_others_are_not() {
    use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
    use rustls::pki_types::PrivateKeyDer;
    use rustls::{ServerConfig, ServerConnection, StreamOwned};
    use std::net::TcpStream;

    /// An authority, and the settings of a server with a certificate from it.
    fn authority(name: &str) -> (String, Arc<ServerConfig>) {
        let key = KeyPair::generate().unwrap();
        let mut params = CertificateParams::new(Vec::new()).unwrap();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.distinguished_name.push(DnType::CommonName, name);
        let pem = params.self_signed(&key).unwrap().pem();
        let issuer = Issuer::new(params, key);
        let key = KeyPair::generate().unwrap();
        let leaf = CertificateParams::new(vec!["localhost".to_owned()]).unwrap();
        let leaf = leaf.signed_by(&key, &issuer).unwrap();
        #[expect(deprecated, reason = "see `agent`")]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![leaf.der().clone()],
                PrivateKeyDer::Pkcs8(key.serialize_der().into()),
            )
            .unwrap();
        (pem, Arc::new(config))
    }
    fn encrypt(
        stream: TcpStream,
        config: &Arc<ServerConfig>,
    ) -> StreamOwned<ServerConnection, TcpStream> {
        StreamOwned::new(ServerConnection::new(config.clone()).unwrap(), stream)
    }

    let Some(file) = std::env::var_os("SSL_CERT_FILE")
        .filter(|file| file.to_string_lossy().contains("pocketop-authority"))
    else {
        let file = std::env::temp_dir().join(format!("pocketop-authority-{}", std::process::id()));
        std::fs::write(&file, "").unwrap();
        let name = "receivers::tests::own_authorities_are_trusted_and_others_are_not";
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact", "--nocapture"])
            .env("SSL_CERT_FILE", &file)
            .env_remove("SSL_CERT_DIR")
            .output()
            .unwrap();
        std::fs::remove_file(&file).unwrap();
        let output = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && output.contains("1 passed"),
            "{output}{}",
            String::from_utf8_lossy(&child.stderr)
        );
        return;
    };

    let (pem, config) = authority("Home");
    std::fs::write(file, pem).unwrap();
    let (_, unknown) = authority("Other");
    let https = |config: Arc<ServerConfig>| {
        test_server::listen(move |_, stream| {
            let mut stream = encrypt(stream, &config);
            let request = test_server::read_request(&mut stream)?;
            test_server::write_answer(&mut stream, "200 OK");
            Some(request)
        })
    };
    let send = |port: u16, host: &str| {
        let kind = receiver(&format!(
            "type = 'ntfy'\nurl = 'https://{host}:{port}/topic'"
        ));
        deliver(&kind, "box", &notification("a", Severity::Info, false))
    };
    let server = https(config.clone());
    send(server.port, "localhost").unwrap();
    assert!(server.next().contains("\"topic\":\"topic\""));
    let problem = send(server.port, "127.0.0.1").unwrap_err();
    assert!(problem.text.contains("another name"), "{}", problem.text);
    let problem = send(https(unknown.clone()).port, "localhost").unwrap_err();
    assert!(problem.text.contains("does not trust"), "{}", problem.text);
    assert_eq!(problem.retry, Retry::Later);

    let smtps = |config: Arc<ServerConfig>, start_tls: bool| {
        test_server::listen(move |_, mut stream| {
            if start_tls {
                let offer = |command: &str| {
                    command
                        .starts_with("EHLO")
                        .then_some("250-test\r\n250 STARTTLS")
                };
                let said = test_server::smtp(&mut stream, true, offer);
                assert!(!said.contains("AUTH") && said.contains("STARTTLS"));
            }
            let mut stream = encrypt(stream, &config);
            Some(test_server::smtp(&mut stream, !start_tls, |_| None))
        })
    };
    for (start_tls, encryption) in [
        (true, Encryption::StartTls),
        (false, Encryption::FromTheStart),
    ] {
        let send = |port| {
            let mut kind = email(port, "user = 'me'\npassword = 'pw'");
            if let ReceiverKind::Email { host, .. } = &mut kind {
                *host = "localhost".into();
            }
            let message = Message::new("box", &notification("a", Severity::Info, false));
            send_mail(&kind, &message, &mut Secrets::default(), Some(encryption))
        };
        let server = smtps(config.clone(), start_tls);
        send(server.port).unwrap();
        assert!(server.next().contains("Subject: box"));
        let problem = send(smtps(unknown.clone(), start_tls).port).unwrap_err();
        assert!(problem.text.contains("does not trust"), "{}", problem.text);
    }
}
