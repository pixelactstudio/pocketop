//! The log of the system: the journal on Linux, the event log on Windows.

use crate::Severity;
use crate::types::wire;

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
    }
}

/// More lines than anyone reads, and few enough to keep in memory.
const MOST_LINES: usize = 10_000;

/// Oldest first. Slow, so call it from a thread that may wait.
pub fn logs(query: &LogQuery) -> Result<Vec<LogLine>, String> {
    if let Some(service) = &query.service
        && !crate::actions::is_service_name(service)
    {
        return Err("This is not the name of a service.".into());
    }
    let limit = query.limit.min(MOST_LINES);
    if limit == 0 {
        return Ok(Vec::new());
    }
    read(query, limit)
}

#[cfg(target_os = "linux")]
fn read(query: &LogQuery, limit: usize) -> Result<Vec<LogLine>, String> {
    let mut command = std::process::Command::new("journalctl");
    command
        .args(["--output=json", "--no-pager"])
        .arg("--output-fields=MESSAGE,PRIORITY,SYSLOG_IDENTIFIER,_SYSTEMD_UNIT,_COMM")
        .arg(format!("--lines={limit}"))
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null());
    if let Some(service) = &query.service {
        command.arg(format!("--unit={service}"));
    }
    if let Some(after) = query.after {
        let after = after.max(0);
        command.arg(format!("--since=@{}.{:03}", after / 1000, after % 1000));
    }
    if let Some(before) = query.before {
        let before = before.max(0);
        command.arg(format!("--until=@{}.{:03}", before / 1000, before % 1000));
    }
    let output = command
        .output()
        .map_err(|_| "This system has no journal to read, because journalctl is missing.")?;
    let errors = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        let reason = errors.lines().next().unwrap_or("journalctl gave no reason");
        return Err(format!("The journal could not be read: {reason}"));
    }
    let mut lines: Vec<_> = output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(parse_line)
        // The options include the time itself.
        .filter(|line| query.after.is_none_or(|after| line.time > after))
        .filter(|line| query.before.is_none_or(|before| line.time < before))
        .collect();
    if lines.is_empty()
        && query.after.is_none()
        && errors.contains("not seeing messages from other")
    {
        return Err(
            "You may only read your own log. To see the rest, run `sudo usermod -aG \
             systemd-journal $USER` and log in again."
                .into(),
        );
    }
    lines.sort_by_key(|line| line.time);
    Ok(lines)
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
        severity: match text("PRIORITY").as_deref() {
            Some("0" | "1" | "2" | "3") => Severity::Critical,
            Some("4") => Severity::Warning,
            _ => Severity::Info,
        },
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
#[cfg(any(target_os = "linux", windows, test))]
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

#[cfg(windows)]
fn read(query: &LogQuery, limit: usize) -> Result<Vec<LogLine>, String> {
    let filter = event_log::filter(query);
    let mut lines = Vec::new();
    // One after the other, because together they do not come in the order of time.
    for channel in ["System", "Application"] {
        lines.extend(
            event_log::read(channel, &filter, query, limit)
                .map_err(|error| format!("The event log could not be read: {}", error.message()))?,
        );
    }
    lines.sort_by_key(|line| line.time);
    lines.drain(..lines.len().saturating_sub(limit));
    Ok(lines)
}

#[cfg(windows)]
mod event_log {
    use std::collections::HashMap;

