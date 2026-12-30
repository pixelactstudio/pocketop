//! A machine over SSH: the `ssh` of this computer logs in and runs `pocketop api` there. What it
//! asks on the way goes to the page. Everything that comes from the other side is taken with care,
//! because it does not have to be our program.

use std::collections::{HashMap, HashSet};
use std::env;
use std::process::Stdio;

use data_encoding::BASE64URL_NOPAD;
use futures_util::{SinkExt, StreamExt};
use pocketop_core::protocol::{Call, Request};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::time::{Instant, sleep, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

use crate::Server;
use crate::askpass::{self, Listener, Question};
use crate::dial::Reason;
use crate::link::{clean, clean_to};

/// Bytes per line, as messages of a paired machine.
const MAX_LINE: usize = 8 << 20;
/// Lines before `welcome` that are passed on after it.
const MAX_HELD: usize = 64;
/// Characters of a question, and of what went wrong.
const MAX_PROMPT: usize = 1000;
const MAX_DETAIL: usize = 200;
/// Of the call that this server makes itself. The page counts up from 1, and pings with 0.
const STATUS: u32 = u32::MAX;
/// The last [`pocketop_core::protocol::LEVEL`] before `pocketop api` said its own.
const OLD_LEVEL: u64 = 8;

/// What was typed for a question. It has no `Debug`, so that it cannot end up in a log.
#[derive(Clone)]
pub struct Secret(String);

/// The passwords that worked, by machine and question. Only in memory.
pub type Kept = HashMap<(String, String), Secret>;

/// `[user@]host[:port]`, and nothing that `ssh` or a shell could take for something else.
pub struct Destination<'a> {
    /// `[user@]host`
    pub target: &'a str,
    pub host: &'a str,
    pub port: Option<&'a str>,
}

pub fn destination(text: &str) -> Option<Destination<'_>> {
    // One that starts with `-` would be an option.
    let is_plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('-')
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    };
    let (target, port) = match text.split_once(':') {
        Some((target, port)) => (target, Some(port)),
        None => (text, None),
    };
    let is_port = |port: &str| {
        port.bytes().all(|byte| byte.is_ascii_digit())
            && port.parse::<u16>().is_ok_and(|port| port > 0)
    };
    let (user, host) = match target.split_once('@') {
        Some((user, host)) => (Some(user), host),
        None => (None, target),
    };
    let is_usable = text.len() <= 255
        && is_plain(host)
        && user.is_none_or(is_plain)
        && port.is_none_or(is_port);
    is_usable.then_some(Destination { target, host, port })
}

/// Lines of at most [`MAX_LINE`] bytes.
pub struct Lines<R> {
    reader: BufReader<R>,
    line: Vec<u8>,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    fn new(reader: R) -> Self {
        Self {
            reader: BufReader::new(reader),
            line: Vec::new(),
        }
    }

    /// Nothing at the end, and after a line that is too long or no text. Nothing is lost when this
    /// is dropped while it waits.
    pub async fn next(&mut self) -> Option<String> {
        let left = (MAX_LINE + 1).saturating_sub(self.line.len()) as u64;
        let mut limited = (&mut self.reader).take(left);
        limited.read_until(b'\n', &mut self.line).await.ok()?;
        if self.line.pop() != Some(b'\n') {
            return None;
        }
        String::from_utf8(std::mem::take(&mut self.line)).ok()
    }
}

/// What `ssh` writes to stderr, as far as it says why something did not work.
pub struct Complaints {
    pipe: ChildStderr,
    line: Vec<u8>,
    /// The line that says that the login was refused.
    refused: Option<String>,
    /// The line that says that `pocketop` is not there.
    missing: Option<String>,
    last: Option<String>,
}

impl Complaints {
    fn new(pipe: ChildStderr) -> Self {
        Self {
            pipe,
            line: Vec::new(),
            refused: None,
            missing: None,
            last: None,
        }
    }

    /// Takes what has come. False at the end.
    pub async fn read(&mut self) -> bool {
        let mut chunk = [0; 1024];
        let Ok(count @ 1..) = self.pipe.read(&mut chunk).await else {
            self.end_line();
            return false;
        };
        for &byte in &chunk[..count] {
            if byte == b'\n' {
                self.end_line();
            } else if self.line.len() < 1024 {
                self.line.push(byte);
            }
        }
        true
    }

