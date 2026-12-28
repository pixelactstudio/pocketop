//! Asks systemd for its services over the system bus. Starting `systemctl` for it costs many times
//! as much, and the agent asks twice a minute.
//!
//! It asks only this one question, so it needs no D-Bus library. The format is described in the
//! [specification](https://dbus.freedesktop.org/doc/dbus-specification.html).

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use crate::services::Unit;

const BUS: &str = "/run/dbus/system_bus_socket";
const PATIENCE: Duration = Duration::from_secs(10);
/// Far more than any machine has to say about its services.
const LARGEST: usize = 16 << 20;

const METHOD_CALL: u8 = 1;
const METHOD_RETURN: u8 = 2;
const ERROR: u8 = 3;
const REPLY_SERIAL: u8 = 5;

/// The answer to `ListUnitsByPatterns`, for [`units`].
pub(crate) fn list_services() -> io::Result<Vec<u8>> {
    let mut bus = UnixStream::connect(BUS)?;
    bus.set_read_timeout(Some(PATIENCE))?;
    bus.set_write_timeout(Some(PATIENCE))?;

    // SAFETY: only returns a number.
    let user = unsafe { libc::getuid() }.to_string();
    let user: String = user.bytes().map(|byte| format!("{byte:02x}")).collect();
    write!(bus, "\0AUTH EXTERNAL {user}\r\n")?;
    let mut line = Vec::new();
    while !line.ends_with(b"\n") && line.len() < 512 {
        let mut byte = [0];
        bus.read_exact(&mut byte)?;
        line.push(byte[0]);
    }
    if !line.starts_with(b"OK ") {
        return Err(io::Error::other("the bus does not know this user"));
    }

    // No states means every state.
    let mut arguments = Vec::new();
    arguments.extend(0_u32.to_le_bytes());
    let pattern = "*.service";
    arguments.extend((4 + pattern.len() as u32 + 1).to_le_bytes());
    text(&mut arguments, pattern);

    let mut send = b"BEGIN\r\n".to_vec();
    send.extend(call(
        1,
        ["/org/freedesktop/DBus", "org.freedesktop.DBus"],
        "org.freedesktop.DBus",
        "Hello",
        "",
        &[],
    ));
    send.extend(call(
        2,
        ["/org/freedesktop/systemd1", "org.freedesktop.systemd1"],
        "org.freedesktop.systemd1.Manager",
        "ListUnitsByPatterns",
        "asas",
        &arguments,
    ));
    bus.write_all(&send)?;

    loop {
        let (kind, answers, body) = receive(&mut bus)?;
        match (kind, answers) {
            (METHOD_RETURN, Some(2)) => return Ok(body),
            (ERROR, _) => return Err(io::Error::other("systemd did not answer")),
            // The answer to `Hello`, and signals.
            _ => {}
        }
    }
}

/// The units in an answer of [`list_services`]. Nothing when it is not one.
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

/// The kind of the next message, the call that it answers, and its body.
fn receive(bus: &mut impl Read) -> io::Result<(u8, Option<u32>, Vec<u8>)> {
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
    Ok((start[1], answers, body))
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

        let (kind, answers, body) = receive(&mut &message[..]).unwrap();
        assert_eq!(
            (kind, answers, body),
            (METHOD_RETURN, Some(2), vec![1, 2, 3, 4])
        );
        assert!(receive(&mut &message[..20]).is_err());
    }
}
