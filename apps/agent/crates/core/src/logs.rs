//! The log of the system: the journal on Linux, the event log on Windows, the unified log on
//! macOS.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::protocol::LogMinute;
use crate::types::wire;
use crate::{Severity, TimeRange};

wire! {
    pub struct LogLine {
        /// Unix milliseconds.
        pub time: i64,
        pub severity: Severity,
        /// The service or program that wrote it.
        pub source: String,
        pub message: String,
    }

    #[derive(Default)]
    pub struct LogQuery {
        /// Only this service.
        pub service: Option<String>,
        /// Only lines after this time, in Unix milliseconds.
        pub after: Option<i64>,
        /// Only lines before this time, in Unix milliseconds.
        pub before: Option<i64>,
        /// At most this many of the newest lines.
        pub limit: usize,
        /// Only lines that are at least this severe.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub severity: Option<Severity>,
        /// Only lines with this text in the message or the source. Upper and lower case are the
        /// same.
        #[cfg_attr(feature = "ts", ts(optional = nullable))]
        pub search: Option<String>,
    }
}

/// More lines than anyone reads, and few enough to keep in memory.
const MOST_LINES: usize = 10_000;
/// What is kept of one text while the journal is read. A search looks at this much.
#[cfg(any(unix, test))]
const LONGEST_READ: usize = 16 * 1024;
/// How often to look whether somebody still waits for the answer.
#[cfg(unix)]
const LOOK: Duration = Duration::from_millis(50);
const TOO_LONG: &str = "This takes too long. Choose a shorter time.";
/// What was found so far is an answer, but nothing at all could be mistaken for "there is nothing".
const NOT_FOUND_YET: &str = "Nothing found in the newest lines, and the log is too long to search \
     all of it. Choose a service or a level.";
#[cfg(target_os = "linux")]
const ONLY_OWN: &str = "You may only read your own log. To see the rest, run `sudo usermod -aG \
     systemd-journal $USER` and log in again.";
#[cfg(target_os = "macos")]
const ONLY_OWN: &str = "Only an administrator of this Mac may read its log.";
/// What the program that reads the log says when it may not read all of it.
#[cfg(unix)]
const REFUSALS: &[&str] = if cfg!(target_os = "linux") {
    &["not seeing messages from other", "insufficient permissions"]
} else {
    &["not permitted", "Must be admin"]
};

/// For the user who asks, with everything that the user may see.
const OWN: Reader = Reader {
    show: &str::to_owned,
    is_wanted: &|| true,
    patience: Duration::from_secs(60),
    // journalctl has no use for more in JSON either, unless it is asked for everything.
    longest_message: if cfg!(target_os = "linux") {
        4096
    } else {
        usize::MAX
    },
    most_bytes: usize::MAX,
    advice: None,
};

/// What to do when this user may only read their own lines of the log, so that [`logs`] leaves out
/// the rest without a word.
pub fn log_limit() -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    {
        let whole = Reader {
            advice: Some(ONLY_OWN),
            ..OWN
        };
        let newest = whole.logs(&LogQuery {
            limit: 1,
            ..LogQuery::default()
        });
        newest
            .err()
            .and_then(|problem| (problem == ONLY_OWN).then_some(ONLY_OWN))
    }
    #[cfg(not(target_os = "linux"))]
    None
}

/// Oldest first. Slow, so call it from a thread that may wait.
pub fn logs(query: &LogQuery) -> Result<Vec<LogLine>, String> {
    OWN.logs(query)
}

/// Lines per minute in a range. As slow as [`logs`].
pub fn log_activity(range: TimeRange, service: Option<String>) -> Result<Vec<LogMinute>, String> {
    OWN.activity(range, service)
}

/// Reads the log for someone who may not have all of it.
pub struct Reader<'a> {
    /// What may be seen of a message. Also the search only sees that: otherwise it could find out
    /// the rest letter by letter.
    pub show: &'a (dyn Fn(&str) -> String + Sync),
    /// Whether somebody still waits for the answer.
    pub is_wanted: &'a (dyn Fn() -> bool + Sync),
    pub patience: Duration,
    /// In bytes. What is longer gets cut.
    pub longest_message: usize,
    /// Of the whole answer as JSON.
    pub most_bytes: usize,
    /// What to do when this program may only read a part of the log. Without it, that part is
    /// enough, as long as there is something in it.
    pub advice: Option<&'a str>,
}

impl Reader<'_> {
    /// Oldest first. When there is no time to look at everything, the newest lines are there.
    pub fn logs(&self, query: &LogQuery) -> Result<Vec<LogLine>, String> {
        check_service(query.service.as_deref())?;
        let limit = query.limit.min(MOST_LINES);
        if limit == 0 {
            return Ok(Vec::new());
        }
        let mut lines = read(self, query, limit)?;
        lines.sort_by_key(|line| line.time);
        Ok(lines)
    }

    /// Lines per minute in a range. Counts them one by one, however many there are.
    pub fn activity(
        &self,
        range: TimeRange,
        service: Option<String>,
    ) -> Result<Vec<LogMinute>, String> {
        check_service(service.as_deref())?;
        let query = LogQuery {
            service,
            after: Some(range.from.saturating_sub(1)),
            before: Some(range.to),
            ..LogQuery::default()
        };
        let mut minutes = BTreeMap::new();
        let mut count = |time: i64, severity| {
            if !is_between(&query, time) {
                return;
            }
            let minute = time.div_euclid(MINUTE) * MINUTE;
            let minute = minutes.entry(minute).or_insert(LogMinute {
                time: minute,
                lines: 0,
                warnings: 0,
                errors: 0,
            });
            minute.lines += 1;
            match severity {
                Severity::Info => {}
                Severity::Warning => minute.warnings += 1,
                Severity::Critical => minute.errors += 1,
            }
        };
        // A part of it would look as if there had been nothing before.
        if count_lines(self, &query, &mut count)? {
            Ok(minutes.into_values().collect())
        } else {
            Err(TOO_LONG.into())
        }
    }
}

const MINUTE: i64 = 60_000;

fn check_service(service: Option<&str>) -> Result<(), String> {
    if service.is_some_and(|service| !crate::actions::is_service_name(service)) {
        return Err("This is not the name of a service.".into());
    }
    Ok(())
}

fn is_between(query: &LogQuery, time: i64) -> bool {
    query.after.is_none_or(|after| time > after) && query.before.is_none_or(|before| time < before)
}

