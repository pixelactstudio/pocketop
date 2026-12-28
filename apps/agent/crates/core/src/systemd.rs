//! Asks systemd for its services over the system bus, and hears from it when one of them changes.
//! Starting `systemctl` for it costs many times as much, and the agent looks twice a minute.
//!
//! It needs only this, so it needs no D-Bus library. The format is described in the
//! [specification](https://dbus.freedesktop.org/doc/dbus-specification.html).

use std::io::{self, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use crate::services::Unit;

const BUS: &str = "/run/dbus/system_bus_socket";
const PATIENCE: Duration = Duration::from_secs(10);
/// Far more than any machine has to say about its services.
const LARGEST: usize = 16 << 20;

const METHOD_CALL: u8 = 1;
const METHOD_RETURN: u8 = 2;
const REPLY_SERIAL: u8 = 5;

const SIGNAL: u8 = 4;

const SYSTEMD: &str = "org.freedesktop.systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
/// Whatever is new about a service is said in the name of this.
const SERVICE: &str = "org.freedesktop.systemd1.Service";

/// A connection that stays open.
pub(crate) struct Bus {
    stream: BufReader<UnixStream>,
    /// The number of the last call.
    last: u32,
    /// systemd says when a service changes.
    is_told: bool,
}

impl Bus {
    pub(crate) fn connect() -> io::Result<Self> {
        let mut stream = UnixStream::connect(BUS)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;

        // SAFETY: only returns a number.
        let user = unsafe { libc::getuid() }.to_string();
        let user: String = user.bytes().map(|byte| format!("{byte:02x}")).collect();
        write!(stream, "\0AUTH EXTERNAL {user}\r\n")?;
        let mut line = Vec::new();
        while !line.ends_with(b"\n") && line.len() < 512 {
            let mut byte = [0];
            stream.read_exact(&mut byte)?;
            line.push(byte[0]);
        }
        if !line.starts_with(b"OK ") {
            return Err(io::Error::other("the bus does not know this user"));
        }
        stream.write_all(b"BEGIN\r\n")?;

        let mut bus = Self {
            stream: BufReader::new(stream),
            last: 0,
            is_told: false,
        };
        let of_bus = ["/org/freedesktop/DBus", "org.freedesktop.DBus"];
        bus.call(of_bus, of_bus[1], "Hello", "", &[])?;
        // Before the first list, so that nothing gets lost between the two.
        let listen = |bus: &mut Self| -> io::Result<()> {
            for rule in [
                format!("member='PropertiesChanged',arg0='{SERVICE}'"),
                "member='UnitNew'".into(),
                "member='UnitRemoved'".into(),
            ] {
                let mut rule_text = Vec::new();
                text(
                    &mut rule_text,
                    &format!("type='signal',sender='{SYSTEMD}',{rule}"),
                );
                bus.call(of_bus, of_bus[1], "AddMatch", "s", &rule_text)?;
            }
            bus.call(OF_SYSTEMD, MANAGER, "Subscribe", "", &[])?;
            Ok(())
        };
        bus.is_told = listen(&mut bus).is_ok();
        Ok(bus)
    }

    /// Whether a service can have changed since the last call.
    pub(crate) fn has_news(&mut self) -> io::Result<bool> {
        let mut has_news = !self.is_told;
        while self.has_message()? {
            has_news |= receive(&mut self.stream)?.is_about_a_service();
        }
        Ok(has_news)
    }

    /// Whether there is one to receive, without waiting for it.
    fn has_message(&self) -> io::Result<bool> {
        if !self.stream.buffer().is_empty() {
            return Ok(true);
        }
        let mut byte = 0_u8;
        // SAFETY: the pointer is valid for one byte, which also stays in the queue.
        let read = unsafe {
            let flags = libc::MSG_PEEK | libc::MSG_DONTWAIT;
            let socket = self.stream.get_ref().as_raw_fd();
            libc::recv(socket, (&raw mut byte).cast(), 1, flags)
        };
        match read {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            1.. => Ok(true),
            _ => match io::Error::last_os_error() {
                error if error.kind() == io::ErrorKind::WouldBlock => Ok(false),
                error => Err(error),
            },
        }
    }

    /// The answer to `ListUnitsByPatterns`, for [`units`].
    pub(crate) fn list_services(&mut self) -> io::Result<Vec<u8>> {
        // No states means every state.
        let mut arguments = Vec::new();
        arguments.extend(0_u32.to_le_bytes());
        let pattern = "*.service";
        arguments.extend((4 + pattern.len() as u32 + 1).to_le_bytes());
        text(&mut arguments, pattern);
        self.call(
            OF_SYSTEMD,
            MANAGER,
            "ListUnitsByPatterns",
            "asas",
            &arguments,
        )
    }

    /// Returns the body of the answer. What comes before it is thrown away: an answer to an earlier
    /// call, or news that the answer has too.
    fn call(
        &mut self,
        target: [&str; 2],
        interface: &str,
        member: &str,
        signature: &str,
        body: &[u8],
    ) -> io::Result<Vec<u8>> {
        self.last += 1;
        let message = call(self.last, target, interface, member, signature, body);
        self.stream.get_mut().write_all(&message)?;
        loop {
            let message = receive(&mut self.stream)?;
            if message.answers == Some(self.last) {
                return match message.kind {
                    METHOD_RETURN => Ok(message.body),
                    _ => Err(io::Error::other("the bus refused a call")),
                };
            }
        }
    }
}

const OF_SYSTEMD: [&str; 2] = ["/org/freedesktop/systemd1", SYSTEMD];

struct Message {
    kind: u8,
    /// The call that it answers.
    answers: Option<u32>,
    body: Vec<u8>,
}

impl Message {
    fn is_about_a_service(&self) -> bool {
        let mut body = Cursor {
            bytes: &self.body,
            at: 0,
        };
        // All that it can be begin with a text: what has changed, or the name of the unit.
        let about = |text: &str| text == SERVICE || text.ends_with(".service");
        self.kind == SIGNAL && body.text().is_some_and(about)
    }
}

/// The units in an answer of [`Bus::list_services`]. Nothing when it is not one.
pub(crate) fn units(body: &[u8]) -> Option<Vec<Unit<'_>>> {
    let mut read = Cursor { bytes: body, at: 0 };
    let length = read.number()? as usize;
    read.align(8);
    let end = read.at.checked_add(length)?;
    let mut units = Vec::new();
    while read.at < end {
        read.align(8);
        let name = read.text()?;
        let description = read.text()?;
        let load = read.text()?;
        let active = read.text()?;
        let sub = read.text()?;
        // The unit that it follows, its path, and the job that waits for it.
        read.text()?;
        read.text()?;
        read.number()?;
        read.text()?;
        read.text()?;
        // Others mention this unit, but it is not installed.
        if load != "not-found" {
            units.push(Unit {
                name,
                active,
                sub,
                description: description.trim(),
            });
        }
    }
    // As `systemctl` sorts them.
    units.sort_by_cached_key(|unit| unit.name.to_ascii_lowercase());
    Some(units)
}