    use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, ERROR_TIMEOUT};
    use windows::Win32::System::EventLog::{
        EVT_HANDLE, EVT_VARIANT, EvtClose, EvtCreateRenderContext, EvtFormatMessage,
        EvtFormatMessageEvent, EvtNext, EvtOpenPublisherMetadata, EvtQuery, EvtQueryChannelPath,
        EvtQueryReverseDirection, EvtRender, EvtRenderContextSystem, EvtRenderEventValues,
        EvtSystemEventID, EvtSystemLevel, EvtSystemPropertyIdEND, EvtSystemProviderName,
        EvtSystemTimeCreated, EvtVarTypeByte, EvtVarTypeFileTime, EvtVarTypeString,
        EvtVarTypeUInt16,
    };
    use windows::core::{HSTRING, PCWSTR, Result};

    use super::{LogLine, LogQuery, plain};
    use crate::Severity;

    struct Handle(EVT_HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle is open, and nothing uses it after this.
            let _ = unsafe { EvtClose(self.0) };
        }
    }

    pub(super) fn filter(query: &LogQuery) -> String {
        let mut conditions: Vec<_> = query.service.iter().map(|name| of_service(name)).collect();
        // Without this, it would go through everything newer. A little more than needed, because
        // the clock goes on until the system looks.
        conditions.extend(query.before.map(|before| {
            let age = crate::now().saturating_sub(before).max(0);
            format!("System[TimeCreated[timediff(@SystemTime) >= {age}]]")
        }));
        if conditions.is_empty() {
            return "*".to_owned();
        }
        format!("*[{}]", conditions.join(" and "))
    }

    /// Events that a service wrote, and those that name it, such as when it was started. The
    /// caller has made sure that the name has no quotes.
    fn of_service(service: &str) -> String {
        // Most events have the name that people see.
        let shown = crate::services::shown_name(service)
            .filter(|name| !name.contains('\''))
            .unwrap_or_else(|| service.to_owned());
        format!(
            "(System[Provider[@Name='{service}' or @Name='{shown}']] or \
             EventData[Data='{service}' or Data='{shown}'])"
        )
    }

    /// The newest events of a channel, newest first.
    pub(super) fn read(
        channel: &str,
        filter: &str,
        query: &LogQuery,
        limit: usize,
    ) -> Result<Vec<LogLine>> {
        let flags = EvtQueryChannelPath.0 | EvtQueryReverseDirection.0;
        // SAFETY: the texts live during the calls, and nothing else owns the new handles.
        let (events, context) = unsafe {
            (
                EvtQuery(None, &HSTRING::from(channel), &HSTRING::from(filter), flags)
                    .map(Handle)?,
                EvtCreateRenderContext(None, EvtRenderContextSystem.0).map(Handle)?,
            )
        };
        let mut publishers = HashMap::new();
        let mut lines = Vec::new();
        while lines.len() < limit {
            let mut batch = [0_isize; 64];
            let mut count = 0;
            // SAFETY: the handle is open and the pointers are valid for the whole call.
            match unsafe { EvtNext(events.0, &mut batch, 1000, 0, &mut count) } {
                Ok(()) => {}
                Err(error)
                    if [ERROR_NO_MORE_ITEMS.to_hresult(), ERROR_TIMEOUT.to_hresult()]
                        .contains(&error.code()) =>
                {
                    break;
                }
                Err(error) => return Err(error),
            }
            // All of them first, so that every handle gets closed.
            let batch: Vec<_> = batch[..count as usize]
                .iter()
                .map(|event| Handle(EVT_HANDLE(*event)))
                .collect();
            for event in &batch {
                let Some(line) = line(event, &context, &mut publishers) else {
                    continue;
                };
                if lines.len() == limit || query.after.is_some_and(|after| line.time <= after) {
                    return Ok(lines);
                }
                if query.before.is_some_and(|before| line.time >= before) {
                    continue;
                }
                lines.push(line);
            }
        }
        Ok(lines)
    }

    fn line(
        event: &Handle,
        context: &Handle,
        publishers: &mut HashMap<String, Option<Handle>>,
    ) -> Option<LogLine> {
        /// Milliseconds from 1601, where Windows starts to count, to 1970.
        const UNIX_EPOCH: i64 = 11_644_473_600_000;

        // The texts are behind the values, in the same buffer.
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
            .and_then(|publisher| message(publisher, event))
            // The program that wrote it did not install its texts, or is gone.
            .unwrap_or_else(|| format!("Event {id}, without a description"));
        Some(LogLine {
            time: (time / 10_000) as i64 - UNIX_EPOCH,
            severity: match level {
                1 | 2 => Severity::Critical,
                3 => Severity::Warning,
                _ => Severity::Info,
            },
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

#[cfg(target_os = "macos")]
fn read(_: &LogQuery, _: usize) -> Result<Vec<LogLine>, String> {
    Err("Reading the log does not work on macOS yet.".into())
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
