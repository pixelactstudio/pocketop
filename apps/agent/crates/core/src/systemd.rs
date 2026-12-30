//! Asks systemd for its services over the system bus, and hears from it when one of them changes.
//! Starting `systemctl` for it costs many times as much, and the agent looks twice a minute.
//!
//! It needs only this and [the health of drives](crate::health), so it needs no D-Bus library. The format is described in the
//! [specification](https://dbus.freedesktop.org/doc/dbus-specification.html).

use std::collections::HashSet;
use std::io::{self, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use crate::services::{Details, Unit, is_enabled};

const BUS: &str = "/run/dbus/system_bus_socket";
const PATIENCE: Duration = Duration::from_secs(10);
/// Far more than any machine has to say about its services.
const LARGEST: usize = 16 << 20;
/// Calls without an answer yet. The usual bus allows 128.
const AT_ONCE: usize = 100;

const METHOD_CALL: u8 = 1;
const METHOD_RETURN: u8 = 2;
const SIGNAL: u8 = 4;

/// The bus would start a service that does not run. What is not there is not needed.
const NO_AUTO_START: u8 = 2;

const PATH: u8 = 1;
const MEMBER: u8 = 3;
const REPLY_SERIAL: u8 = 5;

const SYSTEMD: &str = "org.freedesktop.systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const UNIT: &str = "org.freedesktop.systemd1.Unit";
/// Whatever is new about a service is said in the name of this.
const SERVICE: &str = "org.freedesktop.systemd1.Service";
/// Before the name of a unit.
const UNITS: &str = "/org/freedesktop/systemd1/unit/";

/// A connection that stays open.
pub(crate) struct Bus {
    stream: BufReader<UnixStream>,
    /// The number of the last call.
    last: u32,
    /// systemd says when a service changes.
    is_told: bool,
    news: News,
}

/// What systemd has said since somebody last took it.
#[derive(Default)]
pub(crate) struct News {
    /// The services that have changed in any way.
    pub services: HashSet<String>,
    /// What starts with the system can be different for all of them.
    pub files: bool,
}

impl Bus {
    /// Only to ask something.
    pub(crate) fn open() -> io::Result<Self> {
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
            news: News::default(),
        };
        bus.call(OF_BUS, OF_BUS[1], "Hello", "", &[])?;
        Ok(bus)
    }

    /// Also hears what is new about services.
    pub(crate) fn connect() -> io::Result<Self> {
        let mut bus = Self::open()?;
        // Before the first list, so that nothing gets lost between the two.
        let listen = |bus: &mut Self| -> io::Result<()> {
            for rule in [
                format!("member='PropertiesChanged',arg0='{SERVICE}'"),
                "member='UnitNew'".into(),
                "member='UnitRemoved'".into(),
                "member='UnitFilesChanged'".into(),
                "member='Reloading'".into(),
            ] {
                let mut rule_text = Vec::new();
                text(
                    &mut rule_text,
                    &format!("type='signal',sender='{SYSTEMD}',{rule}"),
                );
                bus.call(OF_BUS, OF_BUS[1], "AddMatch", "s", &rule_text)?;
            }
            bus.call(OF_SYSTEMD, MANAGER, "Subscribe", "", &[])?;
            Ok(())
        };
        bus.is_told = listen(&mut bus).is_ok();
        Ok(bus)
    }

    /// Whether a service can have changed since [`Bus::take_news`].
    pub(crate) fn has_news(&mut self) -> io::Result<bool> {
        while self.has_message()? {
            let message = receive(&mut self.stream)?;
            self.news.add(&message);
        }
        Ok(!self.is_told || self.news.files || !self.news.services.is_empty())
    }

    /// Nothing when systemd does not say what is new.
    pub(crate) fn take_news(&mut self) -> Option<News> {
        self.is_told.then(|| std::mem::take(&mut self.news))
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

    /// What is not in the list, for each of these services with their active state. Asks for single
    /// values, because `systemctl` makes systemd tell all that it knows about a unit.
    pub(crate) fn details(&mut self, services: &[(&str, &str)]) -> io::Result<Vec<Details>> {
        let mut details = vec![Details::default(); services.len()];
        let mut wanted = Vec::new();
        for (index, (_, active)) in services.iter().enumerate() {
            wanted.extend([UNIT_FILE_STATE, STATE_CHANGE, RESTARTS].map(|value| (index, value)));
            // The others have none.
            if *active != "inactive" {
                wanted.extend([MAIN_PID, CONTROL_GROUP].map(|value| (index, value)));
            }
        }
        for wanted in wanted.chunks(AT_ONCE) {
            let first = self.last + 1;
            let mut calls = Vec::new();
            for (index, [interface, name]) in wanted {
                self.last += 1;
                let path = path_of(services[*index].0);
                let mut body = Vec::new();
                text(&mut body, interface);
                text(&mut body, name);
                let target = [&path, SYSTEMD];
                calls.extend(call(self.last, target, PROPERTIES, "Get", "ss", &body));
            }
            self.stream.get_mut().write_all(&calls)?;
            let mut missing = wanted.len();
            while missing > 0 {
                let message = receive(&mut self.stream)?;
                self.news.add(&message);
                let answers = message.answers.and_then(|serial| serial.checked_sub(first));
                let Some((index, value)) = answers.and_then(|at| wanted.get(at as usize)) else {
                    continue;
                };
                missing -= 1;
                // An old systemd does not know all of them.
                if message.kind == METHOD_RETURN {
                    set(&mut details[*index], *value, &message.body);
                }
            }
        }
        Ok(details)
    }

    /// Returns the body of the answer. An answer to an earlier call that comes before it is thrown
    /// away. Only an error of the kind `Other` leaves the connection as it was.
    pub(crate) fn call(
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
            self.news.add(&message);
            if message.answers == Some(self.last) {
                return match message.kind {
                    METHOD_RETURN => Ok(message.body),
                    _ => Err(io::Error::other("the bus refused a call")),
                };
            }
        }
    }
}

