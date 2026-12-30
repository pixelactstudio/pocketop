//! The questions of `ssh`. It starts the program in `SSH_ASKPASS` with the question as its
//! argument, and takes what that prints as the answer. That program is `pocketop` itself: it passes
//! the question to the server that started `ssh`, over a port of this computer that is made for
//! this one login, with a token that only the two have.

use std::env;
use std::io::{self, BufRead, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::process::ExitCode;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};

use crate::store;

/// The port and the token, in the environment of `ssh`, which its askpass program inherits.
pub const VARIABLE: &str = "POCKETOP_ASKPASS";
/// What `ssh` says about the kind of question.
const HINT: &str = "SSH_ASKPASS_PROMPT";
/// Bytes of a question or an answer.
const MOST: u64 = 16 << 10;
/// Characters of a question that are passed on.
const MOST_ASKED: usize = 1000;
/// For the question of one connection to arrive. It comes from this computer.
const QUICK: Duration = Duration::from_secs(5);
/// Longer than the server waits for the user.
const PATIENCE: Duration = Duration::from_secs(10 * 60);

#[derive(Serialize, Deserialize)]
struct Asked {
    token: String,
    prompt: String,
    /// Yes or no, as `SSH_ASKPASS_PROMPT` says it.
    confirm: bool,
}

#[derive(Serialize, Deserialize)]
struct Answered {
    answer: String,
}

/// Nothing when `ssh` did not start this program. Otherwise asks, prints the answer and returns the
/// exit code, which is 1 without an answer.
pub fn askpass() -> Option<ExitCode> {
    env::var_os(VARIABLE)?;
    // `ssh` only tells something, such as to touch a security key, and ends this program itself.
    if env::var_os(HINT).is_some_and(|hint| hint == "none") {
        return Some(ExitCode::SUCCESS);
    }
    let prompt = env::args_os().nth(1).unwrap_or_default();
    Some(match ask(&prompt.to_string_lossy()) {
        Some(answer) if writeln!(io::stdout(), "{answer}").is_ok() => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    })
}

/// The answer of the server. Nothing when it does not give one, or when it says no.
pub(crate) fn ask(prompt: &str) -> Option<String> {
    let server = env::var(VARIABLE).ok()?;
    let confirm = env::var_os(HINT).is_some_and(|hint| hint == "confirm");
    let (port, token) = server.split_once(' ')?;
    // Only ever this computer, whatever the variable says.
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port.parse().ok()?)).ok()?;
    stream.set_read_timeout(Some(PATIENCE)).ok()?;
    let asked = Asked {
        token: token.to_owned(),
        prompt: prompt.chars().take(MOST_ASKED).collect(),
        confirm,
    };
    writeln!(stream, "{}", serde_json::to_string(&asked).ok()?).ok()?;
    let mut line = String::new();
    io::BufReader::new(stream.take(MOST))
        .read_line(&mut line)
        .ok()?;
    let Answered { answer } = serde_json::from_str(&line).ok()?;
    // For a yes or no, `ssh` looks at the exit code.
    (!confirm || answer == "yes").then_some(answer)
}

/// One question of `ssh`. Dropping it gives no answer.
pub struct Question {
    pub prompt: String,
    pub confirm: bool,
    reply: oneshot::Sender<String>,
}

impl Question {
    pub fn answer(self, answer: String) {
        let _ = self.reply.send(answer);
    }
}

/// Where the askpass program of one login asks. It closes when this is dropped.
pub struct Listener {
    /// What [`VARIABLE`] has to be for `ssh`.
    pub variable: String,
    questions: mpsc::Receiver<Question>,
    task: JoinHandle<()>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        // Also ends the connections that wait for an answer.
        self.task.abort();
    }
}