    fn end_line(&mut self) {
        let line = clean_to(&String::from_utf8_lossy(&self.line), MAX_DETAIL);
        self.line.clear();
        // Said on every good connection, or a frame around a warning.
        let is_noise = ["Warning:", "Connection to ", "Shared connection to", "@"]
            .iter()
            .any(|start| line.starts_with(start));
        if line.is_empty() || is_noise {
            return;
        }
        let has = |all: &[&str]| all.iter().any(|part| line.contains(part));
        if has(&[
            "Permission denied",
            "Too many authentication failures",
            "Host key verification failed",
        ]) {
            self.refused = Some(line.clone());
        }
        // As the shells of Unix and of Windows say it.
        if has(&["pocketop"]) && has(&["not found", "not recognized"]) {
            self.missing = Some(line.clone());
        }
        self.last = Some(line);
    }

    /// Why it ended, from that and the exit code. `ssh` itself ends with 255, and anything else is
    /// the code of the command over there.
    fn failed(&mut self, code: Option<i32>) -> Failed {
        let (reason, line) = if code == Some(127) || code != Some(255) && self.missing.is_some() {
            (Reason::SshMissing, self.missing.take())
        } else if code == Some(255) && self.refused.is_some() {
            (Reason::SshLogin, self.refused.take())
        } else {
            (Reason::Ssh, None)
        };
        Failed {
            reason: Some(reason),
            detail: line.or_else(|| self.last.take()),
        }
    }
}

/// Why there is no connection over SSH.
pub struct Failed {
    /// Nothing when the page has left.
    pub reason: Option<Reason>,
    /// One line of what `ssh` said.
    pub detail: Option<String>,
}

impl Failed {
    fn left() -> Self {
        Self {
            reason: None,
            detail: None,
        }
    }

    fn gave_up() -> Self {
        Self {
            reason: Some(Reason::SshLogin),
            detail: None,
        }
    }

    fn other(detail: &str) -> Self {
        Self {
            reason: Some(Reason::Ssh),
            detail: Some(clean_to(detail, MAX_DETAIL)),
        }
    }
}

/// `pocketop api` on the other side, after the login.
pub struct Session {
    pub child: Child,
    pub stdin: ChildStdin,
    pub lines: Lines<ChildStdout>,
    pub stderr: Complaints,
    /// What it has said already, for the page after `welcome`.
    pub held: Vec<String>,
    pub level: u32,
    pub host_name: Option<String>,
    /// Of the certificate of its agent, base64url.
    pub fingerprint: Option<String>,
    /// When its agent started, in Unix milliseconds.
    pub started: Option<i64>,
    /// The passwords of this login, by question. They have worked.
    pub passwords: HashMap<String, Secret>,
}

/// What one try to log in has asked so far.
#[derive(Default)]
struct Attempt {
    asked: HashSet<String>,
    passwords: HashMap<String, Secret>,
    number: u32,
}