/// Takes the lines that a query asks for, the newest first.
struct Collected<'a> {
    reader: &'a Reader<'a>,
    query: &'a LogQuery,
    /// In small letters.
    search: Option<String>,
    limit: usize,
    lines: Vec<LogLine>,
    bytes: usize,
}

impl<'a> Collected<'a> {
    fn new(reader: &'a Reader, query: &'a LogQuery, limit: usize) -> Self {
        let search = query.search.as_ref().filter(|search| !search.is_empty());
        Self {
            reader,
            query,
            search: search.map(|search| search.to_lowercase()),
            limit,
            lines: Vec::new(),
            bytes: 0,
        }
    }

    /// Whether there is room for more.
    fn add(&mut self, mut line: LogLine) -> bool {
        if !is_between(self.query, line.time) {
            return true;
        }
        line.message = (self.reader.show)(&line.message);
        let has = |text: &str, search: &String| text.to_lowercase().contains(search);
        if let Some(search) = &self.search
            && !has(&line.message, search)
            && !has(&line.source, search)
        {
            return true;
        }
        if line.message.len() > self.reader.longest_message {
            let end = line
                .message
                .floor_char_boundary(self.reader.longest_message);
            line.message.truncate(end);
            line.message.push('…');
        }
        if self.reader.most_bytes < usize::MAX {
            self.bytes += serde_json::to_string(&line).map_or(0, |text| text.len() + 1);
            if self.bytes > self.reader.most_bytes {
                return false;
            }
        }
        self.lines.push(line);
        self.lines.len() < self.limit
    }

    #[cfg(any(target_os = "linux", test))]
    fn finish(mut self, in_time: bool) -> Result<Vec<LogLine>, String> {
        if self.lines.is_empty() && !in_time {
            return Err(NOT_FOUND_YET.into());
        }
        // Lines of the same moment stay in their order when they are sorted.
        self.lines.reverse();
        Ok(self.lines)
    }
}

#[cfg(target_os = "linux")]
fn read(reader: &Reader, query: &LogQuery, limit: usize) -> Result<Vec<LogLine>, String> {
    let fields = "MESSAGE,PRIORITY,SYSLOG_IDENTIFIER,_SYSTEMD_UNIT,_COMM";
    let mut collected = Collected::new(reader, query, limit);
    let mut command = journal(query, fields);
    // Without this, a message of more than a few thousand letters is missing, such as the report of
    // a crash. `read_line` keeps only the start of it.
    command.arg("--all");
    let end = lines_of(command, reader, |line| {
        parse_line(line).is_none_or(|line| collected.add(line))
    })?;
    // Someone who follows the log gets nothing new most of the time.
    if collected.lines.is_empty() && query.after.is_none() && end.is_partial {
        return Err(ONLY_OWN.into());
    }
    collected.finish(end.in_time)
}

/// Whether there was time for all of them.
#[cfg(target_os = "linux")]
fn count_lines(
    reader: &Reader,
    query: &LogQuery,
    count: &mut (dyn FnMut(i64, Severity) + Send),
) -> Result<bool, String> {
    let mut is_empty = true;
    let end = lines_of(journal(query, "PRIORITY"), reader, |line| {
        if let Some((time, severity)) = parse_time(line) {
            count(time, severity);
            is_empty = false;
        }
        true
    })?;
    // It would look as if nothing had happened.
    if is_empty && end.is_partial {
        return Err(ONLY_OWN.into());
    }
    Ok(end.in_time)
}

#[cfg(unix)]
struct End {
    in_time: bool,
    /// The lines of others are missing, because this user may not read them.
    #[cfg_attr(target_os = "macos", allow(dead_code, reason = "there it is an error"))]
    is_partial: bool,
}

/// Shows the newest lines first. The search is not part of it, because journalctl only knows
/// patterns, and cannot look at what may be shown.
#[cfg(target_os = "linux")]
fn journal(query: &LogQuery, fields: &str) -> std::process::Command {
    // One argument each, and every value behind the name of its option, so none of them can be
    // taken for something else.
    let mut command = std::process::Command::new("journalctl");
    command
        .args(["--output=json", "--no-pager", "--reverse"])
        .arg(format!("--output-fields={fields}"));
    if let Some(service) = &query.service {
        command.arg(format!("--unit={service}"));
    }
    match query.severity {
        Some(Severity::Critical) => _ = command.arg("--priority=err"),
        Some(Severity::Warning) => _ = command.arg("--priority=warning"),
        Some(Severity::Info) | None => {}
    }
    for (option, time) in [("since", query.after), ("until", query.before)] {
        if let Some(time) = time.map(|time| time.max(0)) {
            command.arg(format!("--{option}=@{}.{:03}", time / 1000, time % 1000));
        }
    }
    command
}

/// Passes on every line that a program prints, until `each` has enough.
#[cfg(unix)]
fn lines_of(
    mut command: std::process::Command,
    reader: &Reader,
    mut each: impl FnMut(&[u8]) -> bool + Send,
) -> Result<End, String> {
    use std::io::{BufReader, Read};
    use std::process::Stdio;
    use std::sync::mpsc::{RecvTimeoutError, channel};
    use std::thread;
    use std::time::Instant;

    let mut child = command
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| {
            let name = command.get_program().to_string_lossy();
            format!("This system has no log to read, because {name} is missing.")
        })?;
    let (output, errors) = (child.stdout.take(), child.stderr.take());

    let deadline = Instant::now() + reader.patience;
    let (done, wait) = channel();
    // The end of the lines comes through the channel, or nothing when `each` has enough.
    let read = move || {
        let mut lines = BufReader::new(output.into_iter().next()?);
        let mut line = Vec::new();
        while read_line(&mut lines, &mut line).ok()? {
            if !each(&line) {
                return None;
            }
        }
        done.send(()).ok()
    };
    let result = thread::scope(|scope| {
        let thread = thread::Builder::new().name("journal".into());
        if let Err(error) = thread.spawn_scoped(scope, read) {
            let _ = child.kill();
            return Err(error.to_string());
        }
        let result = loop {
            match wait.recv_timeout(LOOK) {
                Err(RecvTimeoutError::Timeout)
                    if Instant::now() < deadline && (reader.is_wanted)() => {}
                result => break result,
            }
        };
        if result.is_err() {
            // It also ends the thread, which waits for more lines.
            let _ = child.kill();
        }
        Ok(result)
    });
    let mut text = String::new();
    // Never much, and it ends with the program.
    let _ = errors.map(|mut errors| errors.read_to_string(&mut text));
    let status = child.wait().map_err(|error| error.to_string())?;
    let result = result?;

    let is_partial = REFUSALS.iter().any(|reason| text.contains(reason));
    if let Some(advice) = reader.advice.filter(|_| is_partial) {
        return Err(advice.into());
    }
    if result.is_ok() && !status.success() {
        if is_partial {
            return Err(ONLY_OWN.into());
        }
        let reason = text.lines().next().unwrap_or("there is no reason given");
        return Err(format!("The log could not be read: {reason}"));
    }
    Ok(End {
        in_time: result != Err(RecvTimeoutError::Timeout),
        is_partial,
    })
}