impl Listener {
    pub async fn open() -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let token = store::random::<32>();
        let variable = format!("{} {token}", listener.local_addr()?.port());
        let (sender, questions) = mpsc::channel(1);
        let task = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    // Other users of this computer can connect too, so only a few at once.
                    accepted = listener.accept(), if connections.len() < 8 => match accepted {
                        Ok((stream, _)) => {
                            let (token, sender) = (token.clone(), sender.clone());
                            connections.spawn(connection(stream, token, sender));
                        }
                        Err(_) => sleep(Duration::from_millis(100)).await,
                    },
                    Some(_) = connections.join_next() => {}
                }
            }
        });
        Ok(Self {
            variable,
            questions,
            task,
        })
    }

    pub async fn next(&mut self) -> Question {
        match self.questions.recv().await {
            Some(question) => question,
            None => std::future::pending().await,
        }
    }
}

async fn connection(
    mut stream: tokio::net::TcpStream,
    token: String,
    questions: mpsc::Sender<Question>,
) {
    let mut line = String::new();
    let mut reader = BufReader::new((&mut stream).take(MOST));
    if !matches!(timeout(QUICK, reader.read_line(&mut line)).await, Ok(Ok(_))) {
        return;
    }
    let Ok(asked) = serde_json::from_str::<Asked>(&line) else {
        return;
    };
    if !bool::from(asked.token.as_bytes().ct_eq(token.as_bytes())) {
        return;
    }
    let (reply, answered) = oneshot::channel();
    let question = Question {
        prompt: asked.prompt,
        confirm: asked.confirm,
        reply,
    };
    if questions.send(question).await.is_err() {
        return;
    }
    let Ok(answer) = answered.await else {
        return;
    };
    if let Ok(mut line) = serde_json::to_string(&Answered { answer }) {
        line.push('\n');
        let _ = timeout(QUICK, stream.write_all(line.as_bytes())).await;
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// What the fake `ssh` of the tests starts in the place of `pocketop`: the test program, which
    /// runs only this. See `tests_of_ssh.rs`.
    #[test]
    fn as_the_program() {
        let Some(file) = env::var_os("POCKETOP_TEST_ANSWER") else {
            return;
        };
        let prompt = env::var("POCKETOP_TEST_PROMPT").unwrap();
        match ask(&prompt) {
            Some(answer) => fs::write(file, format!("{answer}\n")).unwrap(),
            None => std::process::exit(1),
        }
    }

    #[tokio::test]
    async fn only_who_has_the_token_gets_a_question_through() {
        let mut listener = Listener::open().await.unwrap();
        let variable = listener.variable.clone();
        let (port, token) = variable.split_once(' ').unwrap();
        let address = (Ipv4Addr::LOCALHOST, port.parse().unwrap());
        let send = async |line: String| {
            let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
            stream.write_all(line.as_bytes()).await.unwrap();
            stream
        };
        let asked = |token: &str| {
            let asked = Asked {
                token: token.to_owned(),
                prompt: "Password:".into(),
                confirm: false,
            };
            serde_json::to_string(&asked).unwrap() + "\n"
        };
        // Hung up on, without a question to anyone.
        for wrong in [
            asked("no"),
            asked(""),
            "junk\n".into(),
            "a".repeat(17 << 10),
        ] {
            let mut stream = send(wrong).await;
            let mut answer = Vec::new();
            let _ = stream.read_to_end(&mut answer).await;
            assert!(answer.is_empty());
        }
        let right = send(asked(token)).await;
        let question = listener.next().await;
        assert_eq!(question.prompt, "Password:");
        question.answer("secret".into());
        let mut line = String::new();
        BufReader::new(right).read_line(&mut line).await.unwrap();
        assert_eq!(line, "{\"answer\":\"secret\"}\n");

        // Without an answer, the other end sees only the end.
        let mut right = send(asked(token)).await;
        drop(listener.next().await);
        let mut answer = Vec::new();
        right.read_to_end(&mut answer).await.unwrap();
        assert!(answer.is_empty());
    }
}