fn pad(message: &mut Vec<u8>, to: usize) {
    message.resize(message.len().next_multiple_of(to), 0);
}

fn text(message: &mut Vec<u8>, value: &str) {
    pad(message, 4);
    message.extend((value.len() as u32).to_le_bytes());
    message.extend(value.as_bytes());
    message.push(0);
}

/// A method call. `target` is the path of the object and the name of who has it.
fn call(
    serial: u32,
    target: [&str; 2],
    interface: &str,
    member: &str,
    signature: &str,
    body: &[u8],
) -> Vec<u8> {
    let mut message = vec![b'l', METHOD_CALL, 0, 1];
    message.extend((body.len() as u32).to_le_bytes());
    message.extend(serial.to_le_bytes());
    // The length of the header fields comes here.
    message.extend([0; 4]);
    let [path, destination] = target;
    let fields = [
        (1, b'o', path),
        (2, b's', interface),
        (3, b's', member),
        (6, b's', destination),
    ];
    for (code, kind, value) in fields {
        pad(&mut message, 8);
        message.extend([code, 1, kind, 0]);
        text(&mut message, value);
    }
    if !signature.is_empty() {
        pad(&mut message, 8);
        message.extend([8, 1, b'g', 0, signature.len() as u8]);
        message.extend(signature.as_bytes());
        message.push(0);
    }
    let length = message.len() as u32 - 16;
    message[12..16].copy_from_slice(&length.to_le_bytes());
    pad(&mut message, 8);
    message.extend(body);
    message
}

fn receive(bus: &mut impl Read) -> io::Result<Message> {
    let broken = || io::Error::other("the bus sent something else");
    let mut start = [0; 16];
    bus.read_exact(&mut start)?;
    let mut read = Cursor {
        bytes: &start,
        at: 4,
    };
    let (body, _serial, fields) = (read.number(), read.number(), read.number());
    let (body, fields) = (body.ok_or_else(broken)?, fields.ok_or_else(broken)?);
    let (body, fields) = (body as usize, fields as usize);
    // systemd is on the same machine, so it has the same byte order.
    if start[0] != b'l' || body > LARGEST || fields > LARGEST {
        return Err(broken());
    }
    let mut rest = vec![0; fields.next_multiple_of(8) + body];
    bus.read_exact(&mut rest)?;
    let body = rest.split_off(fields.next_multiple_of(8));

    let mut read = Cursor {
        bytes: &rest[..fields],
        at: 0,
    };
    let mut answers = None;
    while answers.is_none() && read.at < fields {
        read.align(8);
        let code = read.bytes(1).ok_or_else(broken)?[0];
        let kind = read.signature().ok_or_else(broken)?;
        match kind {
            "u" => {
                let number = read.number().ok_or_else(broken)?;
                answers = (code == REPLY_SERIAL).then_some(number);
            }
            "s" | "o" => {
                read.text().ok_or_else(broken)?;
            }
            "g" => {
                read.signature().ok_or_else(broken)?;
            }
            _ => return Err(broken()),
        }
    }
    Ok(Message {
        kind: start[1],
        answers,
        body,
    })
}

