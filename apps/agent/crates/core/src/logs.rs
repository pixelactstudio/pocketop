//! The log of the system: the journal on Linux, the event log on Windows.
#![allow(unused_variables)] // Until it is written.

use crate::Severity;

#[derive(Debug, Clone, PartialEq)]
pub struct LogLine {
    /// Unix milliseconds.
    pub time: i64,
    pub severity: Severity,
    /// The service or program that wrote it.
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogQuery {
    /// Only this service.
    pub service: Option<String>,
    /// Only lines after this time, in Unix milliseconds.
    pub after: Option<i64>,
    /// At most this many of the newest lines.
    pub limit: usize,
}

/// Oldest first. Slow, so call it from a thread that may wait.
pub fn logs(query: &LogQuery) -> Result<Vec<LogLine>, String> {
    todo!()
}