/// Reads the next line of JSON into `line`. Of a very long text, or list of bytes, only the start
/// is kept, so that the line stays small whatever a program writes. False at the end.
#[cfg(any(unix, test))]
fn read_line(input: &mut impl std::io::BufRead, line: &mut Vec<u8>) -> std::io::Result<bool> {
    use std::io::{BufRead, Read};

    line.clear();
    let most = LONGEST_READ as u64;
    if input.by_ref().take(most).read_until(b'\n', line)? < LONGEST_READ || line.ends_with(b"\n") {
        return Ok(!line.is_empty());
    }
    let mut cut = Cut::default();
    for byte in std::mem::take(line) {
        cut.add(byte, line);
    }
    loop {
        let bytes = input.fill_buf()?;
        if bytes.is_empty() {
            return Ok(true);
        }
        let end = bytes.iter().position(|byte| *byte == b'\n');
        let used = end.map_or(bytes.len(), |end| end + 1);
        for &byte in &bytes[..used] {
            cut.add(byte, line);
        }
        input.consume(used);
        if end.is_some() {
            return Ok(true);
        }
    }
}

/// Where in the JSON of a long line we are.
#[cfg(any(unix, test))]
#[derive(Default)]
struct Cut {
    in_text: bool,
    /// How many bytes still belong to a `\` in a text.
    escaped: u8,
    /// Bytes of the text, or numbers in a list of them, which are bytes too.
    length: usize,
    skips: bool,
}

#[cfg(any(unix, test))]
impl Cut {
    fn add(&mut self, byte: u8, line: &mut Vec<u8>) {
        if self.in_text {
            if self.escaped > 0 {
                self.escaped = if byte == b'u' { 4 } else { self.escaped - 1 };
            } else if byte == b'"' {
                (self.in_text, self.skips, self.length) = (false, false, 0);
            } else {
                // Only in front of a letter, so no letter and no `\` is cut in two.
                if !self.skips && byte & 0xc0 != 0x80 && self.length >= LONGEST_READ {
                    self.skips = true;
                    line.extend_from_slice("…".as_bytes());
                }
                self.escaped = u8::from(byte == b'\\');
            }
            self.length += 1;
        } else {
            match byte {
                b'0'..=b'9' => {}
                // In front of a number, so that the list still ends as it should.
                b',' => {
                    self.length += 1;
                    self.skips = self.length >= LONGEST_READ;
                }
                _ => {
                    (self.skips, self.length) = (false, 0);
                    self.in_text = byte == b'"';
                }
            }
        }
        if !self.skips {
            line.push(byte);
        }
    }
}

#[cfg(target_os = "linux")]
fn severity(priority: Option<&str>) -> Severity {
    match priority {
        Some("0" | "1" | "2" | "3") => Severity::Critical,
        Some("4") => Severity::Warning,
        _ => Severity::Info,
    }
}

/// Time and severity of a line that is only counted.
#[cfg(target_os = "linux")]
fn parse_time(line: &[u8]) -> Option<(i64, Severity)> {
    #[derive(serde::Deserialize)]
    struct Fields {
        #[serde(rename = "__REALTIME_TIMESTAMP")]
        time: String,
        #[serde(rename = "PRIORITY")]
        priority: Option<serde_json::Value>,
    }
    let fields: Fields = serde_json::from_slice(line).ok()?;
    let priority = fields.priority.as_ref().and_then(field_text);
    let microseconds: i64 = fields.time.parse().ok()?;
    Some((microseconds / 1000, severity(priority.as_deref())))
}

/// Every line of the journal is one JSON object, with all values as text.
#[cfg(target_os = "linux")]
fn parse_line(line: &[u8]) -> Option<LogLine> {
    use serde_json::Value;

    let fields: serde_json::Map<String, Value> = serde_json::from_slice(line).ok()?;
    let text = |name: &str| fields.get(name).and_then(field_text);
    let microseconds: i64 = text("__REALTIME_TIMESTAMP")?.parse().ok()?;
    let service = text("_SYSTEMD_UNIT")
        // What a user runs is all in one service, so the program says more.
        .filter(|unit| unit.ends_with(".service") && !unit.starts_with("user@"));
    Some(LogLine {
        time: microseconds / 1000,
        severity: severity(text("PRIORITY").as_deref()),
        source: service
            .or_else(|| text("SYSLOG_IDENTIFIER"))
            .or_else(|| text("_COMM"))
            .unwrap_or_else(|| "unknown".into()),
        message: match fields.get("MESSAGE") {
            Some(Value::Null) => "(too long to show, use journalctl to read it)".into(),
            Some(value) => plain(&field_text(value)?),
            None => String::new(),
        },
    })
}