/// Reads the values of a message one after the other. Nothing when it ends early.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn align(&mut self, to: usize) {
        self.at = self.at.next_multiple_of(to);
    }

    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let bytes = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(bytes)
    }

    fn number(&mut self) -> Option<u32> {
        self.align(4);
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }

    /// A text with the given length, and the zero after it.
    fn ended(&mut self, length: usize) -> Option<&'a str> {
        let text = self.bytes(length.checked_add(1)?)?;
        str::from_utf8(&text[..length]).ok()
    }

    fn text(&mut self) -> Option<&'a str> {
        let length = self.number()? as usize;
        self.ended(length)
    }

    fn signature(&mut self) -> Option<&'a str> {
        let length = self.bytes(1)?[0];
        self.ended(length.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer as systemd sends it, with units of name, load state and description.
    fn answer(units: &[[&str; 3]]) -> Vec<u8> {
        let mut list = Vec::new();
        for [name, load, description] in units {
            pad(&mut list, 8);
            for value in [name, description, load, "active", "running", ""] {
                text(&mut list, value);
            }
            text(&mut list, "/org/freedesktop/systemd1/unit/x");
            pad(&mut list, 4);
            list.extend(0_u32.to_le_bytes());
            text(&mut list, "");
            text(&mut list, "/");
        }
        let mut body = (list.len() as u32).to_le_bytes().to_vec();
        pad(&mut body, 8);
        body.extend(list);
        body
    }

    #[test]
    fn reads_the_services_of_an_answer() {
        let body = answer(&[
            ["b.service", "loaded", " Second "],
            ["gone.service", "not-found", "gone"],
            ["A@x-1.service", "loaded", "First"],
        ]);
        let found = units(&body).unwrap();
        let names: Vec<_> = found.iter().map(|unit| unit.name).collect();
        assert_eq!(names, ["A@x-1.service", "b.service"]);
        assert_eq!(found[1].description, "Second");
        assert_eq!((found[1].active, found[1].sub), ("active", "running"));

        assert_eq!(units(&answer(&[])), Some(Vec::new()));
        // A cut answer is not a shorter list.
        assert_eq!(units(&body[..body.len() - 3]), None);
    }

    #[test]
    fn finds_the_call_that_a_message_answers() {
        let mut message = vec![b'l', METHOD_RETURN, 1, 1];
        message.extend(4_u32.to_le_bytes());
        message.extend(9_u32.to_le_bytes());
        message.extend([0; 4]);
        message.extend([6, 1, b's', 0]);
        text(&mut message, ":1.7");
        pad(&mut message, 8);
        message.extend([8, 1, b'g', 0, 1, b'u', 0]);
        pad(&mut message, 8);
        message.extend([REPLY_SERIAL, 1, b'u', 0]);
        message.extend(2_u32.to_le_bytes());
        let length = message.len() as u32 - 16;
        message[12..16].copy_from_slice(&length.to_le_bytes());
        pad(&mut message, 8);
        message.extend([1, 2, 3, 4]);

        let found = receive(&mut &message[..]).unwrap();
        assert_eq!((found.kind, found.answers), (METHOD_RETURN, Some(2)));
        assert_eq!(found.body, [1, 2, 3, 4]);
        assert!(receive(&mut &message[..20]).is_err());
    }

    #[test]
    fn news_are_only_those_about_services() {
        let about = |kind, first: &str| {
            let mut body = Vec::new();
            text(&mut body, first);
            let answers = None;
            Message {
                kind,
                answers,
                body,
            }
            .is_about_a_service()
        };
        assert!(about(SIGNAL, "org.freedesktop.systemd1.Service"));
        assert!(about(SIGNAL, "nginx.service"));
        assert!(!about(SIGNAL, "run-docker.mount"));
        assert!(!about(SIGNAL, ":1.7"), "the name on the bus");
        assert!(!about(METHOD_RETURN, "nginx.service"));
    }

    /// Only where the tests run on a system with systemd.
    #[test]
    fn a_connection_answers_again_and_again() {
        let Ok(mut bus) = Bus::connect() else { return };
        for _ in 0..2 {
            let answer = bus.list_services().unwrap();
            assert!(!units(&answer).unwrap().is_empty());
            bus.has_news().unwrap();
        }
    }
}