/// Logs in, and asks the page on `socket` what `ssh` wants to know. `id` is the machine, under
/// which passwords are kept.
pub async fn open<S: AsyncRead + AsyncWrite + Unpin>(
    server: &Server,
    socket: &mut WebSocketStream<S>,
    id: &str,
    to: &Destination<'_>,
) -> Result<Session, Failed> {
    let mut listener = Listener::open()
        .await
        .map_err(|error| Failed::other(&format!("cannot listen for ssh: {error}")))?;
    let mut child = command(server, to, &listener.variable)
        .spawn()
        .map_err(|error| Failed::other(&format!("cannot run ssh: {error}")))?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(Failed::other("cannot talk to ssh"));
    };
    let (mut lines, mut stderr) = (Lines::new(stdout), Complaints::new(stderr));
    let mut attempt = Attempt::default();
    let (mut held, mut status) = (Vec::new(), Value::Null);
    // Set by the first `source`, which shows that the login is over.
    let mut level = None;
    let patience = sleep(server.times.ssh);
    tokio::pin!(patience);
    loop {
        tokio::select! {
            line = lines.next() => {
                let Some(line) = line else {
                    return Err(ended(&mut child, &mut stderr).await);
                };
                // Other lines are such as what a shell writes when it starts.
                let Some(message) = message(&line) else { continue };
                if message["type"] == "reply" && message["id"] == STATUS {
                    status = message["reply"]["value"].clone();
                    break;
                }
                let is_source = level.is_none() && message["type"] == "source";
                if is_source {
                    level = Some(message["level"].as_u64().unwrap_or(OLD_LEVEL));
                }
                if held.len() < MAX_HELD {
                    held.push(line);
                }
                if is_source {
                    let call = Call { id: STATUS, request: Request::Status };
                    let mut call = serde_json::to_string(&call).unwrap_or_default();
                    call.push('\n');
                    // A failure shows as the end of the lines.
                    let _ = stdin.write_all(call.as_bytes()).await;
                    let _ = stdin.flush().await;
                    patience.as_mut().reset(Instant::now() + server.times.ssh);
                }
            }
            true = stderr.read() => {}
            question = listener.next(), if level.is_none() => {
                let answer = answer(server, socket, id, &mut attempt, &question).await?;
                question.answer(answer);
                patience.as_mut().reset(Instant::now() + server.times.ssh);
            }
            // The page sends nothing that matters here, so this is how it shows that it has left.
            said = socket.next() => match said {
                Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Text(_))) => {}
                _ => return Err(Failed::left()),
            },
            () = &mut patience => {
                // Without an answer about itself, the machine works all the same.
                if level.is_some() {
                    break;
                }
                let failed = stderr.last.take();
                return Err(Failed::other(failed.as_deref().unwrap_or("no answer in time")));
            }
        }
    }
    let fingerprint = status["fingerprint"].as_str().filter(|one| {
        let bytes = BASE64URL_NOPAD.decode(one.as_bytes());
        bytes.is_ok_and(|bytes| bytes.len() == 32)
    });
    let host_name = status["hostName"].as_str().map(clean);
    Ok(Session {
        child,
        stdin,
        lines,
        stderr,
        held,
        level: level
            .and_then(|level| level.try_into().ok())
            .unwrap_or(OLD_LEVEL as u32),
        host_name: host_name.filter(|name| !name.is_empty()),
        fingerprint: fingerprint.map(str::to_owned),
        started: status["started"].as_i64(),
        passwords: attempt.passwords,
    })
}

/// A message of `pocketop api`.
fn message(line: &str) -> Option<Value> {
    let message: Value = serde_json::from_str(line).ok()?;
    message["type"].is_string().then_some(message)
}

async fn ended(child: &mut Child, stderr: &mut Complaints) -> Failed {
    let patience = std::time::Duration::from_secs(2);
    let status = timeout(patience, child.wait()).await;
    // What is still on the way. A program that `ssh` started can keep it open.
    let _ = timeout(patience, async { while stderr.read().await {} }).await;
    stderr.failed(
        status
            .ok()
            .and_then(Result::ok)
            .and_then(|status| status.code()),
    )
}

/// `ssh … -- destination pocketop api`
fn command(server: &Server, to: &Destination<'_>, askpass: &str) -> Command {
    let (program, before) = &server.ssh;
    let mut command = Command::new(program);
    command.args(before).arg("-T");
    if let Some(port) = to.port {
        command.args(["-p", port]);
    }
    for option in [
        "ConnectTimeout=10",
        "ServerAliveInterval=15",
        "ServerAliveCountMax=3",
        // Forwards of the config of the user are for their own sessions.
        "ClearAllForwardings=yes",
    ] {
        command.args(["-o", option]);
    }
    // After `--`, nothing is an option. The command is always the same.
    command.args(["--", to.target, "pocketop", "api"]);
    command
        .env("SSH_ASKPASS", &server.askpass)
        .env("SSH_ASKPASS_REQUIRE", "force")
        .env(askpass::VARIABLE, askpass)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // An older `ssh` only asks the program when there is a display.
    if env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) {
        command.env("DISPLAY", ":0");
    }
    // Without a terminal, `ssh` cannot ask in that of `pocketop web`.
    #[cfg(unix)]
    // SAFETY: setsid is safe to call between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    // No console window.
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    command
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Password,
    Confirm,
    Text,
}