/// journalctl writes anything but clean text as a list of bytes. A field that a program sent
/// twice becomes a list of both.
#[cfg(target_os = "linux")]
fn field_text(value: &serde_json::Value) -> Option<String> {
    use serde_json::Value;

    match value {
        Value::String(text) => Some(text.clone()),
        Value::Array(items) if items.iter().all(Value::is_number) => {
            let bytes: Vec<u8> = items
                .iter()
                .filter_map(|item| item.as_u64()?.try_into().ok())
                .collect();
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        Value::Array(items) => field_text(items.first()?),
        _ => None,
    }
}

/// Without colours and other commands to a terminal. Anybody can write to the log.
fn plain(message: &str) -> String {
    let mut text = String::with_capacity(message.len());
    let mut letters = message.trim_end().chars().peekable();
    while let Some(letter) = letters.next() {
        if letter == '\x1b' && letters.next_if_eq(&'[').is_some() {
            // Ends with the first letter, such as the `m` in `ESC[31m`.
            letters.by_ref().find(|letter| ('@'..='~').contains(letter));
        } else if !letter.is_control() || matches!(letter, '\n' | '\t') {
            text.push(letter);
        }
    }
    text
}

/// Passes on what comes in batches, until `each` has enough. `next` waits for a moment and can come
/// back with nothing, which is not the end. That is `None`. False when there was no time for all.
#[cfg(any(windows, test))]
fn drain<T, E>(
    mut next: impl FnMut() -> Result<Option<Vec<T>>, E>,
    mut each: impl FnMut(&T) -> bool,
    has_time: impl Fn() -> bool,
) -> Result<bool, E> {
    while let Some(batch) = next()? {
        for one in &batch {
            if !each(one) {
                return Ok(true);
            }
            if !has_time() {
                return Ok(false);
            }
        }
        if batch.is_empty() && !has_time() {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(windows)]
fn read(reader: &Reader, query: &LogQuery, limit: usize) -> Result<Vec<LogLine>, String> {
    let filter = event_log::filter(query, crate::now());
    let mut lines = Vec::new();
    // Where a channel was cut off because there was no time for the rest.
    let mut from = i64::MIN;
    // One after the other, because together they do not come in the order of time.
    for channel in event_log::CHANNELS {
        let mut collected = Collected::new(reader, query, limit);
        let mut oldest = i64::MAX;
        let in_time = event_log::read(channel, &filter, reader, |event, publishers| {
            let Some(event) = event_log::line(event, publishers) else {
                return true;
            };
            oldest = event.time;
            collected.add(event)
        });
        let in_time = in_time.map_err(|error| cannot_read(reader, &error))?;
        if !in_time {
            from = from.max(oldest);
        }
        lines.extend(collected.lines);
    }
    lines.retain(|line| line.time >= from);
    if lines.is_empty() && from > i64::MIN {
        return Err(NOT_FOUND_YET.into());
    }
    // Each channel can have as much as both may have.
    keep_newest(&mut lines, limit, reader.most_bytes);
    Ok(lines)
}

#[cfg(any(windows, target_os = "macos"))]
fn keep_newest(lines: &mut Vec<LogLine>, limit: usize, most_bytes: usize) {
    lines.sort_by_key(|line| line.time);
    lines.drain(..lines.len().saturating_sub(limit));
    let mut bytes = 0;
    let fits = lines.iter().rev().take_while(|line| {
        bytes += serde_json::to_string(line).map_or(0, |text| text.len() + 1);
        bytes <= most_bytes
    });
    let fits = fits.count();
    lines.drain(..lines.len() - fits);
}

#[cfg(windows)]
fn count_lines(
    reader: &Reader,
    query: &LogQuery,
    count: &mut (dyn FnMut(i64, Severity) + Send),
) -> Result<bool, String> {
    let filter = event_log::filter(query, crate::now());
    for channel in event_log::CHANNELS {
        let in_time = event_log::read(channel, &filter, reader, |event, _| {
            if let Some(event) = event_log::fields(event) {
                count(event.time, event.severity);
            }
            true
        });
        if !in_time.map_err(|error| cannot_read(reader, &error))? {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(windows)]
fn cannot_read(reader: &Reader, error: &windows::core::Error) -> String {
    use windows::Win32::Foundation::ERROR_ACCESS_DENIED;

    let is_denied = error.code() == ERROR_ACCESS_DENIED.to_hresult();
    match reader.advice.filter(|_| is_denied) {
        Some(advice) => advice.into(),
        None => format!("The event log could not be read: {}", error.message()),
    }
}

#[cfg(windows)]
pub(crate) mod event_log {
    use std::collections::HashMap;
    use std::time::Instant;

    use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, ERROR_TIMEOUT};
    use windows::Win32::System::EventLog::{
        EVT_HANDLE, EVT_VARIANT, EVT_VARIANT_TYPE, EvtClose, EvtCreateRenderContext,
        EvtFormatMessage, EvtFormatMessageEvent, EvtNext, EvtOpenPublisherMetadata, EvtQuery,
        EvtQueryChannelPath, EvtQueryReverseDirection, EvtRender, EvtRenderContextSystem,
        EvtRenderContextUser, EvtRenderEventValues, EvtSystemEventID, EvtSystemLevel,
        EvtSystemPropertyIdEND, EvtSystemProviderName, EvtSystemTimeCreated, EvtVarTypeByte,
        EvtVarTypeFileTime, EvtVarTypeHexInt32, EvtVarTypeHexInt64, EvtVarTypeString,
        EvtVarTypeUInt16, EvtVarTypeUInt32, EvtVarTypeUInt64,
    };
    use windows::core::{HSTRING, PCWSTR, Result};

    use super::{LogLine, LogQuery, Reader, drain, plain};
    use crate::Severity;

    pub(super) const CHANNELS: [&str; 2] = ["System", "Application"];

    pub(crate) struct Handle(pub(crate) EVT_HANDLE);

    /// An event, and what it takes to read its values.
    pub(crate) struct Event<'a> {
        pub(crate) handle: Handle,
        pub(crate) context: &'a Handle,
    }

    /// The programs that wrote events, with their texts.
    pub(super) type Publishers = HashMap<String, Option<Handle>>;

    pub(crate) struct Fields {
        provider: String,
        pub(crate) id: u16,
        pub(super) severity: Severity,
        pub(crate) time: i64,
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle is open, and nothing uses it after this.
            let _ = unsafe { EvtClose(self.0) };
        }
    }

    /// The conditions of a query, as the event log understands them. Times are only roughly right.
    pub(super) fn filter(query: &LogQuery, now: i64) -> String {
        let mut conditions = Vec::new();
        // Events that a service wrote, and those that name it, such as when it was started. The
        // caller has made sure that the name has no quotes.
        if let Some(service) = &query.service {
            // Most events have the name that people see.
            let shown = crate::services::shown_name(service)
                .filter(|name| !name.contains('\''))
                .unwrap_or_else(|| service.to_owned());
            conditions.push(format!(
                "(System[Provider[@Name='{service}' or @Name='{shown}']] or \
                 EventData[Data='{service}' or Data='{shown}'])"
            ));
        }
        match query.severity {
            Some(Severity::Critical) => {
                conditions.push("System[(Level=1 or Level=2)]".into());
            }
            Some(Severity::Warning) => {
                conditions.push("System[(Level=1 or Level=2 or Level=3)]".into());
            }
            Some(Severity::Info) | None => {}
        }
        // Milliseconds from the event until now, with a second to spare.
        for (compare, age) in [
            (
                "<=",
                query
                    .after
                    .map(|after| now.saturating_sub(after).saturating_add(1_000)),
            ),
            (
                ">=",
                query
                    .before
                    .map(|before| now.saturating_sub(before).saturating_sub(1_000)),
            ),
        ] {
            if let Some(age) = age.filter(|age| *age > 0) {
                conditions.push(format!(
                    "System[TimeCreated[timediff(@SystemTime) {compare} {age}]]"
                ));
            }
        }
        if conditions.is_empty() {
            "*".into()
        } else {
            format!("*[{}]", conditions.join(" and "))
        }
    }

    /// Passes on the events of a channel, the newest first, until `each` has enough. False when
    /// there was no time for all of them.
    pub(super) fn read(
        channel: &str,
        filter: &str,
        reader: &Reader,
        mut each: impl FnMut(&Event, &mut Publishers) -> bool,
    ) -> Result<bool> {
        // Both channels together have to be done in time.
        let deadline = Instant::now() + reader.patience / CHANNELS.len() as u32;
        let flags = EvtQueryChannelPath.0 | EvtQueryReverseDirection.0;
        // SAFETY: the texts live during the calls, and nothing else owns the new handles.
        let events =
            unsafe { EvtQuery(None, &HSTRING::from(channel), &HSTRING::from(filter), flags) };
        let (events, context) = (Handle(events?), system_values()?);
        let next = || {
            let mut batch = [0_isize; 64];
            let mut count = 0;
            // SAFETY: the handle is open and the pointers are valid for the whole call.
            match unsafe { EvtNext(events.0, &mut batch, 1000, 0, &mut count) } {
                Ok(()) => {}
                Err(error) if error.code() == ERROR_NO_MORE_ITEMS.to_hresult() => return Ok(None),
                // Such as with a filter that fits few events.
                Err(error) if error.code() == ERROR_TIMEOUT.to_hresult() => count = 0,
                Err(error) => return Err(error),
            }
            // All of them first, so that every handle gets closed.
            let batch = batch[..count as usize].iter().map(|event| Event {
                handle: Handle(EVT_HANDLE(*event)),
                context: &context,
            });
            Ok(Some(batch.collect()))
        };
        let mut publishers = Publishers::new();
        drain(
            next,
            |event| each(event, &mut publishers),
            || Instant::now() <= deadline && (reader.is_wanted)(),
        )
    }

    /// For [`fields`].
    pub(crate) fn system_values() -> Result<Handle> {
        // SAFETY: nothing else owns the new handle.
        unsafe { EvtCreateRenderContext(None, EvtRenderContextSystem.0) }.map(Handle)
    }

    /// For [`texts`].
    pub(crate) fn user_values() -> Result<Handle> {
        // SAFETY: nothing else owns the new handle.
        unsafe { EvtCreateRenderContext(None, EvtRenderContextUser.0) }.map(Handle)
    }

    /// The values of an event, and how many of them there are. The texts are behind them, in the same
    /// buffer.
    fn values(event: &Handle, context: &Handle) -> Option<(Vec<EVT_VARIANT>, usize)> {
        let mut values = vec![EVT_VARIANT::default(); 256];
        let (mut used, mut count) = (0, 0);
        // SAFETY: the handles are open, and the size is that of the buffer.
        unsafe {
            EvtRender(
                Some(context.0),
                event.0,
                EvtRenderEventValues.0,
                size_of_val(&values[..]) as u32,
                Some(values.as_mut_ptr().cast()),
                &mut used,
                &mut count,
            )
        }
        .ok()?;
        Some((values, count as usize))
    }

    /// What the program gave to the event, in its order. Numbers are in hexadecimal.
    pub(crate) fn texts(event: &Event, context: &Handle) -> Vec<String> {
        let Some((values, count)) = values(&event.handle, context) else {
            return Vec::new();
        };
        let texts = values.iter().take(count).map(|value| {
            // SAFETY: the type says which of them is stored, and the texts are still in the buffer.
            unsafe {
                let is = |kind: EVT_VARIANT_TYPE| value.Type == kind.0 as u32;
                if is(EvtVarTypeString) {
                    value.Anonymous.StringVal.to_string().unwrap_or_default()
                } else if is(EvtVarTypeUInt32) || is(EvtVarTypeHexInt32) {
                    format!("{:x}", value.Anonymous.UInt32Val)
                } else if is(EvtVarTypeUInt64) || is(EvtVarTypeHexInt64) {
                    format!("{:x}", value.Anonymous.UInt64Val)
                } else {
                    String::new()
                }
            }
        });
        texts.collect()
    }

    pub(crate) fn fields(event: &Event) -> Option<Fields> {
        /// Milliseconds from 1601, where Windows starts to count, to 1970.
        const UNIX_EPOCH: i64 = 11_644_473_600_000;

        let (values, count) = values(&event.handle, event.context)?;
        if (count as i32) < EvtSystemPropertyIdEND.0 {
            return None;
        }
        let value = |index: i32, kind: i32| {
            let value = &values[index as usize];
            (value.Type == kind as u32).then_some(value.Anonymous)
        };
        // SAFETY: `value` has checked that this is the type that is stored.
        let (provider, id, level, time) = unsafe {
            (
                value(EvtSystemProviderName.0, EvtVarTypeString.0)?
                    .StringVal
                    .to_string()
                    .ok()?,
                value(EvtSystemEventID.0, EvtVarTypeUInt16.0)?.UInt16Val,
                value(EvtSystemLevel.0, EvtVarTypeByte.0).map_or(4, |level| level.ByteVal),
                value(EvtSystemTimeCreated.0, EvtVarTypeFileTime.0)?.FileTimeVal,
            )
        };
        Some(Fields {
            provider,
            id,
            severity: match level {
                1 | 2 => Severity::Critical,
                3 => Severity::Warning,
                _ => Severity::Info,
            },
            time: (time / 10_000) as i64 - UNIX_EPOCH,
        })
    }

    pub(super) fn line(event: &Event, publishers: &mut Publishers) -> Option<LogLine> {
        let Fields {
            provider,
            id,
            severity,
            time,
        } = fields(event)?;
        let publisher = publishers.entry(provider.clone()).or_insert_with(|| {
            // SAFETY: the text lives during the call, and nothing else owns the new handle.
            unsafe {
                EvtOpenPublisherMetadata(None, &HSTRING::from(&provider), PCWSTR::null(), 0, 0)
            }
            .ok()
            .map(Handle)
        });
        let message = publisher
            .as_ref()
            .and_then(|publisher| message(publisher, &event.handle))
            // The program that wrote it did not install its texts, or is gone.
            .unwrap_or_else(|| format!("Event {id}, without a description"));
        Some(LogLine {
            time,
            severity,
            source: provider,
            message,
        })
    }

    fn message(publisher: &Handle, event: &Handle) -> Option<String> {
        let flags = EvtFormatMessageEvent.0;
        let mut length = 0;
        // SAFETY: the handles are open and the pointers are valid during both calls. The first
        // one fails, and tells how long the text is.
        unsafe {
            let (publisher, event) = (Some(publisher.0), Some(event.0));
            let _ = EvtFormatMessage(publisher, event, 0, None, flags, None, &mut length);
            let mut text = vec![0; length as usize];
            EvtFormatMessage(
                publisher,
                event,
                0,
                None,
                flags,
                Some(&mut text),
                &mut length,
            )
            .ok()?;
            let end = text.iter().position(|letter| *letter == 0);
            Some(plain(&String::from_utf16_lossy(
                &text[..end.unwrap_or(text.len())],
            )))
        }
    }
}

/// `log` only reads forwards, and a Mac writes thousands of lines a minute. So this looks at the last
/// seconds, and then at longer and longer times before them, until there are enough lines.
#[cfg(target_os = "macos")]
fn read(reader: &Reader, query: &LogQuery, limit: usize) -> Result<Vec<LogLine>, String> {
    use std::time::Instant;

    /// What the first look is at.
    const FIRST: i64 = 10_000;
    /// The system keeps less than this.
    const OLDEST: i64 = 60 * 24 * 60 * MINUTE;

    let Some(filter) = log_filter(query) else {
        return Ok(Vec::new());
    };
    let deadline = Instant::now() + reader.patience;
    let now = crate::now();
    // Without the moments themselves, as everywhere.
    let mut to = query.before.unwrap_or(i64::MAX).min(now + 1000);
    let oldest = query.after.unwrap_or(i64::MIN).max(now - OLDEST);
    let (mut lines, mut span) = (Vec::new(), FIRST);
    while lines.len() < limit && to > oldest {
        let from = (to - span).max(oldest);
        // All that match are needed here, because the newest come last.
        let all = Reader {
            patience: deadline.saturating_duration_since(Instant::now()),
            most_bytes: usize::MAX,
            ..*reader
        };
        let part = LogQuery {
            after: Some(from),
            before: Some(to),
            ..query.clone()
        };
        let mut found = Collected::new(&all, &part, usize::MAX);
        let end = lines_of(log_show(from, to, &filter), &all, |line| {
            if let Some(line) = parse_log_line(line) {
                found.add(line);
            }
            if found.lines.len() >= 2 * limit {
                found.lines.drain(..limit);
            }
            true
        })?;
        if !end.in_time || !(reader.is_wanted)() {
            // The newest of this part were not read yet, so there would be a hole.
            if lines.is_empty() {
                return Err(NOT_FOUND_YET.into());
            }
            break;
        }
        lines.append(&mut found.lines);
        // What is at this moment itself belongs to the next part.
        to = from + 1;
        if from == oldest {
            break;
        }
        span *= 6;
    }
    keep_newest(&mut lines, limit, reader.most_bytes);
    Ok(lines)
}

/// Counting takes as long as reading, which for an hour would be minutes.
#[cfg(target_os = "macos")]
fn count_lines(
    _: &Reader,
    _: &LogQuery,
    _: &mut (dyn FnMut(i64, Severity) + Send),
) -> Result<bool, String> {
    Err("A Mac writes too many lines to count them.".into())
}

/// What `log` itself leaves out. The search is not part of it, because it must only see what may be
/// shown. Nothing when there is no such service.
#[cfg(target_os = "macos")]
fn log_filter(query: &LogQuery) -> Option<String> {
    let mut filter = "eventType == logEvent".to_owned();
    match query.severity {
        Some(Severity::Critical) => filter.push_str(" AND messageType == fault"),
        Some(Severity::Warning) => filter.push_str(" AND messageType >= error"),
        Some(Severity::Info) | None => {}
    }
    if let Some(service) = &query.service {
        let program = crate::services_macos::program(service)?;
        filter.push_str(&format!(" AND process == \"{program}\""));
    }
    Some(filter)
}

#[cfg(target_os = "macos")]
fn log_show(from: i64, to: i64, filter: &str) -> std::process::Command {
    // One argument each, and every value behind the name of its option.
    let mut command = std::process::Command::new("/usr/bin/log");
    command
        .args(["show", "--style", "ndjson"])
        .args(["--start", &format!("@{}", from.div_euclid(1000))])
        .args(["--end", &format!("@{}", to.div_euclid(1000) + 1)])
        .args(["--predicate", filter]);
    command
}

/// Every line is one JSON object. The last one only says how many there were.
#[cfg(any(target_os = "macos", all(test, unix)))]
fn parse_log_line(line: &[u8]) -> Option<LogLine> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Fields {
        timestamp: String,
        message_type: Option<String>,
        event_message: Option<String>,
        process_image_path: Option<String>,
    }
    let fields: Fields = serde_json::from_slice(line).ok()?;
    let program = fields.process_image_path.unwrap_or_default();
    let program = program.rsplit('/').next().filter(|name| !name.is_empty());
    Some(LogLine {
        time: crate::crashes_macos::time(&fields.timestamp)?,
        severity: match fields.message_type.as_deref() {
            Some("Fault") => Severity::Critical,
            Some("Error") => Severity::Warning,
            _ => Severity::Info,
        },
        source: program.unwrap_or("unknown").to_owned(),
        message: plain(&fields.event_message.unwrap_or_default()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_to_the_terminal_are_removed() {
        assert_eq!(
            plain("\x1b[1;31mError\x1b[0m: a\tb\r\nc\n"),
            "Error: a\tb\nc"
        );
        assert_eq!(plain("\x1b]0;title\x07x"), "]0;titlex");
        assert_eq!(plain("\x1b[31"), "");
        assert_eq!(plain("é\u{9b}"), "é");
    }

    #[cfg(unix)]
    #[test]
    fn reads_a_line_of_the_log_of_a_mac() {
        let line = br#"{"timezoneName":"","messageType":"Error","eventType":"logEvent",
            "source":null,"userID":0,"timestamp":"2027-01-01 13:04:31.936912+0000",
            "eventMessage":"no answer","processImagePath":"\/usr\/sbin\/mDNSResponder"}"#;
        let line = parse_log_line(line).unwrap();
        assert_eq!(line.time, 1_798_808_671_936);
        assert_eq!(
            (line.severity, &*line.source),
            (Severity::Warning, "mDNSResponder")
        );
        assert_eq!(line.message, "no answer");
        assert_eq!(parse_log_line(br#"{"count":219464,"finished":1}"#), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "needs an administrator, and a log that somebody writes to"]
    fn reads_the_newest_lines_of_a_mac() {
        let started = std::time::Instant::now();
        let query = LogQuery {
            limit: 200,
            ..LogQuery::default()
        };
        let lines = logs(&query).unwrap();
        println!("{} lines in {:?}", lines.len(), started.elapsed());
        assert_eq!(lines.len(), 200);
        assert!(lines.is_sorted_by_key(|line| line.time));
        assert!(crate::now() - lines[199].time < 60_000);
        let worse = logs(&LogQuery {
            severity: Some(Severity::Critical),
            ..query.clone()
        });
        let worse = worse.unwrap();
        println!("{} faults, {:?}", worse.len(), started.elapsed());
        assert!(worse.iter().all(|line| line.severity == Severity::Critical));
        // Only those before, without the moment itself.
        let middle = lines[100].time;
        let before = logs(&LogQuery {
            before: Some(middle),
            ..query.clone()
        });
        assert!(before.unwrap().iter().all(|line| line.time < middle));
        let service = logs(&LogQuery {
            service: Some("com.openssh.sshd".into()),
            limit: 5,
            after: Some(crate::now() - 600_000),
            ..query
        });
        println!("{service:?}, {:?}", started.elapsed());
        service.unwrap();
    }

    #[test]
    fn a_pause_is_not_the_end_of_the_log() {
        use std::cell::Cell;

        let read = |batches: &[&[u32]], looks: u32, most: usize| {
            let mut batches = batches.iter();
            let (mut seen, looks) = (Vec::new(), Cell::new(looks));
            let in_time = drain(
                || Ok::<_, ()>(batches.next().map(|batch| batch.to_vec())),
                |one| {
                    seen.push(*one);
                    seen.len() < most
                },
                || looks.replace(looks.get().saturating_sub(1)) > 0,
            );
            (seen, in_time.unwrap())
        };
        assert_eq!(
            read(&[&[1, 2], &[], &[], &[3]], 99, 99),
            (vec![1, 2, 3], true)
        );
        assert_eq!(read(&[&[1], &[], &[], &[3]], 2, 99), (vec![1], false));
        assert_eq!(read(&[&[1, 2, 3]], 1, 99), (vec![1, 2], false));
        assert_eq!(
            read(&[&[1, 2, 3], &[4]], 99, 2),
            (vec![1, 2], true),
            "enough"
        );
        assert_eq!(read(&[], 0, 99), (vec![], true));
    }

    #[test]
    fn hostile_queries_are_refused() {
        let query = |service: &str, limit| LogQuery {
            service: Some(service.into()),
            limit,
            ..LogQuery::default()
        };
        assert!(logs(&query("a' or '1'='1", 10)).is_err());
        assert!(logs(&query("", 10)).is_err());
        assert_eq!(logs(&LogQuery::default()), Ok(Vec::new()), "limit 0");
    }

    fn reader<'a>(is_wanted: &'a (dyn Fn() -> bool + Sync)) -> Reader<'a> {
        Reader {
            show: &|message| message.replace("hunter2", "***"),
            is_wanted,
            patience: Duration::from_secs(20),
            longest_message: 20,
            most_bytes: 400,
            advice: Some("Ask an administrator."),
        }
    }

    #[test]
    fn a_search_finds_only_what_is_shown() {
        let reader = reader(&|| true);
        let line = |time, message: &str| LogLine {
            time,
            severity: Severity::Info,
            source: "Web.service".into(),
            message: message.into(),
        };
        let found = |search: &str, limit, messages: &[&str]| {
            let query = LogQuery {
                search: Some(search.into()),
                before: Some(9),
                ..LogQuery::default()
            };
            let mut collected = Collected::new(&reader, &query, limit);
            let mut messages = messages.iter().rev().zip(0..);
            let has_room = messages.all(|(message, age)| collected.add(line(9 - age, message)));
            let lines = collected.finish(true).unwrap().into_iter();
            let messages: Vec<_> = lines.map(|line| line.message).collect();
            (messages, has_room)
        };
        let all = ["Login hunter2", "a.b", "ÄRGER", "aXb", "too new"];
        assert_eq!(found("hunter", 9, &all).0, [""; 0]);
        assert_eq!(found("LOGIN", 9, &all).0, ["Login ***"]);
        assert_eq!(found("a.b", 9, &all).0, ["a.b"], "no pattern");
        assert_eq!(found("ärger", 9, &all).0, ["ÄRGER"]);
        assert_eq!(found("web", 9, &all).0.len(), 4, "the source");
        assert_eq!(
            found("", 2, &all),
            (vec!["ÄRGER".into(), "aXb".into()], false)
        );

        let long = "é".repeat(50);
        assert_eq!(
            found("", 9, &[&long, ""]).0,
            [format!("{}…", "é".repeat(10))]
        );
        let (many, has_room) = found("", 9_000, &[&*long; 50]);
        assert!((3..8).contains(&many.len()) && !has_room, "{}", many.len());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn values_cannot_become_options() {
        let query = LogQuery {
            service: Some("a.service".into()),
            severity: Some(Severity::Warning),
            search: Some("--rotate".into()),
            after: Some(-5),
            before: Some(1_500),
            limit: 5,
        };
        let command = journal(&query, "PRIORITY");
        let arguments: Vec<_> = command.get_args().skip(4).collect();
        assert_eq!(
            arguments,
            [
                "--unit=a.service",
                "--priority=warning",
                "--since=@0.000",
                "--until=@1.500"
            ]
        );
        for service in ["--rotate", "--rotate.service", "a*.service", "a b.service"] {
            let service = Some(service.to_owned());
            let query = LogQuery {
                service: service.clone(),
                limit: 5,
                ..LogQuery::default()
            };
            assert!(logs(&query).is_err(), "{service:?}");
            let range = TimeRange { from: 0, to: 1 };
            assert!(reader(&|| true).activity(range, service).is_err());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_that_goes_on_is_ended() {
        use std::process::Command;
        use std::time::Instant;

        let shell = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            command
        };
        let start = Instant::now();
        let hangs = || shell("echo $$; echo b; exec sleep 60");
        let waits = |reader: &Reader, most| {
            let mut lines = Vec::new();
            let end = lines_of(hangs(), reader, |line| {
                lines.push(String::from_utf8_lossy(line).trim().to_owned());
                lines.len() < most
            });
            let pid = lines[0].parse().unwrap();
            assert_eq!(crate::procfs::cpu_time(pid), None, "it still runs");
            (lines.len(), end.unwrap().in_time)
        };
        let nobody = |since: Instant| since.elapsed() < Duration::from_secs(2);
        assert_eq!(waits(&reader(&|| nobody(start)), 9), (2, false));
        assert_eq!(waits(&reader(&|| true), 1), (1, true), "it has enough");
        let hasty = Reader {
            patience: Duration::from_secs(2),
            ..reader(&|| true)
        };
        assert_eq!(waits(&hasty, 9), (2, false));
        assert!(start.elapsed() < Duration::from_secs(20));

        // The two ways in which journalctl says that it may not read everything.
        for hint in [
            "echo {}; echo 'Hint: You are currently not seeing messages from other users' >&2",
            "echo 'No journal files were opened due to insufficient permissions.' >&2; exit 1",
        ] {
            let error = lines_of(shell(hint), &reader(&|| true), |_| true).err();
            assert_eq!(error.as_deref(), Some("Ask an administrator."));
        }
        // Without advice, whoever may read nothing at all hears that, also when only following.
        let nothing =
            "echo 'No journal files were opened due to insufficient permissions.' >&2; exit 1";
        let own = Reader {
            advice: None,
            ..reader(&|| true)
        };
        assert_eq!(
            lines_of(shell(nothing), &own, |_| true).err().as_deref(),
            Some(ONLY_OWN)
        );
        let error = lines_of(shell("echo Oops >&2; exit 1"), &reader(&|| true), |_| true);
        assert!(error.err().unwrap().ends_with("Oops"));
    }

    #[test]
    fn a_very_long_value_keeps_only_its_start() {
        let text = format!(
            r#"Process 1 dumped core.\n{}"#,
            r#"é\"\u001b\\"#.repeat(20_000)
        );
        let bytes = vec!["200"; 40_000].join(",");
        let journal = format!(
            "{{\"MESSAGE\":\"{text}\",\"PRIORITY\":\"2\"}}\n\
             {{\"MESSAGE\":[[{bytes}],[{bytes}]],\"PRIORITY\":\"3\"}}\n\
             {{\"PRIORITY\":\"4\"}}\n"
        );
        // A small buffer, so that the cuts fall between two reads.
        let mut input = std::io::BufReader::with_capacity(7, journal.as_bytes());
        let mut line = Vec::new();
        let mut next = || {
            read_line(&mut input, &mut line).unwrap().then(|| {
                // A list of bytes takes four letters for each.
                assert!(line.len() < 9 * LONGEST_READ, "{}", line.len());
                serde_json::from_slice::<serde_json::Value>(&line).unwrap()
            })
        };
        let first = next().unwrap();
        let message = first["MESSAGE"].as_str().unwrap();
        assert!(message.starts_with("Process 1 dumped core.\né\"\u{1b}\\"));
        assert!(message.len() <= LONGEST_READ + 3 && message.ends_with('…'));
        assert_eq!(first["PRIORITY"], "2", "what follows it stays");
        let second = next().unwrap();
        assert_eq!(second["MESSAGE"][1].as_array().unwrap().len(), LONGEST_READ);
        assert_eq!(second["PRIORITY"], "3");
        assert_eq!(next().unwrap()["PRIORITY"], "4");
        assert_eq!(next(), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn counts_need_only_two_fields() {
        let parse = |line: &str| parse_time(line.as_bytes());
        assert_eq!(
            parse(r#"{"__CURSOR":"s","__REALTIME_TIMESTAMP":"61000000","PRIORITY":"3"}"#),
            Some((61_000, Severity::Critical))
        );
        assert_eq!(
            parse(r#"{"__REALTIME_TIMESTAMP":"1000","PRIORITY":["4","6"]}"#),
            Some((1, Severity::Warning))
        );
        assert_eq!(
            parse(r#"{"__REALTIME_TIMESTAMP":"1000"}"#),
            Some((1, Severity::Info))
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn parses_the_journal() {
        let parse = |line: &str| parse_line(line.as_bytes());
        let line = |time, severity, source: &str, message: &str| {
            Some(LogLine {
                time,
                severity,
                source: source.into(),
                message: message.into(),
            })
        };
        assert_eq!(
            parse(
                r#"{"__CURSOR":"s=1","__REALTIME_TIMESTAMP":"1797663160123456","PRIORITY":"3","_SYSTEMD_UNIT":"nginx.service","SYSLOG_IDENTIFIER":"nginx","MESSAGE":"bind() failed"}"#
            ),
            line(
                1_797_663_160_123,
                Severity::Critical,
                "nginx.service",
                "bind() failed"
            )
        );
        assert_eq!(
            parse(
                r#"{"__REALTIME_TIMESTAMP":"1000","PRIORITY":"4","_SYSTEMD_UNIT":"user@1000.service","SYSLOG_IDENTIFIER":"kwin","MESSAGE":[27,91,51,49,109,104,105]}"#
            ),
            line(1, Severity::Warning, "kwin", "hi")
        );
        assert_eq!(
            parse(r#"{"__REALTIME_TIMESTAMP":"1000","_COMM":["a","b"],"MESSAGE":null}"#),
            line(
                1,
                Severity::Info,
                "a",
                "(too long to show, use journalctl to read it)"
            )
        );
        assert_eq!(parse(r#"{"MESSAGE":"no time"}"#), None);
        assert_eq!(parse(""), None);
    }
}
