//! Small servers on loopback that write down what they get.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

/// Generous, because the machine that runs the tests can be busy.
const PATIENCE: Duration = Duration::from_secs(60);

/// Can be read and written, encrypted or not.
pub trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

pub struct Server {
    pub port: u16,
    inbox: Receiver<String>,
}

impl Server {
    /// The next request, or conversation with a mail server.
    pub fn next(&self) -> String {
        self.inbox.recv_timeout(PATIENCE).expect("nothing arrived")
    }

    pub fn is_silent(&self, time: Duration) -> bool {
        self.inbox.recv_timeout(time) == Err(RecvTimeoutError::Timeout)
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
}

/// Runs `answer` for every connection, one after the other. What it returns is the record.
pub fn listen(
    mut answer: impl FnMut(usize, TcpStream) -> Option<String> + Send + 'static,
) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (log, inbox) = mpsc::channel();
    thread::spawn(move || {
        for (count, stream) in listener.incoming().enumerate() {
            let stream = stream.unwrap();
            stream.set_read_timeout(Some(PATIENCE)).unwrap();
            if let Some(record) = answer(count, stream)
                && log.send(record).is_err()
            {
                return;
            }
        }
    });
    Server { port, inbox }
}

/// Gives each request the next answer, and the last one to all that follow. An answer is a status
/// with headers and body, such as `429 X\r\nRetry-After: 5\r\n\r\nslow down`.
pub fn http(answers: &[&str]) -> Server {
    let answers: Vec<String> = answers.iter().map(|&answer| answer.to_owned()).collect();
    listen(move |count, mut stream| {
        let request = read_request(&mut stream)?;
        let answer = &answers[count.min(answers.len() - 1)];
        write_answer(&mut stream, answer);
        Some(request)
    })
}

pub fn read_request(stream: &mut dyn Stream) -> Option<String> {
    let mut reader = BufReader::new(stream);
    let mut request = String::new();
    let mut length = 0;
    loop {
        let start = request.len();
        reader
            .read_line(&mut request)
            .ok()
            .filter(|read| *read > 0)?;
        let line = request[start..].trim_end().to_lowercase();
        if let Some(value) = line.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        if line.is_empty() {
            break;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(request + &String::from_utf8(body).unwrap())
}

pub fn write_answer(stream: &mut dyn Stream, answer: &str) {
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((answer, ""));
    let length = body.len();
    let answer =
        format!("HTTP/1.1 {head}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}");
    // The client may be gone already.
    let _ = stream.write_all(answer.as_bytes());
    let _ = stream.flush();
}

/// Speaks just enough SMTP. Returns everything the client said. `answer` can replace the answer to
/// a line.
pub fn smtp(
    stream: &mut dyn Stream,
    greets: bool,
    answer: impl Fn(&str) -> Option<&'static str>,
) -> String {
    let mut reader = BufReader::new(stream);
    let say = |reader: &mut BufReader<&mut dyn Stream>, text: &str| {
        let _ = reader.get_mut().write_all(format!("{text}\r\n").as_bytes());
        let _ = reader.get_mut().flush();
    };
    if greets {
        say(&mut reader, "220 test");
    }
    let mut said = String::new();
    let mut in_mail = false;
    loop {
        let start = said.len();
        if !matches!(reader.read_line(&mut said), Ok(1..)) {
            return said;
        }
        let line = said[start..].trim_end().to_owned();
        let command = line.split([' ', ':']).next().unwrap_or_default();
        if in_mail {
            if line == "." {
                in_mail = false;
                say(&mut reader, "250 taken");
            }
        } else if let Some(text) = answer(&line) {
            say(&mut reader, text);
        } else {
            match command {
                "EHLO" => say(
                    &mut reader,
                    "250-test\r\n250-8BITMIME\r\n250 AUTH PLAIN LOGIN",
                ),
                "AUTH" => say(&mut reader, "235 welcome"),
                "DATA" => {
                    in_mail = true;
                    say(&mut reader, "354 go on");
                }
                "QUIT" => {
                    say(&mut reader, "221 bye");
                    return said;
                }
                "STARTTLS" => {
                    say(&mut reader, "220 ready");
                    return said;
                }
                _ => say(&mut reader, "250 fine"),
            }
        }
    }
}