impl Kind {
    fn of(prompt: &str, confirm: bool) -> Self {
        let prompt = prompt.to_lowercase();
        if confirm || prompt.contains("(yes/no") {
            Self::Confirm
        } else if prompt.contains("password") || prompt.contains("passphrase") {
            Self::Password
        } else {
            Self::Text
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum FromPage {
    Answer { id: u32, text: Option<String> },
}

/// Asks the page, and waits for the user. Nothing when they do not want to answer.
async fn ask<S: AsyncRead + AsyncWrite + Unpin>(
    server: &Server,
    socket: &mut WebSocketStream<S>,
    number: u32,
    kind: Kind,
    prompt: &str,
) -> Result<Option<String>, Failed> {
    let ask = json!({ "type": "ask", "id": number, "kind": kind, "prompt": prompt });
    let answered = timeout(server.times.ask, async {
        socket.send(Message::text(ask.to_string())).await.ok()?;
        loop {
            match socket.next().await?.ok()? {
                Message::Text(text) => {
                    // Anything else, such as a ping of the page, waits for no answer here.
                    if let Ok(FromPage::Answer { id, text }) = serde_json::from_str(&text)
                        && id == number
                    {
                        return Some(text);
                    }
                }
                Message::Ping(_) | Message::Pong(_) => {}
                _ => return None,
            }
        }
    });
    match answered.await {
        Ok(Some(text)) => Ok(text),
        Err(_) => Err(Failed::gave_up()),
        Ok(None) => Err(Failed::left()),
    }
}

/// Whether the user takes this machine for one that the list has already. Asked when
/// [`crate::machines::is_same`] cannot tell: what it says about itself over SSH proves nothing, and it
/// would be shown under the name of that one.
pub async fn is_same<S: AsyncRead + AsyncWrite + Unpin>(
    server: &Server,
    socket: &mut WebSocketStream<S>,
    known: &str,
) -> Result<bool, Failed> {
    let prompt = format!(
        "This machine says that it is {known}, which is in your list already. If you say yes, \
         Pocketop also uses SSH to reach {known}. If you say no, this one stays on its own."
    );
    // Those of `ssh` count up from 1, and this one comes after them.
    let answer = ask(server, socket, u32::MAX, Kind::Confirm, &prompt).await?;
    Ok(answer.as_deref() == Some("yes"))
}

/// The answer to one question: the password that worked before, or what the page says.
async fn answer<S: AsyncRead + AsyncWrite + Unpin>(
    server: &Server,
    socket: &mut WebSocketStream<S>,
    id: &str,
    attempt: &mut Attempt,
    question: &Question,
) -> Result<String, Failed> {
    let prompt = question.prompt.replace(['\r', '\n', '\t'], " ");
    let prompt = clean_to(&prompt, MAX_PROMPT);
    let kind = Kind::of(&prompt, question.confirm);
    // One that works only once is a code, not a password.
    let is_kept = kind == Kind::Password && !prompt.to_lowercase().contains("one-time");
    if is_kept {
        let mut kept = server.passwords.lock().unwrap();
        let key = (id.to_owned(), prompt.clone());
        if !attempt.asked.insert(prompt.clone()) {
            // The same question again: the last answer was wrong.
            kept.remove(&key);
        } else if let Some(secret) = kept.get(&key) {
            attempt.passwords.insert(prompt, secret.clone());
            return Ok(secret.0.clone());
        }
    }
    attempt.number += 1;
    let text = ask(server, socket, attempt.number, kind, &prompt)
        .await?
        .ok_or_else(Failed::gave_up)?;
    // `ssh` takes one line.
    let text = text.split(['\r', '\n']).next().unwrap_or_default();
    let text = match kind {
        Kind::Confirm if text != "yes" => "no",
        _ => text,
    };
    if is_kept {
        attempt.passwords.insert(prompt, Secret(text.to_owned()));
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_what_cannot_be_an_option_or_a_command() {
        for (text, target, port) in [
            ("titan", "titan", None),
            ("me@box", "me@box", None),
            ("me@box.lan:2222", "me@box.lan", Some("2222")),
            ("10.0.0.7:22", "10.0.0.7", Some("22")),
            ("a_b-c", "a_b-c", None),
        ] {
            let found = destination(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((found.target, found.port), (target, port), "{text}");
        }
        for text in [
            "",
            "-oProxyCommand=x",
            "-F/tmp/x",
            "me@-oProxyCommand=x",
            "-l@box",
            "box -oProxyCommand=x",
            "box;reboot",
            "box$(reboot)",
            "box`reboot`",
            "a\nb",
            "me@",
            "@box",
            "a@b@c",
            "box:",
            "box:0",
            "box:70000",
            "box:+22",
            "box:22:33",
            "box:-p",
            "[fd7a::1]:22",
            "ssh://box",
            "bö",
            &"a".repeat(256),
        ] {
            assert!(destination(text).is_none(), "{text:?}");
        }
    }
}