/// The bus itself.
pub(crate) const OF_BUS: [&str; 2] = ["/org/freedesktop/DBus", "org.freedesktop.DBus"];
const OF_SYSTEMD: [&str; 2] = ["/org/freedesktop/systemd1", SYSTEMD];

pub(crate) const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
type Value = [&'static str; 2];
const UNIT_FILE_STATE: Value = [UNIT, "UnitFileState"];
const STATE_CHANGE: Value = [UNIT, "StateChangeTimestamp"];
const RESTARTS: Value = [SERVICE, "NRestarts"];
const MAIN_PID: Value = [SERVICE, "MainPID"];
const CONTROL_GROUP: Value = [SERVICE, "ControlGroup"];

/// Puts the answer to a `Get` where it belongs.
fn set(details: &mut Details, value: Value, body: &[u8]) {
    let mut read = Cursor { bytes: body, at: 0 };
    match (value, read.signature()) {
        (UNIT_FILE_STATE, Some("s")) => details.enabled = read.text().and_then(is_enabled),
        (CONTROL_GROUP, Some("s")) => {
            let group = read.text().filter(|group| !group.is_empty());
            details.group = group.map(str::to_owned);
        }
        (RESTARTS, Some("u")) => details.restarts = read.number(),
        (MAIN_PID, Some("u")) => details.pid = read.number().filter(|pid| *pid != 0),
        (STATE_CHANGE, Some("t")) => {
            // In microseconds. `systemctl` only tells whole seconds.
            let seconds = read.long().filter(|time| *time != 0);
            details.since = seconds.map(|time| (time / 1_000_000 * 1000) as i64);
        }
        _ => {}
    }
}

/// The object of a unit. Its name can only have letters and digits there.
fn path_of(unit: &str) -> String {
    let mut path = UNITS.to_owned();
    for (index, byte) in unit.bytes().enumerate() {
        match byte {
            b'0'..=b'9' if index == 0 => path.push_str(&format!("_{byte:02x}")),
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => path.push(byte.into()),
            _ => path.push_str(&format!("_{byte:02x}")),
        }
    }
    path
}

/// The other way round.
fn unit_of(path: &str) -> Option<String> {
    let mut parts = path.strip_prefix(UNITS)?.split('_');
    let mut unit = parts.next()?.as_bytes().to_vec();
    for part in parts {
        unit.push(u8::from_str_radix(part.get(..2)?, 16).ok()?);
        unit.extend(&part.as_bytes()[2..]);
    }
    String::from_utf8(unit).ok()
}

struct Message {
    kind: u8,
    /// The object and the name of a signal.
    path: Option<String>,
    member: Option<String>,
    /// The call that it answers.
    answers: Option<u32>,
    body: Vec<u8>,
}

impl News {
    fn add(&mut self, message: &Message) {
        if message.kind != SIGNAL {
            return;
        }
        let mut body = Cursor {
            bytes: &message.body,
            at: 0,
        };
        match message.member.as_deref() {
            Some("PropertiesChanged") if body.text() == Some(SERVICE) => {
                let unit = message.path.as_deref().and_then(unit_of);
                self.services.extend(unit);
            }
            Some("UnitNew" | "UnitRemoved") => {
                let service = body.text().filter(|unit| unit.ends_with(".service"));
                self.services.extend(service.map(str::to_owned));
            }
            Some("UnitFilesChanged" | "Reloading") => self.files = true,
            _ => {}
        }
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

pub(crate) fn pad(message: &mut Vec<u8>, to: usize) {
    message.resize(message.len().next_multiple_of(to), 0);
}

pub(crate) fn text(message: &mut Vec<u8>, value: &str) {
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
    let mut message = vec![b'l', METHOD_CALL, NO_AUTO_START, 1];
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
    let (mut path, mut member, mut answers) = (None, None, None);
    while read.at < fields {
        read.align(8);
        let code = read.bytes(1).ok_or_else(broken)?[0];
        let kind = read.signature().ok_or_else(broken)?;
        match kind {
            "u" => {
                let number = read.number().ok_or_else(broken)?;
                if code == REPLY_SERIAL {
                    answers = Some(number);
                }
            }
            "s" | "o" => {
                let text = read.text().ok_or_else(broken)?;
                match code {
                    PATH => path = Some(text.to_owned()),
                    MEMBER => member = Some(text.to_owned()),
                    _ => {}
                }
            }
            "g" => {
                read.signature().ok_or_else(broken)?;
            }
            _ => return Err(broken()),
        }
    }
    Ok(Message {
        kind: start[1],
        path,
        member,
        answers,
        body,
    })
}

/// Reads the values of a message one after the other. Nothing when it ends early.
pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    pub(crate) at: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    pub(crate) fn align(&mut self, to: usize) {
        self.at = self.at.next_multiple_of(to);
    }

    pub(crate) fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let bytes = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(bytes)
    }

    pub(crate) fn number(&mut self) -> Option<u32> {
        self.align(4);
        Some(u32::from_le_bytes(self.bytes(4)?.try_into().ok()?))
    }

    pub(crate) fn long(&mut self) -> Option<u64> {
        self.align(8);
        Some(u64::from_le_bytes(self.bytes(8)?.try_into().ok()?))
    }

    /// A text with the given length, and the zero after it.
    fn ended(&mut self, length: usize) -> Option<&'a str> {
        let text = self.bytes(length.checked_add(1)?)?;
        str::from_utf8(&text[..length]).ok()
    }

    pub(crate) fn text(&mut self) -> Option<&'a str> {
        let length = self.number()? as usize;
        self.ended(length)
    }

    pub(crate) fn signature(&mut self) -> Option<&'a str> {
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
    fn news_say_which_service_has_changed() {
        let news = |kind, path: &str, member: &str, first: &str| {
            let mut body = Vec::new();
            text(&mut body, first);
            let mut news = News::default();
            news.add(&Message {
                kind,
                path: Some(path.into()),
                member: Some(member.into()),
                answers: None,
                body,
            });
            (Vec::from_iter(news.services), news.files)
        };
        let of = |name: &str| (vec![name.to_owned()], false);
        let nothing = (Vec::new(), false);
        let manager = OF_SYSTEMD[0];
        let unit = path_of("A@x-1.service");
        let changed = "PropertiesChanged";
        assert_eq!(news(SIGNAL, &unit, changed, SERVICE), of("A@x-1.service"));
        assert_eq!(news(SIGNAL, &unit, changed, UNIT), nothing);
        let new = "nginx.service";
        assert_eq!(news(SIGNAL, manager, "UnitNew", new), of(new));
        assert_eq!(news(SIGNAL, manager, "UnitNew", "a.mount"), nothing);
        assert_eq!(news(SIGNAL, manager, "NameAcquired", ":1.7"), nothing);
        assert_eq!(news(METHOD_RETURN, manager, "UnitNew", new), nothing);
        let files = (Vec::new(), true);
        assert_eq!(news(SIGNAL, manager, "UnitFilesChanged", ""), files);
        assert_eq!(news(SIGNAL, manager, "Reloading", ""), files);
    }

    #[test]
    fn a_unit_has_a_path_without_other_letters() {
        let name = "7-a_b@x\\x2dé.service";
        let path = path_of(name);
        assert_eq!(
            path,
            format!("{UNITS}_37_2da_5fb_40x_5cx2d_c3_a9_2eservice")
        );
        assert_eq!(unit_of(&path).as_deref(), Some(name));
        assert_eq!(unit_of("/org/freedesktop/systemd1"), None);
        assert_eq!(unit_of(&format!("{UNITS}a_2")), None);
        assert_eq!(unit_of(&format!("{UNITS}a_é")), None);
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
